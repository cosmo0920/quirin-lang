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

"""Compare a base and a tip `run_pinned_audit.py` output directory (card CONF-07).

Usage: compare_runs.py BASE_DIR TIP_DIR OUT_JSON

Every file the runs wrote is compared by SHA-256, except run.json (times and the
binary digest differ by construction). audit.log is compared line by line; its
added and removed lines are recorded whole. The result is written to OUT_JSON.
"""

import difflib
import hashlib
import json
import pathlib
import sys


def digest(path: pathlib.Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    base, tip, out = (pathlib.Path(argument) for argument in sys.argv[1:4])
    names = sorted(
        {p.relative_to(base).as_posix() for p in base.rglob("*") if p.is_file()}
        | {p.relative_to(tip).as_posix() for p in tip.rglob("*") if p.is_file()}
    )
    files = {}
    for name in names:
        if name == "run.json":
            continue
        left, right = base / name, tip / name
        files[name] = {
            "base_sha256": digest(left) if left.is_file() else None,
            "tip_sha256": digest(right) if right.is_file() else None,
        }
        files[name]["identical"] = files[name]["base_sha256"] == files[name]["tip_sha256"]
    log_diff = [
        line
        for line in difflib.unified_diff(
            (base / "audit.log").read_text(errors="replace").splitlines(),
            (tip / "audit.log").read_text(errors="replace").splitlines(),
            lineterm="",
            n=0,
        )
        if line[:1] in "+-" and not line.startswith(("+++", "---"))
    ]
    runs = {
        side: json.loads((root / "run.json").read_text())
        for side, root in (("base", base), ("tip", tip))
    }
    result = {
        "schema": "conf-07-pinned-parity/1",
        "runs": {
            side: {key: record.get(key) for key in ("binary_sha256", "exit", "start", "end", "source_commit")}
            for side, record in runs.items()
        },
        "files": files,
        "audit_log_changed_lines": log_diff,
        "artifacts_identical": all(entry["identical"] for name, entry in files.items() if name != "audit.log"),
    }
    out.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"artifacts_identical": result["artifacts_identical"], "audit_log_changed_lines": log_diff}, indent=2))
    return 0 if result["artifacts_identical"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
