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

import json
import os
import pathlib
import subprocess
import sys
import tempfile
import threading

from tls_server import DAY, Key, Server, code, until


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
                ("the same with the authority behind it", own, own.certificate(**issued), company.authority()),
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
