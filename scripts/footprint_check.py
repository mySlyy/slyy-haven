#!/usr/bin/env python3
"""Runtime memory gate for havend (macOS).

Measures phys_footprint (what Activity Monitor shows as "Memory") with
`footprint -p`:
  1. idle: daemon started, nothing connected            -> gated (--idle-max)
  2. in use: after 5 CLI connections (each a signature check) -> gated (--in-use-max)

The signature check runs in a child process (`havend verify-peer`), so (2)
must stay near (1); before, one Developer ID check left ~2 MB in the daemon.

Usage: scripts/footprint_check.py <havend> --idle-max KB --in-use-max KB
Lines go to stdout and, in CI, the job summary ($GITHUB_STEP_SUMMARY).
Stdlib only. Temp socket and state dir; never touches the user's Haven.
"""

import argparse
import os
import re
import subprocess
import sys
import tempfile
import time


def footprint_kb(pid: int) -> int:
    """phys_footprint of pid in KB; exits when unreadable (a gate must not pass blind)."""
    out = subprocess.run(["footprint", "-p", str(pid)], capture_output=True, text=True).stdout
    m = re.search(r"phys_footprint:\s+([\d.]+)\s*(KB|MB)", out)
    if not m:
        raise SystemExit(f"footprint: cannot read pid {pid}:\n{out}")
    v = float(m[1])
    return int(v * 1024 if m[2] == "MB" else v)


def report(line: str) -> None:
    print(line)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write(line + "\n\n")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("havend", help="path to the havend binary")
    ap.add_argument("--idle-max", type=int, required=True, help="idle limit, KB")
    ap.add_argument("--in-use-max", type=int, required=True, help="limit after 5 connections, KB")
    a = ap.parse_args()

    tmp = tempfile.mkdtemp(prefix="haven-footprint-")
    # MallocNanoZone as in the launch agent (install.rs).
    env = dict(os.environ, MallocNanoZone="0", HAVEN_SOCKET=os.path.join(tmp, "h.sock"), HAVEN_DATA_DIR=os.path.join(tmp, "data"))
    daemon = subprocess.Popen([a.havend, "serve"], env=env, stderr=subprocess.DEVNULL)
    try:
        for _ in range(100):
            if os.path.exists(env["HAVEN_SOCKET"]):
                break
            time.sleep(0.05)
        else:
            raise SystemExit("footprint: havend did not start")
        time.sleep(2)
        idle = footprint_kb(daemon.pid)
        # The CLI must be admitted and be Haven: with a Team ID that needs the
        # isolated signature check (child `havend verify-peer`) to report a
        # verified `ai.slyy.havend`. Haven's grants/list view has "pending".
        gl = subprocess.run([a.havend, "grants", "list"], env=env, capture_output=True, text=True)
        if gl.returncode != 0 or '"pending"' not in gl.stdout:
            raise SystemExit(f"footprint: havend grants list not as Haven: {gl.stdout.strip()} {gl.stderr.strip()}")
        for _ in range(4):
            subprocess.run([a.havend, "status"], env=env, capture_output=True)
        time.sleep(1)
        one = footprint_kb(daemon.pid)
    finally:
        daemon.kill()
        daemon.wait()

    ok_idle = idle <= a.idle_max
    ok_use = one <= a.in_use_max
    report(f"footprint: havend idle {idle} KB (limit {a.idle_max} KB){'' if ok_idle else ' OVER'}")
    report(f"footprint: havend in use (5 connections) {one} KB (limit {a.in_use_max} KB){'' if ok_use else ' OVER'}")
    return 0 if ok_idle and ok_use else 1


if __name__ == "__main__":
    sys.exit(main())
