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

"""A transcription of `QCore.ScalarCallsTyping` (checker, evaluator) and of the
admission rules in `QCore.ScalarCallsAdmission`, for `make_vectors.py`.

Neither side trusts it: Lean decides every row and the Rust test runs every row.

Types are "unit", a scalar's name, or ("record", index). A record is a list of
(name, type), names being numbers. Expressions are tuples:

  ("int", n) ("bool", b) ("slot", i) ("neg", e) ("binary", op, a, b)
  ("compare", c, a, b) ("convert", e, ty) ("call", f, *args) ("try", f, *args)
  ("construct", r, [(name, e), ...]) ("field", e, [name, ...])

A slot counts the names in scope, parameters first. Statements are
("bind", annotation, e), ("discard", e) and ("write", slot, path, e). Blocks are
("ret", body, e or None), ("raise", body, r) and
("handle", body, f, args, ok_first, ok, err), where r is ("variant", name) or
("bound", index). A row is None or (throws, mut); a function is
(row, params, result, block).
"""

import sys
from pathlib import Path

FIRST = Path(__file__).resolve().parents[2] / "scalar-calls-type-soundness/scripts"
sys.path.insert(0, str(FIRST))
import make_vectors as first  # noqa: E402

arith, fits, holds, limits, cons, option = (
    first.arith, first.fits, first.holds, first.limits, first.cons, first.option)
UNIT, Refused = first.UNIT, first.Refused
MAX_DEPTH, MAX_STEPS, MAX_CALLS, MAX_FUNCTIONS = 64, 100000, 100000, 256
MAX_NESTING, MAX_LEAVES, MAX_FIELDS = 8, 256, 32


class Stop(Exception):
    """fault, raised, steps, calls or depth."""


def is_record(ty):
    return isinstance(ty, tuple)


