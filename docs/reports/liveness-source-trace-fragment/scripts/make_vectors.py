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
"""Generate crates/qcore-core/tests/vectors/source_liveness_trace.vectors.json.

Card LIVENESS-SOURCE-TRACE-FRAGMENT. The rows are programs of the fragment
`QCore.SourceLivenessTrace.Program`; `expected` is this script's own reading of
the rules, in another shape than the Lean one: a static check that says whether
the frontend takes the program, then one run per sequence of branch outcomes.
Neither side trusts it: `proof/QCore/Vectors/SourceLivenessTraceVectors.lean`
decides every row against the Lean lowering, and
`compiler/tests/source_liveness_trace_vectors.rs` renders every row to source
text and compares the compiled route.

Tables: `body_*` every sequence of at most three statements in a created
reader's success arm (exhaustive over the statements below); `owner_*` every
sequence of at most three statements on two Buffers outside a scope; of both,
every sequence the frontend takes and one in four of those it refuses;
`accepted_*` random accepted programs; `edited_*` one edit away from an accepted
program; `named` hand-picked boundaries; `phases_*` the authority-phase program
of the distinct event lists the rows above lower to and the windows take, every
short one and a sample of the others.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import itertools
import json
import random
import sys

FULL = 1024
UNIT, I32, BOOL, U8 = "unit", "i32", ("fixed", 0), ("fixed", 1)
ONE = ("lit", I32)


class Refused(Exception):
    """The frontend refuses the program."""


def need(condition):
    if not condition:
        raise Refused


# ---------------------------------------------------------------- static check


def signature(worker):
    params, body, result, value = worker
    need(len({name for name, _ in params}) == len(params))
    need(all(kind != ("scalar", UNIT) for _, kind in params))
    scope, block, reads = dict(params), set(), 0

    def scalar(v):
        if v[0] == "lit":
            return v[1]
        need(v[1] in scope and scope[v[1]] != "loan")
        return scope[v[1]][1]

    for step in body:
        if step[0] == "read":
            need(scope.get(step[2]) == "loan")
            reads, ty = reads + 1, I32
        else:
            ty = scalar(step[2])
        need(step[1] not in block)
        block.add(step[1])
        scope[step[1]] = ("scalar", ty)
    need(result == UNIT if value is None else scalar(value) == result)
    return [kind for _, kind in params], reads, result


class Static:
    def __init__(self, workers, result):
        self.workers, self.result = [signature(w) for w in workers], result

    def scalar(self, env, v):
        if v[0] == "lit":
            return v[1]
        kind = env.get(v[1])
        need(kind is not None and kind[0] == "scalar")
        return kind[1]

    def creation(self, env, depth, stmt_scope, worker, args):
        need(depth > 0 and env.get(stmt_scope) == ("scope", depth))
        need(worker < len(self.workers))
        params, _, result = self.workers[worker]
        need(len(params) == len(args) and params.count("loan") <= 1)
        for param, arg in zip(params, args):
            if param == "loan":
                need(arg[0] == "loan" and env.get(arg[1]) == ("buffer",)
                     and 0 < arg[2] <= FULL)
            else:
                need(arg[0] == "copy" and env.get(arg[1]) == param)
        return ("handle", result)

    def block(self, stmts, env, names, depth):
        """Whether the block falls through."""
        env, names = dict(env), set(names)

        def bind(name, kind):
            need(name not in names)
            names.add(name)
            env[name] = kind

        for index, stmt in enumerate(stmts):
            op, last = stmt[0], index + 1 == len(stmts)
            falls = True
            if op == "ret":
                need(self.result == UNIT if stmt[1] is None
                     else self.scalar(env, stmt[1]) == self.result)
                falls = False
            elif op == "raise":
                need(env.get(stmt[1]) == ("error",))
                falls = False
            elif op == "raiseNew":
                falls = False
            elif op == "copy":
                bind(stmt[1], ("scalar", self.scalar(env, stmt[2])))
            elif op == "read":
                need(env.get(stmt[2]) == ("buffer",))
                bind(stmt[1], ("scalar", I32))
            elif op == "write":
                need(env.get(stmt[2]) == ("buffer",) and self.scalar(env, stmt[3]) == I32)
                bind(stmt[1], ("scalar", UNIT))
            elif op == "drop":
                need(env.get(stmt[1]) == ("buffer",))
            elif op == "alloc":
                bind(stmt[1], ("buffer",))
            elif op == "spawn":
                bind(stmt[1], self.creation(env, depth, *stmt[2:5]))
            elif op in ("allocMatch", "spawnMatch"):
                kind = (("buffer",) if op == "allocMatch"
                        else self.creation(env, depth, *stmt[3:6]))
                yes = self.block(stmt[-2], {**env, stmt[1]: kind}, {stmt[1]}, depth)
                no = self.block(stmt[-1], {**env, stmt[2]: ("error",)}, {stmt[2]}, depth)
                falls = yes or no
            elif op == "join":
                kind = env.get(stmt[2])
                need(kind is not None and kind[0] == "handle")
                form = stmt[1]
                if form == "discard":
                    need(kind[1] == UNIT)
                else:
                    bind(form[1], ("scalar" if form[0] == "take" else "result", kind[1]))
            elif op == "unwrap":
                kind = env.get(stmt[2])
                need(kind is not None and kind[0] == "result")
                bind(stmt[1], ("scalar", kind[1]))
            elif op == "scope":
                falls = self.block(stmt[2], {**env, stmt[1]: ("scope", depth + 1)},
                                   {stmt[1]}, depth + 1)
            need(falls or last)
            if not falls:
                return False
        return True


# ------------------------------------------------------------------- one path


class Left(Exception):
    """The entry was left."""


class Run:
    """One run, with the branch outcomes `plan` and then successes."""

    def __init__(self, signatures, plan):
        self.signatures, self.plan = signatures, list(plan)
        self.choices, self.facts = [], []
        self.generations = self.children = 0
        self.live, self.loans, self.unjoined, self.held = set(), {}, set(), []
        self.sound = self.within = True

    def choose(self, kind):
        at = len(self.choices)
        outcome = self.plan[at] if at < len(self.plan) else True
        self.choices.append((kind, outcome))
        return outcome

    def leave(self):
        self.sound &= not self.live and not self.unjoined
        self.within &= not self.held
        raise Left

    def create(self):
        self.generations += 1
        self.live.add(self.generations)
        self.facts.append(("create", self.generations))
        return self.generations

    def quiet(self, generation):
        return generation in self.live and all(g != generation for g, _ in self.loans.values())

    def start(self, env, worker, args):
        self.children += 1
        child = self.children
        self.facts.append(("spawn", child))
        self.unjoined.add(child)
        lent = None
        for arg in args:
            if arg[0] == "loan":
                lent = env[arg[1]]
                self.facts.append(("lend", child, lent))
                self.sound &= lent in self.live
                shares = [share for _, share in self.loans.values()]
                self.within &= (len(shares) < 2
                                and sum(shares) + arg[2] <= FULL
                                and all(g == lent for g, _ in self.loans.values()))
                self.loans[child] = (lent, arg[2])
        return child, lent, self.signatures[worker][1]

    def finish(self, handle):
        child, lent, reads = handle
        self.sound &= child in self.unjoined
        self.unjoined.discard(child)
        self.loans.pop(child, None)
        self.facts += [("access", child, lent)] * (reads if lent is not None else 0)
        self.facts.append(("join", child))
        if lent is not None:
            self.facts.append(("giveBack", child, lent))
        return child

    def block(self, stmts, env):
        env = dict(env)
        for stmt in stmts:
            op = stmt[0]
            if op in ("ret", "raise", "raiseNew"):
                self.leave()
            elif op == "read":
                self.sound &= env[stmt[2]] in self.live
                self.facts.append(("access", 0, env[stmt[2]]))
                env[stmt[1]] = None
            elif op == "write":
                self.sound &= self.quiet(env[stmt[2]])
                self.facts.append(("write", env[stmt[2]]))
                env[stmt[1]] = None
            elif op == "drop":
                self.sound &= self.quiet(env[stmt[1]])
                self.live.discard(env[stmt[1]])
                self.facts.append(("destroy", 0, env[stmt[1]]))
            elif op in ("alloc", "allocMatch"):
                taken = self.choose("allocation")
                if op == "alloc":
                    if not taken:
                        self.leave()
                    env[stmt[1]] = self.create()
                elif taken:
                    self.block(stmt[3], {**env, stmt[1]: self.create()})
                else:
                    self.block(stmt[4], env)
            elif op == "spawn":
                if not self.choose("creation"):
                    self.leave()
                env[stmt[1]] = self.start(env, *stmt[3:5])
            elif op == "spawnMatch":
                if self.choose("creation"):
                    self.block(stmt[6], {**env, stmt[1]: self.start(env, *stmt[4:6])})
                else:
                    self.block(stmt[7], env)
            elif op == "join":
                child = self.finish(env[stmt[2]])
                if stmt[1] != "discard":
                    env[stmt[1][1]] = child
                    if stmt[1][0] == "hold":
                        self.held.append(child)
            elif op == "unwrap":
                self.within &= env[stmt[2]] in self.held
                if env[stmt[2]] in self.held:
                    self.held.remove(env[stmt[2]])
            elif op == "scope":
                self.block(stmt[2], env)


def allocates(stmts):
    return any(s[0] in ("alloc", "allocMatch")
               or any(allocates(part) for part in s if isinstance(part, list)
                      and part and isinstance(part[0], tuple))
               for s in stmts)


def lower(program):
    """`None`, or whether a claim is made and every path."""
    workers, result, body = program
    try:
        static = Static(workers, result)
        need(not static.block(body, {}, set(), 0))
    except Refused:
        return None
    paths, plan = [], []
    while True:
        run = Run(static.workers, plan)
        try:
            run.block(body, {})
        except Left:
            pass
        paths.append((run.choices, run.facts, run.sound, run.within))
        plan = [outcome for _, outcome in run.choices]
        while plan and not plan[-1]:
            plan.pop()
        if not plan:
            return allocates(body), paths
        plan[-1] = False


def accepted(program):
    low = lower(program)
    return low is not None and all(s and w for _, _, s, w in low[1])


# ----------------------------------------------------------- authority phases


def windows(facts):
    created, spawned, joined, acted, lent, after = set(), set(), set(), set(), set(), set()
    for f in facts:
        op, g = f[0], f[-1]
        if op == "create":
            if g in created:
                return False
            created.add(g)
        elif op not in ("spawn", "join") and g not in created:
            return False
        if op in ("create", "write"):
            after |= {(c, g) for c in spawned}
        elif op == "spawn":
            spawned.add(g)
        elif op == "join":
            joined.add(g)
        elif op == "access":
            acted.add(f[1])
        elif op == "lend":
            if f[1] not in spawned - joined - acted or (f[1], g) in after:
                return False
            lent.add((f[1], g))
        elif op == "giveBack" and (f[1] not in joined or (f[1], g) not in lent):
            return False
    return True


def phases(facts):
    last = max([f[1] for f in facts if f[0] == "create"], default=0)
    current, given, moves, shares = {}, {}, [], []

    def fresh(g):
        nonlocal last
        moves.append(("destroy", 0, current[g][0]))
        last += 1
        current[g] = [last, False, False]
        shares.append((last, 0))

    for f in facts:
        op, g = f[0], f[-1]
        if op == "create":
            current[g] = [g, False, False]
            shares.append((g, 0))
        elif op in ("spawn", "join"):
            moves.append((op, g))
        elif op == "write":
            if current[g][2]:
                fresh(g)
            current[g][1] = True
            moves.append(("access", 0, current[g][0], True))
        elif op == "lend":
            if current[g][1]:
                fresh(g)
            current[g][2] = True
            given[f[1], g] = current[g][0]
            shares.append((current[g][0], f[1]))
            moves.append(("access", 0, current[g][0], False))
        elif op == "giveBack":
            moves.append(("access", 0, current[g][0], False))
        elif op == "access":
            moves.append(("access", f[1], given.get((f[1], g), current[g][0]), False))
        else:
            moves.append(("destroy", f[1], current[g][0]))
    return moves, shares


# -------------------------------------------------------------------- encoding


def ctor(name, *args):
    return {"ctor": name, "args": list(args)} if args else name


def seq(items):
    out = "nil"
    for item in reversed(items):
        out = ctor("cons", item, out)
    return out


def option(value, encode):
    return "none" if value is None else ctor("some", encode(value))


def ty(t):
    return ctor(*t) if isinstance(t, tuple) else t


def value(v):
    return ctor("lit", ty(v[1])) if v[0] == "lit" else ctor("var", v[1])


def param(p):
    return "loan" if p == "loan" else ctor("scalar", ty(p[1]))


def worker(w):
    params, body, result, returned = w
    return ctor("mk", seq([ctor("mk", n, param(p)) for n, p in params]),
                seq([ctor("read", s[1], s[2]) if s[0] == "read"
                     else ctor("copy", s[1], value(s[2])) for s in body]),
                ty(result), option(returned, value))


def code(stmts):
    if not stmts:
        return "done"
    s, rest = stmts[0], stmts[1:]
    op = s[0]
    if op in ("ret", "raise", "raiseNew"):
        assert not rest, "a statement after the end of a block has no Lean form"
        return (ctor("ret", option(s[1], value)) if op == "ret"
                else ctor("raise", s[1]) if op == "raise" else op)
    after = code(rest)
    args = [seq([ctor(*a) for a in part]) for part in s if op.startswith("spawn")
            and isinstance(part, list) and part is s[4 if op == "spawn" else 5]][:1]
    if op == "copy":
        return ctor(op, s[1], value(s[2]), after)
    if op == "write":
        return ctor(op, s[1], s[2], value(s[3]), after)
    if op == "allocMatch":
        return ctor(op, s[1], s[2], code(s[3]), code(s[4]), after)
    if op == "spawn":
        return ctor(op, s[1], s[2], s[3], *args, after)
    if op == "spawnMatch":
        return ctor(op, *s[1:5], *args, code(s[6]), code(s[7]), after)
    if op == "join":
        return ctor(op, s[1] if s[1] == "discard" else ctor(*s[1]), s[2], after)
    if op == "scope":
        return ctor(op, s[1], code(s[2]), after)
    return ctor(op, *s[1:], after)


def outcome(low):
    return option(low, lambda l: ctor("mk", l[0], seq([
        ctor("mk", seq([ctor(*c) for c in choices]), seq([ctor(*f) for f in facts]), s, w)
        for choices, facts, s, w in l[1]])))


# -------------------------------------------------------------------- programs

READER = ([(0, "loan")], [("read", 1, 0)], I32, ("var", 1))
TWICE = ([(0, "loan"), (1, ("scalar", I32))],
         [("read", 2, 0), ("copy", 3, ("var", 1)), ("read", 0, 0)], I32, ("var", 0))
SILENT = ([(0, "loan")], [], UNIT, None)
ANSWER = ([], [], I32, ONE)
FLAG = ([(0, ("scalar", BOOL)), (1, "loan")], [], BOOL, ("var", 0))
BYTE = ([(0, ("scalar", U8))], [("copy", 0, ("lit", U8))], U8, ("var", 0))
WORKERS = [READER, TWICE, SILENT, ANSWER, FLAG, BYTE]
END = ("ret", ONE)
X, S, H, G, Y, E = 0, 1, 2, 3, 4, 9


def reading(h, x, share, body, scope=S, on_error=()):
    return ("spawnMatch", h, E, scope, 0, [("loan", x, share)], list(body), list(on_error))


def take(y, h):
    return ("join", ("take", y), h)


def hold(y, h):
    return ("join", ("hold", y), h)


def in_scope(body, workers=None):
    return (workers or [READER], I32, [("alloc", X), ("scope", S, list(body)), ("drop", X), END])


def short_programs():
    inner = [("read", 20, X), ("write", 21, X, ONE), ("drop", X), take(22, H), hold(23, H),
             ("unwrap", 24, 23), reading(G, X, 512, [take(25, G)])]
    for size in range(4):
        for stmts in itertools.product(inner, repeat=size):
            yield "body", in_scope([reading(H, X, 512, stmts)])
    outer = [("read", 20, X), ("write", 21, X, ("var", 20)), ("drop", X), ("drop", Y),
             ("allocMatch", Y, E, [("drop", Y)], []), ("alloc", Y)]
    for size in range(4):
        for stmts in itertools.product(outer, repeat=size):
            yield "owner", ([], I32, [("alloc", X), *stmts, ("drop", X), END])


class Maker:
    """Random programs that keep every rule on the paths it tracks."""

    def __init__(self, rng):
        self.rng, self.next = rng, 0
        self.workers = rng.sample(WORKERS, 2)

    def name(self):
        self.next += 1
        return self.next

    def scalars(self, env, t):
        return [n for n, k in env.items() if k == ("scalar", t)]

    def block(self, env, buffers, scope, budget):
        """Statements that return what they take. `buffers` are free to use."""
        out, env, rng = [], dict(env), self.rng
        for _ in range(rng.randrange(1, 4)):
            pick = rng.randrange(8)
            if pick == 0 and buffers:
                y = self.name()
                out.append(("read", y, rng.choice(buffers)))
                env[y] = ("scalar", I32)
            elif pick == 1 and buffers:
                known = self.scalars(env, I32)
                v = ("var", rng.choice(known)) if known and rng.random() < 0.5 else ONE
                y = self.name()
                out.append(("write", y, rng.choice(buffers), v))
                env[y] = ("scalar", UNIT)
            elif pick == 2:
                t, y = rng.choice([I32, BOOL, U8]), self.name()
                known = self.scalars(env, t)
                v = ("var", rng.choice(known)) if known and rng.random() < 0.5 else ("lit", t)
                out.append(("copy", y, v))
                env[y] = ("scalar", t)
            elif pick == 3 and budget > 0:
                budget -= 1
                x, e = self.name(), self.name()
                inner = self.block(env, [*buffers, x], scope, 0)
                out.append(("allocMatch", x, e, [*inner, ("drop", x)],
                            self.block(env, buffers, scope, 0) if rng.random() < 0.3 else []))
            elif pick in (4, 5, 6) and budget > 0 and scope is not None:
                budget -= 1
                out += self.reader(env, buffers, scope, budget)
            elif pick == 7 and budget > 0:
                budget -= 1
                s = self.name()
                out.append(("scope", s, self.block(env, buffers, s, budget)))
        return out

    def reader(self, env, buffers, scope, budget, share=FULL, lent=None):
        rng = self.rng
        lends = [any(k == "loan" for _, k in w[0]) for w in self.workers]
        choices = [i for i, lend in enumerate(lends) if buffers or lent is not None or not lend]
        if not choices:
            return []
        index, args, pre = rng.choice(choices), [], []
        x = lent if lent is not None else rng.choice(buffers) if buffers else None
        part = rng.choice([1, share // 2, share]) if lends[index] else 0
        for kind in [k for _, k in self.workers[index][0]]:
            if kind == "loan":
                args.append(("loan", x, part))
            else:
                y = self.name()
                pre.append(("copy", y, ("lit", kind[1])))
                args.append(("copy", y))
        h, e = self.name(), self.name()
        body = []
        rest = [b for b in buffers if b != x or not lends[index]]
        if lends[index] and rng.random() < 0.6:
            body.append(("read", self.name(), x))
        if lends[index] and part < share and rng.random() < 0.5 and budget > 0:
            body += self.reader(env, [], scope, 0, share - part, x)
        elif rng.random() < 0.3 and rest:
            body.append(("write", self.name(), rng.choice(rest), ONE))
        y = self.name()
        if self.workers[index][2] == UNIT and rng.random() < 0.6:
            body.append(("join", "discard", h))
        elif rng.random() < 0.4:
            body += [hold(y, h), ("unwrap", self.name(), y)]
        else:
            body.append(take(y, h))
        return [*pre, ("spawnMatch", h, e, scope, index, args, body, [])]

    def program(self):
        rng, x = self.rng, self.name()
        result = rng.choice([I32, I32, UNIT])
        body = [("alloc", x)]
        s = self.name()
        body.append(("scope", s, self.block({}, [x], s, 2)))
        body += self.block({}, [x], None, 1)
        body.append(("drop", x))
        body.append(("ret", None if result == UNIT else ONE) if rng.random() < 0.8
                    else ("raiseNew",))
        return self.workers, result, body


def edits(stmts):
    """Every program one statement away."""
    for i, s in enumerate(stmts):
        rest = stmts[i + 1:]
        if s[0] not in ("ret", "raise", "raiseNew"):
            yield stmts[:i] + rest
            yield stmts[:i] + [s, s] + rest
            if rest and rest[0][0] not in ("ret", "raise", "raiseNew"):
                yield stmts[:i] + [rest[0], s] + rest[1:]
        at = {"allocMatch": (3, 4), "spawnMatch": (6, 7), "scope": (2,)}.get(s[0], ())
        for k in at:
            for inner in edits(s[k]):
                yield stmts[:i] + [(*s[:k], inner, *s[k + 1:])] + rest
        if s[0] == "spawnMatch":
            for k, a in enumerate(s[5]):
                if a[0] == "loan":
                    for share in (0, FULL, FULL + 1):
                        args = [*s[5][:k], ("loan", a[1], share), *s[5][k + 1:]]
                        yield stmts[:i] + [(*s[:5], args, *s[6:])] + rest


def named():
    leaf = [take(5, H)]
    two = lambda a, b: reading(H, X, a, [reading(G, X, b, [take(6, G)]), take(5, H)])
    yield in_scope([reading(H, X, 1, leaf)])
    # The four counterexamples of `acceptance_is_stricter`.
    yield in_scope([reading(H, X, 1, [reading(G, X, 1, [reading(8, X, 1, [take(7, 8)]),
                                                       take(6, G)]), take(5, H)])])
    yield in_scope([two(1024, 1)])
    yield ([READER], I32, [("alloc", X), ("allocMatch", Y, E, [
        ("scope", S, [reading(H, X, 1, [reading(G, Y, 1, [take(6, G)]), take(5, H)])]),
        ("drop", Y)], []), ("drop", X), END])
    yield in_scope([reading(H, X, 1, [hold(5, H)])])
    # Their neighbours inside the limits.
    yield in_scope([two(1023, 1)])
    yield in_scope([two(512, 512)])
    yield in_scope([reading(H, X, 1024, leaf), reading(H, X, 1024, leaf)])
    yield in_scope([reading(H, X, 0, leaf)])
    yield in_scope([reading(H, X, 1025, leaf)])
    # The shapes of case.qr and write.qr: two readers, a second generation.
    again = ("allocMatch", Y, E, [("write", 10, Y, ONE), ("scope", 11, [
        ("spawnMatch", 12, E, 11, 0, [("loan", Y, 1024)], [take(13, 12)], [])]),
        ("write", 14, Y, ONE), ("drop", Y)], [])
    yield ([READER], I32, [("alloc", X), ("write", 15, X, ONE), ("scope", S, [two(512, 512)]),
                           ("write", 16, X, ONE), ("read", 17, X), ("drop", X), again,
                           ("ret", ("var", 17))])
    # A stale name while its successor is live.
    yield ([READER], I32, [("alloc", X), ("drop", X), ("alloc", Y), ("read", 5, X),
                           ("drop", Y), END])
    yield ([READER], I32, [("alloc", X), ("drop", X), ("alloc", Y), ("scope", S, [
        reading(H, X, 1, leaf)]), ("drop", Y), END])
    # A reader that reads nothing: only its loan forbids the root's operation.
    yield in_scope([reading(H, X, 1, [("write", 6, X, ONE), take(5, H)])], [SILENT])
    yield in_scope([reading(H, X, 1, [take(5, H), ("write", 6, X, ONE)])], [SILENT])
    yield in_scope([reading(H, X, 1, [("drop", X), take(5, H)])], [SILENT])
    # Names: a duplicate in one block, a shadow in an inner one, arm binders.
    yield in_scope([("copy", 5, ONE), ("copy", 5, ONE)])
    yield in_scope([("copy", S, ONE)])
    yield in_scope([("copy", X, ONE), ("copy", 5, ("var", X))])
    yield in_scope([("copy", X, ONE), ("read", 5, X)])
    yield in_scope([reading(H, X, 1, [("copy", H, ONE)])])
    yield in_scope([reading(X, X, 1, [take(5, X)])])
    yield ([], I32, [("alloc", X), ("alloc", X), ("drop", X), END])
    yield ([], I32, [("alloc", X), ("copy", S, ONE), ("scope", S, [("drop", X)]),
                     ("ret", ("var", S))])
    # Scopes: nested, the outer one named from the inner, none at all.
    yield in_scope([reading(H, X, 1, [("scope", 7, leaf)])])
    yield in_scope([("scope", 7, [reading(H, X, 1, leaf, 7)])])
    yield in_scope([("scope", 7, [reading(H, X, 1, leaf)])])
    yield in_scope([("scope", S, [reading(H, X, 1, leaf)])])
    yield ([READER], I32, [("alloc", X), reading(H, X, 1, leaf), ("drop", X), END])
    yield ([READER], I32, [("alloc", X), ("scope", S, [("drop", X), END])])
    yield ([READER], I32, [("alloc", X), ("scope", S, [("drop", X), END]), END])
    # Ways out: `?`, a bound error, a declared one, with and without a leak.
    yield ([ANSWER], I32, [("scope", S, [("spawn", H, S, 0, []), take(5, H)]), ("alloc", X),
                           ("drop", X), END])
    yield ([ANSWER], I32, [("alloc", X), ("scope", S, [("spawn", H, S, 0, []), take(5, H)]),
                           ("drop", X), END])
    yield ([], I32, [("allocMatch", X, E, [("drop", X), END], [("raise", E)])])
    yield ([], I32, [("allocMatch", X, E, [("drop", X), END], [("raise", E)]), END])
    yield ([], I32, [("allocMatch", X, E, [("drop", X), END], []), END])
    yield ([], I32, [("alloc", X), ("raise", X)])
    yield ([], I32, [("alloc", X), ("drop", X), ("raiseNew",)])
    yield ([], I32, [("alloc", X), ("raiseNew",)])
    yield ([], UNIT, [("alloc", X), ("drop", X), ("ret", None)])
    yield ([], UNIT, [("alloc", X), ("write", 5, X, ONE), ("drop", X), ("ret", ("var", 5))])
    yield ([], I32, [("alloc", X), ("drop", X), ("ret", None)])
    yield ([], I32, [("alloc", X), ("drop", X)])
    yield in_scope([reading(H, X, 1, [("drop", X), take(5, H), END])])
    yield in_scope([reading(H, X, 1, [take(5, H), ("drop", X), ("ret", ("var", 5))])])
    # No Buffer, so no claim; the ledger still decides.
    yield ([], I32, [END])
    yield ([ANSWER], I32, [("scope", S, [("spawn", H, S, 0, []), take(5, H)]), END])
    yield ([ANSWER], I32, [("scope", S, [("spawn", H, S, 0, [])]), END])
    # Types: capture, return, write, join of a unit worker, a Result as a scalar.
    typed = lambda t, w, args: in_scope(
        [("copy", 5, ("lit", t)), ("spawnMatch", H, E, S, 0, args, [take(6, H)], [])], [w])
    yield typed(BOOL, FLAG, [("copy", 5), ("loan", X, 1)])
    yield typed(I32, FLAG, [("copy", 5), ("loan", X, 1)])
    yield typed(BOOL, FLAG, [("loan", X, 1), ("copy", 5)])
    yield typed(BOOL, FLAG, [("copy", 5)])
    yield typed(U8, BYTE, [("copy", 5)])
    yield typed(I32, TWICE, [("loan", X, 1), ("copy", 5)])
    yield in_scope([("copy", 5, ("lit", U8)), ("write", 6, X, ("var", 5))])
    yield in_scope([reading(H, X, 1, [("join", "discard", H)])])
    yield in_scope([reading(H, X, 1, [("join", "discard", H)])], [SILENT])
    yield in_scope([reading(H, X, 1, [take(5, H), ("copy", 6, ("var", 5))])], [SILENT])
    yield in_scope([reading(H, X, 1, [hold(5, H), ("copy", 6, ("var", 5))])])
    yield in_scope([reading(H, X, 1, [hold(5, H), ("unwrap", 6, 5), ("unwrap", 7, 5)])])
    yield in_scope([reading(H, X, 1, [("copy", 5, ONE), ("unwrap", 6, 5)])])
    yield in_scope([("copy", 5, ("var", X))])
    yield in_scope([("drop", S)])
    yield in_scope([take(5, X)])
    yield in_scope([("spawnMatch", H, E, S, 3, [], [take(5, H)], [])])
    # Workers the frontend checks although nothing creates them.
    bare = [("alloc", X), ("drop", X), END]
    yield ([([(0, "loan"), (1, "loan")], [], I32, ONE)], I32, bare)
    yield ([([(0, "loan"), (0, "loan")], [], I32, ONE)], I32, bare)
    yield ([([(0, "loan")], [("copy", 1, ("var", 0))], I32, ONE)], I32, bare)
    yield ([([(0, ("scalar", I32))], [("read", 1, 0)], I32, ONE)], I32, bare)
    yield ([([(0, ("scalar", UNIT))], [], I32, ONE)], I32, bare)
    yield ([([(0, "loan")], [("read", 1, 0), ("read", 1, 0)], I32, ONE)], I32, bare)
    yield ([([(0, "loan")], [("read", 0, 0)], I32, ("var", 0))], I32, bare)
    yield ([([], [], I32, None)], I32, bare)
    yield ([([], [], UNIT, ONE)], I32, bare)
    yield ([([], [], I32, ("lit", BOOL))], I32, bare)
    yield in_scope([("spawnMatch", H, E, S, 0, [("loan", X, 1), ("loan", X, 1)],
                     [take(5, H)], [])], [([(0, "loan"), (1, "loan")], [], I32, ONE)])


def table(name, rows, per_table=40, **shape):
    parts = [rows[i:i + per_table] for i in range(0, len(rows), per_table)]
    for index, part in enumerate(parts):
        yield {
            "name": name if len(parts) == 1 else f"{name}_{index}", **shape,
            "output_kind": "ctor", "expected_count": len(part),
            "vectors": [{"id": f"{name}_{index * per_table + i}", "input": given,
                         "expected": expected} for i, (given, expected) in enumerate(part)],
        }


def main():
    rng, seen = random.Random(20261227), set()
    groups = {"body": [], "owner": [], "accepted": [], "edited": [], "named": []}

    def add(group, program):
        text = json.dumps([[worker(w) for w in program[0]], ty(program[1]), code(program[2])])
        low = lower(program)
        if text in seen or (low is not None and len(low[1]) > 12):
            return False
        seen.add(text)
        groups[group].append((program, low))
        return True

    for program in named():
        add("named", program)
    refused = 0
    for group, program in short_programs():
        refused += lower(program) is None
        if lower(program) is not None or refused % 4 == 1:
            add(group, program)
    while len(groups["accepted"]) < 48:
        program = Maker(rng).program()
        if accepted(program):
            add("accepted", program)
    pool = [p for p, _ in groups["accepted"]]
    while len(groups["edited"]) < 96:
        workers, result, body = rng.choice(pool)
        add("edited", (workers, result, rng.choice(list(edits(body)))))

    programs = {
        "lean_fn": "outcome", "call_style": "struct", "lean_input_type": "Program",
        "lean_output_type": "Option Outcome",
        "fields": [{"name": n, "lean_kind": "ctor"} for n in ("workers", "result", "body")],
    }
    tables = []
    for group in ("body", "owner", "accepted", "edited", "named"):
        rows = [({"workers": seq([worker(w) for w in p[0]]), "result": ty(p[1]),
                  "body": code(p[2])}, outcome(low)) for p, low in groups[group]]
        tables += table(group, rows, **programs)
    lists = sorted({tuple(facts) for rows in groups.values() for _, low in rows if low
                    for _, facts, _, _ in low[1] if windows(facts)}, key=lambda f: (len(f), f))
    short = [f for f in lists if len(f) <= 8]
    lists = short + rng.sample([f for f in lists if len(f) > 8], 48)
    rows = []
    for facts in lists:
        moves, shares = phases(facts)
        rows.append(({"facts": seq([ctor(*f) for f in facts])},
                     ctor("mk", seq([ctor(*m) for m in moves]),
                          seq([ctor("mk", *s) for s in shares]))))
    tables += table("phases", rows, lean_fn="phased", call_style="struct",
                    lean_input_type="Trace", lean_output_type="LivenessPhases.Program",
                    fields=[{"name": "facts", "lean_kind": "ctor"}])
    print('{\n  "schema_version": 1,\n  "module": "source_liveness_trace",\n'
          '  "lean_module": "QCore.SourceLivenessTrace",\n'
          '  "lean_audit": "AuditSourceLivenessTrace.lean",\n  "tables": [')
    for index, one in enumerate(tables):
        head = json.dumps({k: v for k, v in one.items() if k != "vectors"})
        print(f'    {head[:-1]}, "vectors": [')
        print(",\n".join("      " + json.dumps(row) for row in one["vectors"]))
        print("    ]}" + ("," if index + 1 < len(tables) else ""))
    print("  ]\n}")
    for group, rows in groups.items():
        lows = [low for _, low in rows]
        print(group, len(rows), "refused by the frontend", sum(l is None for l in lows),
              "accepted", sum(l is not None and all(s and w for _, _, s, w in l[1])
                              for l in lows), file=sys.stderr)
    print("phases", len(lists), file=sys.stderr)


if __name__ == "__main__":
    main()
