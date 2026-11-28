#!/usr/bin/env python3
"""collect_totals.py FPS_DIR OUT.json -- card FORGET-MARK-BORROWED-USE (after FORGET-PUBLISHED-STALE-MARK): the
four Fluent Bit runs' status totals (totals.py), report digests, times, exits,
census line counts and binary digests, from private/fmb/{run,system}-{base,tip}."""
import hashlib
import json
import os
import subprocess
import sys


def main() -> int:
    root, out_path = sys.argv[1], sys.argv[2]
    totals = os.path.join(os.path.dirname(os.path.abspath(__file__)), "totals.py")
    out = {}
    for name, directory in [
        ("opt-in base", "run-base"), ("opt-in tip", "run-tip"),
        ("system base", "system-base"), ("system tip", "system-tip"),
    ]:
        d = os.path.join(root, directory)
        report = os.path.join(d, "resource-diagnostics.json")
        census = os.path.join(d, "forget-use-census.jsonl")
        out[name] = {
            "totals": json.loads(subprocess.check_output([sys.executable, totals, report])),
            "report_sha256": hashlib.sha256(open(report, "rb").read()).hexdigest(),
            "started": open(os.path.join(d, "started")).read().strip(),
            "finished": open(os.path.join(d, "finished")).read().strip(),
            "exit": int(open(os.path.join(d, "exit")).read()),
            "census_lines": sum(1 for _ in open(census)) if os.path.exists(census) else 0,
        }
    out["binaries"] = {
        name: open(os.path.join(root, directory, "binary.sha256")).read().split()[0]
        for name, directory in [("base", "run-base"), ("tip", "run-tip")]
    }
    json.dump(out, open(out_path, "w"), indent=1)
    print(json.dumps(out, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
