#!/usr/bin/env python3
"""Pairs a debug havend with a server that has an IP address and its own certificate.

A pairing code that carries the fingerprint of the server's key is enough to
trust a server at an IP address; the system still checks the address, the dates
and the purpose of its certificate. Every other server must be refused before
it gets a pairing code or a device key. The server is scripts/stand_in_slyyd.py
behind real TLS, on this computer; the certificates are made here.

usage: scripts/ip_trust_check.py <debug havend>
Needs openssl; otherwise stdlib only.
"""

import base64
import hashlib
import json
import os
import pathlib
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zlib

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import stand_in_slyyd  # noqa: E402

DAY = 86400
LEAF = "critical,CA:FALSE"
SERVER = "serverAuth"


def openssl(*args) -> bytes:
    return subprocess.run(["openssl", *map(str, args)], check=True, capture_output=True).stdout


class Key:
    def __init__(self, folder: pathlib.Path, name: str):
        self.folder, self.name = folder, name
        self.file = folder / f"{name}.key"
        self.file.write_bytes(openssl("ecparam", "-name", "prime256v1", "-genkey", "-noout"))
        self.fingerprint = hashlib.sha256(openssl("pkey", "-in", self.file, "-pubout", "-outform", "DER")).digest()

    def certificate(self, name="IP:127.0.0.1", start=-DAY, end=90 * DAY, purpose=SERVER, issuer=None) -> str:
        """A certificate this key signed itself, or another key did, as PEM."""
        work = pathlib.Path(tempfile.mkdtemp(dir=self.folder))
        (work / "index").touch()
        (work / "serial").write_text(os.urandom(8).hex() + "\n")
        config = work / "config"
        config.write_text(
            f"[ca]\ndefault_ca=own\n[own]\nnew_certs_dir={work.as_posix()}\ndatabase={(work / 'index').as_posix()}\n"
            f"serial={(work / 'serial').as_posix()}\ndefault_md=sha256\npolicy=policy\nx509_extensions=leaf\n"
            "[policy]\ncommonName=supplied\n[req]\ndistinguished_name=subject\n[subject]\n"
            f"[leaf]\nsubjectAltName={name}\nextendedKeyUsage={purpose}\n"
            # A company's own authority often leaves these two out.
            + ("" if issuer else f"basicConstraints={LEAF}\nkeyUsage=critical,digitalSignature\n")
        )
        request, out = work / "request", work / "certificate"
        openssl("req", "-new", "-key", self.file, "-subj", f"/CN={self.name}", "-config", config, "-out", request)
        signer = ["-keyfile", self.file, "-selfsign"]
        if issuer:
            (work / "issuer").write_text(issuer.certificate())
            signer = ["-keyfile", issuer.file, "-cert", work / "issuer"]
        at = [time.strftime("%y%m%d%H%M%SZ", time.gmtime(time.time() + s)) for s in (start, end)]
        openssl("ca", "-batch", "-notext", "-config", config, *signer, "-in", request,
                "-startdate", at[0], "-enddate", at[1], "-out", out)
        return out.read_text()


class Connection(stand_in_slyyd.Connection):
    def handle(self) -> None:
        # Haven speaks first; a client that only looked at the certificate says nothing.
        try:
            if not self.rfile.peek(1):
                return
        except OSError:
            return
        self.server.spoken += 1
        super().handle()


class Server(stand_in_slyyd.Slyyd):
    """The stand-in behind TLS. Counts who got as far as sending something."""

    def __init__(self, folder: pathlib.Path):
        super().__init__(0, folder)
        self.RequestHandlerClass = Connection
        self.port = self.server_address[1]
        self.folder, self.spoken, self.names = folder, 0, set()

    def show(self, key: Key, *chain: str) -> None:
        """From now on the server has this key and these certificates."""
        pem = self.folder / "chain.pem"
        pem.write_text("".join(chain))
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(pem, key.file)
        context.sni_callback = lambda _, name, __: self.names.add(name)
        self.context = context
        for connection in list(self.open):
            connection.request.shutdown(socket.SHUT_RDWR)

    def get_request(self):
        plain, address = super().get_request()
        plain.settimeout(10)
        tls = self.context.wrap_socket(plain, server_side=True)
        tls.settimeout(None)
        return tls, address


class Haven:
    def __init__(self, binary: str, folder: pathlib.Path):
        self.binary = binary
        self.env = dict(os.environ, HAVEN_SOCKET=str(folder / "s"), HAVEN_DATA_DIR=str(folder / "data"),
                        HAVEN_TEST_KEYSTORE_DIR=str(folder / "keys"), NO_PROXY="*")
        (folder / "keys").mkdir()
        self.log = folder / "havend.log"
        self.process = subprocess.Popen([binary, "serve"], env=self.env, stderr=open(self.log, "wb"))
        until(lambda: self.run("status").returncode == 0, "havend does not start")

    def run(self, *args, text=None):
        return subprocess.run([self.binary, *args], env=self.env, input=text, capture_output=True, text=True, timeout=60)

    def pair(self, code: str) -> str:
        """What went wrong, or nothing."""
        result = self.run("pair", "-", text=code)
        return "" if result.returncode == 0 else result.stderr.strip()

    def link(self) -> str:
        return json.loads(self.run("status", "--json").stdout)["link"]["state"]


