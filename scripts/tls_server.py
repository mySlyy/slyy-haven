"""A server with TLS and certificates of its own, for the checks in this folder:
scripts/stand_in_slyyd.py behind real TLS, on this computer. Needs openssl.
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
import time
import zlib

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import stand_in_slyyd  # noqa: E402

DAY = 86400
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
            + ("" if issuer else "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\n")
        )
        request, out = work / "request", work / "certificate"
        openssl("req", "-new", "-key", self.file, "-subj", f"/CN={self.name}", "-config", config, "-out", request)
        signer = ["-keyfile", self.file, "-selfsign"]
        if issuer:
            (work / "issuer").write_text(issuer.authority())
            signer = ["-keyfile", issuer.file, "-cert", work / "issuer"]
        at = [time.strftime("%y%m%d%H%M%SZ", time.gmtime(time.time() + s)) for s in (start, end)]
        openssl("ca", "-batch", "-notext", "-config", config, *signer, "-in", request,
                "-startdate", at[0], "-enddate", at[1], "-out", out)
        return out.read_text()

    def authority(self) -> str:
        """The certificate of an authority with this key, as PEM."""
        if not hasattr(self, "root"):
            config = self.folder / f"{self.name}.config"
            config.write_text("[req]\ndistinguished_name=subject\nx509_extensions=root\n[subject]\n[root]\n"
                              "basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign\n"
                              "subjectKeyIdentifier=hash\n")
            self.root = openssl("req", "-new", "-x509", "-key", self.file, "-subj", f"/CN={self.name}",
                                "-days", 30, "-config", config).decode()
        return self.root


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


def until(condition, what: str, seconds=40) -> None:
    end = time.monotonic() + seconds
    while not condition():
        if time.monotonic() > end:
            raise SystemExit(what)
        time.sleep(0.1)


def code(host: str, *keys: Key, expires=300) -> str:
    """A pairing code as in haven-core/src/link.rs, with the fingerprints of these keys."""
    body = bytes([1, len(keys)]) + struct.pack("!I", int(time.time()) + expires) + os.urandom(32)
    body += b"".join(k.fingerprint for k in keys) + host.encode()
    return "slyy_" + base64.urlsafe_b64encode(body + struct.pack("!I", zlib.crc32(body))).decode().rstrip("=")


def code_without_fingerprint(host: str) -> str:
    return json.dumps({"slyy": 1, "url": f"wss://{host}/v1/racp/ws", "token": "ppt1." + os.urandom(16).hex(),
                       "exp": "2099-01-01T00:00:00.000Z"}, separators=(",", ":"))
