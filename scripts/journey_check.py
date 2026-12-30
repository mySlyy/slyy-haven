#!/usr/bin/env python3
"""The way of a user, from the disk image to an answer in Mailr, on a real Mac.

Installs Slyy Haven, sets it up in its window and pastes one pairing code. The
server's certificate comes from a company's own authority, which this Mac gets
to know on the way, as if an administrator installed it. Then an app asks for
permission, gets answers, stops one, and lives through trouble with the network,
the server and its certificate.

Real: the app as a user gets it, its window, macOS and its Keychain, TLS, and
the code with which Mailr talks to Haven (scripts/mailr_client). Simulated: the
server and its answers (scripts/stand_in_slyyd.py, on this computer), and the
window of Mailr.

It installs Haven for the current user, so it runs only on GitHub's throwaway
runners and refuses where a Haven is already installed. The program that runs it
needs the Accessibility permission and sudo without a password.
usage: scripts/journey_check.py "<Slyy Haven.app>" <MailrClient> <Team ID> <folder for the pictures> [address]
With "address" the server has an IP address and stays unknown to the Mac.
"""

import json
import os
import pathlib
import queue
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

import tls_server as tls

HERE = pathlib.Path(__file__).parent
APP = pathlib.Path("/Applications/Slyy Haven.app")
HOME = pathlib.Path.home()
CONTRACT = "The offer is valid until May."


class Connection(tls.Connection):
    """Slyyd's side of a question: a tool of the app, a text, a draft."""

    def answer(self, call: dict, is_pairing: bool) -> None:
        method, p = call.get("method"), call.get("params") or {}
        session = p.get("sessionId", "")
        if method is None:
            # The app answered the search.
            self.server.log.write("tool " + json.dumps(call.get("result")) + "\n")
            self.event("item.completed", {"item": {"content": {"toolName": "mailr__search_mail", "isError": False}}})
            self.text("It is valid until May.")
            self.event("item.completed", {"item": {"content": {}, "proposal": {
                "id": "prop_1", "kind": "draft", "body": "Dear Anna", "to": ["anna@example.com"]}}})
            self.event("turn.completed", {"turn": {}})
        elif method == "session/create":
            self.reply(call, {"session": {"id": "ses-" + os.urandom(6).hex()}})
        elif method == "tools/advertise":
            self.reply(call, {"tools": [t["name"] for t in p["tools"]]})
        elif method == "turn/start":
            self.session = session
            self.reply(call, {"accepted": True, "turn": {"id": session.replace("ses", "turn")}})
            self.event("turn.started", {"turn": {}})
            self.text("Looking.")
            if "offer" in p["input"]["text"]:
                self.call("tool/execute", {"executionId": "ex", "sessionId": session, "toolCallId": "tc",
                                           "turnId": session.replace("ses", "turn"), "toolName": "mailr__search_mail",
                                           "args": {"query": "offer"}}, id="srv_1")
        elif method == "turn/cancel":
            self.server.log.write("cancelled\n")
            self.reply(call, {"turn": {"status": "canceled"}})
            self.event("turn.canceled", {"turn": {}})
        else:
            super().answer(call, is_pairing)

    def reply(self, call: dict, result: dict) -> None:
        self.send(tls.stand_in_slyyd.TEXT, json.dumps({"jsonrpc": "2.0", "id": call["id"], "result": result}).encode())

    def call(self, method: str, params: dict, **more) -> None:
        self.send(tls.stand_in_slyyd.TEXT, json.dumps({"jsonrpc": "2.0", "method": method, "params": params, **more}).encode())

    def event(self, kind: str, payload: dict) -> None:
        self.call("session/event", {"sessionId": self.session, "turnId": self.session.replace("ses", "turn"),
                                    "kind": kind, "payload": payload})

    def text(self, text: str) -> None:
        self.event("item.delta", {"itemType": "message", "itemId": "m-" + os.urandom(3).hex(), "event": {"deltaText": text}})


