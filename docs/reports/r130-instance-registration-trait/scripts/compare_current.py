#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Compare two `quirin-audit current` reports row for row (card
R130-FLB-NEW-PENDING behaviour parity; reused unchanged by card
R130-INSTANCE-TRAIT).

Usage: compare_current.py BASE.json CHANGE.json

Keys each unit `library/file` (a repeated configuration gets `#n`), compares
the unit status and reason and every function status (`not_projected` names
included), and the report's top-level count fields. Prints a JSON summary;
exits 1 on any difference.
"""

import json
import sys


def rows(path):
    with open(path, encoding="utf-8") as handle:
        report = json.load(handle)
    units = {}
    for row in report["units"]:
        key = f"{row['library']}/{row['file']}"
        if key in units:
            key = f"{key}#{sum(1 for k in units if k.startswith(key))}"
        functions = {f["function"]: f["status"] for f in row.get("functions", [])}
        for name in row.get("not_projected", []):
            functions.setdefault(name, "not_projected")
        units[key] = {"status": row["status"], "reason": row.get("reason"),
                      "functions": functions}
    counts = {k: v for k, v in report.items()
              if isinstance(v, (int, float, str)) and not isinstance(v, bool)}
    return units, counts


def main():
    base_units, base_counts = rows(sys.argv[1])
    change_units, change_counts = rows(sys.argv[2])
    diffs = []
    for key in sorted(set(base_units) | set(change_units)):
        b, c = base_units.get(key), change_units.get(key)
        if b is None or c is None:
            diffs.append({"unit": key, "base": b and b["status"], "change": c and c["status"]})
            continue
        if (b["status"], b["reason"]) != (c["status"], c["reason"]):
            diffs.append({"unit": key, "base": [b["status"], b["reason"]],
                          "change": [c["status"], c["reason"]]})
        for name in sorted(set(b["functions"]) | set(c["functions"])):
            if b["functions"].get(name) != c["functions"].get(name):
                diffs.append({"unit": key, "function": name,
                              "base": b["functions"].get(name),
                              "change": c["functions"].get(name)})
    count_diffs = {k: [base_counts.get(k), change_counts.get(k)]
                   for k in sorted(set(base_counts) | set(change_counts))
                   if base_counts.get(k) != change_counts.get(k)}
    functions = sum(len(u["functions"]) for u in base_units.values())
    print(json.dumps({"units": len(base_units), "functions": functions,
                      "row_differences": diffs, "top_level_differences": count_diffs},
                     indent=1))
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
