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
"""Write the vectors of SOURCE-WRONG-ACCEPTANCES.

* `function_tail`: every list of at most three items after a function's `->`, and
  every single edit of the ten accepted forms.
* `scalar_positions`: every pair of a declared and a bound integer or `bool`
  type.
* `literal_reader`, table `extern_argument` only: the rows with no recorded
  target. The other rows stay as `integer-literal-extrema/scripts` wrote them.

The expected values are computed here in another way than Lean's: a tail by the
longest prefix it shares with an accepted string, a literal by Python integers.
Lean decides every row. Run from the repository root, then
`python3 scripts/gen_decision_vectors.py`.
"""

import json
import re
from itertools import product
from pathlib import Path

CORE = Path("crates/qcore-core/tests/vectors")
TAIL = Path("crates/qcore-frontend/tests/vectors/function_tail.vectors.json")
CHUNK = 64
CODES = {"t": "type", "e": "effects", "c": "contract", "b": "block", "s": "semicolon",
         "d": "start", "o": "other"}
FORMS = [f"t{clauses}b{end}" for clauses in ("", "eb", "cb", "ebcb", "cbeb") for end in ("", "d")]
TYPES = ["bool", "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize"]


def dump(path, module, lean, audit, tables):
    out = ["{", '  "schema_version": 1,', f'  "module": "{module}",', f'  "lean_module": "{lean}",',
           f'  "lean_audit": "{audit}",', '  "tables": [']
    for index, (head, rows) in enumerate(tables):
        text = json.dumps({**head, "expected_count": len(rows)})[:-1]
        out.append(f"    {text}, \"vectors\": [")
        out += [f"      {json.dumps(row)}{',' if at + 1 < len(rows) else ''}"
                for at, row in enumerate(rows)]
        out.append("    ]}" + ("," if index + 1 < len(tables) else ""))
    out += ["  ]", "}", ""]
    path.write_text("\n".join(out))


def shared(row, form):
    return next((at for at, (a, b) in enumerate(zip(row, form)) if a != b),
                min(len(row), len(form)))


def tail(row):
    accepted = re.fullmatch(r"(t(?:ebcb|cbeb|eb|cb)?)b(?:d.*)?", row)
    if accepted:
        return {"ctor": "body", "args": [len(accepted[1])]}
    return {"ctor": "refused", "args": [max(shared(row, form) for form in FORMS)]}


def edits(form):
    for at in range(len(form)):
        yield form[:at] + form[at + 1:]
        yield form[:at]
        yield from (form[:at] + code + form[at + 1:] for code in CODES)
    yield from (form[:at] + code + form[at:] for at in range(len(form) + 1) for code in CODES)


def tails():
    rows = dict.fromkeys("".join(row) for size in range(4) for row in product(CODES, repeat=size))
    rows.update(dict.fromkeys(FORMS))
    rows.update(dict.fromkeys(row for form in FORMS for row in edits(form)))
    # What follows the next declaration's first token is that declaration's.
    kept = [row for row in rows if not re.fullmatch(r"t(ebcb|cbeb|eb|cb)?bd.+", row)]
    tables = []
    for start in range(0, len(kept), CHUNK):
        tables.append(({"name": f"tails_{start // CHUNK}", "lean_fn": "reading",
                        "call_style": "args", "lean_output_type": "Reading",
                        "fields": [{"name": "items", "lean_kind": "list_enum",
                                    "lean_type": "List Item"}],
                        "output_kind": "ctor", "output_ctor_arities": {"refused": 1, "body": 1}},
                       [{"id": f"tail_{row or 'empty'}",
                         "input": {"items": [CODES[code] for code in row]}, "expected": tail(row)}
                        for row in kept[start:start + CHUNK]]))
    dump(TAIL, "function_tail", "QCore.FunctionTail", "AuditFunctionTail.lean", tables)
    accepted = sum(tail(row)["ctor"] == "body" for row in kept)
    print(f"function_tail: {len(kept)} rows, {accepted} read")


def bound_arguments():
    field = {"lean_kind": "enum", "lean_type": "ScalarTypes.Ty"}
    dump(CORE / "scalar_positions.vectors.json", "scalar_positions",
         "QCore.ScalarPositions", "AuditScalarPositions.lean",
         [({"name": "bound", "lean_fn": "boundArgumentAdmitted", "call_style": "args",
            "lean_output_type": "Bool",
            "fields": [{"name": "declared", **field}, {"name": "supplied", **field}],
            "output_kind": "bool"},
           [{"id": f"{declared}_from_{supplied}",
             "input": {"declared": declared, "supplied": supplied},
             "expected": declared == supplied} for declared in TYPES for supplied in TYPES])])


def without_target():
    path = CORE / "literal_reader.vectors.json"
    lines = path.read_text().split("\n")
    at = next(i for i, line in enumerate(lines) if '"name": "extern_argument"' in line)
    end = next(i for i in range(at, len(lines)) if lines[i].startswith("    ]}"))
    rows = [json.loads(line.strip().rstrip(",")) for line in lines[at + 1:end]]
    rows = [row for row in rows if not re.match(r"[iu]size_none_", row["id"])]
    for ty in ("isize", "usize"):
        ranges = [(-(2**(bits - 1)), 2**(bits - 1) - 1) if ty == "isize" else (0, 2**bits - 1)
                  for bits in (32, 64)]
        (lo, hi), (wide_lo, wide_hi) = ranges
        for name, value in (("min", lo), ("max", hi), ("below", lo - 1), ("above", hi + 1),
                            ("inside", 8), ("minus_five", -5), ("max_at_64", wide_hi),
                            ("min_at_64", wide_lo), ("past_64", wide_hi + 1),
                            ("below_64", wide_lo - 1)):
            admitted = all(low <= value <= high for low, high in ranges)
            rows.append({"id": f"{ty}_none_{name}",
                         "input": {"target": "none", "ty": ty, "text": str(value)},
                         "expected": {"ctor": "some", "args": [value]} if admitted else "none"})
    lines[at] = re.sub(r'"expected_count": \d+', f'"expected_count": {len(rows)}', lines[at])
    lines[at + 1:end] = [f"      {json.dumps(row)}{',' if row is not rows[-1] else ''}"
                         for row in rows]
    path.write_text("\n".join(lines))


tails()
bound_arguments()
without_target()
