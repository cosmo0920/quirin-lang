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

"""Generate crates/qcore-core/tests/vectors/scalar_calls_typing.vectors.json.

Card SCALAR-CALLS-TYPE-SOUNDNESS. A row is a `QCore.ScalarCallsTyping.Case`: a
program of the fragment, an entry function and its arguments. `expected` is this
script's own transcription of `decideCase`. Neither side trusts it:
`proof/QCore/Vectors/ScalarCallsTypingVectors.lean` decides every row with the
Lean checker and evaluator, and `compiler/tests/scalar_calls_typing_vectors.rs`
runs every row through the compiler's.

Tables: `short_*` every expression with at most one operator over five kinds of
operand, returned at four types (exhaustive); `operations_*` and `conversions_*`
boundary arguments for every type; `random_*` generated accepted programs;
`edited_*` one edit away from one of those; `named` hand-picked boundaries.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import json
import random
import sys

MAX_DEPTH, MAX_STEPS, MAX_CALLS, MAX_FUNCTIONS = 64, 100000, 100000, 256
UNIT = "unit"
RANGES = {"bool": (0, 1)}
for bits in (8, 16, 32, 64):
    RANGES[f"i{bits}"] = (-(1 << bits - 1), (1 << bits - 1) - 1)
    RANGES[f"u{bits}"] = (0, (1 << bits) - 1)
INTS = ["i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize"]
OPS = ["add", "sub", "mul", "div", "rem"]
CMPS = ["eq", "ne", "lt", "le", "gt", "ge"]


class Refused(Exception):
    pass


class Stop(Exception):
    pass


def limits(target, ty):
    if ty in ("isize", "usize"):
        return None if target is None else RANGES[ty[0] + target[1:]]
    return RANGES[ty]


def fits(target, ty, n):
    r = limits(target, ty)
    return r is not None and r[0] <= n <= r[1]


def arith(target, op, ty, a, b):
    """The value, or the name of the fault."""
    if op in ("div", "rem"):
        if b == 0:
            return "divisionByZero"
        if ty[0] == "i" and a == limits(target, ty)[0] and b == -1:
            return "overflow"
        q = abs(a) // abs(b) * (1 if (a < 0) == (b < 0) else -1)
        r = q if op == "div" else a - q * b
    else:
        r = {"add": a + b, "sub": a - b, "mul": a * b}[op]
    return r if fits(target, ty, r) else "overflow"


def holds(c, a, b):
    return {"eq": a == b, "ne": a != b, "lt": a < b, "le": a <= b, "gt": a > b, "ge": a >= b}[c]


class Checker:
    """Expressions are tuples; a function is (params, result, body, returned)."""

    def __init__(self, target, program):
        self.target, self.program = target, program
        if not 0 < len(program) <= MAX_FUNCTIONS:
            raise Refused
        self.typed = [self.function(f) for f in program]
        for f in range(len(program)):
            self.depth(f, MAX_DEPTH)

    def depth(self, f, left):
        if left == 0:
            raise Refused
        for g in set(self.calls[f]):
            self.depth(g, left - 1)

    def function(self, f):
        params, result, body, returned = f
        if not hasattr(self, "calls"):
            self.calls = []
        self.calls.append([])
        for ty in params:
            if ty == UNIT:
                raise Refused
        for ty in params + [result]:
            if ty != UNIT and limits(self.target, ty) is None:
                raise Refused
        env, out = list(params), []
        for s in body:
            found = self.synth(env, s[-1])
            if s[0] == "bind":
                ty = s[1] or found or "i32"
                if ty == UNIT or (found or ty) != ty or limits(self.target, ty) is None:
                    raise Refused
            else:
                ty = found or "i32"
            out.append((s[0], self.elab(env, s[-1], ty)[0]))
            if s[0] == "bind":
                env.append(ty)
        if returned is None:
            if result != UNIT:
                raise Refused
            return out, None
        if (self.synth(env, returned) or result) != result:
            raise Refused
        return out, self.elab(env, returned, result)[0]

    def synth(self, env, e):
        k = e[0]
        if k == "int":
            return None
        if k in ("bool", "compare"):
            return "bool"
        if k == "slot":
            if e[1] >= len(env):
                raise Refused
            return env[e[1]]
        if k == "convert":
            return e[2]
        if k == "call":
            if e[1] >= len(self.program):
                raise Refused
            return self.program[e[1]][1]
        types = {self.synth(env, x) for x in e[(1 if k == "neg" else 2):]} - {None}
        if types & {UNIT, "bool"} or len(types) > 1:
            raise Refused
        return types.pop() if types else None

    def integer(self, ty):
        if ty in (UNIT, "bool") or limits(self.target, ty) is None:
            raise Refused
        return ty

    def elab(self, env, e, want):
        """The typed expression and its constant."""
        k = e[0]
        if k == "int":
            if not fits(self.target, self.integer(want), e[1]):
                raise Refused
            return ("int", want, e[1]), e[1]
        if k == "bool":
            if want != "bool":
                raise Refused
            return ("int", "bool", int(e[1])), int(e[1])
        if k == "slot":
            if self.synth(env, e) != want:
                raise Refused
            return e, None
        if k in ("neg", "binary"):
            self.integer(want)
            self.synth(env, e)
            op, parts = ("sub", e[1:]) if k == "neg" else (e[1], e[2:])
            parts = [self.elab(env, x, want) for x in parts]
            if k == "neg":
                parts.insert(0, (None, 0))
            const = None
            if all(c is not None for _, c in parts):
                const = arith(self.target, op, want, parts[0][1], parts[1][1])
                if isinstance(const, str):
                    raise Refused
            return (k, op, want, parts[0][0], parts[1][0]), const
        if k == "compare":
            types = {self.synth(env, x) for x in e[2:]} - {None} or {"i32"}
            ty = types.pop()
            if want != "bool" or types or ty == UNIT:
                raise Refused
            if ty == "bool" and e[1] not in ("eq", "ne"):
                raise Refused
            (a, x), (b, y) = [self.elab(env, z, ty) for z in e[2:]]
            const = None if x is None or y is None else int(holds(e[1], x, y))
            return ("compare", e[1], a, b), const
        if k == "convert":
            if want != e[2]:
                raise Refused
            src = self.integer(self.synth(env, e[1]) or "i32")
            self.integer(want)
            x, const = self.elab(env, e[1], src)
            if const is not None and not fits(self.target, want, const):
                raise Refused
            return ("convert", want, x), const
        params, result = self.program[e[1]][:2] if e[1] < len(self.program) else ([], None)
        if result != want or len(params) != len(e) - 2:
            raise Refused
        args = []
        for x, ty in zip(e[2:], params):
            if (self.synth(env, x) or ty) != ty:
                raise Refused
            args.append(self.elab(env, x, ty)[0])
        self.calls[-1].append(e[1])
        return ("call", e[1], *args), None

    def run(self, f, args):
        self.steps, self.invocations = MAX_STEPS, MAX_CALLS
        return self.invoke(f, args)

    def invoke(self, f, args):
        if self.invocations == 0:
            raise Stop("calls")
        self.invocations -= 1
        env = list(args)
        body, returned = self.typed[f]
        for how, e in body:
            v = self.eval(env, e)
            if how == "bind":
                env.append(v)
        return None if returned is None else self.eval(env, returned)

    def eval(self, env, e):
        if self.steps == 0:
            raise Stop("steps")
        self.steps -= 1
        k = e[0]
        if k == "int":
            return e[2]
        if k == "slot":
            return env[e[1]]
        if k == "call":
            return self.invoke(e[1], [self.eval(env, x) for x in e[2:]])
        if k == "convert":
            v = self.eval(env, e[2])
            if not fits(self.target, e[1], v):
                raise Stop("outOfRange")
            return v
        if k == "compare":
            a = self.eval(env, e[2])
            return int(holds(e[1], a, self.eval(env, e[3])))
        a = 0 if e[3] is None else self.eval(env, e[3])
        r = arith(self.target, e[1], e[2], a, self.eval(env, e[4]))
        if isinstance(r, str):
            raise Stop(r)
        return r


def decide(target, program, entry, args):
    try:
        checked = Checker(target, program)
    except Refused:
        return "refused"
    if entry >= len(program):
        return "noEntry"
    params = program[entry][0]
    if len(args) != len(params) or not all(fits(target, t, a) for t, a in zip(params, args)):
        return "badArguments"
    try:
        v = checked.run(entry, args)
    except Stop as stop:
        name = stop.args[0]
        return name if name in ("steps", "calls") else {"ctor": "fault", "args": [name]}
    return "unit" if v is None else {"ctor": "value", "args": [v]}


# JSON -----------------------------------------------------------------------

def cons(items):
    out = "nil"
    for item in reversed(items):
        out = {"ctor": "cons", "args": [item, out]}
    return out


def option(x):
    return "none" if x is None else {"ctor": "some", "args": [x]}


def j_ty(ty):
    return UNIT if ty == UNIT else {"ctor": "scalar", "args": [ty]}


def j_expr(e):
    k = e[0]
    if k in ("int", "bool", "slot"):
        args = [e[1]]
    elif k == "neg":
        args = [j_expr(e[1])]
    elif k in ("binary", "compare"):
        args = [e[1], j_expr(e[2]), j_expr(e[3])]
    elif k == "convert":
        args = [j_expr(e[1]), e[2]]
    else:
        args = [e[1], cons([j_expr(x) for x in e[2:]])]
    return {"ctor": k, "args": args}


def j_stmt(s):
    if s[0] == "bind":
        return {"ctor": "bind", "args": [option(s[1] and j_ty(s[1])), j_expr(s[2])]}
    return {"ctor": "discard", "args": [j_expr(s[1])]}


def row(ident, target, program, entry=0, args=()):
    return {
        "id": ident,
        "input": {
            "target": option(target),
            "program": cons([{"ctor": "fn", "args": [
                cons([j_ty(t) for t in p]), j_ty(r), cons([j_stmt(s) for s in b]),
                option(e and j_expr(e))]} for p, r, b, e in program]),
            "entry": entry,
            "arguments": cons(list(args)),
        },
        "expected": decide(target, program, entry, list(args)),
    }


# Rows -----------------------------------------------------------------------

def short_rows():
    """Slots: i32, u8, bool. Function 1 returns unit."""
    leaves = [("int", 1), ("bool", True), ("slot", 0), ("slot", 1), ("call", 1)]
    exprs = leaves + [("neg", a) for a in leaves]
    exprs += [("convert", a, ty) for a in leaves for ty in ("u8", "bool")]
    exprs += [(k, op, a, b) for k, op in (("binary", "sub"), ("compare", "eq"), ("compare", "lt"))
              for a in leaves for b in leaves]
    n = 0
    for e in exprs:
        for want in ("i32", "u8", "bool", UNIT):
            program = [(["i32", "u8"], want, [], e), ([], UNIT, [], None)]
            yield row(f"short_{n}", None, program, 0, [2, 200])
            n += 1


def operation_rows():
    n = 0
    for ty in INTS:
        target = ("w32", "w64")[n % 2] if ty.endswith("size") else None
        lo, hi = limits(target, ty)
        low = -1 if lo < 0 else 1
        pairs = {"add": [(hi, 1), (hi - 1, 1)], "sub": [(lo, 1), (lo + 1, 1)],
                 "mul": [(hi, 2), (hi, 1)], "div": [(lo, low), (hi, 0)], "rem": [(hi, 0), (lo, low)]}
        for op in OPS:
            for a, b in pairs[op]:
                program = [([ty, ty], ty, [], ("binary", op, ("slot", 0), ("slot", 1)))]
                yield row(f"operation_{n}", target, program, 0, [a, b])
                n += 1


def conversion_rows():
    n = 0
    for src in INTS:
        for dst in INTS:
            size = src.endswith("size") or dst.endswith("size")
            target = ("w32", "w64")[n // 3 % 2] if size else None
            lo, hi = limits(target, src)
            value = lo if lo < 0 and n % 2 else hi
            program = [([src], dst, [], ("convert", ("slot", 0), dst))]
            yield row(f"conversion_{n}", target, program, 0, [value])
            n += 1


def random_program(rng):
    """Type-directed, so nearly every one is accepted. Calls go to later functions."""
    target = rng.choice([None, "w32", "w64"])
    pool = ["bool", "i32", "i32", "u8", "i8", "i64", "u64"] + (["usize", "isize"] if target else [])
    count = rng.randrange(2, 5)
    sigs = [([rng.choice(pool) for _ in range(rng.randrange(3))], rng.choice(pool + [UNIT]))
            for _ in range(count)]

    def expr(ty, env, f, depth):
        choices = []
        slots = [i for i, t in enumerate(env) if t == ty]
        callees = [g for g in range(f + 1, count) if sigs[g][1] == ty]
        if slots:
            choices += ["slot"] * 3
        if callees and depth:
            choices += ["call"] * 4
        if ty == UNIT:
            choices = ["call"] if callees else []
        elif depth:
            choices += ["compare"] * 2 if ty == "bool" else ["binary"] * 3 + ["neg", "convert"]
        if ty != UNIT and not (slots and depth):
            choices.append("literal")
        if not choices:
            return None
        k = rng.choice(choices)
        if k == "literal":
            return ("bool", rng.random() < 0.5) if ty == "bool" else ("int", rng.randrange(1, 9))
        if k == "slot":
            return ("slot", rng.choice(slots))
        if k == "call":
            g = rng.choice(callees)
            return ("call", g, *[expr(t, env, f, depth - 1) for t in sigs[g][0]])
        if k == "neg":
            return ("neg", expr(ty, env, f, depth - 1))
        if k == "convert":
            src = rng.choice([t for t in env if t not in ("bool", ty)] or ["i32"])
            return ("convert", expr(src, env, f, depth - 1), ty)
        inner = ty if k == "binary" else rng.choice(env or ["i32"])
        op = rng.choice(OPS if k == "binary" else CMPS[:2] if inner == "bool" else CMPS)
        return (k, op, expr(inner, env, f, depth - 1), expr(inner, env, f, depth - 1))

    program = []
    for f, (params, result) in enumerate(sigs):
        env, body = list(params), []
        for _ in range(rng.randrange(4)):
            if rng.random() < 0.25:
                e = expr(rng.choice([UNIT, "i32"]), env, f, 2)
                if e and e[0] == "call":
                    body.append(("discard", e))
            else:
                ty = rng.choice(pool)
                body.append(("bind", rng.choice([None, ty]), expr(ty, env, f, 2)))
                env.append(ty)
        returned = expr(result, env, f, 2)
        program.append((params, result, body, returned))
    args = [rng.choice([0, 1]) if t == "bool" else rng.choice([1, 2, 5, 100, limits(target, t)[1]])
            for t in sigs[0][0]]
    return target, program, 0, args


def edit(rng, target, program, entry, args):
    """One change to one function: a type, an operand, a literal, a statement."""
    program = [(list(p), r, list(b), e) for p, r, b, e in program]
    f = rng.randrange(len(program))
    params, result, body, returned = program[f]

    def change(e):
        if e[0] == "binary" or e[0] == "compare":
            if rng.random() < 0.5:
                i = rng.choice([2, 3])
                return e[:i] + (change(e[i]),) + e[i + 1:]
            return ("compare", rng.choice(CMPS), *e[2:]) if e[0] == "binary" else \
                ("binary", rng.choice(OPS), *e[2:])
        if e[0] == "call":
            return rng.choice([("call", rng.randrange(len(program) + 1), *e[2:]), e + (("int", 1),),
                               e[:-1] if len(e) > 2 else ("int", 0)])
        if e[0] in ("neg", "convert") and rng.random() < 0.5:
            return (e[0], change(e[1]), *e[2:])
        return rng.choice([("slot", rng.randrange(4)), ("bool", True), ("int", 300), ("int", -1),
                           ("convert", e, "u8"), ("neg", e)])

    how = rng.choice(["returned", "statement", "result", "parameter", "delete", "annotation"])
    if how == "returned":
        returned = change(returned) if returned else ("int", 0)
    elif how == "result":
        result = rng.choice(["i32", "bool", UNIT, "u8", "usize"])
    elif how == "parameter" and params:
        params[rng.randrange(len(params))] = rng.choice(["bool", "i32", "u8"])
    elif body:
        i = rng.randrange(len(body))
        s = body[i]
        if how == "delete":
            del body[i]
        elif how == "annotation" and s[0] == "bind":
            body[i] = ("bind", rng.choice(["i32", "u8", "bool", None]), s[2])
        else:
            body[i] = s[:-1] + (change(s[-1]),)
    program[f] = (params, result, body, returned)
    return target, program, entry, args


def named_rows():
    one = ("int", 1)
    zero = ("binary", "sub", one, one)
    s0, s1 = ("slot", 0), ("slot", 1)
    inc = (["i32"], "i32", [("bind", None, ("binary", "add", s0, one))], s1)
    unit = ([], UNIT, [], None)

    def main(e, *more, body=(), result="i32"):
        return [([], result, list(body), e), *more]

    def small(e, ty="u8"):
        return main(e, result=ty)

    cases = [
        ("call_returns", None, main(("call", 1, ("int", 41)), inc)),
        ("call_raises", None, main(("call", 1, ("int", 2147483647)), inc)),
        ("call_too_few", None, main(("call", 1), inc)),
        ("call_too_many", None, main(("call", 1, one, one), inc)),
        ("call_unknown", None, main(("call", 5))),
        ("call_wrong_type", None, main(("call", 1, ("bool", True)), inc)),
        ("unit_returned_by_call", None, main(("call", 1), unit, result=UNIT)),
        ("unit_returned_with_value", None, main(one, result=UNIT)),
        ("value_missing", None, main(None)),
        ("unit_bound", None, main(one, unit, body=[("bind", None, ("call", 1))])),
        ("unit_discarded", None, main(one, unit, body=[("discard", ("call", 1))])),
        ("unit_parameter", None, main(one, ([UNIT], "i32", [], one))),
        ("unit_annotation", None, main(one, body=[("bind", UNIT, one)])),
        ("unit_argument", None, main(("call", 1, ("call", 2)), inc, unit)),
        ("let_defaults_to_i32", None, main(s0, body=[("bind", None, one)])),
        ("let_default_is_not_u8", None, [([], "u8", [("bind", None, one)], s0)]),
        ("let_annotated_u8", None, [([], "u8", [("bind", "u8", one)], s0)]),
        ("let_annotation_mismatch", None, [(["i32"], "u8", [("bind", "u8", s0)], s1)], [1]),
        ("let_annotated_bool_literal", None, main(one, body=[("bind", "bool", one)])),
        ("let_reads_itself", None, main(s0, body=[("bind", None, s0)])),
        ("slot_unbound", None, main(s0)),
        ("literal_largest_u8", None, small(("int", 255))),
        ("literal_past_u8", None, small(("int", 256))),
        ("literal_negative_u8", None, small(("int", -1))),
        ("literal_smallest_i64", None, small(("int", -(1 << 63)), "i64")),
        ("literal_largest_u64", None, small(("int", (1 << 64) - 1), "u64")),
        ("literal_is_not_bool", None, small(one, "bool")),
        ("constant_overflow", None, small(("binary", "add", ("int", 255), one))),
        ("constant_division_by_zero", None, main(("binary", "div", one, zero))),
        ("constant_remainder_of_minimum", None,
         main(("binary", "rem", ("int", -(1 << 31)), ("int", -1)))),
        ("constant_negation_u8", None, small(("neg", one))),
        ("constant_negation_of_zero_u8", None, small(("neg", ("int", 0)))),
        ("constant_conversion_fits", None, small(("convert", ("int", 200), "u8"))),
        ("constant_conversion_out_of_range", None, small(("convert", ("int", 300), "u8"))),
        ("conversion_literal_is_i32_first", None,
         small(("convert", ("int", 4294967296), "u64"), "u64")),
        ("uncalled_constant_fault", None, main(one, ([], "i32", [], ("binary", "div", one, zero)))),
        ("uncalled_dynamic_fault", None,
         main(one, (["i32"], "i32", [], ("binary", "div", one, s0)))),
        ("divisor_zero_from_call", None,
         main(("binary", "div", one, ("call", 1)), ([], "i32", [], ("int", 0)))),
        ("remainder_zero_from_call", None,
         main(("binary", "rem", one, ("call", 1)), ([], "i32", [], ("int", 0)))),
        ("left_fault_first", None,
         [(["u8", "u8"], "u8", [], ("binary", "add", ("binary", "add", s0, one),
                                    ("binary", "div", one, s1)))], [255, 0]),
        ("negated_minimum", None, [(["i8"], "i8", [], ("neg", s0))], [-128]),
        ("negated_unsigned", None, [(["u32"], "u32", [], ("neg", s0))], [1]),
        ("comparison_of_constants", None, small(("compare", "lt", one, ("int", 2)), "bool")),
        ("comparison_mixed", None,
         [(["i32", "u8"], "bool", [], ("compare", "eq", s0, s1))], [1, 1]),
        ("bool_compared", None, [(["bool"], "bool", [], ("compare", "ne", s0, ("bool", True)))], [0]),
        ("bool_ordered", None, [(["bool"], "bool", [], ("compare", "ge", s0, ("bool", True)))], [0]),
        ("bool_added", None, [(["bool"], "bool", [], ("binary", "add", s0, s0))], [0]),
        ("bool_converted", None, [(["bool"], "i32", [], ("convert", s0, "i32"))], [0]),
        ("converted_to_bool", None, [(["i32"], "bool", [], ("convert", s0, "bool"))], [0]),
        ("usize_without_target", None, [([], "usize", [], one)]),
        ("usize_w32_largest", "w32", [([], "usize", [], ("int", (1 << 32) - 1))]),
        ("usize_w32_past", "w32", [([], "usize", [], ("int", 1 << 32))]),
        ("usize_w64", "w64", [([], "usize", [], ("int", 1 << 32))]),
        ("usize_inside_without_target", None,
         [(["i32"], "bool", [], ("compare", "eq", ("convert", s0, "usize"), one))], [1]),
        ("argument_out_of_type", None, [(["u8"], "u8", [], s0)], [256]),
        ("argument_missing", None, [(["u8"], "u8", [], s0)]),
        ("argument_not_bool", None, [(["bool"], "bool", [], s0)], [2]),
        ("no_functions", None, []),
    ]
    for case in cases:
        yield row(case[0], case[1], case[2], 0, case[3] if len(case) > 3 else [])


def main():
    rng = random.Random(20261227)
    tables = []

    def chunked(name, rows, size):
        rows = list(rows)
        for n, i in enumerate(range(0, len(rows), size)):
            part = rows[i:i + size]
            tables.append({
                "name": f"{name}_{n}", "lean_fn": "decideCase", "call_style": "struct",
                "lean_input_type": "Case", "lean_output_type": "Outcome",
                "fields": [{"name": "target", "lean_kind": "ctor"},
                           {"name": "program", "lean_kind": "ctor"},
                           {"name": "entry", "lean_kind": "nat"},
                           {"name": "arguments", "lean_kind": "ctor"}],
                "output_kind": "ctor", "expected_count": len(part), "vectors": part,
            })

    chunked("short", short_rows(), 38)
    chunked("operations", operation_rows(), 50)
    chunked("conversions", conversion_rows(), 50)
    accepted, faults, edited, seen = [], 0, [], set()
    while len(accepted) < 80:
        p = random_program(rng)
        result = decide(*p)
        size = len(repr(p[1]))
        if result == "refused" or repr(p) in seen or size > 900:
            continue
        # Half of the rows return a value, half raise.
        fault = isinstance(result, dict) and result["ctor"] == "fault"
        if fault and faults == 40 or not fault and len(accepted) - faults == 40:
            continue
        faults += fault
        seen.add(repr(p))
        accepted.append(p)
    refused = 0
    while len(edited) < 80:
        p = edit(rng, *rng.choice(accepted))
        if repr(p) in seen:
            continue
        # A cycle is outside the fragment (the compiler decides it otherwise).
        if any(f"('call', {g}" in repr(p[1][f]) for f in range(len(p[1])) for g in range(f + 1)):
            continue
        gone = decide(*p) == "refused"
        if gone and refused == 60 or not gone and len(edited) - refused == 20:
            continue
        refused += gone
        seen.add(repr(p))
        edited.append(p)
    chunked("random", [row(f"random_{i}", *p) for i, p in enumerate(accepted)], 20)
    chunked("edited", [row(f"edited_{i}", *p) for i, p in enumerate(edited)], 20)
    chunked("named", named_rows(), 30)

    head = {"schema_version": 1, "module": "scalar_calls_typing",
            "lean_module": "QCore.ScalarCallsTyping", "lean_audit": "AuditScalarCallsTyping.lean"}
    # One row per line: the nested constructors would indent to megabytes.
    out = ["{"] + [f"  {json.dumps(k)}: {json.dumps(v)}," for k, v in head.items()]
    out.append('  "tables": [')
    for i, t in enumerate(tables):
        rows = t.pop("vectors")
        out.append("    " + json.dumps(t)[:-1] + ', "vectors": [')
        out.append(",\n".join("      " + json.dumps(r) for r in rows))
        out.append("    ]}" + ("," if i + 1 < len(tables) else ""))
    out += ["  ]", "}"]
    text = "\n".join(out) + "\n"
    sys.stdout.write(text)
    tally = {}
    for t in json.loads(text)["tables"]:
        for r in t["vectors"]:
            x = r["expected"]
            x = x if isinstance(x, str) else x["ctor"] + (
                " " + x["args"][0] if x["ctor"] == "fault" else "")
            tally[x] = tally.get(x, 0) + 1
    print(sum(tally.values()), "rows:", dict(sorted(tally.items())), file=sys.stderr)


if __name__ == "__main__":
    main()
