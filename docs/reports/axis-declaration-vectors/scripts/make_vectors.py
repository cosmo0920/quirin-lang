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

"""Write `axis_declaration_cases.vectors.json`: every declaration list of at
most four declarations, up to renaming of the dimension names, of the axis names
and of `Count` nominals, with the errors expected of it.

`errors` below is a third writing of the rule, separate from the Lean and Rust
ones. Lean decides every row (`QCore.Vectors.AxisDeclarationCasesVectors`) and
proves that the rows are the whole family (`QCore.AxisDeclarationCoverage`), so
a mistake here fails the Lean build.

Usage: make_vectors.py [OUTPUT]
"""

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
OUTPUT = ROOT / "crates/qcore-frontend/tests/vectors/axis_declaration_cases.vectors.json"
BOUND = 4
CHUNK = 64


def shapes(length, dims, axes):
    """Lists in the order of Lean's `shapes`: numbers appear in order of first use."""
    if length == 0:
        yield []
        return
    for d in range(dims + 1):
        for rest in shapes(length - 1, max(dims, d + 1), axes):
            yield [("dim", d)] + rest
    for x in range(axes + 1):
        for d in range(dims + 1):
            for rest in shapes(length - 1, max(dims, d + 1), max(axes, x + 1)):
                yield [("named", x, d)] + rest
    for x in range(axes + 1):
        for rest in shapes(length - 1, dims, max(axes, x + 1)):
            yield [("count", x)] + rest


def errors(row):
    """Duplicate dimensions first; then per axis, unknown before duplicate."""
    declared = [decl[1] for decl in row if decl[0] == "dim"]
    out = []
    for index, decl in enumerate(row):
        if decl[0] == "dim" and decl in row[:index]:
            out.append(("duplicateDimension", decl[1], index))
    for index, decl in enumerate(row):
        if decl[0] == "dim":
            continue
        if decl[0] == "named" and decl[2] not in declared:
            out.append(("unknownDimension", decl[2], index))
        if any(other[0] != "dim" and other[1] == decl[1] for other in row[:index]):
            out.append(("duplicateAxis", decl[1], index))
    return out


def nested(items):
    value = "nil"
    for name, *args in reversed(items):
        value = {"ctor": "cons", "args": [{"ctor": name, "args": args}, value]}
    return value


def table(name, rows):
    return {
        "name": name,
        "lean_fn": "errorsOf",
        "call_style": "args",
        "lean_output_type": "List CodedError",
        "fields": [{"name": "decls", "lean_kind": "ctor", "lean_type": "List Shape"}],
        "output_kind": "ctor",
        "expected_count": len(rows),
        "vectors": rows,
    }


def main():
    output = Path(sys.argv[1]) if len(sys.argv) > 1 else OUTPUT
    tables = []
    short = [row for length in range(3) for row in shapes(length, 0, 0)]
    groups = [("up_to_two", short)]
    groups += [(f"{word}", list(shapes(length, 0, 0))) for length, word in ((3, "three"), (4, "four"))]
    total = 0
    for group, rows in groups:
        for start in range(0, len(rows), CHUNK):
            name = group if len(rows) <= CHUNK else f"{group}_{start // CHUNK}"
            tables.append(table(name, [
                {
                    "id": f"{group}_{start + offset}",
                    "input": {"decls": nested(row)},
                    "expected": nested(errors(row)),
                }
                for offset, row in enumerate(rows[start:start + CHUNK])
            ]))
        total += len(rows)
    compact = lambda value: json.dumps(value, separators=(",", ":"))
    lines = ["{", '  "schema_version": 1,', '  "module": "axis_declaration_cases",',
             '  "lean_module": "QCore.AxisDeclarationCases",',
             '  "lean_audit": "AuditAxisDeclarationCases.lean",', '  "tables": [']
    for index, entry in enumerate(tables):
        rows = entry.pop("vectors")
        lines.append("    " + compact(entry)[:-1] + ',"vectors":[')
        lines += ["      " + compact(row) + ("," if row is not rows[-1] else "") for row in rows]
        lines.append("    ]}" + ("," if index + 1 < len(tables) else ""))
    lines += ["  ]", "}", ""]
    output.write_text("\n".join(lines), encoding="utf-8")
    rejected = sum(bool(errors(row)) for _, rows in groups for row in rows)
    print(f"{total} rows ({total - rejected} accepted, {rejected} rejected) in {len(tables)} tables")


if __name__ == "__main__":
    main()
