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
"""Write crates/qcore-frontend/tests/vectors/declaration_body.vectors.json.

For each form a few accepted item lists; then every accepted list with one item
removed, and with each of STRAYS put before each of its items. The expected value
is computed here from GRAMMAR, written apart from the Rust and Lean tables; Lean
decides every row. A list whose brackets do not close is left out, because the
lexer refuses it first. Run from the repository root, then
`python3 scripts/gen_lean_roots.py` and `python3 scripts/gen_decision_vectors.py`.
"""

import itertools
import json
from pathlib import Path

PATH = Path("crates/qcore-frontend/tests/vectors/declaration_body.vectors.json")
PAIRS = {"leftParen": "rightParen", "leftBrace": "rightBrace", "leftBracket": "rightBracket"}
MEMBERS = ["repr", "state", "footprint", "destructor", "copy", "move"]
HEADWORDS = ["asWord", "epoch", "inWord", "share", "under"]
NAMES = {"word", "noexcept", "use", "effects", "contract", *MEMBERS, *HEADWORDS}
STRAYS = ["word", "integer", "other", "comma", "semicolon", "noexcept"]
# The statement heads (follow-up SOURCE-STATEMENT-HEAD-TOKENS-UNREAD).
HEADS = ["statement", "drop", "move", "discharge", "block", "region", "scope", "lock", "loop",
         "taskLocal"]
HEAD_STRAYS = [*STRAYS, "dot", "minus", "body", "less", "under"]
SHORT = {"w": "word", "i": "integer", "l": "literal", "q": "quant", "b": "block", ":": "colon",
         "=": "equals", ";": "semicolon", ",": "comma", "<": "less", ">": "greater",
         "(": "leftParen", ")": "rightParen", "{": "leftBrace", "}": "rightBrace",
         "[": "leftBracket", "]": "rightBracket", "&": "ampersand", "*": "star", "-": "minus",
         "!": "bang", "->": "arrow", "'": "apostrophe", "+": "operator", "?": "other",
         ".": "dot", "as": "asWord", "in": "inWord", "B": "body", "T": "task"}
SAMPLES = {
    "constant": [": w = i ;", ": w = - i ;", ": & w = l ;", ": w = ( w + i ) * i ;",
                 ": w = ! w ;"],
    "alias": ["= w ;", "= q ;", "= w < w < w , i > > ;", "= w < ' w , w , w > ;",
              "= w < i , { w , w } > ;", "= fn ( w , w ) -> w ;", "= ( w , w ) ;",
              "= [ w ] ;", "= * ! ;", "= fn ( ) -> w ;"],
    "error": ["{ }", "{ w ; }", "{ w ; w }", "{ w ( w < w > use w , w ) ; w ; }",
              "{ w { w : w , w : w } ; }", "{ w ( ) ; }"],
    "resource": ["{ repr : w ; footprint : { w = i } ; destructor : w noexcept ; }",
                 "{ repr = w ; state : w ; footprint = w ; destructor = w ; copy : w ; move : w }",
                 "{ destructor : w ; footprint : { w = w , w = i } ; repr : w < w , w > ; }"],
    "externTail": [";", "effects { } ;", "contract b ;", "effects { w , w < w > } contract b ;",
                   "contract b effects { w } ;"],
    "parameters": ["( )", "( w )", "( w , w )", "( w , )"],
    "condition": ["( )"],
    "statement": ["w"],
    "drop": ["w ;", "w . w ;", "epoch . in . w ;"],
    "move": [";", "w ;", "w . w ;"],
    "discharge": ["w ;"],
    "block": ["B"],
    "region": ["w B"],
    "scope": ["w B", "w epoch B", "w under w B", "w share w B", "w share w under w B",
              "epoch epoch B", "under under under B"],
    "lock": ["w as w B", "as as as B"],
    "loop": ["w in i . . i B", "w in - i . . w B", "w in w . . - i B", "in in in . . in B"],
    "taskLocal": ["w = T ;"],
}


class Refused(Exception):
    pass


