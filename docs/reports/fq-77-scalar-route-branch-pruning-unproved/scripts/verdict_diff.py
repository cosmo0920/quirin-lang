#!/usr/bin/env python3
"""Card FQ-77: diff the function verdicts of the census and noprune runs.

Usage: python3 verdict_diff.py <census report> <noprune report> \
           <census.jsonl> <noprune census.jsonl>

Prints a JSON summary: totals per side, every moved function (key
`unit::function`), its verdicts, the diagnostics added and withdrawn, and
whether the function has a pruned-edge census row (by function name; the
census does not carry the unit).
"""
import collections
import json
import sys

ORDER = {"Safe": 0, "Pending": 1, "Unknown": 2, "Unsafe": 3}


def messages(row):
    return collections.Counter(d["message"] for d in row.get("diagnostics", []))


def census_functions(path):
    names = set()
    for line in open(path):
        if line.strip():
            names.add(json.loads(line)["function"])
    return names


def main():
    base = json.load(open(sys.argv[1]))["functions"]
    tip = json.load(open(sys.argv[2]))["functions"]
    pruned = census_functions(sys.argv[3]) | census_functions(sys.argv[4])
    totals = {
        side: dict(collections.Counter(r["verdict"] for r in rows.values()))
        for side, rows in (("census", base), ("noprune", tip))
    }
    moved, changed_only = [], 0
    for key in sorted(set(base) | set(tip)):
        b, t = base.get(key), tip.get(key)
        if b is None or t is None:
            moved.append({"function": key, "census": b and b["verdict"],
                          "noprune": t and t["verdict"], "unmatched": True})
            continue
        bm, tm = messages(b), messages(t)
        if b["verdict"] == t["verdict"]:
            changed_only += bm != tm
            continue
        moved.append({
            "function": key,
            "census": b["verdict"],
            "noprune": t["verdict"],
            "direction": "toward Safe" if ORDER[t["verdict"]] < ORDER[b["verdict"]] else "away from Safe",
            "has_census_row": t["function"] in pruned,
            "added": sorted((tm - bm).elements()),
            "withdrawn": sorted((bm - tm).elements()),
        })
    transitions = collections.Counter(f"{m['census']} -> {m['noprune']}" for m in moved)
    print(json.dumps({
        "totals": totals,
        "functions": len(base),
        "moved": len(moved),
        "transitions": dict(sorted(transitions.items())),
        "moved_without_census_row": sum(1 for m in moved if not m.get("has_census_row")),
        "same_verdict_diagnostics_changed": changed_only,
        "rows": moved,
    }, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
