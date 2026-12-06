#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Reduce a `quirin-audit current` report to its verdict rows: per unit
(`library/file#configuration`) the status, reason code, reason and every
function's status (`not_projected` names marked). Card R130-FLB-NEW-PENDING,
reused by card R130-INSTANCE-TRAIT."""
import json
import sys

report = json.load(open(sys.argv[1]))
seen = {}
out = []
for unit in report["units"]:
    n = seen.get(unit["file"], 0)
    seen[unit["file"]] = n + 1
    functions = {f["function"]: f["status"] for f in unit.get("functions", [])}
    for name in unit.get("not_projected", []):
        functions.setdefault(name, "not_projected")
    out.append({"unit": f"{unit['library']}/{unit['file']}#{n}",
                "status": unit["status"], "reason_code": unit.get("reason_code"),
                "reason": unit.get("reason"),
                "functions": dict(sorted(functions.items()))})
json.dump({"fluent_bit_revision": report.get("fluent_bit_revision"),
           "diagnostic_counts": report.get("diagnostic_counts"),
           "units": out}, sys.stdout, indent=1, sort_keys=True)
print()
