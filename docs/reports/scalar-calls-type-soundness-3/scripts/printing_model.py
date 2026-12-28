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

"""Printing on top of the second slice's `model.py`, for `make_vectors.py`.

Neither side trusts it: Lean decides every row and the Rust test runs every row.

`print(e);`, a line statement and `flush;` are the statements ("discard", x) with x
one of ("print", e), ("line", sink, rendering, e) and ("flush",), where the sink is
None for `print` or a level. A row is None, (throws, mut) or (throws, mut, io).
"""

import importlib.util
import sys
from pathlib import Path

SECOND = Path(__file__).resolve().parents[2] / "scalar-calls-type-soundness-2/scripts"
sys.path.insert(0, str(SECOND))
import model  # noqa: E402

# Its generator has the same file name as this slice's.
spec = importlib.util.spec_from_file_location("second_slice", SECOND / "make_vectors.py")
second = importlib.util.module_from_spec(spec)
spec.loader.exec_module(second)

UNIT, Refused, cons, ctor, option = (
    model.UNIT, model.Refused, model.cons, model.ctor, model.option)
SHOWS = ("print", "line", "flush")
BITS = {"isize": None, "usize": None}


def render(target, rendering, ty, n):
    if rendering == "dec":
        return ("false", "true")[n] if ty == "bool" else str(n)
    bits = {"w32": 32, "w64": 64}[target] if ty in BITS else int(ty[1:])
    return f"0x{n % (1 << bits):0{bits // 4}X}"


class Printing(model.Checker):
    def __init__(self, target, records, program):
        self.prints, self.number, self.newer = [], False, False
        self.output = []
        super().__init__(target, records, program)
        for f, (row, *_) in enumerate(program):
            if row is not None and any(self.prints[g] for g in self.reach[f]) and not (
                    len(row) == 3 and row[2]):
                raise Refused
        if self.number and self.newer:
            raise Refused

    # Typing: any type but `i32` and `unit`, and any newer form, is noted. ----

    def function(self, f):
        self.prints.append(False)
        row, params, result, _ = f
        if row is not None and row[0] or {*params, result} - {"i32", UNIT}:
            self.newer = True
        return super().function(f)

    def block(self, b, result, env, errors):
        if b[0] != "ret" or any(s[0] == "write" for s in b[1]):
            self.newer = True
        return super().block(b, result, env, errors)

    def synth(self, env, e):
        return UNIT if e[0] in SHOWS else super().synth(env, e)

    def elab(self, env, e, want):
        if e[0] not in SHOWS:
            if e[0] in ("compare", "convert", "try") or want not in ("i32", UNIT):
                self.newer = True
            return super().elab(env, e, want)
        self.prints[-1] = True
        if e[0] == "print":
            self.number = True
            return ("print", self.at(env, e[1], "i32")), None
        self.newer = True
        if e[0] == "flush":
            return e, None
        _, sink, rendering, x = e
        ty = self.synth(env, x) or "i32"
        if ty == UNIT or model.is_record(ty) or (rendering, ty) == ("hex", "bool"):
            raise Refused
        return ("line", sink, rendering, ty, self.elab(env, x, ty)[0]), None

    # Running -----------------------------------------------------------------

    def run(self, f, args):
        self.output = []
        Printing.last = self
        return super().run(f, args)

    def eval(self, env, e, throws, depth):
        if e[0] not in SHOWS:
            return super().eval(env, e, throws, depth)
        if e[0] == "flush":
            return None
        v = self.eval(env, e[-1], throws, depth)
        if e[0] == "print":
            self.output.append(ctor("number", v))
        else:
            text = render(self.target, e[2], e[3], v)
            self.output.append(ctor("text", option(e[1]), cons([ord(c) for c in text])))
        return None


model.Checker = Printing


def observe(target, records, program, entry, args):
    """The outcome, and the output of a run that returned or raised."""
    outcome = model.decide(target, records, program, entry, args)
    kind = outcome if isinstance(outcome, str) else outcome["ctor"]
    kept = kind in ("unit", "value", "record", "raised")
    return ctor("mk", outcome, cons(Printing.last.output if kept else []))


second_stmt = model.j_stmt


def j_stmt(s):
    x = s[1]
    if s[0] != "discard" or x[0] not in SHOWS:
        return second_stmt(s)
    if x[0] == "flush":
        return "flush"
    if x[0] == "print":
        return ctor("print", model.j_expr(x[1]))
    sink = ctor("print", x[2]) if x[1] is None else ctor("log", x[1], x[2])
    return ctor("line", sink, model.j_expr(x[3]))


model.j_stmt = j_stmt
