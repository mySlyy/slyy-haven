#!/usr/bin/env python3
"""Stands in for Slyyd in the checks of this folder: pairs a device and keeps its link.

It serves this computer only, takes every pairing code and knows just the calls
that connect a device. The folder keeps the paired devices, as a server would
across a restart, and a log of what happened.

usage: scripts/stand_in_slyyd.py <port> <folder>    (SIGUSR1 removes all devices)
Stdlib only.
"""

import base64
import hashlib
import json
import pathlib
import secrets
import signal
import socketserver
import struct
import sys

SUBPROTOCOL = "pi-racp.v1.jsonrpc"
TEXT, CLOSE, PING, PONG = 1, 8, 9, 10
REMOVED = 4401
WELCOME = {
    "protocolVersion": "1.0",
    "server": {"name": "stand-in", "version": "0"},
    "connectionId": "c1",
    "principal": {"subject": "d1", "roles": ["controller", "approver"]},
    "capabilities": {"serverRequests": True, "toolRelay": True},
    "limits": {"maxFrameBytes": 1048576},
}


class Slyyd(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, port: int, folder: pathlib.Path):
        super().__init__(("127.0.0.1", port), Connection)
        self.devices = folder / "devices"
        self.log = open(folder / "log", "a", encoding="utf-8", buffering=1)
        self.used = None  # a set, if a code may work only once
        self.open = set()

    def tokens(self) -> list:
        return self.devices.read_text().split() if self.devices.exists() else []

    def add_device(self) -> str:
        token = f"pdt1.{secrets.token_urlsafe(32)}"
        with open(self.devices, "a", encoding="utf-8") as f:
            f.write(token + "\n")
        return token

    def remove_devices(self, *_) -> None:
        self.devices.unlink(missing_ok=True)
        for connection in list(self.open):
            connection.send(CLOSE, struct.pack("!H", REMOVED) + b"device revoked")


class Connection(socketserver.StreamRequestHandler):
    def handle(self) -> None:
        self.rfile.readline()
        headers = {}
        while line := self.rfile.readline().decode().strip():
            name, _, value = line.partition(":")
            headers[name.lower()] = value.strip()
        token = headers.get("authorization", "").removeprefix("Bearer ")
        is_pairing = token.startswith("ppt1.") and token not in (self.server.used or ())
        self.token = token
        known = is_pairing or token in self.server.tokens()
        if not known or headers.get("sec-websocket-protocol") != SUBPROTOCOL:
            self.server.log.write("refused\n")
            self.wfile.write(b"HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\n")
            return
        key = headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        accept = base64.b64encode(hashlib.sha1(key.encode()).digest()).decode()
        self.wfile.write(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: {SUBPROTOCOL}\r\n\r\n".encode()
        )
        self.server.open.add(self)
        try:
            self.serve(is_pairing)
        except OSError:
            pass
        finally:
            self.server.open.discard(self)

    def serve(self, is_pairing: bool) -> None:
        while frame := self.receive():
            op, payload = frame
            if op == PING:
                self.send(PONG, payload)
            elif op == TEXT:
                self.answer(json.loads(payload), is_pairing)
            elif op == CLOSE:
                return

    def answer(self, call: dict, is_pairing: bool) -> None:
        method = call.get("method")
        reply = {"jsonrpc": "2.0", "id": call.get("id")}
        if method == "connection/initialize":
            reply["result"] = WELCOME
            if not is_pairing:
                self.server.log.write("connected\n")
        elif method == "connection/pair" and is_pairing:
            reply["result"] = {
                "deviceId": "dev-1",
                "deviceToken": self.server.add_device(),
                "roles": ["controller", "approver"],
            }
            if self.server.used is not None:
                self.server.used.add(self.token)
            self.server.log.write("paired\n")
        elif method == "connection/ping":
            reply["result"] = {"ok": True}
        elif "id" not in call:
            return
        else:
            reply["error"] = {"code": -32601, "message": "not in the stand-in"}
        self.send(TEXT, json.dumps(reply).encode())

    def receive(self):
        head = self.rfile.read(2)
        if len(head) < 2:
            return None
        length = head[1] & 0x7F
        if length == 126:
            (length,) = struct.unpack("!H", self.rfile.read(2))
        elif length == 127:
            (length,) = struct.unpack("!Q", self.rfile.read(8))
        mask = self.rfile.read(4)
        payload = bytes(b ^ mask[i % 4] for i, b in enumerate(self.rfile.read(length)))
        return head[0] & 0x0F, payload

    def send(self, op: int, payload: bytes) -> None:
        size = len(payload)
        head = bytes([0x80 | op, size]) if size < 126 else struct.pack("!BBH", 0x80 | op, 126, size)
        self.wfile.write(head + payload)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    server = Slyyd(int(sys.argv[1]), pathlib.Path(sys.argv[2]))
    signal.signal(signal.SIGUSR1, server.remove_devices)
    server.log.write("ready\n")
    server.serve_forever()
