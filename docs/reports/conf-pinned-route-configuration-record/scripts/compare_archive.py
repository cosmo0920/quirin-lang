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

"""Compare a pinned run with the frozen Cycle 19 archive.

Usage: compare_archive.py ARCHIVE_DIR REPORT_JSON OUT_JSON

ARCHIVE_DIR holds the gzipped `diagnostics.json.gz` and `contracts.json.gz` of
docs/reports/detach-lookup-membership/artifacts/corpus/after. Only units of the
run are compared, so the run may select fewer libraries. Contract modules are
keyed on their path below `providers/` or `contract/`.
"""

import collections
import gzip
import json
import pathlib
import re
import sys


def key(path: str) -> str:
    return re.sub(r"^.*?/((?:providers|contract)/(?!.*\.\./).*)$", r"\1", path)


def main() -> int:
    archive, report_path = map(pathlib.Path, sys.argv[1:3])
    with gzip.open(archive / "diagnostics.json.gz") as stream:
        old_report = json.load(stream)
    with gzip.open(archive / "contracts.json.gz") as stream:
        old_contracts = json.load(stream)
    report = json.loads(report_path.read_text())
    contracts = json.loads(report_path.with_suffix(".contracts.json").read_text())
    old = {(u["library"], u["file"]): u for u in old_report["units"]}
    units = []
    moves = collections.Counter()
    moved = []
    for unit in report["units"]:
        before = old.get((unit["library"], unit["file"]))
        if before is None:
            units.append({"file": unit["file"], "absent_from_archive": True})
            continue
        fields = sorted(k for k in set(before) | set(unit) if before.get(k) != unit.get(k))
        rows = [{f["function"]: f for f in u.get("functions", [])} for u in (before, unit)]
        for name in sorted(set(rows[0]) | set(rows[1])):
            pair = [side.get(name, {}).get("status", "absent") for side in rows]
            moves[" -> ".join(pair)] += 1
            if pair[0] != pair[1]:
                moved.append(f"{unit['file']} {name}: {pair[0]} -> {pair[1]}")
        units.append({
            "library": unit["library"], "file": unit["file"], "fields_differing": fields,
            "status": [before.get("status"), unit.get("status")],
            "diagnostics": [sum(len(f.get("diagnostics", [])) for f in side.values()) for side in rows],
        })
    left, right = ({key(k): v for k, v in side["sources"].items()} for side in (old_contracts, contracts))
    result = {
        "archive": str(archive), "units": units, "function_statuses": dict(sorted(moves.items())),
        "moved_functions": moved,
        "contract_modules": {
            "archive": len(left), "run": len(right),
            "same_text": sum(left[k] == right[k] for k in left.keys() & right.keys()),
            "changed_text": sum(left[k] != right[k] for k in left.keys() & right.keys()),
            "only_archive": len(left.keys() - right.keys()), "only_run": len(right.keys() - left.keys()),
        },
        "manifest_equal": old_contracts["manifest"] == contracts["manifest"],
        "sidecar_keys": {
            "only_archive": sorted(old_contracts.keys() - contracts.keys()),
            "only_run": sorted(contracts.keys() - old_contracts.keys()),
        },
    }
    pathlib.Path(sys.argv[3]).write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2)[:5000])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