class Checker:
    def __init__(self, target, records, program):
        self.target, self.records, self.program = target, records, program
        if not 0 < len(program) <= MAX_FUNCTIONS:
            raise Refused
        for r, fields in enumerate(records):
            leaves = self.leaves(("record", r))
            if not 0 < len(fields) <= MAX_FIELDS or len({n for n, _ in fields}) != len(fields):
                raise Refused
            if len(leaves) > MAX_LEAVES or any(limits(target, s) is None for s in leaves):
                raise Refused
        self.graph, self.writes, self.typed = [], [], []
        for f in program:
            self.graph.append([])
            self.writes.append(False)
            self.typed.append(self.function(f))
        self.reach = [self.closure(f) for f in range(len(program))]
        for f in range(len(program)):
            self.chain(f, MAX_DEPTH)
        derived = [any(self.writes[g] for g in self.reach[f]) for f in range(len(program))]
        for (row, *_), needed in zip(program, derived):
            if row is not None and needed and not row[1]:
                raise Refused

    # The call graph ---------------------------------------------------------

    def closure(self, f):
        seen, todo = {f}, [f]
        while todo:
            for g in self.graph[todo.pop()]:
                if g not in seen:
                    seen.add(g)
                    todo.append(g)
        return seen

    def recursive(self, f):
        return any(f in self.reach[g] for g in self.graph[f])

    def chain(self, f, left):
        """Chains of call cycles, a function outside every cycle counting as one."""
        if left == 0:
            raise Refused
        for h in [h for h in self.reach[f] if f in self.reach[h]]:
            for g in set(self.graph[h]):
                if f not in self.reach[g]:
                    self.chain(g, left - 1)

    # Records ----------------------------------------------------------------

    def leaves(self, ty, left=MAX_NESTING):
        if ty == UNIT:
            raise Refused
        if not is_record(ty):
            return [ty]
        if left == 0 or ty[1] >= len(self.records):
            raise Refused
        return [s for _, t in self.records[ty[1]] for s in self.leaves(t, left - 1)]

    def locate(self, ty, path):
        """The first leaf and the type of the field at `path`."""
        start = 0
        if not path:
            raise Refused
        for name in path:
            if not is_record(ty):
                raise Refused
            for n, t in self.records[ty[1]]:
                if n == name:
                    ty = t
                    break
                start += len(self.leaves(t))
            else:
                raise Refused
        return start, ty

    # Typing -----------------------------------------------------------------

    def function(self, f):
        row, params, result, block = f
        self.throws = row is not None and row[0]
        if UNIT in params or self.throws and is_record(result):
            raise Refused
        for ty in params + [result]:
            if ty != UNIT and not is_record(ty) and limits(self.target, ty) is None:
                raise Refused
            if is_record(ty):
                self.leaves(ty)
        return self.block(block, result, list(params), 0)

    def block(self, b, result, env, errors):
        env, body = list(env), []
        for s in b[1]:
            found = self.synth(env, s[-1])
            if s[0] == "bind":
                ty = s[1] or found or "i32"
                if ty == UNIT or not is_record(ty) and limits(self.target, ty) is None:
                    raise Refused
                body.append(("bind", self.at(env, s[-1], ty)))
                env.append(ty)
            elif s[0] == "discard":
                body.append(("discard", self.elab(env, s[-1], found or "i32")[0]))
            else:
                if s[1] >= len(env) or not is_record(env[s[1]]):
                    raise Refused
                start, ty = self.locate(env[s[1]], s[2])
                if is_record(ty):
                    raise Refused
                body.append(("write", s[1], start, self.at(env, s[-1], ty)))
                self.writes[-1] = True
        if b[0] == "ret":
            if b[2] is None:
                if result != UNIT:
                    raise Refused
                return "ret", body, None
            return "ret", body, self.at(env, b[2], result)
        if b[0] == "raise":
            if not self.throws or b[2][0] == "bound" and b[2][1] >= errors:
                raise Refused
            return "raise", body, b[2]
        _, _, f, args, _, ok, err = b
        if f >= len(self.program):
            raise Refused
        row, _, value, _ = self.program[f]
        if row is None or not row[0] or value == UNIT or is_record(value):
            raise Refused
        args = self.arguments(env, f, args)
        return ("handle", body, f, args, self.block(ok, result, env + [value], errors),
                self.block(err, result, env, errors + 1))

    def at(self, env, e, ty):
        if (self.synth(env, e) or ty) != ty:
            raise Refused
        return self.elab(env, e, ty)[0]

    def arguments(self, env, f, args):
        params = self.program[f][1]
        if len(params) != len(args):
            raise Refused
        self.graph[-1].append(f)
        return [self.at(env, x, ty) for x, ty in zip(args, params)]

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
        if k in ("call", "try"):
            if e[1] >= len(self.program):
                raise Refused
            return self.program[e[1]][2]
        if k == "construct":
            return ("record", e[1])
        if k == "field":
            return self.locate(self.synth(env, e[1]), e[2])[1]
        types = {self.synth(env, x) for x in e[(1 if k == "neg" else 2):]} - {None}
        if types & {UNIT, "bool"} or len(types) > 1 or any(map(is_record, types)):
            raise Refused
        return types.pop() if types else None

    def integer(self, ty):
        if ty in (UNIT, "bool") or is_record(ty) or limits(self.target, ty) is None:
            raise Refused
        return ty

    def elab(self, env, e, want):
        """The typed expression and its constant."""
        k = e[0]
        if k == "int":
            if not fits(self.target, self.integer(want), e[1]):
                raise Refused
            return ("int", e[1]), e[1]
        if k == "bool":
            if want != "bool":
                raise Refused
            return ("int", int(e[1])), int(e[1])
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
            return ("binary", op, want, parts[0], parts[1]), const
        if k == "compare":
            types = {self.synth(env, x) for x in e[2:]} - {None} or {"i32"}
            ty = types.pop()
            if want != "bool" or types or ty == UNIT or is_record(ty):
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
        if k in ("call", "try"):
            if e[1] >= len(self.program):
                raise Refused
            row, _, result, _ = self.program[e[1]]
            raises = row is not None and row[0]
            if result != want or raises != (k == "try") or raises and not self.throws:
                raise Refused
            return (k, e[1], self.arguments(env, e[1], e[2:])), None
        if k == "construct":
            if want != ("record", e[1]) or e[1] >= len(self.records):
                raise Refused
            fields = self.records[e[1]]
            if sorted(n for n, _ in e[2]) != sorted(n for n, _ in fields):
                raise Refused
            given = dict(e[2])
            return ("construct", [self.at(env, given[n], ty) for n, ty in fields]), None
        whole = self.synth(env, e[1])
        start, ty = self.locate(whole, e[2])
        if ty != want:
            raise Refused
        width = len(self.leaves(ty)) if is_record(ty) else None
        return ("field", start, width, self.elab(env, e[1], whole)[0]), None

    # Running. A record is the list of its leaves. ---------------------------

    def run(self, f, args):
        self.steps, self.calls, self.invoked = MAX_STEPS, MAX_CALLS, set()
        self.deepest = 0
        return self.invoke(f, args, 0)

    def invoke(self, f, args, depth):
        if depth > MAX_DEPTH:
            raise Stop("depth")
        self.deepest = max(self.deepest, depth)
        if self.calls == 0:
            raise Stop("calls")
        self.calls -= 1
        self.invoked.add(f)
        row = self.program[f][0]
        return self.enter(self.typed[f], list(args), [], row is not None and row[0], depth)

    def enter(self, b, env, errors, throws, depth):
        def value(e):
            return self.eval(env, e, throws, depth)

        for s in b[1]:
            v = value(s[-1])
            if s[0] == "bind":
                env.append(v)
            elif s[0] == "write":
                env[s[1]] = env[s[1]][:s[2]] + [v] + env[s[1]][s[2] + 1:]
        if b[0] == "ret":
            return None if b[2] is None else value(b[2])
        if b[0] == "raise":
            raise Stop("raised", b[2][1] if b[2][0] == "variant" else errors[b[2][1]])
        args = [value(x) for x in b[3]]
        try:
            v = self.invoke(b[2], args, depth + 1)
        except Stop as stop:
            if stop.args[0] != "raised":
                raise
            return self.enter(b[5], env, errors + [stop.args[1]], throws, depth)
        return self.enter(b[4], env + [v], errors, throws, depth)

    def eval(self, env, e, throws, depth):
        if self.steps == 0:
            raise Stop("steps")
        self.steps -= 1

        def value(e):
            return self.eval(env, e, throws, depth)

        def fails(name):
            raise Stop("raised" if throws else "fault", name)

        k = e[0]
        if k == "int":
            return e[1]
        if k == "slot":
            return env[e[1]]
        if k in ("call", "try"):
            return self.invoke(e[1], [value(x) for x in e[2]], depth + 1)
        if k == "convert":
            v = value(e[2])
            return v if fits(self.target, e[1], v) else fails("outOfRange")
        if k == "compare":
            a = value(e[2])
            return int(holds(e[1], a, value(e[3])))
        if k == "construct":
            out = []
            for x in e[1]:
                v = value(x)
                out += v if isinstance(v, list) else [v]
            return out
        if k == "field":
            v = value(e[3])
            return v[e[1]] if e[2] is None else v[e[1]:e[1] + e[2]]
        a = 0 if e[3][0] is None else value(e[3][0])
        r = arith(self.target, e[1], e[2], a, value(e[4][0]))
        return fails(r) if isinstance(r, str) else r