class Server(tls.Server):
    """A code works once; the network can be cut."""

    def __init__(self, folder: pathlib.Path):
        super().__init__(folder)
        self.RequestHandlerClass = Connection
        self.used, self.is_cut = set(), False

    def get_request(self):
        if self.is_cut:
            self.socket.accept()[0].close()
            raise OSError("cut")
        return super().get_request()

    def cut(self) -> None:
        self.is_cut = True
        for connection in list(self.open):
            try:
                connection.request.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def seen(self, line: str) -> int:
        return (self.folder / "log").read_text().splitlines().count(line)


class Window:
    """Slyy Haven as a user sees and uses it."""

    def __init__(self, program: pathlib.Path, pictures: pathlib.Path):
        self.program, self.pictures, self.count = program, pictures, 0

    def do(self, verb: str, text: str) -> None:
        result = subprocess.run([self.program, verb, text], capture_output=True, text=True)
        if result.returncode:
            raise Failed(f"cannot {verb} '{text}': {result.stdout}{result.stderr}")

    def see(self, text: str, picture: str = "") -> None:
        self.do("see", text)
        if picture:
            self.count += 1
            self.picture(f"{self.count:02}-{picture}")

    def click(self, text: str) -> None:
        self.do("click", text)

    def paste(self, text: str) -> None:
        subprocess.run(["pbcopy"], input=text, text=True, check=True)
        self.do("paste", "Pairing code")
        subprocess.run(["pbcopy"], input="", text=True, check=True)

    def press_return(self) -> None:
        self.do("press", "return")

    def picture(self, name: str) -> None:
        time.sleep(1)
        subprocess.run(["screencapture", "-x", self.pictures / f"{name}.png"], check=False)


class Mailr:
    """Mailr's assistant without its window: a question in, what Mailr shows out."""

    def __init__(self, program: str, team: str):
        self.process = subprocess.Popen([program, team], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
        self.lines = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self) -> None:
        for line in self.process.stdout:
            self.lines.put(line.rstrip("\n"))
        self.lines.put(None)

    def type(self, line: str) -> None:
        self.process.stdin.write(line + "\n")

    def shows(self, *wanted: str, seconds=60) -> list:
        """Everything up to the last of these lines, which have to come in this order."""
        seen, missing, end = [], list(wanted), time.monotonic() + seconds
        while missing:
            try:
                line = self.lines.get(timeout=max(0, end - time.monotonic()))
            except queue.Empty:
                line = None
            if line is None:
                raise Failed(f"Mailr does not show '{missing[0]}', but {seen}")
            seen.append(line)
            if missing[0] in line:
                missing.pop(0)
        return seen


class Failed(Exception):
    pass


