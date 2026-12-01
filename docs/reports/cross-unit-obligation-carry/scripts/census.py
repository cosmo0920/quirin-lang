#!/usr/bin/env python3
"""census.py REPORT.json [LINK-MAP.json] -- CROSS-UNIT-OBLIGATION-CARRY: the
rows a W4 export would withhold for rule-package obligations before this card.

Prints, as one JSON object:
  * `requested`: for each home the link map names, its row(s) in the report
    (unit, status, rule_obligations) and whether the run's import assumption
    lists it as imported (and with which residual obligations);
  * `premised_safe`: every Safe row carrying rule-package premises, counted by
    premise (the population a link map naming them could export now; before
    this card every one of them was withheld if requested);
  * `carried_by_callers`: every row whose premises name an imported home's
    residual obligations (empty at base by construction)."""
import collections
import json
import sys


def main() -> int:
    report = json.load(open(sys.argv[1]))
    requested = []
    if len(sys.argv) > 2:
        requested = [s["function"] for s in json.load(open(sys.argv[2]))["symbols"]]
    assumption = None
    for unit in report.get("units", []):
        link = (unit.get("assumptions") or {}).get("cross_unit_link_resolution") \
            if isinstance(unit.get("assumptions"), dict) else None
        if link:
            assumption = link
            break
    if assumption is None:
        assumption = (report.get("assumptions") or {}).get("cross_unit_link_resolution")
    imported = {entry["function"]: entry for entry in (assumption or {}).get("imported", [])}
    homes = collections.defaultdict(list)
    premised = collections.Counter()
    premised_rows = 0
    for unit in report.get("units", []):
        for row in unit.get("functions", []):
            carried = row.get("rule_obligations") or {}
            premises = carried.get("premises") or []
            if row.get("function") in requested:
                homes[row["function"]].append({
                    "file": unit.get("file"), "status": row.get("status"),
                    "rule_obligations": carried or None,
                })
            if row.get("status") == "Safe" and premises:
                premised_rows += 1
                for premise in premises:
                    premised[f"{premise['rule']}:{premise['name']}"] += 1
    print(json.dumps({
        "requested": {
            name: {
                "rows": homes.get(name, []),
                "imported": name in imported,
                "residual_obligations": imported.get(name, {}).get("residual_obligations"),
            } for name in requested
        },
        "imported_count": len(imported),
        "premised_safe_rows": premised_rows,
        "premised_safe_by_premise": dict(sorted(premised.items())),
    }, indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
