#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare a base and a tip `quirin-audit current` report row for row (card
CB-3): unit verdicts, function verdicts and, for every moved row, its leaves
(category, description, origin). Prints JSON; exits 0 whether or not rows
moved (the report judges them).

Usage: compare.py BASE.json TIP.json
"""

import json
import sys


def rows(path):
    with open(path, encoding="utf-8") as handle:
        report = json.load(handle)
    units = {}
    for row in report["units"]:
        functions = {}
        for function in row.get("functions") or []:
            leaves = sorted(
                f"{d['category']}: {d['description']} @ {d.get('origin')}"
                for d in function.get("diagnostics", [])
            )
            functions[function["function"]] = (function["status"], leaves)
        units[row["file"]] = (row["status"], functions)
    return units


def main():
    base, tip = rows(sys.argv[1]), rows(sys.argv[2])
    out = {"units": {}, "moved": [], "leaves_changed": [], "totals": {}}
    for unit in sorted(set(base) | set(tip)):
        (bs, bf), (ts, tf) = base.get(unit, ("absent", {})), tip.get(unit, ("absent", {}))
        out["units"][unit] = {"base": bs, "tip": ts}
        for name in sorted(set(bf) | set(tf)):
            b, t = bf.get(name, ("absent", [])), tf.get(name, ("absent", []))
            entry = {"unit": unit, "function": name, "base": b[0], "tip": t[0],
                     "base_leaves": b[1], "tip_leaves": t[1]}
            if b[0] != t[0]:
                out["moved"].append(entry)
            elif b[1] != t[1]:
                out["leaves_changed"].append(entry)
    for side, data in (("base", base), ("tip", tip)):
        counts = {}
        for _, functions in data.values():
            for status, _ in functions.values():
                counts[status] = counts.get(status, 0) + 1
        out["totals"][side] = dict(sorted(counts.items()))
    json.dump(out, sys.stdout, indent=1, sort_keys=True)
    print()


if __name__ == "__main__":
    main()
