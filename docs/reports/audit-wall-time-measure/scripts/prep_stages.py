#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE: per-stage seconds of timed prepare runs.

    prep_stages.py LOGDIR NAME... [--json OUT]

Reads LOGDIR/prep-NAME.stderr (timed.py's timestamped stderr) and
LOGDIR/prep-NAME.json, and prints one row per run: clone (launch to the
first cmake), the Fluent Bit configure, cmetrics-static, generated inputs,
Monkey configure (each cmake's own "finished ... in Xs"), and the total wall.
"""

import json
import re
import sys
from pathlib import Path

STAGES = ["configure.log", "native-build.log", "generated-inputs-build.log", "monkey/configure.log"]
NAMES = ["clone+validate", "configure", "cmetrics-static", "generated-inputs", "monkey-configure"]


def stages(stderr: str) -> dict:
    found = {}
    first_cmake = None
    for line in stderr.splitlines():
        stamp = re.match(r"\[\s*([0-9.]+)\] (.*)", line)
        if not stamp:
            continue
        at, text = float(stamp.group(1)), stamp.group(2)
        if first_cmake is None and text.startswith("prepare: running cmake"):
            first_cmake = at
        done = re.match(r"prepare: cmake finished \(.*\) in ([0-9.]+)s; log: (.*)", text)
        if done:
            log = done.group(2)
            for key, name in zip(STAGES, NAMES[1:]):
                if log.endswith("/" + key) and not (key == "configure.log" and log.endswith("monkey/configure.log")):
                    found[name] = float(done.group(1))
    found["clone+validate"] = first_cmake
    return found


def main() -> int:
    args = sys.argv[1:]
    out = None
    if "--json" in args:
        index = args.index("--json")
        out = args[index + 1]
        args = args[:index] + args[index + 2:]
    logdir, names = Path(args[0]), args[1:]
    rows = []
    for name in names:
        record = json.loads((logdir / f"prep-{name}.json").read_text())
        row = {"run": name, **stages((logdir / f"prep-{name}.stderr").read_text()),
               "total": record["wall_seconds"], "exit": record["exit"],
               "user": record["user_seconds"], "system": record["system_seconds"],
               "max_rss_kib": record["max_rss_kib"]}
        rows.append(row)
    print("| run | " + " | ".join(NAMES) + " | total | exit |")
    print("|---|" + "---:|" * (len(NAMES) + 2))
    for row in rows:
        print(f"| {row['run']} | " + " | ".join(
            f"{row.get(n):.1f}" if row.get(n) is not None else "-" for n in NAMES)
            + f" | {row['total']:.1f} | {row['exit']} |")
    if out:
        Path(out).write_text(json.dumps(rows, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