def until(condition, what: str, seconds=40) -> None:
    end = time.monotonic() + seconds
    while not condition():
        if time.monotonic() > end:
            raise SystemExit(f"ip trust: {what}")
        time.sleep(0.1)


def code(host: str, *keys: Key, expires=300) -> str:
    """A pairing code as in haven-core/src/link.rs, with the fingerprints of these keys."""
    body = bytes([1, len(keys)]) + struct.pack("!I", int(time.time()) + expires) + os.urandom(32)
    body += b"".join(k.fingerprint for k in keys) + host.encode()
    return "slyy_" + base64.urlsafe_b64encode(body + struct.pack("!I", zlib.crc32(body))).decode().rstrip("=")


def code_without_fingerprint(host: str) -> str:
    return json.dumps({"slyy": 1, "url": f"wss://{host}/v1/racp/ws", "token": "ppt1." + os.urandom(16).hex(),
                       "exp": "2099-01-01T00:00:00.000Z"}, separators=(",", ":"))


def main(binary: str) -> None:
    folder = pathlib.Path(tempfile.mkdtemp(prefix="ip-"))
    own, following, other, company = (Key(folder, n) for n in ("own", "next", "other", "company"))
    server = Server(folder)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    haven = Haven(binary, folder)
    address, name = f"127.0.0.1:{server.port}", f"localhost:{server.port}"
    good = own.certificate()
    issued = dict(name="DNS:slyyd.test,IP:127.0.0.1", issuer=company)
    certificate = "TLS handshake with" if sys.platform != "darwin" else "OSStatus -98"
    failures = []

    def check(what: str, ok: bool, seen="") -> None:
        print(f"{'ok  ' if ok else 'FAIL'} {what}" + ("" if ok else f"  [{seen}]"), flush=True)
        if not ok:
            failures.append(what)

    def refused(what: str, pairing_code: str, reason: str, key: Key, *chain: str) -> None:
        server.show(key, *chain)
        before = server.spoken
        said = haven.pair(pairing_code)
        ok = reason in said and server.spoken == before and haven.link() == "unpaired"
        check(f"refused, and nothing sent: {what}", ok, f"{said or 'paired'}; sent {server.spoken - before}")

    try:
        wrong_key = "matches neither pin"
        refused("another key", code(address, own, following), wrong_key, other, other.certificate())
        refused("another key, with the right certificate behind it", code(address, own), wrong_key, other, other.certificate(), good)
        refused("certificate for another address", code(address, own), certificate, own, own.certificate("IP:127.0.0.2"))
        refused("certificate for a name only", code(address, own), certificate, own, own.certificate("DNS:localhost"))
        refused("expired certificate", code(address, own), certificate, own, own.certificate(start=-9 * DAY, end=-DAY))
        refused("certificate that is not valid yet", code(address, own), certificate, own, own.certificate(start=DAY))
        refused("certificate for another purpose", code(address, own), certificate, own, own.certificate(purpose="clientAuth"))
        refused("code without a fingerprint", code_without_fingerprint(address), certificate, own, good)
        refused("another key, issued by the same company", code(address, own), wrong_key, other, other.certificate(**issued))
        refused("company certificate, and a code without a fingerprint", code_without_fingerprint(address), certificate, own,
                own.certificate(**issued))
        refused("company certificate for another address", code(address, own), certificate, own,
                own.certificate("DNS:slyyd.test,IP:127.0.0.2", issuer=company))
        refused("expired company certificate", code(address, own), certificate, own,
                own.certificate(start=-9 * DAY, end=-DAY, **issued))
        refused("name instead of an address", code(name, own), certificate, own, own.certificate("DNS:localhost,IP:127.0.0.1"))

        server.show(own, own.certificate(**issued))
        said = haven.pair(code(address, own))
        check("pairs with an address and a certificate from the company's own authority", said == "", said)
        haven.run("unpair")

        server.names.clear()
        server.show(own, good)
        said = haven.pair(code(address, own, following))
        check("pairs with an address and the server's own certificate", said == "", said)
        if said == "":
            until(lambda: haven.link() == "connected", "paired, but not connected")
            check("no server name is sent for an address", server.names <= {None}, server.names)
            log = folder / "log"
            connected = lambda: log.read_text().count("connected")  # noqa: E731
            for what, key, *chain in (
                ("a renewed certificate with the same key", own, own.certificate(), other.certificate()),
                ("a certificate from the company's own authority", own, own.certificate(**issued)),
                ("the same with the authority behind it", own, own.certificate(**issued), company.certificate()),
                ("the next key", following, following.certificate(**issued)),
            ):
                before = connected()
                server.show(key, *chain)
                until(lambda: connected() > before and haven.link() == "connected", f"no connection after {what}")
                check(f"stays paired: {what}", True)
            before = server.spoken
            server.show(other, other.certificate())
            until(lambda: haven.link() == "repair_needed", "another key does not stop the connection")
            check("a changed server stops the connection, and the device key is not sent", server.spoken == before)
        secrets = [s for s in ("ppt1.", "pdt1.", "slyy_") if s in haven.log.read_text(errors="replace")]
        check("no credentials in the log", not secrets, secrets)
    finally:
        haven.process.kill()
        haven.process.wait()
        server.shutdown()
    if failures:
        print(haven.log.read_text(errors="replace"), file=sys.stderr)
        raise SystemExit(f"ip trust: {len(failures)} failed")
    print("ip trust: all checks passed")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    main(sys.argv[1])
