#!/usr/bin/env python3
"""census.py CENSUS.jsonl -- CROSS-UNIT-RELATIONAL-IMPORT: the relational
homes a link map could export.

Reads the probe commit's `relational-home-census` stream (one JSON line per
inferred relational disposition of an analysed definition, per analysis; a
unit analysed in two phases appears twice) and prints, as one JSON object:

  * `dispositions`: distinct (unit digest, function) pairs, by route
    (`forwarded`, rule 12s; `exit_specific`, rule 11r);
  * `exportable`: those whose row is `Safe`, has no diagnostic, carries no
    open obligation on its name and has external linkage (rule 4c's other
    conditions, a unique definition and a link map naming it, are not
    decided here), by route, with their names and premises;
  * `withheld`: the others, by reason."""
import collections
import json
import sys


def main() -> int:
    seen = {}
    with open(sys.argv[1]) as stream:
        for line in stream:
            record = json.loads(line)
            seen[(record["unit"], record["function"])] = record
    by_route = collections.Counter(r["route"] for r in seen.values())
    exportable = collections.defaultdict(list)
    withheld = collections.Counter()
    for record in sorted(seen.values(), key=lambda r: (r["function"], r["unit"])):
        reasons = []
        if record["status"] != "Safe":
            reasons.append(f"row {record['status']}")
        if record["diagnostics"]:
            reasons.append("diagnostic")
        if record["declaration_open"]:
            reasons.append("open obligation")
        if record["internal_linkage"]:
            reasons.append("internal linkage")
        if reasons:
            for reason in reasons:
                withheld[reason] += 1
            continue
        exportable[record["route"]].append({
            "function": record["function"],
            "unit_sha256": record["unit"],
            "classes": record["classes"],
            "premises": sorted(set(record["row_premises"]) | set(record["declaration_premises"])),
        })
    print(json.dumps({
        "dispositions": len(seen),
        "by_route": dict(sorted(by_route.items())),
        "exportable_count": {route: len(rows) for route, rows in sorted(exportable.items())},
        "exportable": dict(sorted(exportable.items())),
        "withheld": dict(sorted(withheld.items())),
    }, indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