def journey(window, open_app, havend, client, server: Server, keys: dict, know) -> None:
    """The steps themselves. `havend` runs a command of the installed Haven, and
    `know` makes the Mac trust an authority; without it the server has only an
    address and its key (hub ADR 0018, proposed)."""
    address = f"{'localhost' if know else '127.0.0.1'}:{server.port}"
    own, following, other, company = (keys[n] for n in ("own", "next", "other", "company"))
    issued = dict(name="DNS:localhost,IP:127.0.0.1", issuer=company)
    server.show(own, own.certificate(**issued))

    def step(what: str) -> None:
        print(f"--- {what}", flush=True)

    def link(wanted: str) -> None:
        def state() -> str:
            return json.loads(havend("status", "--json").stdout)["link"]["state"]
        for _ in range(120):
            if state() == wanted:
                return
            time.sleep(0.5)
        raise Failed(f"expected the link to be '{wanted}', it is '{state()}'")

    def count(what: str, wanted: int, seen: int) -> None:
        if seen != wanted:
            raise Failed(f"{what}: expected {wanted}, got {seen}")

    def refused(what: str, code: str, says: str, picture: str) -> None:
        step(what)
        window.paste(code)
        if "expired" not in says:
            window.see("Check that this is your server")
            window.press_return()
        window.see(says, picture)
        count("pairings", 0, server.seen("paired"))

    step("open the app and set it up")
    open_app()
    window.see("Welcome to Slyy Haven", "welcome")
    window.click("Set Up Haven")
    window.see("Connect to your Slyy server", "connect")

    old = tls.code(address, own, expires=-60)
    refused("a code that has expired", old, "This pairing code has expired", "expired")
    window.click("Use Another Code")

    for_another_key = tls.code(address, other)
    if know:
        refused("a server that this Mac does not know", for_another_key, "cannot confirm", "unknown-server")
        step("the Mac knows the company's authority, but the code is for another key")
        know(company)
        window.click("Try Again")
        window.see("is not the server this code was made for", "wrong-key")
    else:
        refused("a code for another key", for_another_key, "is not the server this code was made for", "wrong-key")
    window.click("Use Another Code")
    count("sent to a server with the wrong key", 0, server.spoken)

    step("paste one code and press Return")
    code = tls.code(address, own, following)
    window.paste(code)
    window.see("Check that this is your server", "check-the-server")
    window.press_return()
    window.see("No apps yet", "connected")
    link("connected")
    count("pairings", 1, server.seen("paired"))

    step("Mailr asks; the user does not allow it")
    mailr = client()
    try:
        mailr.shows("status ready")
        mailr.type("ask when does the offer end?")
        mailr.shows("Waiting for your OK")
        window.see("to use your Slyy server?", "permission")
        window.click("Don")  # Don’t Allow
        mailr.shows("error grantDenied")
        count("questions at the server", 0, server.seen("cancelled"))
        window.see("Not allowed", "not-allowed")

        step("the user lets it ask again and allows it")
        window.click("Let ")  # Let It Ask Again
        window.see("No apps yet")
        mailr.type("ask when does the offer end?")
        mailr.shows("Waiting for your OK")
        window.see("to use your Slyy server?")
        window.click("Allow")
        shown = mailr.shows("text Looking.", "text", "draft Dear Anna", "done")
        if not any("valid until May" in line for line in shown):
            raise Failed(f"no answer in {shown}")
        if not any("offer" in line.lower() for line in (server.folder / "log").read_text().splitlines() if line.startswith("tool ")):
            raise Failed("the server did not get the mail that Mailr found")
        window.see("Allowed", "allowed")

        step("stop an answer")
        mailr.type("stop wait for me")
        mailr.shows("text Looking.", "stopped")
        tls.until(lambda: server.seen("cancelled") == 1, "the server does not hear that the user stopped")
        mailr.type("ask the offer again")
        mailr.shows("done")

        step("the network fails and comes back")
        server.cut()
        mailr.shows("status slyyNotConnected")
        window.see("Not connected", "no-network")
        mailr.type("ask the offer again")
        mailr.shows("error slyydUnavailable")
        server.is_cut = False
        mailr.shows("status ready", seconds=90)
        window.see("Connected")
        mailr.type("ask the offer again")
        mailr.shows("done")

        step("the server restarts with a renewed certificate, and later with the next key")
        for key in (own, following):
            server.show(key, key.certificate(**issued))
            mailr.shows("status slyyNotConnected", "status ready", seconds=90)
        mailr.type("ask the offer again")
        mailr.shows("done")
        count("pairings", 1, server.seen("paired"))

        step("Haven restarts, as after a crash")
        havend("restart")
        mailr.shows("status reconnecting", "status ready", seconds=90)
        mailr.type("ask the offer again")
        mailr.shows("done")

        step("the user takes the permission away")
        window.click("Remove")
        window.see("No apps yet", "permission-removed")
        mailr.type("ask the offer again")
        mailr.shows("Waiting for your OK")
        window.see("to use your Slyy server?")
        window.click("Allow")
        mailr.shows("done")

        step("another server answers at the address")
        spoken = server.spoken
        server.show(other, other.certificate(**issued))
        window.see("Your Slyy server has changed", "changed-server")
        count("sent to another server", spoken, server.spoken)
        server.show(own, own.certificate(**issued))
        window.click("Enter New Code")

        step("a used code does not help, a new one does")
        window.paste(code)
        window.see("Check that this is your server")
        window.press_return()
        window.see("The server did not accept this code", "used-code")
        window.click("Use Another Code")
        window.paste(tls.code(address, own, following))
        window.see("Check that this is your server")
        window.press_return()
        mailr.shows("status ready")
        count("pairings", 2, server.seen("paired"))

        step("the server removes this Mac")
        server.remove_devices()
        window.see("This Mac is no longer connected", "removed")
        window.click("Enter New Code")
        window.paste(tls.code(address, own))
        window.see("Check that this is your server")
        window.press_return()
        mailr.shows("status ready")
        mailr.type("ask the offer again")
        mailr.shows("done")
        window.see("Connected", "connected-again")
    finally:
        mailr.process.kill()


