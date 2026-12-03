#!/usr/bin/env python3
"""obligations.py BASE.json TIP.json -- CROSS-UNIT-RELATIONAL-IMPORT: rows
(unit file, function, occurrence) whose status or `rule_obligations` differ
between two `current` reports, and the run's imported homes on each side."""
import collections
import json
import sys


def rows(path):
    data = json.load(open(path))
    out = {}
    for unit in data["units"]:
        seen = collections.Counter()
        for function in unit["functions"]:
            seen[function["function"]] += 1
            key = (unit["file"], function["function"], seen[function["function"]])
            out[key] = (function["status"],
                        json.dumps(function.get("rule_obligations"), sort_keys=True))
    imported = []
    for unit in data["units"]:
        link = (unit.get("assumptions") or {}).get("cross_unit_link_resolution") \
            if isinstance(unit.get("assumptions"), dict) else None
        if link:
            imported = link.get("imported", [])
            break
    if not imported:
        link = (data.get("assumptions") or {}).get("cross_unit_link_resolution") or {}
        imported = link.get("imported", [])
    return out, imported


def main() -> int:
    (base, base_imported), (tip, tip_imported) = rows(sys.argv[1]), rows(sys.argv[2])
    changed = [list(key) for key in sorted(set(base) | set(tip)) if base.get(key) != tip.get(key)]
    print(json.dumps({
        "rows": [len(base), len(tip)],
        "changed": changed,
        "imported": [len(base_imported), len(tip_imported)],
        "relational_imported": [e["function"] for e in tip_imported
                                if "relational_disposition" in e],
    }, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
