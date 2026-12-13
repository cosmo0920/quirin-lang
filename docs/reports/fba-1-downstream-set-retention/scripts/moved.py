#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card FBA-1 (after R131-INSTANCE-CONSTRUCTORS' moved.py): list every
function row whose status or diagnostics differ between two `quirin-audit
current` reports, with the diagnostics removed and added, and every unit whose
status or reason differs. Writes run/moved-rows.json's shape to stdout.
Usage: moved.py BASE.json CHANGE.json"""
import hashlib
import json
import sys


def load(path):
    with open(path, "rb") as handle:
        raw = handle.read()
    report = json.loads(raw)
    units, rows, seen = {}, {}, {}
    for unit in report["units"]:
        n = seen.get(unit["file"], 0)
        seen[unit["file"]] = n + 1
        key = f"{unit['file']}#{n}"
        units[key] = (unit.get("status"), unit.get("reason"))
        for f in unit.get("functions", []):
            diags = {json.dumps({k: d[k] for k in ("category", "description", "origin")}, sort_keys=True)
                     for d in f.get("diagnostics", [])}
            rows[(key, f["function"])] = (f["status"], diags)
    return hashlib.sha256(raw).hexdigest(), units, rows


(bh, bu, base), (ch, cu, change) = load(sys.argv[1]), load(sys.argv[2])
moved = []
for key in sorted(set(base) | set(change)):
    b, c = base.get(key, (None, set())), change.get(key, (None, set()))
    if b != c:
        moved.append({"unit": key[0], "function": key[1], "base": b[0], "change": c[0],
                      "removed": [json.loads(x) for x in sorted(b[1] - c[1])],
                      "added": [json.loads(x) for x in sorted(c[1] - b[1])]})
keys = sorted(set(bu) | set(cu))
json.dump({"base_report_sha256": bh, "change_report_sha256": ch, "units": len(bu), "rows": len(base),
           "units_moved_status": sum(1 for k in keys if (bu.get(k) or (None,))[0] != (cu.get(k) or (None,))[0]),
           "units_reason_changed": [k for k in keys if bu.get(k) != cu.get(k)],
           "differing_rows": len(moved), "status_moved": sum(m["base"] != m["change"] for m in moved),
           "moved": moved}, sys.stdout, indent=1)
print()
