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

"""Row-level parity of two pinned resource-diagnostics.json files (card CONF-07).

Usage: verdict_check.py BASE_REPORT TIP_REPORT OUT_JSON

Compares every unit field except `functions` and `reading_site_environments`,
every function field except `hypothesis_context` and `reading_site_evidence`,
and each function's reading-site evidence as a multiset with `id`,
`environment_sha256` and `context` removed (those digest the build and the
checkout path, and order the list).
"""

import json
import sys


def strip(value):
    if isinstance(value, dict):
        return {k: strip(v) for k, v in value.items() if k not in ("environment_sha256", "id", "context")}
    if isinstance(value, list):
        return [strip(v) for v in value]
    return value


def main() -> int:
    base, tip = (json.load(open(path)) for path in sys.argv[1:3])
    units = functions = evidence = 0
    differences = []
    if len(base["units"]) != len(tip["units"]):
        differences.append("unit count")
    for left, right in zip(base["units"], tip["units"]):
        units += 1
        for key in set(left) | set(right):
            if key not in ("functions", "reading_site_environments") and left.get(key) != right.get(key):
                differences.append(f"{left.get('file')}: unit.{key}")
        if len(left.get("functions", [])) != len(right.get("functions", [])):
            differences.append(f"{left.get('file')}: function count")
        for f, g in zip(left.get("functions", []), right.get("functions", [])):
            functions += 1
            for key in set(f) | set(g):
                if key not in ("hypothesis_context", "reading_site_evidence") and f.get(key) != g.get(key):
                    differences.append(f"{left.get('file')}: function.{key}")
            a = sorted(json.dumps(strip(e), sort_keys=True) for e in f.get("reading_site_evidence", []))
            b = sorted(json.dumps(strip(e), sort_keys=True) for e in g.get("reading_site_evidence", []))
            evidence += len(a)
            if a != b:
                differences.append(f"{left.get('file')}: reading_site_evidence")
    result = {"units": units, "functions": functions, "reading_site_evidence": evidence, "differences": differences}
    open(sys.argv[3], "w").write(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))
    return 0 if not differences else 1


if __name__ == "__main__":
    raise SystemExit(main())
