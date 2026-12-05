#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Compare one `quirin-audit current` report with its `--function-linker`
report, row for row (card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT, rule 110).

Usage: compare_routes.py STANDARD.json LINKER.json [--out PATH]

The standard report's unit rows are keyed `library/file`, each function by
name; the linker report's units by `unit_label` (`library/file`). A unit or
function verdict is compared on the four-value lattice
Safe < Pending < Unknown < Unsafe; `gateway_failure` and `data_only` read as
no verdict. A linker verdict strictly better than the standard verdict is a
soundness defect (`linker_better`); worse is a precision gap
(`linker_worse`). Prints a JSON summary and exits 1 when any row is
`linker_better`.
"""

import json
import sys

ORDER = {"Safe": 0, "Pending": 1, "Unknown": 2, "Unsafe": 3}


def standard_rows(path):
    with open(path, encoding="utf-8") as handle:
        report = json.load(handle)
    units = {}
    for row in report["units"]:
        key = f"{row['library']}/{row['file']}"
        if key in units:
            key = f"{key}#{sum(1 for k in units if k.startswith(key))}"
        functions = {f["function"]: f["status"] for f in row.get("functions", [])}
        for name in row.get("not_projected", []):
            functions.setdefault(name, "not_projected")
        units[key] = {
            "status": row["status"],
            "reason": row.get("reason"),
            "functions": functions,
        }
    return units


def linker_rows(path):
    with open(path, encoding="utf-8") as handle:
        report = json.load(handle)
    units = {}
    for unit in report["units"]:
        units[unit["unit_label"]] = {
            "status": unit["verdict"],
            "reason": unit.get("gate_reason"),
            "functions": {
                name: leaf["verdict"] for name, leaf in unit.get("functions", {}).items()
            },
        }
    return units


def compare(left, right):
    a = ORDER.get(left)
    b = ORDER.get(right)
    if a is None and b is None:
        return "same" if left == right else "both_unpublished"
    if a is None:
        return "standard_unpublished"
    if b is None:
        return "linker_unpublished"
    if a == b:
        return "same"
    return "linker_better" if b < a else "linker_worse"


def main(argv):
    if len(argv) < 3:
        print(__doc__, file=sys.stderr)
        return 2
    standard = standard_rows(argv[1])
    linker = linker_rows(argv[2])
    out = argv[argv.index("--out") + 1] if "--out" in argv else None
    units = []
    tally = {}
    functions_tally = {}
    for key in sorted(set(standard) | set(linker)):
        s = standard.get(key)
        k = linker.get(key)
        row = {"unit": key}
        if s is None or k is None:
            row["comparison"] = "standard_missing" if s is None else "linker_missing"
        else:
            row["standard"] = s["status"]
            row["linker"] = k["status"]
            row["comparison"] = compare(s["status"], k["status"])
            row["standard_reason"] = s["reason"]
            row["linker_reason"] = k["reason"]
            differing = []
            for name in sorted(set(s["functions"]) | set(k["functions"])):
                verdict = compare(
                    s["functions"].get(name, "absent"), k["functions"].get(name, "absent")
                )
                functions_tally[verdict] = functions_tally.get(verdict, 0) + 1
                if verdict != "same":
                    differing.append(
                        {
                            "function": name,
                            "standard": s["functions"].get(name, "absent"),
                            "linker": k["functions"].get(name, "absent"),
                            "comparison": verdict,
                        }
                    )
            row["function_count"] = len(set(s["functions"]) | set(k["functions"]))
            row["differing_functions"] = differing
        tally[row["comparison"]] = tally.get(row["comparison"], 0) + 1
        units.append(row)
    summary = {
        "schema": "fb-plugin-chunk-lifecycle-route-compare/1",
        "units": tally,
        "functions": functions_tally,
        "rows": units,
    }
    text = json.dumps(summary, indent=2, sort_keys=True) + "\n"
    if out:
        with open(out, "w", encoding="utf-8") as handle:
            handle.write(text)
    print(json.dumps({"units": tally, "functions": functions_tally}, sort_keys=True))
    better = tally.get("linker_better", 0) + functions_tally.get("linker_better", 0)
    return 1 if better else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
