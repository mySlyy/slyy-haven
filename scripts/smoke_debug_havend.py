#!/usr/bin/env python3
"""Smoke test of the debug havend artifact (hub spec 003, step 3).

Runs the binary exactly as a consumer CI would: temp socket, temp state,
fake keystore, this script as an unsigned third-party app. Checks the flows
spec 003 asks consumers to test: S3, G1-G2 (approve via the CLI), chat/stream
-> SLYYD_UNAVAILABLE while unpaired, assist/run behind the agent grant, -32601
for the v1.1 method not served yet.

Usage: scripts/smoke_debug_havend.py <path/to/havend>
Stdlib only; exits non-zero on the first failed check.
"""

import json
import os
import socket
import subprocess
import sys
import tempfile
import time


def main(binary: str) -> int:
    tmp = tempfile.mkdtemp(prefix="haven-smoke-")
    env = dict(os.environ)
    env.update(
        HAVEN_SOCKET=os.path.join(tmp, "h.sock"),
        HAVEN_DATA_DIR=os.path.join(tmp, "data"),
        # Debug builds only: keeps the device token in files, no Keychain prompt.
        HAVEN_TEST_KEYSTORE_DIR=os.path.join(tmp, "data"),
    )
    log = open(os.path.join(tmp, "havend.log"), "wb")
    daemon = subprocess.Popen([binary, "serve"], env=env, stderr=log)
    try:
        run(binary, env)
    except Exception:
        log.flush()
        sys.stderr.write(open(log.name, encoding="utf-8", errors="replace").read())
        raise
    finally:
        daemon.kill()
        daemon.wait()
    print("smoke: debug havend ok")
    return 0


def run(binary: str, env: dict) -> None:
    # Wait for the socket (S1: connect fails -> not running).
    deadline = time.monotonic() + 5
    while True:
        try:
            s = socket.socket(socket.AF_UNIX)
            s.connect(env["HAVEN_SOCKET"])
            break
        except OSError:
            s.close()
            if time.monotonic() > deadline:
                raise SystemExit("smoke: daemon did not start")
            time.sleep(0.05)
    s.settimeout(5)
    f = s.makefile("rw", encoding="utf-8", newline="\n")
    ids = iter(range(1, 1000))

    # S2 framing: one JSON object per line.
    def call(method: str, params: dict) -> dict:
        f.write(json.dumps({"jsonrpc": "2.0", "id": next(ids), "method": method, "params": params}) + "\n")
        f.flush()
        return json.loads(f.readline())

    def check(ok: bool, what: str, msg: dict) -> None:
        if not ok:
            raise SystemExit(f"smoke: {what}: {json.dumps(msg)}")
        print(f"ok   {what}")

    def err(msg: dict) -> int:
        return msg.get("error", {}).get("code", 0)

    # S3: anything before initialize -> NOT_INITIALIZED.
    r = call("models/list", {})
    check(err(r) == -32002, "S3 NOT_INITIALIZED before initialize", r)
    r = call("haven/initialize", {"protocol": "haven.v1", "app": {"name": "Smoke App", "version": "0"}})
    check(r.get("result", {}).get("protocol", "").startswith("haven.v1"), "S3 initialize (unsigned peer admitted)", r)

    # G1/G2: request -> pending r1, Haven's CLI approves, grants/decided arrives on this connection.
    r = call("grants/request", {"classes": ["fast"]})
    res = r.get("result", {})
    check(res.get("status") == "pending" and res.get("request_id") == "r1", "G1 grants/request pending", r)
    subprocess.run([binary, "grants", "approve", "r1"], env=env, check=True, capture_output=True)
    note = json.loads(f.readline())
    check(
        note.get("method") == "grants/decided" and note.get("params", {}).get("allowed") is True,
        "G2 grants/decided allowed",
        note,
    )

    # chat/stream while unpaired -> SLYYD_UNAVAILABLE, configured false.
    r = call("chat/stream", {"class": "fast", "messages": [{"role": "user", "content": "hi"}]})
    check(
        err(r) == -32007 and r["error"].get("data", {}).get("configured") is False,
        "chat/stream SLYYD_UNAVAILABLE unpaired",
        r,
    )

    # v1.1: runs need the agent grant; writes are not served yet -> -32601.
    # Haven-only -> FORBIDDEN.
    r = call("assist/run", {"agent": "mailr", "prompt": "Hi"})
    check(err(r) == -32003, "assist/run GRANT_DENIED without the agent grant", r)
    r = call("assist/confirm", {})
    check(err(r) == -32601, "assist/confirm -32601 (not served yet)", r)
    r = call("grants/decide", {"request_id": "r1", "allow": True})
    check(err(r) == -32004, "grants/decide FORBIDDEN", r)
    s.close()


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    sys.exit(main(sys.argv[1]))