class Reader:
    """A recursive-descent reader; `at` is where it stands."""

    def __init__(self, items):
        self.items, self.at = items, 0

    def peek(self):
        return self.items[self.at] if self.at < len(self.items) else None

    def take(self, *allowed):
        if self.peek() not in allowed:
            raise Refused
        self.at += 1
        return self.items[self.at - 1]

    def name(self):
        return self.take(*NAMES)

    def listed(self, element, close, empty=True, trailing=False):
        """`element , element … close`."""
        if empty and self.peek() == close:
            return self.take(close)
        element()
        while self.take("comma", close) == "comma":
            if trailing and self.peek() == close:
                return self.take(close)
            element()
        return None

    def type(self):
        while self.peek() in ("ampersand", "star"):
            self.at += 1
        match self.peek():
            case "bang" | "quant":
                self.at += 1
            case "fn":
                self.at += 1
                self.take("leftParen")
                self.listed(self.type, "rightParen")
                self.take("arrow")
                self.type()
            case "leftParen":
                self.at += 1
                self.listed(self.type, "rightParen")
            case "leftBracket":
                self.at += 1
                self.type()
                self.take("rightBracket")
            case _:
                self.name()
                self.arguments()

    def arguments(self):
        if self.peek() == "less":
            self.at += 1
            self.listed(self.argument, "greater", empty=False)

    def argument(self):
        match self.peek():
            case "integer":
                self.at += 1
            case "apostrophe":
                self.at += 1
                self.name()
            case "leftBrace":
                self.at += 1
                self.listed(self.name, "rightBrace", empty=False)
            case _:
                self.type()

    def value(self):
        while self.peek() in ("minus", "bang"):
            self.at += 1
        if self.take("integer", "literal", "leftParen", *NAMES) == "leftParen":
            self.value()
            self.take("rightParen")
        if self.peek() in ("operator", "minus", "star", "ampersand", "less", "greater"):
            self.at += 1
            self.value()

    def constant(self):
        self.take("colon")
        self.type()
        self.take("equals")
        self.value()
        self.take("semicolon")

    def alias(self):
        self.take("equals")
        self.type()
        self.take("semicolon")

    def payload(self):
        self.type()
        if self.peek() == "use":
            self.at += 1
            self.take("integer", *NAMES)

    def field(self):
        self.name()
        self.take("colon")
        self.type()

    def error(self):
        self.take("leftBrace")
        while self.peek() != "rightBrace":
            self.name()
            if self.peek() == "leftParen":
                self.at += 1
                self.listed(self.payload, "rightParen")
            elif self.peek() == "leftBrace":
                self.at += 1
                self.listed(self.field, "rightBrace", trailing=True)
            if self.take("semicolon", "rightBrace") == "rightBrace":
                return
        self.at += 1

    def axis(self):
        self.name()
        self.take("equals")
        self.take("integer", *NAMES)

    def resource(self):
        self.take("leftBrace")
        left = list(MEMBERS)
        while True:
            end = [] if {"repr", "footprint", "destructor"} & set(left) else ["rightBrace"]
            member = self.take(*left, *end)
            if member == "rightBrace":
                return
            left.remove(member)
            self.take("colon", "equals")
            if member == "repr":
                self.type()
            elif member == "footprint" and self.peek() == "leftBrace":
                self.at += 1
                self.listed(self.axis, "rightBrace", empty=False)
            else:
                self.name()
            if member == "destructor" and self.peek() == "noexcept":
                self.at += 1
            end = [] if {"repr", "footprint", "destructor"} & set(left) else ["rightBrace"]
            if self.take("semicolon", *end) == "rightBrace":
                return

    def effect(self):
        self.name()
        self.arguments()

    def externTail(self):
        left = ["effects", "contract"]
        while (clause := self.take("semicolon", *left)) != "semicolon":
            left.remove(clause)
            if clause == "contract":
                self.take("block")
            else:
                self.take("leftBrace")
                self.listed(self.effect, "rightBrace", trailing=True)

    def parameters(self):
        self.take("leftParen")
        self.listed(lambda: self.take("word"), "rightParen", trailing=True)

    def condition(self):
        self.take("leftParen")

    def statement(self):
        self.name()

    def drop(self):
        self.name()
        while self.peek() == "dot":
            self.at += 1
            self.name()
        self.take("semicolon")

    def move(self):
        if self.peek() == "semicolon":
            self.at += 1
        else:
            self.drop()

    def discharge(self):
        self.name()
        self.take("semicolon")

    def block(self):
        self.take("body")

    def region(self):
        self.name()
        self.take("body")

    def scope(self):
        self.name()
        if self.peek() == "epoch":
            self.at += 1
        elif self.peek() in ("under", "share"):
            while self.peek() == "integer" or self.peek() in NAMES:
                self.at += 1
        self.take("body")

    def lock(self):
        self.name()
        self.take("asWord")
        self.region()

    def bound(self):
        if self.take("integer", "minus", *NAMES) == "minus":
            self.take("integer")

    def loop(self):
        self.name()
        self.take("inWord")
        self.bound()
        self.take("dot")
        self.take("dot")
        self.bound()
        self.take("body")

    def taskLocal(self):
        self.name()
        self.take("equals")
        self.take("task")
        self.take("semicolon")


def reading(kind, items):
    reader = Reader(items)
    try:
        getattr(reader, kind)()
    except Refused:
        return {"ctor": "refused", "args": [reader.at]}
    return {"ctor": "read", "args": [reader.at]}


