#!/usr/bin/env python3
"""moves.py OUT.json ROUTE=BASE_ROWS,TIP_ROWS,BASE_REPORT,TIP_REPORT ... -- card
OTEL-PROTO-NULL-CONDITIONAL-READING: per route, the totals of both sides
(null_rows.py --rows output; custody from the resource-diagnostics report),
every row whose custody, null or combined verdict moved, and every row whose
null open checks changed without a verdict move."""
import collections
import json
import sys


def null_rows(path):
    lines = open(path).readlines()
    rows = {}
    for line in lines[1:]:
        r = json.loads(line)
        rows[(r["file"], r["function"], r["occurrence"])] = r
    return json.loads(lines[0]), rows


def custody(path):
    data = json.load(open(path))
    out = {}
    status = collections.Counter()
    for unit in data["units"]:
        seen = collections.Counter()
        for function in unit.get("functions", []):
            seen[function["function"]] += 1
            out[(unit["file"], function["function"], seen[function["function"]])] = function["status"]
            status[function["status"]] += 1
    return dict(status), out


def main() -> int:
    document = {"schema": "otel-null-conditional-moves/1", "routes": {}}
    for argument in sys.argv[2:]:
        route, paths = argument.split("=", 1)
        base_rows, tip_rows, base_report, tip_report = paths.split(",")
        (bt, b), (tt, t) = null_rows(base_rows), null_rows(tip_rows)
        (bc, bcs), (tc, tcs) = custody(base_report), custody(tip_report)
        moved, open_changed = [], []
        for key in sorted(set(b) | set(t)):
            x, y = b.get(key), t.get(key)
            if x is None or y is None:
                moved.append({"row": list(key), "rowset": "absent on one side"})
                continue
            change = {k: [x[k], y[k]] for k in ("custody", "null", "combined") if x[k] != y[k]}
            if change:
                moved.append({"row": list(key), **change,
                              "base_open": x["open"], "tip_open": y["open"]})
            elif x["open"] != y["open"]:
                removed = [c for c in x["open"] if c not in y["open"]]
                added = [c for c in y["open"] if c not in x["open"]]
                open_changed.append({"row": list(key), "null": y["null"],
                                     "removed": removed, "added": added})
        custody_moved = [
            {"row": list(k), "custody": [bcs.get(k), tcs.get(k)]}
            for k in sorted(set(bcs) | set(tcs)) if bcs.get(k) != tcs.get(k)
        ]
        document["routes"][route] = {
            "base_null_totals": bt, "tip_null_totals": tt,
            "base_custody": bc, "tip_custody": tc,
            "moved": moved, "open_checks_changed": open_changed,
            "custody_report_moved": custody_moved,
        }
    with open(sys.argv[1], "w") as handle:
        json.dump(document, handle, indent=1)
        handle.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