class Unmeasured(Exception):
    pass


class Measure:
    """The termination measure: the frames a function needs for any arguments."""

    def __init__(self, checked):
        self.c, self.n = checked, len(checked.program)

    def guard(self, f):
        """What `f` computes from its first parameter, as (kind, constant)."""
        b = self.c.typed[f]
        if b[0] != "ret" or b[2] is None or b[2][0] != "binary":
            return None
        _, op, _, (a, x), (b, y) = b[2]
        n = ("slot", 0)
        if op == "add" and a == n:
            return None if y is None else ("add", y)
        if op == "add" and b == n:
            return None if x is None else ("add", x)
        if op == "sub" and a == n:
            return None if y is None else ("sub", y)
        return ("divisor", x) if op in ("div", "rem") and b == n and x is not None else None

    def narrowed(self, f, args, slot, limit, span):
        """`span` once the call `f(args)` completed."""
        g = self.guard(f)
        if g is None or args != [("slot", slot)]:
            return span
        (low, high), (least, most), (kind, c) = span, limit, g
        if kind == "divisor":
            return (1 if low == 0 else low, -1 if high == 0 else high)
        c = c if kind == "add" else -c
        return max(low, least - c), min(high, most - c)

    def own(self, f):
        bounds = []
        for slot, ty in enumerate(self.c.program[f][1]):
            if is_record(ty) or ty in ("bool", "isize", "usize"):
                continue
            limit, sites = limits(None, ty), []

            def lowered(args):
                a = args[slot]
                if a[0] == "binary" and a[1] == "sub" and a[3][0] == ("slot", slot):
                    return a[4][1] or 0
                return 0

            def expr(e, span):
                if e[0] in ("call", "try"):
                    for x in e[2]:
                        expr(x, span)
                    if e[1] == f:
                        sites.append((lowered(e[2]), *span))
                elif e[0] == "construct":
                    for x in e[1]:
                        expr(x, span)
                elif e[0] == "binary":
                    for x, _ in e[3:]:
                        if x is not None:
                            expr(x, span)
                elif e[0] == "compare":
                    expr(e[2], span)
                    expr(e[3], span)
                elif e[0] in ("convert", "field"):
                    expr(e[-1], span)

            def block(b, span):
                for s in b[1]:
                    e = s[-1]
                    expr(e, span)
                    if e[0] == "try":
                        span = self.narrowed(e[1], e[2], slot, limit, span)
                if b[0] == "ret" and b[2] is not None:
                    expr(b[2], span)
                if b[0] == "handle":
                    expr(("call", b[2], b[3]), span)
                    block(b[4], self.narrowed(b[2], b[3], slot, limit, span))
                    block(b[5], span)

            block(self.c.typed[f], limit)

            def frames(step, low, high):
                if step < 1 or high < low or low - step < limit[0]:
                    raise Unmeasured
                return (high - low) // step + 2

            try:
                for site in sites:
                    frames(*site)
                steps, lows, highs = zip(*sites)
                bounds.append(frames(min(steps), min(lows), max(highs)))
            except Unmeasured:
                pass
        if not bounds:
            raise Unmeasured
        return min(bounds)

    def depth(self, f):
        others = set(self.c.graph[f]) - {f}
        if any(f in self.c.reach[g] for g in others):
            raise Unmeasured
        own = self.own(f) if f in self.c.graph[f] else 1
        if own > MAX_DEPTH:
            raise Unmeasured
        total = own + max(map(self.depth, others), default=0)
        if total > MAX_DEPTH:
            raise Unmeasured
        return total

    def holds(self, functions):
        try:
            for f in functions:
                self.depth(f)
        except Unmeasured:
            return False
        return True