def balanced(items):
    stack = []
    for item in items:
        if item in PAIRS:
            stack.append(PAIRS[item])
        elif item in PAIRS.values() and (not stack or stack.pop() != item):
            return False
    return not stack


def neighbours(row):
    return [list(pair) for pair in zip(row, row[1:])]


MEMBER = {"repr": "repr : w", "footprint": "footprint : w", "destructor": "destructor : w",
          "state": "state : w", "copy": "copy : w", "move": "move : w"}
CLAUSE = {"effects": "effects { w }", "contract": "contract b"}


def parts(kind):
    """Whole members and clauses left out, repeated or in another order. An edit of
    one token never makes these."""
    if kind == "resource":
        need = ("repr", "footprint", "destructor")
        chosen = [some for size in range(4) for some in itertools.permutations(need, size)]
        chosen += [(*need, more) for more in MEMBER] + [(more, *need) for more in MEMBER]
        chosen += [(*need, more, more) for more in ("state", "copy", "move")]
        rows = ["{ " + " ; ".join(MEMBER[part] for part in some) + end
                for some in chosen for end in (" ; }", " }")]
    elif kind == "externTail":
        rows = [" ".join(CLAUSE[part] for part in some) + " ;"
                for size in (1, 2, 3) for some in itertools.product(CLAUSE, repeat=size)]
    elif kind == "statement":
        # `&` is left to the operator pass, and brackets are read as groups.
        # `footprint NAME` has a reader of its own.
        rows = [item for item in SHORT if item not in "wq&(){}[]BTb"]
        rows += sorted(NAMES - {"footprint"})
    else:
        rows = []
    return [[SHORT.get(item, item) for item in row.split()] for row in rows]


def lists(kind):
    rows = parts(kind)
    for sample in SAMPLES[kind]:
        items = [SHORT.get(item, item) for item in sample.split()]
        assert reading(kind, items)["ctor"] == "read", (kind, sample)
        rows.append(items)
        rows += [items[:at] + items[at + 1:] for at in range(len(items))]
        strays = (["comma"] if kind == "parameters" else HEAD_STRAYS if kind in HEADS
                  else STRAYS)
        rows += [[*items[:at], stray, *items[at:]] for at in range(len(items)) for stray in strays]
    rows = [json.loads(row) for row in dict.fromkeys(map(json.dumps, rows))]
    # What follows a whole form belongs to the next declaration.
    return [row for row in rows if balanced(row)
            and (reading(kind, row)["ctor"] == "refused" or reading(kind, row)["args"] == [len(row)]
                 or kind == "condition")
            # Two parameters without a comma are one parameter with a longer type.
            and not (kind == "parameters" and ["word"] * 2 in neighbours(row))
            # A block may be a statement.
            and not (kind == "statement" and "body" in row)
            # Before the first clause an item belongs to the result type.
            and (kind != "externTail" or row[:1] in (["effects"], ["contract"], ["semicolon"]))]


SIZE = 64
tables = []
for kind in SAMPLES:
    rows = lists(kind)
    for part in range(0, len(rows), SIZE):
        chunk = rows[part:part + SIZE]
        tables.append({
            "name": f"{kind}_{part // SIZE}", "lean_fn": "reading", "call_style": "args",
            "lean_output_type": "Reading",
            "fields": [{"name": "kind", "lean_kind": "enum", "lean_type": "Kind"},
                       {"name": "items", "lean_kind": "list_enum", "lean_type": "List Item"}],
            "output_kind": "ctor", "output_ctor_arities": {"refused": 1, "read": 1},
            "expected_count": len(chunk),
            "vectors": [{"id": f"{kind}_{part + at}", "input": {"kind": kind, "items": row},
                         "expected": reading(kind, row)} for at, row in enumerate(chunk)]})
out = ["{", '  "schema_version": 1,', '  "module": "declaration_body",',
       '  "lean_module": "QCore.DeclarationBody",', '  "lean_audit": "AuditDeclarationBody.lean",',
       '  "tables": [']
for at, table in enumerate(tables):
    rows = table.pop("vectors")
    out.append(f"    {json.dumps(table)[:-1]}, \"vectors\": [")
    out += [f"      {json.dumps(row)}{',' if n + 1 < len(rows) else ''}"
            for n, row in enumerate(rows)]
    out.append("    ]}" + ("," if at + 1 < len(tables) else ""))
PATH.write_text("\n".join([*out, "  ]", "}", ""]))
rows = [reading(kind, row)["ctor"] for kind in SAMPLES for row in lists(kind)]
print(f"{len(rows)} rows, {rows.count('read')} read, {len(tables)} tables")
