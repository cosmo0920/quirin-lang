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

"""Structural diff of the base and tip pinned JSON outputs (card CONF-07).

Usage: structural_diff.py BASE_DIR TIP_DIR OUT_JSON [REPLACE=WITH ...]

Each REPLACE=WITH pair is applied to the base text first (the base tree and
output directory spellings). Both files are then parsed and walked together;
every differing leaf is counted under its key path with list indices written
as `[]`. The result lists, per file, the differing key paths and their counts,
plus whether any difference lies outside the named identity keys.
"""

import collections
import json
import pathlib
import sys

FILES = (
    "monkey-source.json",
    "resource-diagnostics.json",
    "resource-diagnostics.chunk-contracts.json",
    "resource-diagnostics.components.json",
    "resource-diagnostics.contracts.json",
    "resource-diagnostics.source-effects.json",
)
# Digests of the build (commit, working directory) and the records derived
# from them; PINNED-ROWS-BIND-WORKING-DIRECTORY.
IDENTITY_KEYS = {"build_identity", "evidence_version", "assumptions"}


def walk(left, right, path, out):
    if isinstance(left, dict) and isinstance(right, dict):
        for key in sorted(set(left) | set(right)):
            if key not in left or key not in right:
                out[f"{path}.{key} (present on one side)"] += 1
            else:
                walk(left[key], right[key], f"{path}.{key}", out)
    elif isinstance(left, list) and isinstance(right, list):
        if len(left) != len(right):
            out[f"{path} (length {len(left)} vs {len(right)})"] += 1
        for a, b in zip(left, right):
            walk(a, b, f"{path}[]", out)
    elif left != right:
        out[path] += 1


def main() -> int:
    base, tip, out = (pathlib.Path(a) for a in sys.argv[1:4])
    pairs = [arg.split("=", 1) for arg in sys.argv[4:]]
    result = {"schema": "conf-07-pinned-structural/1", "identity_keys": sorted(IDENTITY_KEYS), "files": {}}
    clean = True
    for name in FILES:
        text = (base / name).read_text()
        for old, new in pairs:
            text = text.replace(old, new)
        diffs = collections.Counter()
        walk(json.loads(text), json.loads((tip / name).read_text()), "$", diffs)
        outside = {k: v for k, v in diffs.items() if k.rsplit(".", 1)[-1] not in IDENTITY_KEYS}
        clean = clean and not outside
        result["files"][name] = {"differing_paths": dict(sorted(diffs.items())), "outside_identity_keys": dict(sorted(outside.items()))}
    result["only_identity_keys_differ"] = clean
    out.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2)[:6000])
    return 0 if clean else 1


if __name__ == "__main__":
    raise SystemExit(main())
