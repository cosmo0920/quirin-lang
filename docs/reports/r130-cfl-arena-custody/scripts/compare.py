#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare a base and a tip `quirin-audit current` report row for row (card
R130-CFL-ARENA-EXT): every unit verdict, every function verdict, and the
report's diagnostic counts. Prints a JSON summary of every moved row; exits 0
whether or not rows moved (the report judges them).

Usage: compare.py BASE.json TIP.json
"""

import json
import sys


def rows(path):
    with open(path, encoding="utf-8") as handle:
        report = json.load(handle)
    units = {}
    for row in report["units"]:
        key = f"{row['library']}/{row['file']}"
        functions = {f["function"]: f["status"] for f in row.get("functions", [])}
        for name in row.get("not_projected", []):
            functions.setdefault(name, "not_projected")
        units[key] = (row["status"], functions)
    return units, report.get("diagnostic_counts")


def main():
    base, base_counts = rows(sys.argv[1])
    tip, tip_counts = rows(sys.argv[2])
    out = {"units": {}, "functions": [], "unmatched": [], "totals": {}}
    for key in sorted(set(base) | set(tip)):
        if key not in base or key not in tip:
            out["unmatched"].append(key)
            continue
        (bs, bf), (ts, tf) = base[key], tip[key]
        out["units"][key] = {"base": bs, "tip": ts, "moved": bs != ts}
        for name in sorted(set(bf) | set(tf)):
            b, t = bf.get(name, "absent"), tf.get(name, "absent")
            if b != t:
                out["functions"].append({"unit": key, "function": name, "base": b, "tip": t})
    for side, data in (("base", base), ("tip", tip)):
        counts = {}
        for _, functions in data.values():
            for status in functions.values():
                counts[status] = counts.get(status, 0) + 1
        out["totals"][side] = dict(sorted(counts.items()))
    out["diagnostic_counts"] = {"base": base_counts, "tip": tip_counts}
    json.dump(out, sys.stdout, indent=1, sort_keys=True)
    print()


if __name__ == "__main__":
    main()
