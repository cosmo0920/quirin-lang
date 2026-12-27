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

"""Write `axis_declaration_grammar.vectors.json`: token lists for the parser of
the `dimension` and `quant axis` declarations.

Three families:
* `forms`: the nine printed forms, and the empty text;
* `edits`: four of those forms with every single edit: each token deleted, the
  text cut after each token, each token replaced by every other lexeme, and
  every lexeme inserted at every place;
* `lists`: every list of at most two declarations over one pool of at most three
  names, and every case of three declarations of `axis_declaration_cases`.

`read` below is a separate writing of the grammar as a pattern over the whole
declaration; Lean decides every row.

Usage: make_grammar_vectors.py [OUTPUT]
"""

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
OUTPUT = ROOT / "crates/qcore-frontend/tests/vectors/axis_declaration_grammar.vectors.json"
CHUNK = 32
sys.path.insert(0, str(ROOT / "docs/reports/axis-declaration-vectors/scripts"))

from make_vectors import errors, shapes  # noqa: E402

WORDS = ["dimension", "quant", "axis", "Idx", "Ordered", "credit", "live", "cost", "total",
         "peak", "Count", "x", "y", "z"]
SYMBOLS = ["colon", "semicolon", "plus", "less", "greater", "dot", "other"]
MODES = {"credit": ["credit"], "live": ["live"], "costTotal": ["cost", "dot", "total"],
         "costPeak": ["cost", "dot", "peak"]}


def dimension(name):
    return ["dimension", name, "colon", "Idx", "plus", "Ordered", "semicolon"]


def axis(name, mode, reference):
    return ["quant", "axis", name, "colon", *MODES[mode], "less", *reference, "greater",
            "semicolon"]


def count(nominal):
    return ["Count", "less", nominal, "greater"]


def patterns():
    """Every declaration as a list of literal tokens and `None` for a name."""
    yield "dimension", None, dimension(None)
    for mode in MODES:
        yield "count", mode, axis(None, mode, count(None))
        yield "named", mode, axis(None, mode, [None])


def read(tokens):
    """The reading of a token list: split into declarations by trying every
    pattern; on failure, the furthest token any pattern reaches."""
    at, decls = 0, []
    while at < len(tokens):
        furthest = at
        for kind, mode, pattern in patterns():
            names = []
            position = at
            for step, want in enumerate(pattern):
                have = tokens[position] if position < len(tokens) else None
                # `Count` in the place of a dimension always opens `Count<...>`.
                opens_count = kind == "named" and step == len(pattern) - 3
                if want is None and have in WORDS and not (opens_count and have == "Count"):
                    names.append(have)
                elif want is None or have != want:
                    break
                position += 1
            else:
                decls.append((kind, names[0]) if kind == "dimension"
                             else (kind, names[0], mode, names[1]))
                at = position
                break
            furthest = max(furthest, position)
        else:
            return {"ctor": "refused", "args": [furthest]}
    found = errors([("dim", d[1]) if d[0] == "dimension" else (d[0], d[1], d[3]) for d in decls])
    return {"ctor": "read", "args": [nested(decls), nested(found)]}


def nested(items):
    value = "nil"
    for name, *args in reversed(items):
        value = {"ctor": "cons", "args": [{"ctor": name, "args": args}, value]}
    return value


def pooled(left, used):
    """Lists over one pool of names, numbered in order of first use."""
    if left == 0:
        yield []
        return
    for first in range(used + 1):
        after = max(used, first + 1)
        for rest in pooled(left - 1, after):
            yield [("dim", first)] + rest
        for second in range(after + 1):
            for rest in pooled(left - 1, max(after, second + 1)):
                yield [("named", first, second)] + rest
                yield [("count", first, second)] + rest


def spell(row, serial):
    out = []
    for index, decl in enumerate(row):
        names = ["xyz"[number] for number in decl[1:]]
        mode = list(MODES)[(serial + index) % 4]
        if decl[0] == "dim":
            out += dimension(names[0])
        elif decl[0] == "named":
            out += axis(names[0], mode, [names[1]])
        else:
            out += axis(names[0], mode, count(names[1] if len(names) > 1 else names[0]))
    return out


def edits(form):
    for at in range(len(form)):
        yield form[:at] + form[at + 1:]
        yield form[:at]
        for lexeme in WORDS + SYMBOLS:
            if lexeme != form[at]:
                yield form[:at] + [lexeme] + form[at + 1:]
    for at in range(len(form) + 1):
        for lexeme in WORDS + SYMBOLS:
            yield form[:at] + [lexeme] + form[at:]


def main():
    output = Path(sys.argv[1]) if len(sys.argv) > 1 else OUTPUT
    forms = [[], dimension("x")]
    for mode in MODES:
        forms += [axis("x", mode, ["y"]), axis("x", mode, count("y"))]
    edited = [dimension("x"), axis("x", "credit", ["y"]), axis("x", "live", count("y")),
              axis("x", "costPeak", ["y"])]
    pools = [row for length in (1, 2) for row in pooled(length, 0)
             if all(number < 3 for decl in row for number in decl[1:])]
    lists = pools + list(shapes(3, 0, 0))
    groups = [("forms", forms), ("edits", [row for form in edited for row in edits(form)]),
              ("lists", [spell(row, serial) for serial, row in enumerate(lists)])]
    seen, tables, tally = set(), [], {}
    for group, rows in groups:
        fresh = []
        for row in rows:
            if tuple(row) not in seen:
                seen.add(tuple(row))
                fresh.append(row)
        for start in range(0, len(fresh), CHUNK):
            vectors = [{"id": f"{group}_{start + offset}", "input": {"lexemes": row},
                        "expected": read(row)}
                       for offset, row in enumerate(fresh[start:start + CHUNK])]
            for vector in vectors:
                value = vector["expected"]
                kind = ("refused" if value["ctor"] == "refused"
                        else "accepted" if value["args"][1] == "nil" else "invalid")
                tally[kind] = tally.get(kind, 0) + 1
            name = group if len(fresh) <= CHUNK else f"{group}_{start // CHUNK}"
            tables.append(({
                "name": name, "lean_fn": "reading", "call_style": "args",
                "lean_output_type": "Reading",
                "fields": [{"name": "lexemes", "lean_kind": "list_enum",
                            "lean_type": "List Lexeme"}],
                "output_kind": "ctor", "output_ctor_arities": {"refused": 1, "read": 2},
                "expected_count": len(vectors),
            }, vectors))
    compact = lambda value: json.dumps(value, separators=(",", ":"))
    lines = ["{", '  "schema_version": 1,', '  "module": "axis_declaration_grammar",',
             '  "lean_module": "QCore.AxisDeclarationGrammar",',
             '  "lean_audit": "AuditAxisDeclarationGrammar.lean",', '  "tables": [']
    for index, (entry, rows) in enumerate(tables):
        lines.append("    " + compact(entry)[:-1] + ',"vectors":[')
        lines += ["      " + compact(row) + ("," if row is not rows[-1] else "") for row in rows]
        lines.append("    ]}" + ("," if index + 1 < len(tables) else ""))
    lines += ["  ]", "}", ""]
    output.write_text("\n".join(lines), encoding="utf-8")
    print(f"{sum(tally.values())} rows in {len(tables)} tables: {tally}")


if __name__ == "__main__":
    main()
