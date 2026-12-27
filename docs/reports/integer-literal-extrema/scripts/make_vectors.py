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

"""Write `literal_reader` and `literal_rendering` vectors (INTEGER-LITERAL-EXTREMA).

Replaces the generator of docs/reports/literal-reader-theorem.

Every expected value here is computed with Python integers from the ranges of
the types; Lean then decides each row as a theorem, so a wrong row fails there.
Run from the repository root, then `python3 scripts/gen_decision_vectors.py`.
"""

import json
from pathlib import Path

VECTORS = Path("crates/qcore-core/tests/vectors")
FIXED = {"i8": (True, 8), "i16": (True, 16), "i32": (True, 32), "i64": (True, 64),
         "u8": (False, 8), "u16": (False, 16), "u32": (False, 32), "u64": (False, 64)}
TYPES = ["i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize"]
WIDTHS = {"w32": 32, "w64": 64}
# Largest magnitude read without and with a sign.
READERS = {"wide": (2**127 - 1, 2**127 - 1), "taskI32": (2**31 - 1, 2**64 - 1), "bufferI32": (2**63 - 1, 2**63 - 1)}


def bounds(ty, width):
    signed, bits = FIXED.get(ty, (ty == "isize", WIDTHS[width]))
    return (-(2**(bits - 1)), 2**(bits - 1) - 1) if signed else (0, 2**bits - 1)


def padded(value):
    return ("-" if value < 0 else "") + "00" + str(abs(value))


def texts(ty, width):
    lo, hi = bounds(ty, width)
    named = [("min", str(lo)), ("max", str(hi)), ("below", str(lo - 1)), ("above", str(hi + 1)),
             ("minus_zero", "-0"), ("inside", "7"), ("minus_seven", "-7"),
             ("padded_min", padded(lo)), ("padded_max", padded(hi)),
             ("padded_below", padded(lo - 1)), ("padded_above", padded(hi + 1)),
             ("past_i64", str(2**63)), ("past_i64_below", str(-(2**63) - 1)),
             ("past_i128", str(2**127)), ("past_i128_below", str(-(2**127)))]
    seen = {}
    for name, text in named:
        seen.setdefault(text, name)
    return [(name, text) for text, name in seen.items()]


def read(reader, ty, width, text):
    positive, negative = READERS[reader]
    value = int(text)
    if abs(value) > (negative if text.startswith("-") else positive):
        return None
    lo, hi = bounds(ty, width)
    return value if lo <= value <= hi else None


def option(value):
    return "none" if value is None else {"ctor": "some", "args": [value]}


def dump(path, module, lean, audit, tables):
    """One vector per line, as the other vector files."""
    out = ["{", '  "schema_version": 1,', f'  "module": "{module}",', f'  "lean_module": "{lean}",',
           f'  "lean_audit": "{audit}",', '  "tables": [']
    for index, (head, rows) in enumerate(tables):
        text = json.dumps({**head, "expected_count": len(rows)})[:-1]
        out.append(f"    {text}, \"vectors\": [")
        out += [f"      {json.dumps(row)}{',' if at + 1 < len(rows) else ''}"
                for at, row in enumerate(rows)]
        out.append("    ]}" + ("," if index + 1 < len(tables) else ""))
    out += ["  ]", "}", ""]
    (VECTORS / path).write_text("\n".join(out))


def reader_tables():
    fields = [{"name": "reader", "lean_kind": "enum", "lean_type": "Reader"},
              {"name": "width", "lean_kind": "enum", "lean_type": "ScalarTypes.Width"},
              {"name": "ty", "lean_kind": "enum", "lean_type": "ScalarTypes.Ty"},
              {"name": "text", "lean_kind": "string", "lean_type": "String"}]
    tables = []
    for ty in TYPES:
        for width in WIDTHS:
            readers = [r for r in READERS if ty == "i32" or not r.endswith("I32")]
            rows = [{"id": f"{reader}_{name}",
                     "input": {"reader": reader, "width": width, "ty": ty, "text": text},
                     "expected": option(read(reader, ty, width, text))}
                    for reader in readers for name, text in texts(ty, width)]
            tables.append(({"name": f"{ty}_{width}", "lean_fn": "readAt", "call_style": "args",
                            "lean_output_type": "Option Int", "fields": fields,
                            "output_kind": "ctor"}, rows))
    # Extern arguments beyond the `wide` rows: `bool`, and no recorded target.
    rows = []
    for ty in ["bool", *TYPES]:
        for name, option_width in (("none", None), ("w32", "w32"), ("w64", "w64")):
            if option_width and ty != "bool":
                continue
            unranged = option_width is None and ty.endswith("size")
            lo, hi = ((0, 1) if ty == "bool" else (-(2**63), 2**63 - 1) if unranged
                      else bounds(ty, "w64"))
            for at, value in (("min", lo), ("max", hi), ("below", lo - 1), ("above", hi + 1)):
                rows.append({"id": f"{ty}_{name}_{at}",
                             "input": {"target": {"ctor": "some", "args": [option_width]}
                                       if option_width else "none", "ty": ty, "text": str(value)},
                             "expected": option(value if lo <= value <= hi else None)})
    tables.append(({"name": "extern_argument", "lean_fn": "externArgumentAt",
                    "call_style": "args", "lean_output_type": "Option Int",
                    "fields": [{"name": "target", "lean_kind": "ctor",
                                "lean_type": "Option ScalarTypes.Width"}, *fields[2:]],
                    "output_kind": "ctor"}, rows))
    malformed = [("empty", ""), ("sign_only", "-"), ("plus", "+1"), ("two_signs", "--1"),
                 ("underscore", "1_0"), ("hex", "0x1f"), ("suffix", "1u8"), ("space", "1 0"),
                 ("fraction", "1.0")]
    rows = [{"id": name, "input": {"reader": "wide", "width": "w64", "ty": "i64", "text": text},
             "expected": "none"} for name, text in malformed]
    tables.append(({"name": "malformed", "lean_fn": "readAt", "call_style": "args",
                    "lean_output_type": "Option Int", "fields": fields, "output_kind": "ctor"},
                   rows))
    return tables


