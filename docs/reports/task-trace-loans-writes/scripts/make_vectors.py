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

"""Generate crates/qcore-core/tests/vectors/source_task_sharing.vectors.json.

Card TASK-TRACE-LOANS-WRITES. The rows are programs of the fragment
`QCore.SourceTaskFailures.Program` that write a Buffer or lend it, with a
`Script`; `expected` is this script's own transcription of `lower`. Neither side
trusts it: `proof/QCore/Vectors/SourceTaskSharingVectors.lean` decides every row
against the Lean `lowerCase`, and `compiler/tests/source_task_failure_vectors.rs`
renders every row to source text and compares the compiler's acceptance and
scripted reference run. The programs without writes and loans stay in
`source_task_failure.vectors.json`.

Tables: `writes_*` the operand and the position of a write; `borrowers_*` every
borrowing worker under `?` and under `match`, each accepted one with every
script of its decisions; `shares_*` the share arithmetic and what the creator
may do under a loan; `random_*` random accepted programs with random scripts;
`defective_*` one edit away from one of those; `named` hand-picked boundaries.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import json
import random
import sys

LIMIT = 2147483648
FINISHES = ["keep", "release", "yield", "raise", "surrender"]
REPLIES = {"done": "release", "value": "yield", "raise": "raise"}
ALLOC, SPAWN, WORKER, RECOVERY = 1, 2, 3, 4
WHOLE, MAX_READERS = 1024, 2


# -- the transcription of `accepts`, `run` and `lower` ----------------------

def finish(worker, refused):
    end = worker[4 if refused else 3] if attempts(worker) else worker[2]
    return REPLIES[end] if borrows(worker) else end


def attempts(worker):
    return worker[0] in ("attempt", "readerAttempt")


def borrows(worker):
    return worker[0] in ("reader", "readerAttempt")


def finishes(worker):
    return {finish(worker, False), finish(worker, True)}


def well_formed(worker):
    ends = finishes(worker)
    return (len(ends & {"keep", "release", "yield"}) <= 1 and not {"raise", "surrender"} <= ends
            and (not attempts(worker) or worker[2] < LIMIT))


def tracked(worker):
    return bool(finishes(worker) & {"keep", "surrender"})


def may_return(worker):
    return not tracked(worker) or bool(finishes(worker) & {"keep", "release", "yield"})


def may_raise(worker):
    return not tracked(worker) or bool(finishes(worker) & {"raise", "surrender"})


def result(end, g, v):
    return {"keep": ("buffer", g, v), "release": ("unit",), "yield": ("int", v),
            "raise": ("fault", WORKER), "surrender": ("held", RECOVERY, g, v)}[end]


def returned(worker, g, v):
    ends = finishes(worker)
    return result("keep" if "keep" in ends else "yield" if "yield" in ends else "release", g, v)


def raised(worker, g, v):
    return result("surrender" if "surrender" in finishes(worker) else "raise", g, v)


def settled(env):
    return not any(b[0] in ("buffer", "handle", "held") for b in env.values())


def shares(env, g):
    return [b[5] for b in env.values() if b[0] == "handle" and borrows(b[2]) and b[3] == g]


def lendable(env, g, share):
    out = shares(env, g)
    if any(b[0] == "handle" and borrows(b[2]) and b[3] != g for b in env.values()):
        return False
    return share > 0 and len(out) < MAX_READERS and sum(out) + share <= WHOLE


def operand(env, value):
    if value[0] == "lit":
        return value[1] if value[1] < LIMIT else None
    held = env.get(value[1], ("unbound",))
    return held[1] if held[0] == "int" else None


def end_value(env, ret):
    if ret[0] == "lit":
        return ["i32", ret[1]] if ret[1] < LIMIT else None
    held = env.get(ret[1], ("unbound",))
    if ret[0] == "var":
        return ["i32", held[1]] if held[0] == "int" else None
    return ["error", held[1]] if held[0] == "fault" else None


def step(code, env):
    """The name a statement uses, if it holds what the statement needs."""
    uses = {"read": (2, "buffer"), "drop": (1, "buffer"), "take": (2, "held"),
            "spawn": (3, "buffer"), "share": (3, "buffer"), "write": (2, "buffer"),
            "join": (2, "handle"), "collect": (2, "handle")}
    at, kind = uses[code[0]]
    held = env.get(code[at], ("unbound",))
    return held if held[0] == kind else None


def accepts(workers, env, g, code):
    op = code[0]
    if op == "ret":
        return settled(env) and end_value(env, code[1]) is not None
    if op == "alloc":
        _, x, v, e, failed, rest = code
        return (x not in env and e not in env and v < LIMIT
                and accepts(workers, {**env, e: ("fault", ALLOC)}, g, failed)
                and accepts(workers, {**env, x: ("buffer", g, v)}, g + 1, rest))
    held = step(code, env)
    if held is None:
        return False
    if op == "drop":
        return not shares(env, held[1]) and accepts(
            workers, {**env, code[1]: ("spent",)}, g, code[2])
    y = code[1]
    if y in env:
        return False
    if op == "read":
        return accepts(workers, {**env, y: ("int", held[2])}, g, code[3])
    if op == "write":
        value = operand(env, code[3])
        return (value is not None and not shares(env, held[1])
                and accepts(workers, {**env, code[2]: ("buffer", held[1], value), y: ("unit",)},
                            g, code[4]))
    if op == "share":
        _, h, w, x, share, e, failed, rest = code
        return (w < len(workers) and e not in env and borrows(workers[w])
                and lendable(env, held[1], share)
                and accepts(workers, {**env, e: ("fault", SPAWN)}, g, failed)
                and accepts(workers, {**env, h: ("handle", None, workers[w]) + held[1:] + (share,)},
                            g, rest))
    spent = {**env, code[3 if op == "spawn" else 2]: ("spent",)}
    if op == "take":
        return accepts(workers, {**spent, y: ("buffer",) + held[2:]}, g, code[3])
    if op == "spawn":
        _, h, w, x, e, failed, rest = code
        return (w < len(workers) and e not in env and not borrows(workers[w])
                and not shares(env, held[1])
                and accepts(workers, {**env, e: ("fault", SPAWN)}, g, failed)
                and accepts(workers, {**spent, h: ("handle", None, workers[w]) + held[1:] + (0,)},
                            g, rest))
    _, _, worker, b, v, _ = held
    good = {**spent, y: returned(worker, b, v)}
    if op == "join":
        return ("surrender" not in finishes(worker)
                and ("raise" not in finishes(worker) or settled({**spent, y: ("fault", WORKER)}))
                and accepts(workers, good, g, code[3]))
    e = code[3]
    return (e not in env and may_return(worker) and may_raise(worker)
            and accepts(workers, {**spent, e: raised(worker, b, v)}, g, code[4])
            and accepts(workers, good, g, code[5]))


def run(workers, code, script):
    """The trace of an accepted program, and whether every decision was used."""
    allocations, creations, refused_in = list(script[0]), list(script[1]), set(script[2])
    env, g, child, trace = {}, 1, 1, []
    while code[0] != "ret":
        op = code[0]
        if op == "alloc":
            _, x, v, e, failed, rest = code
            if allocations.pop(0) if allocations else True:
                env[x] = ("buffer", g, v)
                trace.append(["allocated", 0, g, v])
                g, code = g + 1, rest
            else:
                env[e] = ("fault", ALLOC)
                trace.append(["allocationFailed", 0])
                code = failed
            continue
        held = step(code, env)
        if op == "drop":
            env[code[1]] = ("spent",)
            trace.append(["dropped", 0, held[1]])
            code = code[2]
        elif op == "read":
            env[code[1]] = ("int", held[2])
            trace.append(["read", 0, held[1], held[2]])
            code = code[3]
        elif op == "take":
            env[code[2]] = ("spent",)
            env[code[1]] = ("buffer",) + held[2:]
            code = code[3]
        elif op == "write":
            value = operand(env, code[3])
            env[code[2]] = ("buffer", held[1], value)
            env[code[1]] = ("unit",)
            trace.append(["written", 0, held[1], value])
            code = code[4]
        elif op in ("spawn", "share"):
            h, w, x = code[1:4]
            share = code[4] if op == "share" else 0
            e, failed, rest = code[-3:]
            if creations.pop(0) if creations else True:
                trace.append(["spawned", child, w])
                if op == "share":
                    trace.append(["loaned", child, held[1]])
                else:
                    env[x] = ("spent",)
                env[h] = ("handle", child, workers[w]) + held[1:] + (share,)
                child, code = child + 1, rest
            else:
                env[e] = ("fault", SPAWN)
                trace.append(["creationFailed", w])
                code = failed
        else:
            _, c, worker, b, v, _ = held
            no = attempts(worker) and c in refused_in
            if no:
                refused_in.discard(c)
            env[code[2]] = ("spent",)
            trace += [["read", c, b, v]] * worker[1]
            if no:
                trace.append(["allocationFailed", c])
            elif attempts(worker):
                own = c * 2 ** 32 + 1
                trace += [["allocated", c, own, worker[2]], ["dropped", c, own]]
            end = finish(worker, no)
            if end == "yield":
                trace.append(["read", c, b, v])
            if end in ("release", "yield", "raise") and not borrows(worker):
                trace.append(["dropped", c, b])
            outcome = {"keep": ["buffer", b], "release": "unit", "yield": ["i32", v],
                       "raise": ["error", WORKER], "surrender": ["errorWithBuffer", RECOVERY, b]}
            trace += [["completed", c, outcome[end]], ["joined", c]]
            if borrows(worker):
                trace.append(["returned", c, b])
            fails = end in ("raise", "surrender")
            if op == "join" and fails:
                trace.append(["completed", 0, ["error", WORKER]])
                return trace, not (allocations or creations or refused_in)
            env[code[3] if fails else code[1]] = result(end, b, v)
            code = code[3] if op == "join" else code[4] if fails else code[5]
    trace.append(["completed", 0, end_value(env, code[1])])
    return trace, not (allocations or creations or refused_in)


def accepted(workers, body):
    return all(map(well_formed, workers)) and accepts(workers, {}, 1, body)


def lower(workers, body, script):
    if not accepted(workers, body):
        return "refused"
    trace, used = run(workers, body, script)
    return ("trace", trace) if used else "unused"


# -- rows -------------------------------------------------------------------

def ctor(value):
    if isinstance(value, (list, tuple)):
        return {"ctor": value[0], "args": [ctor(v) for v in value[1:]]}
    return value


def cons(items):
    out = "nil"
    for item in reversed(items):
        out = {"ctor": "cons", "args": [ctor(item), out]}
    return out


def row(ident, workers, body, script=((), (), ())):
    decision = lower(workers, body, script)
    allocations, creations, refused_in = script
    flags = [cons(["true" if b else "false" for b in bits]) for bits in (allocations, creations)]
    return {
        "id": ident,
        "input": {
            "workers": cons(workers),
            "body": ctor(body),
            "script": {"ctor": "mk", "args": flags + [cons(sorted(refused_in))]},
        },
        "expected": decision if isinstance(decision, str)
        else {"ctor": "trace", "args": [cons(decision[1])]},
    }


# -- programs ---------------------------------------------------------------

def lit(n):
    return ("ret", ("lit", n))


def reraise(e):
    return ("ret", ("raise", e))


def settle(binding, name, fresh, end):
    """Release what one bound name still owes, then `end`."""
    if binding[0] == "buffer":
        return ("drop", name, end)
    if binding[0] == "held":
        return ("take", fresh, name, ("drop", fresh, end))
    return end


def borrower_program(worker, how, before=None):
    """The creator keeps the Buffer, so every arm releases it."""
    good = settle(returned(worker, 1, 42), 2, 7, ("drop", 0, lit(1)))
    if how == "join":
        collected = ("join", 2, 1, good)
    else:
        collected = ("collect", 2, 1, 3, ("drop", 0, reraise(3)), good)
    return [worker], ("alloc", 0, 42, 9, reraise(9),
                      ("share", 1, 0, 0, 512, 8, ("drop", 0, reraise(8)), collected))


def borrower_rows():
    shapes = [("reader", n, r) for n in (0, 2) for r in REPLIES] + \
        [("readerAttempt", 0, 7, a, b) for a in REPLIES for b in REPLIES]
    for worker in shapes:
        for how in ("join", "collect"):
            workers, body = borrower_program(worker, how)
            scripts = [((), (), ())]
            if accepted(workers, body):
                scripts += [((), (), (1,)), ((), (False,), ())]
            for script in scripts:
                yield workers, body, script


NO = ((), (), ())


def write_rows():
    """`read`, `write` and `drop` around one write, by operand and position."""
    def program(value, x=0, y=4, end=lit(1), tail=None):
        return ("alloc", 0, 5, 9, reraise(9), ("read", 3, 0, (
            "write", y, x, value, tail or ("read", 5, 0, ("drop", 0, end)))))

    for value in [("lit", 0), ("lit", 77), ("lit", LIMIT - 1), ("lit", LIMIT), ("var", 3),
                  ("var", 0), ("var", 4), ("var", 6)]:
        yield [], program(value), NO
    for end in (("ret", ("var", 5)), ("ret", ("var", 3)), ("ret", ("var", 4))):
        yield [], program(("lit", 77), end=end), NO
    yield [], program(("lit", 77), x=3), NO
    yield [], program(("lit", 77), x=6), NO
    yield [], program(("lit", 77), y=3), NO
    yield [], program(("lit", 77), y=0), NO
    twice = ("write", 6, 0, ("lit", 77), ("read", 5, 0, ("drop", 0, ("ret", ("var", 5)))))
    yield [], program(("lit", 77), tail=twice), NO
    yield [], program(("lit", 78), tail=twice), NO
    yield [], program(("lit", 77), tail=("drop", 0, ("write", 6, 0, ("lit", 1), lit(1)))), NO
    yield [], program(("lit", 77), tail=("write", 6, 0, ("var", 4), ("drop", 0, lit(1)))), NO
    # The written value follows the Buffer into a child and back.
    for worker in (("leaf", 1, "keep"), ("leaf", 1, "yield"), ("attempt", 1, 7, "yield", "surrender")):
        good = ("drop", 7, lit(1)) if worker[-1] == "keep" else ("ret", ("var", 7))
        body = ("alloc", 0, 5, 9, reraise(9), ("write", 4, 0, ("lit", 77), (
            "spawn", 1, 0, 0, 8, ("write", 5, 0, ("lit", 78), ("read", 6, 0, ("drop", 0, reraise(8)))),
            ("collect", 7, 1, 3, ("take", 10, 3, ("write", 11, 10, ("lit", 79), (
                "read", 12, 10, ("drop", 10, ("ret", ("var", 12)))))), good)
            if worker[0] == "attempt" else
            ("join", 7, 1, ("write", 10, 7, ("lit", 79), ("read", 11, 7, ("drop", 7, ("ret", ("var", 11)))))
             if worker[-1] == "keep" else good))))
        for script in (NO, ((), (False,), ()), ((), (), (1,))):
            yield [worker], body, script


def share_rows():
    workers = [("reader", 1, "done"), ("leaf", 0, "release")]
    released = ("drop", 0, lit(1))

    def one(share, during=lambda rest: rest, worker=0, after=released):
        return ("alloc", 0, 42, 9, reraise(9), (
            "share", 1, worker, 0, share, 8, ("drop", 0, reraise(8)),
            during(("join", 2, 1, after))))

    def pair(first, second, rest):
        """Two borrowers at once; `rest` starts with both handles open."""
        return one(first, lambda _: (
            "share", 3, 0, 0, second, 7, ("join", 10, 1, ("drop", 0, reraise(7))), rest))

    both = ("join", 2, 1, ("join", 4, 3, released))
    for share in (0, 1, 512, 1023, 1024, 1025):
        yield workers, one(share), NO
    for first, second in ((512, 512), (1, 1023), (1023, 1), (512, 513), (1024, 1), (1, 1024),
                          (0, 1), (1, 0), (1, 1)):
        yield workers, pair(first, second, both), NO
    yield workers, pair(512, 512, both), ((), (True, False), ())
    yield workers, pair(1, 1, ("join", 4, 3, ("join", 2, 1, released))), NO
    third = ("share", 5, 0, 0, 1, 6, ("join", 11, 1, ("join", 12, 3, ("drop", 0, reraise(6)))),
             ("join", 13, 5, both))
    yield workers, pair(1, 1, third), NO
    # A joined borrower's share is free again.
    again = ("join", 2, 1, ("share", 5, 0, 0, 512, 6, ("join", 11, 3, ("drop", 0, reraise(6))),
                            ("join", 13, 5, ("join", 4, 3, released))))
    yield workers, pair(512, 512, again), NO
    write = ("write", 20, 0, ("lit", 7))
    under = {
        "read": lambda rest: ("read", 20, 0, rest),
        "write": lambda rest: write + (rest,),
        "drop": lambda rest: ("drop", 0, rest),
        "move": lambda rest: ("spawn", 20, 1, 0, 21, ("join", 22, 1, ("drop", 0, reraise(21))),
                              ("join", 23, 20, rest)),
        "other": lambda rest: ("alloc", 24, 6, 25, ("join", 26, 1, ("drop", 0, reraise(25))),
                               ("write", 27, 24, ("lit", 9), ("drop", 24, rest))),
    }
    for op in under.values():
        yield workers, one(512, op), NO
        yield workers, one(512, after=op(released)), NO
        # Between the joins of two borrowers one loan is still out.
        yield workers, pair(512, 512, ("join", 2, 1, op(("join", 4, 3, released)))), NO
    # Two Buffers: both lent at once, and one after the other.
    for rest in (
            ("share", 3, 0, 10, 1, 7, ("join", 4, 1, ("drop", 0, ("drop", 10, reraise(7)))),
             ("join", 5, 1, ("join", 6, 3, ("drop", 0, ("drop", 10, lit(1)))))),
            ("join", 5, 1, ("share", 3, 0, 10, 1, 7, ("drop", 0, ("drop", 10, reraise(7))),
                            ("join", 6, 3, ("drop", 0, ("drop", 10, lit(1))))))):
        yield workers, ("alloc", 0, 42, 9, reraise(9), (
            "alloc", 10, 43, 11, ("drop", 0, reraise(11)), (
                "share", 1, 0, 0, 1, 8, ("drop", 0, ("drop", 10, reraise(8))), rest))), NO
    # An owning worker given a loan, and a borrower given the Buffer.
    yield workers, one(512, worker=1), NO
    yield workers, ("alloc", 0, 42, 9, reraise(9), (
        "spawn", 1, 0, 0, 8, ("drop", 0, reraise(8)), ("join", 2, 1, lit(1)))), NO
    # Not joined at the end, and the Buffer not released.
    yield workers, one(512, lambda _: released), NO
    yield workers, one(512, lambda _: lit(1)), NO
    yield workers, one(512, after=lit(1)), NO


class Builder:
    """A random accepted program: every arm settles what it still owns."""

    def __init__(self, rng):
        self.rng, self.name = rng, 0
        owners = [("leaf", rng.randrange(2), f) for f in FINISHES[:4]] + \
            [("attempt", rng.randrange(2), rng.randrange(90), a, b)
             for a in FINISHES for b in FINISHES]
        owners = [w for w in owners if well_formed(w) and
                  (may_return(w) if "surrender" in finishes(w) else True)]
        borrowers = [("reader", rng.randrange(2), r) for r in REPLIES] + \
            [("readerAttempt", rng.randrange(2), rng.randrange(90), a, b)
             for a in REPLIES for b in REPLIES]
        borrowers = [w for w in borrowers if well_formed(w)]
        self.workers = [rng.choice(borrowers) for _ in range(rng.randrange(1, 3))] + \
            [rng.choice(owners)]

    def fresh(self):
        self.name += 1
        return self.name - 1

    def end(self, env):
        ints = [n for n, b in env.items() if b[0] == "int"]
        faults = [n for n, b in env.items() if b[0] == "fault"]
        kinds = ["lit"] + ["var"] * (2 * bool(ints)) + ["raise"] * (2 * bool(faults))
        kind = self.rng.choice(kinds)
        return ("ret", (kind, self.rng.randrange(90) if kind == "lit" else
                        self.rng.choice(ints if kind == "var" else faults)))

    def collect(self, env, h, budget):
        _, _, worker, g, _, _ = env[h]
        env = {**env, h: ("spent",)}
        y = self.fresh()
        good = {**env, y: returned(worker, g, 0)}
        fallible = finishes(worker) & {"raise", "surrender"}
        if not fallible or (fallible == {"raise"} and settled(env) and self.rng.random() < 0.5):
            return ("join", y, h, self.body(good, budget))
        e = self.fresh()
        bad = {**env, e: raised(worker, g, 0)}
        return ("collect", y, h, e, self.body(bad, 0), self.body(good, budget))

    def body(self, env, budget):
        rng = self.rng
        buffers = [n for n, b in env.items() if b[0] == "buffer"]
        free = [n for n in buffers if not shares(env, env[n][1])]
        handles = [n for n, b in env.items() if b[0] == "handle"]
        held = [n for n, b in env.items() if b[0] == "held"]
        lent = [n for n in buffers if lendable(env, env[n][1], 1)]
        if held:
            y = self.fresh()
            return ("take", y, held[0], self.body(
                {**env, held[0]: ("spent",), y: ("buffer",) + env[held[0]][2:]}, budget))
        if budget <= 0:
            if handles:
                return self.collect(env, rng.choice(handles), 0)
            if buffers:
                x = rng.choice(buffers)
                return ("drop", x, self.body({**env, x: ("spent",)}, 0))
            return self.end(env)
        few = len(handles) < 3
        move = rng.choice(["alloc"] * (2 if not buffers else 1) + ["share"] * (5 * bool(lent) * few) +
                          ["spawn"] * (bool(free) * few) + ["write"] * (3 * bool(free)) +
                          ["read"] * bool(buffers) + ["join"] * (2 * bool(handles)))
        if move == "join":
            return self.collect(env, rng.choice(handles), budget - 1)
        if move == "alloc":
            x, e = self.fresh(), self.fresh()
            # The name is as good as the generation while nothing runs.
            return ("alloc", x, rng.randrange(90), e, self.body({**env, e: ("fault",)}, 0),
                    self.body({**env, x: ("buffer", x, 0)}, budget - 1))
        x = rng.choice({"share": lent, "read": buffers}.get(move, free))
        if move == "read":
            y = self.fresh()
            return ("read", y, x, self.body({**env, y: ("int", 0)}, budget - 1))
        if move == "write":
            y = self.fresh()
            ints = [n for n, b in env.items() if b[0] == "int"]
            value = ("var", rng.choice(ints)) if ints and rng.random() < 0.5 else \
                ("lit", rng.randrange(90))
            return ("write", y, x, value, self.body({**env, y: ("unit",)}, budget - 1))
        h, e = self.fresh(), self.fresh()
        w = rng.choice([i for i, w in enumerate(self.workers) if borrows(w) == (move == "share")])
        g = env[x][1]
        failed = self.body({**env, e: ("fault",)}, 0)
        if move == "spawn":
            return ("spawn", h, w, x, e, failed, self.body(
                {**env, x: ("spent",), h: ("handle", None, self.workers[w], g, 0, 0)}, budget - 1))
        most = WHOLE - sum(shares(env, g))
        share = rng.choice([1, most, rng.randrange(1, most + 1), min(512, most)])
        return ("share", h, w, x, share, e, failed, self.body(
            {**env, h: ("handle", None, self.workers[w], g, 0, share)}, budget - 1))


def parts(code):
    """The positions of the statements inside a statement."""
    if code[0] == "ret":
        return []
    return [i for i, c in enumerate(code)
            if isinstance(c, tuple) and not (code[0] == "write" and i == 3)]


def size(code):
    return 1 + sum(size(code[i]) for i in parts(code))


def nodes(code, path=()):
    yield path
    for i in parts(code):
        yield from nodes(code[i], path + (i,))


def at(code, path):
    for i in path:
        code = code[i]
    return code


def replace(code, path, new):
    if not path:
        return new
    i = path[0]
    return code[:i] + (replace(code[i], path[1:], new),) + code[i + 1:]


def one_edit(rng, body):
    path = rng.choice(list(nodes(body)))
    node = at(body, path)
    names = [n for p in nodes(body) for n in binders(at(body, p))]
    if node[0] == "ret":
        return replace(body, path, ("ret", (rng.choice(["var", "raise"]), rng.choice(names or [0]))))
    how = rng.choice(["delete", "retarget", "swap", "share"])
    if how == "share" and node[0] == "share":
        return replace(body, path, node[:4] + (rng.choice([0, 1, 513, WHOLE, WHOLE + 1]),) + node[5:])
    if how == "delete":
        return replace(body, path, node[-1])
    if how == "swap" and node[0] in ("alloc", "spawn", "share", "collect"):
        return replace(body, path, node[:-2] + (node[-1], node[-2]))
    slot = {"read": 2, "drop": 1, "take": 2, "alloc": None, "spawn": 3, "share": 3, "write": 2, "join": 2,
            "collect": 2}[node[0]]
    if slot is None:
        return body
    return replace(body, path, node[:slot] + (rng.choice(names),) + node[slot + 1:])


def binders(node):
    return {"ret": lambda: [], "drop": lambda: [], "read": lambda: [node[1]],
            "take": lambda: [node[1]], "write": lambda: [node[1]],
            "share": lambda: [node[1], node[5]], "join": lambda: [node[1]],
            "alloc": lambda: [node[1], node[3]], "spawn": lambda: [node[1], node[4]],
            "collect": lambda: [node[1], node[3]]}[node[0]]()


def random_script(rng, workers, body):
    """Decisions the run does ask for, and now and then one it does not."""
    allocations = [rng.random() < 0.7 for _ in range(rng.randrange(4))]
    creations = [rng.random() < 0.7 for _ in range(rng.randrange(3))]
    refused_in = {c for c in (1, 2, 3) if rng.random() < 0.4}
    script = (allocations, creations, refused_in)
    if rng.random() < 0.9:
        for _ in range(9):
            if run(workers, body, script)[1]:
                break
            part = rng.choice([p for p in script if p])
            part.pop()
    return tuple(tuple(sorted(p) if isinstance(p, set) else p) for p in script)


def main():
    rng = random.Random(1163)
    tables = []

    def table(name, rows):
        tables.append({
            "name": name, "lean_fn": "lowerCase", "call_style": "struct",
            "lean_input_type": "Case", "lean_output_type": "Decision",
            "fields": [{"name": n, "lean_kind": "ctor"} for n in ("workers", "body", "script")],
            "output_kind": "ctor", "expected_count": len(rows), "vectors": rows,
        })

    def chunked(name, cases, chunk=26):
        rows = [row(f"{name}_{i}", *case) for i, case in enumerate(cases)]
        for n, i in enumerate(range(0, len(rows), chunk)):
            table(f"{name}_{n}", rows[i:i + chunk])

    chunked("writes", list(write_rows()))
    chunked("borrowers", list(borrower_rows()))
    chunked("shares", list(share_rows()))

    bases, seen = [], set()
    while len(bases) < 78:
        builder = Builder(rng)
        body = builder.body({}, rng.randrange(4, 8))
        if "share" not in repr(body) or not 5 <= size(body) <= 34 or repr(body) in seen:
            continue
        seen.add(repr(body))
        assert accepted(builder.workers, body), (builder.workers, body)
        bases.append((builder.workers, body))
    chunked("random", [(w, b, random_script(rng, w, b)) for w, b in bases for _ in range(2)])

    defective = []
    while len(defective) < 78:
        workers, body = rng.choice(bases)
        body = one_edit(rng, body)
        if repr(body) in seen:
            continue
        seen.add(repr(body))
        script = random_script(rng, workers, body) if accepted(workers, body) else ((), (), ())
        defective.append((workers, body, script))
    chunked("defective", defective)

    readers = [("reader", 0, "value")]
    # `compiler/tests/fixtures/ct/CT03/case.qr`, its creation arms as written.
    ct03 = ("alloc", 0, 1, 9, reraise(9), ("write", 1, 0, ("lit", 42), (
        "share", 2, 0, 0, 512, 10, ("drop", 0, lit(0)), (
            "share", 3, 0, 0, 512, 11, ("join", 12, 2, ("drop", 0, ("ret", ("var", 12)))), (
                "read", 4, 0, ("join", 5, 2, ("join", 6, 3, ("write", 7, 0, ("lit", 7), (
                    "read", 8, 0, ("drop", 0, ("ret", ("var", 8))))))))))))
    # CT16's shape: the borrower raises, and the creator still has the Buffer.
    raising = [("readerAttempt", 1, 7, "value", "raise")]
    ct16 = ("alloc", 0, 42, 9, reraise(9), (
        "share", 1, 0, 0, 1024, 8, ("drop", 0, reraise(8)), (
            "collect", 2, 1, 3, ("write", 4, 0, ("lit", 7), ("drop", 0, reraise(3))),
            ("write", 5, 0, ("var", 2), ("drop", 0, ("ret", ("var", 2)))))))
    propagated = replace(ct16, (5, 7), ("join", 2, 1, ("drop", 0, ("ret", ("var", 2)))))
    named = [
        ("ct03", readers, ct03, NO),
        ("ct03_first_refused", readers, ct03, ((), (False,), ())),
        ("ct03_second_refused", readers, ct03, ((), (True, False), ())),
        ("ct03_allocation_refused", readers, ct03, ((False,), (), ())),
        ("ct03_unused_decision", readers, ct03, ((), (True, True, True), ())),
        ("borrower_returns", raising, ct16, NO),
        ("borrower_raises", raising, ct16, ((), (), (1,))),
        ("borrower_raises_past_the_buffer", raising, propagated, NO),
        ("unused_borrower_is_checked", readers + [("readerAttempt", 0, 1, "done", "value")], ct03, NO),
    ]
    table("named", [row(f"named_{name}", *case) for name, *case in named])

    head = {"schema_version": 1, "module": "source_task_sharing",
            "lean_module": "QCore.SourceTaskSharing", "lean_audit": "AuditSourceTaskFailures.lean"}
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
    rows = [r for t in json.loads(text)["tables"] for r in t["vectors"]]
    sys.stdout.write(text)
    refused = sum(r["expected"] == "refused" for r in rows)
    unused = sum(r["expected"] == "unused" for r in rows)
    failing = sum('Failed"' in json.dumps(r["expected"]) or '"error' in json.dumps(r["expected"])
                  for r in rows)
    print(f"{len(rows)} rows: {len(rows) - refused - unused} traced ({failing} with a failure), "
          f"{unused} unused, {refused} refused", file=sys.stderr)


if __name__ == "__main__":
    main()
