#!/usr/bin/env python3
"""Runtime memory gate for havend (macOS).

Measures phys_footprint (what Activity Monitor shows as "Memory") with
`footprint -p`:
  1. idle: daemon started, nothing connected            -> gated (--idle-max)
  2. after one client: `havend status` connected once     -> report only

(2) shows the one-time cost of the code-signature check on the first peer
(Security framework); with a Developer ID build it is ~2 MB. Gate it once that
check runs out of process (open decision, see README "Memory").

Usage: scripts/footprint_check.py <havend> --idle-max KB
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
    a = ap.parse_args()

    tmp = tempfile.mkdtemp(prefix="haven-footprint-")
    env = dict(os.environ, HAVEN_SOCKET=os.path.join(tmp, "h.sock"), HAVEN_DATA_DIR=os.path.join(tmp, "data"))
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
        st = subprocess.run([a.havend, "status"], env=env, capture_output=True, text=True)
        if st.returncode != 0:
            # The daemon refused its own CLI: signature/Team ID mismatch.
            raise SystemExit(f"footprint: havend status failed: {st.stderr.strip()}")
        time.sleep(1)
        one = footprint_kb(daemon.pid)
    finally:
        daemon.kill()
        daemon.wait()

    ok = idle <= a.idle_max
    report(f"footprint: havend idle {idle} KB (limit {a.idle_max} KB){'' if ok else ' OVER'}")
    report(f"footprint: havend after one client {one} KB (report only)")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
