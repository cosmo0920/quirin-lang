#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE: run one command and time it, measurement only.

    timed.py OUT -- COMMAND [ARGS...]

Writes OUT.stdout (the command's standard output, verbatim), OUT.stderr (each
standard-error line prefixed with ``[seconds since launch]``, monotonic clock)
and OUT.json (argv, Unix start/end, wall seconds, exit, and the children's
``wait4`` resource usage: user/system CPU seconds and the largest single
descendant's peak resident set, ``ru_maxrss`` KiB), and the host's load
average before and after (the host is shared). The command's exit is the
script's. Nothing the command writes is changed besides the stderr prefix.
"""

import json
import os
import subprocess
import sys
import threading
import time


def loadavg() -> str:
    """The host's /proc/loadavg line (other jobs share the host)."""
    try:
        with open("/proc/loadavg", encoding="ascii") as handle:
            return handle.read().strip()
    except OSError:
        return ""


def main() -> int:
    if len(sys.argv) < 4 or sys.argv[2] != "--":
        print(__doc__, file=sys.stderr)
        return 2
    out, command = sys.argv[1], sys.argv[3:]
    load_before = loadavg()
    started_unix = time.time()
    started = time.monotonic()
    with open(out + ".stdout", "wb") as stdout, open(out + ".stderr", "w", encoding="utf-8") as stderr:
        child = subprocess.Popen(command, stdout=stdout, stderr=subprocess.PIPE)

        def pump() -> None:
            assert child.stderr is not None
            for raw in child.stderr:
                line = raw.decode("utf-8", "replace").rstrip("\n")
                stderr.write(f"[{time.monotonic() - started:10.3f}] {line}\n")
                stderr.flush()

        reader = threading.Thread(target=pump)
        reader.start()
        _, status, usage = os.wait4(child.pid, 0)
        reader.join()
        child.returncode = os.waitstatus_to_exitcode(status)
    wall = time.monotonic() - started
    record = {
        "argv": command,
        "start_unix": started_unix,
        "end_unix": started_unix + wall,
        "wall_seconds": round(wall, 3),
        "exit": child.returncode,
        "user_seconds": round(usage.ru_utime, 3),
        "system_seconds": round(usage.ru_stime, 3),
        "max_rss_kib": usage.ru_maxrss,
        "loadavg_before": load_before,
        "loadavg_after": loadavg(),
        "note": "ru_* are wait4's for the command and its waited-for descendants; max_rss is the largest single process",
    }
    with open(out + ".json", "w", encoding="utf-8") as handle:
        json.dump(record, handle, indent=2)
        handle.write("\n")
    return child.returncode if child.returncode >= 0 else 128 - child.returncode


if __name__ == "__main__":
    sys.exit(main())