def main(app: str, program: str, team: str, pictures: pathlib.Path, by_address: bool) -> None:
    agent = HOME / "Library/LaunchAgents/ai.slyy.havend.plist"
    if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("only on a GitHub-hosted runner")
    if agent.exists() or APP.exists():
        raise SystemExit("Haven is already installed here")
    pictures.mkdir(parents=True, exist_ok=True)
    folder = pathlib.Path(tempfile.mkdtemp())
    log = HOME / "Library/Logs/Slyy Haven/havend.log"
    server = Server(folder)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    subprocess.run(["swiftc", HERE / "window.swift", "-o", folder / "window"], check=True)
    window = Window(folder / "window", pictures)
    known = folder / "known.pem"

    def havend(*args):
        if args == ("restart",):
            args = ["pkill", "-9", "-x", "havend"]
        else:
            args = [APP / "Contents/MacOS/havend", *args]
        return subprocess.run(args, capture_output=True, text=True, timeout=60)

    def open_app() -> None:
        subprocess.run(["ditto", app, APP], check=True)
        subprocess.run(["open", APP], check=True)

    def know(authority: tls.Key) -> None:
        known.write_text(authority.authority())
        # The command of docs/release.md for internal tests. It stays in effect until the
        # runner is thrown away: taking it back waits for a password in a dialog.
        subprocess.run(["sudo", "security", "add-trusted-cert", "-d", "-r", "trustRoot", "-p", "ssl", "-s", "localhost",
                        "-k", "/Library/Keychains/System.keychain", known], check=True)

    try:
        journey(window, open_app, havend, lambda: Mailr(program, team), server,
                {n: tls.Key(folder, n) for n in ("own", "next", "other", "company")},
                None if by_address else know)
        if any(secret in log.read_text(errors="replace") for secret in ("ppt1.", "pdt1.", "slyy_", CONTRACT)):
            raise Failed("the log contains a credential or a mail")
    except (Failed, SystemExit) as failure:
        window.picture("failed")
        print("\n".join(log.read_text(errors="replace").splitlines()[-20:]) if log.exists() else "no log", file=sys.stderr)
        raise SystemExit(f"::error::journey: {failure}")
    finally:
        subprocess.run(["osascript", "-e", 'quit app id "ai.slyy.haven"'], capture_output=True, timeout=60)
        havend("unpair")
        havend("uninstall")
        # The command keeps the permissions; the app's own Uninstall removes them, too.
        shutil.rmtree(HOME / "Library/Application Support/Slyy Haven", ignore_errors=True)
        shutil.rmtree(APP, ignore_errors=True)
        server.shutdown()
    print("journey: from the disk image to an answer in Mailr, all steps passed")


if __name__ == "__main__":
    if len(sys.argv) not in (5, 6) or sys.argv[5:] not in ([], ["address"]):
        raise SystemExit(__doc__)
    main(sys.argv[1], sys.argv[2], sys.argv[3], pathlib.Path(sys.argv[4]), bool(sys.argv[5:]))