CTYPE = {"isize": "ptrdiff_t", "usize": "size_t", "bool": "bool",
         **{t: f"{'u' if t[0] == 'u' else ''}int{t[1:]}_t" for t in FIXED}}


def rendered(form, ty, value):
    if form == "scalar":
        if ty == "bool":
            return "true" if value else "false"
        if value == -(2**63):
            body = "INT64_MIN"
        elif value < 0 or ty.startswith("i"):
            body = f"INT64_C({value})"
        else:
            body = f"UINT64_C({value})"
        return f"(({CTYPE[ty]})({body}))"
    if form == "externArgument" and value == -(2**63):
        return "INT64_MIN"
    if form == "externArgument" and value > 2**63 - 1:
        return f"UINT64_C({value})"
    if form in ("bare", "externArgument"):
        return str(value)
    if form == "callsI32":
        return f"((int32_t)INT64_C({value}))"
    if form == "sharedI32":
        return "INT32_MIN" if value == -(2**31) else f"INT32_C({value})"
    if value == -(2**31):
        return "INT32_MIN" if form == "sourceI32" else "(-INT32_C(2147483647) - INT32_C(1))"
    return f"(-INT32_C({-value}))" if value < 0 else f"INT32_C({value})"


def rendering_tables():
    form = {"name": "form", "lean_kind": "enum", "lean_type": "Form"}
    ty_field = {"name": "ty", "lean_kind": "enum", "lean_type": "ScalarTypes.Ty"}
    value_field = {"name": "value", "lean_kind": "int", "lean_type": "Int"}
    cases = []
    for ty in ["bool", *TYPES]:
        for width in (WIDTHS if ty.endswith("size") else ["w64"]):
            lo, hi = (0, 1) if ty == "bool" else bounds(ty, width)
            values = dict.fromkeys(v for v in (lo, lo + 1, -7, -1, 0, 1, 7, 2**63, hi - 1, hi)
                                   if lo <= v <= hi)
            forms = ["scalar"]
            if ty == "i32":
                forms += ["sourceI32", "taskI32", "callsI32", "sharedI32"]
            if ty != "bool":
                forms += ["bare", "externArgument"]
            for form_name in forms:
                cases += [(form_name, ty, width, at, v) for at, v in enumerate(values)
                          if form_name != "bare" or -(2**31) <= v <= 2**31 - 1]
    head = {"call_style": "args", "lean_output_type": "Bool", "output_kind": "bool"}
    text_rows = [{"id": f"{f}_{ty}_{w}_{at}",
                  "input": {"form": f, "ty": ty, "value": v, "text": rendered(f, ty, v)},
                  "expected": True} for f, ty, w, at, v in cases]
    text_rows += [{"id": f"wrong_{at}",
                   "input": {"form": f, "ty": ty, "value": v, "text": text}, "expected": False}
                  for at, (f, ty, v, text) in enumerate([
                      ("scalar", "i64", -(2**63), "((int64_t)(INT64_C(-9223372036854775808)))"),
                      ("scalar", "u64", 2**64 - 1, "((uint64_t)(INT64_C(18446744073709551615)))"),
                      ("scalar", "i8", -128, "((int8_t)(INT64_C(128)))"),
                      ("scalar", "isize", 5, "((int64_t)(INT64_C(5)))"),
                      ("sourceI32", "i32", -(2**31), "(-INT32_C(2147483648))"),
                      ("taskI32", "i32", -5, "INT32_C(-5)"),
                      ("callsI32", "i32", -7, "((int32_t)INT64_C(7))"),
                      ("sharedI32", "i32", -7, "(-INT32_C(7))"),
                      ("sharedI32", "i32", -(2**31), "INT32_C(-2147483648)"),
                      ("bare", "i8", -7, "7"),
                      ("externArgument", "i64", -(2**63), "-9223372036854775808"),
                      ("externArgument", "u64", 2**64 - 1, "18446744073709551615"),
                      ("externArgument", "i64", 2**63 - 1, "INT64_C(9223372036854775807)")])]
    value_rows = [{"id": f"{f}_{ty}_{w}_{at}",
                   "input": {"form": f, "width": w, "ty": ty, "value": v},
                   "expected": True}
                  for f, ty, w, at, v in cases if ty != "bool"]
    text_fields = [form, ty_field, value_field,
                   {"name": "text", "lean_kind": "string", "lean_type": "String"}]
    width_field = {"name": "width", "lean_kind": "enum", "lean_type": "ScalarTypes.Width"}
    value_fields = [form, width_field, ty_field, value_field]
    tables = []
    for kind, lean_fn, fields, rows in (("text", "rendersAs", text_fields, text_rows),
                                        ("value", "denotes", value_fields, value_rows)):
        for name in ("scalar", "sourceI32", "taskI32", "callsI32", "sharedI32", "bare",
                     "externArgument"):
            tables.append(({"name": f"{kind}_{name}", "lean_fn": lean_fn, **head,
                            "fields": fields},
                           [row for row in rows if row["input"]["form"] == name]))
    return tables


dump("literal_reader.vectors.json", "literal_reader", "QCore.LiteralReader",
     "AuditLiteralReader.lean", reader_tables())
dump("literal_rendering.vectors.json", "literal_rendering", "QCore.LiteralRendering",
     "AuditLiteralReader.lean", rendering_tables())
