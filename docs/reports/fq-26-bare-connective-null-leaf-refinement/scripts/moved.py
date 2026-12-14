#!/usr/bin/env python3
# Copied unchanged by card FQ-26 from FQ-16 (itself copied from FL-03).
"""moved.py BASE.json TIP.json -- CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 4:
every row whose status differs between two opt-in `current` reports (rows
keyed by unit file, function and occurrence), with its base leaves and the
tip's contract dependencies (declarations and summaries the Safe row rests
on), as JSON lines; then the status-move totals."""
import collections
import json
import sys


def rows(path):
    data = json.load(open(path))
    out = {}
    units = collections.Counter()
    for unit in data["units"]:
        # W44-CALLEE-NO-CORPUS-BODY: a file analysed in two units (the system
        # route's static and shared builds) keys its second unit as FILE#2,
        # so one unit's rows never overwrite the other's.
        units[unit["file"]] += 1
        file = unit["file"] if units[unit["file"]] == 1 else f'{unit["file"]}#{units[unit["file"]]}'
        seen = collections.Counter()
        for function in unit["functions"]:
            seen[function["function"]] += 1
            out[(file, function["function"], seen[function["function"]])] = function
    return out


def main() -> int:
    base, tip = rows(sys.argv[1]), rows(sys.argv[2])
    moves = collections.Counter()
    for key in sorted(set(base) | set(tip)):
        before, after = base.get(key), tip.get(key)
        a = before["status"] if before else "absent"
        b = after["status"] if after else "absent"
        if a == b:
            continue
        moves[f"{a} -> {b}"] += 1
        deps = (after or {}).get("contract_dependencies") or {}
        print(json.dumps({
            "file": key[0], "function": key[1], "occurrence": key[2], "move": f"{a} -> {b}",
            "base_leaves": [f"{d.get('line')}: {d['description']}" for d in (before or {}).get("diagnostics", [])],
            "tip_declarations": deps.get("declarations", []),
            "tip_summaries": deps.get("summaries", []),
        }, sort_keys=True))
    print(json.dumps({"moves": dict(moves)}, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
