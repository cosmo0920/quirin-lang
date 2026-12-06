#!/usr/bin/env python3
"""Card R130-CIO-MODELS: compact verdict summary of one `quirin-audit current`
report (every unit and function verdict, with the unit reason and the
diagnostics that name the changed functions).

Usage: summarize.py REPORT.json OUT.json
"""

import json
import sys

WATCH = ("cio_chunk_is_locked", "cio_chunk_delete")


def main():
    report = json.load(open(sys.argv[1], encoding="utf-8"))
    units = []
    seen = {}
    for row in report["units"]:
        key = f"{row['library']}/{row['file']}"
        seen[key] = seen.get(key, 0) + 1
        if seen[key] > 1:
            key = f"{key}#{seen[key] - 1}"
        functions = {f["function"]: f["status"] for f in row.get("functions", [])}
        for name in row.get("not_projected", []):
            functions.setdefault(name, "not_projected")
        mentions = sorted(
            {
                json.dumps(d, sort_keys=True)
                for d in row.get("diagnostics", [])
                if any(w in json.dumps(d) for w in WATCH)
            }
        )
        units.append(
            {
                "unit": key,
                "status": row["status"],
                "reason": row.get("reason"),
                "functions": dict(sorted(functions.items())),
                "diagnostics_naming_changed_functions": [json.loads(m) for m in mentions],
            }
        )
    counts = {}
    for unit in units:
        for status in unit["functions"].values():
            counts[status] = counts.get(status, 0) + 1
    json.dump(
        {"units": units, "function_status_counts": dict(sorted(counts.items()))},
        open(sys.argv[2], "w", encoding="utf-8"),
        indent=1,
        sort_keys=True,
    )
    print(json.dumps({"units": len(units), "function_status_counts": counts}))


main()
