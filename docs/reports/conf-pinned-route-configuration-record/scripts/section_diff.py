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

"""Every JSON leaf in which two pinned runs differ.

Usage: section_diff.py BASE_DIR TIP_DIR OUT_JSON

Counts the differing leaves per file and key path (`[]` for a list index), and
exits 1 when anything but the added `declared_configurations` section differs.
Digest keys that one side renames without changing the values they carry are
counted as `(renamed digest keys)`; two runs of one binary into two output
directories show the same renaming, so it is reported and not refused.
`audit.log` is compared by line after the two directory names are made equal.
"""

import collections
import json
import pathlib
import re
import sys

RENAMED = " (renamed digest keys)"
ADDED = "resource-diagnostics.contracts.json", ".declared_configurations"


def walk(left, right, path, out):
    if isinstance(left, dict) and isinstance(right, dict):
        for key in sorted(left.keys() & right.keys()):
            walk(left[key], right[key], f"{path}.{key}", out)
        only = [sorted(a.keys() - b.keys()) for a, b in ((left, right), (right, left))]
        values = [sorted(json.dumps(side[k], sort_keys=True) for k in keys)
                  for side, keys in zip((left, right), only)]
        digests = all(re.fullmatch("[0-9a-f]{64}", k) for keys in only for k in keys)
        if only[0] and digests and values[0] == values[1]:
            out[path + RENAMED] += len(only[0])
        else:
            for key in only[0] + only[1]:
                out[f"{path}.{key}"] += 1
    elif isinstance(left, list) and isinstance(right, list) and len(left) == len(right):
        for a, b in zip(left, right):
            walk(a, b, f"{path}[]", out)
    elif left != right:
        out[path] += 1


def main() -> int:
    base, tip = map(pathlib.Path, sys.argv[1:3])
    names = [{p.name for p in d.iterdir()} for d in (base, tip)]
    files, unexpected = {}, sorted(names[0] ^ names[1])
    for name in sorted(names[0] & names[1]):
        left, right = ((d / name).read_bytes() for d in (base, tip))
        if left == right:
            files[name] = "byte-identical"
        elif name.endswith(".json"):
            out = collections.Counter()
            walk(json.loads(left), json.loads(right), "", out)
            files[name] = dict(sorted(out.items()))
            unexpected += [f"{name}{path}" for path in out
                           if (name, path) != ADDED and not path.endswith(RENAMED)]
        else:
            lines = (left.decode().replace(str(base), "RUN"), right.decode().replace(str(tip), "RUN"))
            files[name] = "equal but for the output directory" if lines[0] == lines[1] else "differs"
            unexpected += [name] * (lines[0] != lines[1])
    section = json.loads((tip / ADDED[0]).read_text()).get(ADDED[1][1:])
    result = {"files": files, "unexpected": unexpected, "added_section": section}
    pathlib.Path(sys.argv[3]).write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2)[:5000])
    return 1 if unexpected or section is None else 0


if __name__ == "__main__":
    raise SystemExit(main())
