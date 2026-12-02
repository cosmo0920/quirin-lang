#!/usr/bin/env python3
"""changed.py BASE.json TIP.json -- W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH:
the totals of two `current` reports and every row whose status or leaf set
differs. Rows are keyed by (unit file, the unit's ordinal among the units
of that file, function, occurrence within the unit), so the variants of one
file (a static and a shared build) stay apart; a leaf is `line:
description`. Prints one JSON document."""
import collections
import json
import sys


def rows(path):
    data = json.load(open(path))
    out = {}
    variants = collections.Counter()
    for unit in data["units"]:
        variants[unit["file"]] += 1
        seen = collections.Counter()
        for function in unit["functions"]:
            seen[function["function"]] += 1
            key = (unit["file"], variants[unit["file"]], function["function"],
                   seen[function["function"]])
            out[key] = function
    return out


def leaves(row):
    return sorted(f"{d.get('line')}: {d['description']}" for d in (row or {}).get("diagnostics", []))


def totals(table):
    return dict(sorted(collections.Counter(row["status"] for row in table.values()).items()))


def main() -> int:
    base, tip = rows(sys.argv[1]), rows(sys.argv[2])
    changed = []
    moves = collections.Counter()
    for key in sorted(set(base) | set(tip)):
        before, after = base.get(key), tip.get(key)
        a = before["status"] if before else "absent"
        b = after["status"] if after else "absent"
        lb, la = leaves(before), leaves(after)
        if a == b and lb == la:
            continue
        if a != b:
            moves[f"{a} -> {b}"] += 1
        changed.append({
            "file": key[0], "variant": key[1], "function": key[2], "occurrence": key[3],
            "status": f"{a} -> {b}" if a != b else a,
            "removed": [x for x in lb if x not in la],
            "added": [x for x in la if x not in lb],
        })
    print(json.dumps({"base_totals": totals(base), "tip_totals": totals(tip),
                      "moves": dict(moves), "changed_rows": changed}, indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