def admit(target, records, program, entry):
    """The admission of an executable, or of a library when `entry` is None."""
    try:
        c = Checker(target, records, program)
    except Refused:
        return "refused"
    every, measure = range(len(program)), Measure(c)
    cyclic = {f for f in every if c.recursive(f)}
    if entry is None:
        return "admitted" if not cyclic or measure.holds(every) else "library"
    if program[entry][1]:
        return "run"
    try:
        c.run(entry, [])
    except Stop as stop:
        if stop.args[0] != "raised":
            return "run"
    left = cyclic - c.invoked
    return "admitted" if measure.holds(
        f for f in every if f not in c.invoked and c.reach[f] & left) else "unreached"


def decide(target, records, program, entry, args):
    try:
        checked = Checker(target, records, program)
    except Refused:
        return "refused"
    if entry >= len(program):
        return "noEntry"
    params = program[entry][1]
    if len(args) != len(params) or not all(
            not is_record(t) and fits(target, t, a) for t, a in zip(params, args)):
        return "badArguments"
    try:
        v = checked.run(entry, args)
    except Stop as stop:
        return stop.args[0] if len(stop.args) == 1 else \
            {"ctor": stop.args[0], "args": [stop.args[1]]}
    if v is None:
        return "unit"
    return {"ctor": "record", "args": [cons(v)]} if isinstance(v, list) else \
        {"ctor": "value", "args": [v]}


# JSON -----------------------------------------------------------------------

def ctor(name, *args):
    return {"ctor": name, "args": list(args)}


def j_ty(ty):
    return UNIT if ty == UNIT else ctor("record", ty[1]) if is_record(ty) else ctor("scalar", ty)


def j_args(args):
    return cons([j_expr(x) for x in args])


def j_expr(e):
    k = e[0]
    if k in ("int", "bool", "slot"):
        return ctor(k, e[1])
    if k == "neg":
        return ctor(k, j_expr(e[1]))
    if k in ("binary", "compare"):
        return ctor(k, e[1], j_expr(e[2]), j_expr(e[3]))
    if k == "convert":
        return ctor(k, j_expr(e[1]), e[2])
    if k == "field":
        return ctor(k, j_expr(e[1]), cons(list(e[2])))
    if k == "construct":
        fields = "nil"
        for name, x in reversed(e[2]):
            fields = ctor("cons", name, j_expr(x), fields)
        return ctor(k, e[1], fields)
    return ctor("propagate" if k == "try" else k, e[1], j_args(e[2:]))


def j_stmt(s):
    if s[0] == "bind":
        return ctor("bind", option(s[1] and j_ty(s[1])), j_expr(s[2]))
    if s[0] == "discard":
        return ctor("discard", j_expr(s[1]))
    return ctor("write", s[1], cons(list(s[2])), j_expr(s[3]))


def j_block(b):
    body = cons([j_stmt(s) for s in b[1]])
    if b[0] == "ret":
        return ctor("ret", body, option(b[2] and j_expr(b[2])))
    if b[0] == "raise":
        return ctor("raise", body, ctor(*b[2]))
    return ctor("handle", body, b[2], j_args(b[3]), b[4], j_block(b[5]), j_block(b[6]))


def j_module(target, records, program):
    return {
        "target": option(target),
        "records": cons([cons([ctor("mk", n, j_ty(t)) for n, t in r]) for r in records]),
        "program": cons([ctor("mk", "absent" if row is None else ctor("listed", *row),
                              cons([j_ty(t) for t in params]), j_ty(result), j_block(block))
                         for row, params, result, block in program]),
    }
