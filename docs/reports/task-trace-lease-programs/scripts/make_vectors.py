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

"""Generate crates/qcore-core/tests/vectors/source_task_leases.vectors.json.

Card TASK-TRACE-LOANS-WRITES, range write leases. The rows are programs of
`QCore.SourceTaskLeases.Program` with a `Script`; `expected` is this script's own
transcription of `lower` and of the position at which `referenceTrace` refuses the
observation. Neither side trusts it: Lean decides every row against `lowerCase`,
and `compiler/tests/source_task_failure_vectors.rs` renders every row to source
text and compares the compiler's acceptance, its scripted reference run and
`reference_trace`'s refusal.

Tables: `ranges_*` one and two leases by their bounds; `footprints_*` byte
accesses against the lease they run through; `writers_*` every lease holder under
`?` and `match`, with every script of its decisions; `under_*` each use of a
Buffer while it is leased, and leases beside loans and beside other Buffers;
`random_*` random accepted programs with random scripts; `defective_*` one-edit
variants of them, most of them refused; `named` the flagship programs of cards
WRITE-LEND-TASKS and WRITE-LEND-TASKS-EXERCISE and the byte order.

Usage: python3 make_vectors.py > crates/qcore-core/tests/vectors/source_task_leases.vectors.json
"""

import importlib.util
import json
import random
import sys
from pathlib import Path

# The worker rules shared with the earlier tables, and nothing about leases.
_PATH = Path(__file__).resolve().parents[2] / "task-trace-loans-writes/scripts/make_vectors.py"
_SPEC = importlib.util.spec_from_file_location("sharing_vectors", _PATH)
old = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(old)

LIMIT, BYTES, MAX_WRITERS = 2 ** 31, 4, 2
ALLOC, SPAWN, WORKER = 1, 2, 3
NO = ((), (), ())
lit, reraise = old.lit, old.reraise


# -- the transcription ------------------------------------------------------

def custody(worker):
    """The borrower whose results and errors a lease holder has."""
    return {"plain": lambda: worker[1], "writer": lambda: ("reader", 0, worker[2]),
            "writerAttempt": lambda: ("readerAttempt", 0) + worker[2:]}[worker[0]]()


def ops_of(worker):
    return [] if worker[0] == "plain" else worker[1]


def well_formed(worker):
    return old.well_formed(custody(worker)) and all(n < LIMIT for op in ops_of(worker) for n in op[1:])


def handles(env):
    return [b for b in env.values() if b[0] in ("handle", "lessee")]


def settled(env):
    return not handles(env) and not any(b[0] in ("buffer", "held") for b in env.values())


def loans(env, g=None):
    return [b[5] for b in env.values()
            if b[0] == "handle" and old.borrows(b[2]) and g in (None, b[3])]


def leases(env, g=None):
    return [b[6] for b in env.values() if b[0] == "lessee" and g in (None, b[5])]


def whole(env, g):
    return not loans(env, g) and not leases(env, g)


def leasable(env, g, low, high):
    out = leases(env, g)
    return (low < high <= BYTES and not loans(env) and len(out) < MAX_WRITERS
            and all(max(low, a) >= min(high, b) for a, b in out))


def get_byte(value, i):
    return value.to_bytes(4, "little")[i]


def put_byte(value, i, byte):
    data = bytearray(value.to_bytes(4, "little"))
    data[i] = byte
    return int.from_bytes(data, "little")


def access(ops, child, g, low, value):
    """The events of a lease holder's accesses, and the payload they leave."""
    out = []
    for op in ops:
        i = low + op[1]
        if op[0] == "read":
            out.append(["bufferByteRead", child, g, i, get_byte(value, i)])
        else:
            value = put_byte(value, i, op[2] % 256)
            out.append(["bufferByteWritten", child, g, i, op[2] % 256])
    return out, value


def close(env, h):
    """(custody, generation, reported value, bindings left) of a joined child."""
    b = env.get(h, ("unbound",))
    if b[0] == "handle":
        return b[2], b[3], b[4], {**env, h: ("spent",)}
    if b[0] == "lessee":
        _, _, worker, ops, x, g, (low, _) = b
        value = access(ops, 0, g, low, env[x][2])[1]
        return worker, g, get_byte(value, low), {**env, x: ("buffer", g, value), h: ("spent",)}
    return None


def accepts(workers, env, g, code):
    op = code[0]
    if op == "ret":
        return settled(env) and old.end_value(env, code[1]) is not None
    if op == "alloc":
        _, x, v, e, failed, rest = code
        return (x not in env and e not in env and v < LIMIT
                and accepts(workers, {**env, e: ("fault", ALLOC)}, g, failed)
                and accepts(workers, {**env, x: ("buffer", g, v)}, g + 1, rest))
    if op in ("join", "collect"):
        closed = close(env, code[2])
        if closed is None or code[1] in env:
            return False
        worker, b, v, left = closed
        ends = old.finishes(worker)
        good = {**left, code[1]: old.returned(worker, b, v)}
        if op == "join":
            return ("surrender" not in ends
                    and ("raise" not in ends or settled({**left, code[1]: ("fault", WORKER)}))
                    and accepts(workers, good, g, code[3]))
        e = code[3]
        return (e not in env and old.may_return(worker) and old.may_raise(worker)
                and accepts(workers, {**left, e: old.raised(worker, b, v)}, g, code[4])
                and accepts(workers, good, g, code[5]))
    at, kind = {"read": (2, "buffer"), "readByte": (2, "buffer"), "drop": (1, "buffer"),
                "take": (2, "held"), "spawn": (3, "buffer"), "share": (3, "buffer"),
                "lease": (3, "buffer"), "write": (2, "buffer")}[op]
    held = env.get(code[at], ("unbound",))
    if held[0] != kind:
        return False
    if op == "drop":
        return whole(env, held[1]) and accepts(workers, {**env, code[1]: ("spent",)}, g, code[2])
    y = code[1]
    if y in env:
        return False
    if op == "read":
        return not leases(env, held[1]) and accepts(workers, {**env, y: ("int", held[2])}, g, code[3])
    if op == "readByte":
        return (not leases(env, held[1]) and code[3] < BYTES
                and accepts(workers, {**env, y: ("int", get_byte(held[2], code[3]))}, g, code[4]))
    if op == "write":
        value = old.operand(env, code[3])
        return (value is not None and whole(env, held[1])
                and accepts(workers, {**env, code[2]: ("buffer", held[1], value), y: ("unit",)},
                            g, code[4]))
    if op == "take":
        return accepts(workers, {**env, code[2]: ("spent",), y: ("buffer",) + held[2:]}, g, code[3])
    w, x = code[2:4]
    e, failed, rest = code[-3:]
    if w >= len(workers) or e in env:
        return False
    worker, b = workers[w], held[1]
    if op == "lease":
        low, high = code[4:6]
        new = {**env, y: ("lessee", None, custody(worker), ops_of(worker), x, b, (low, high))}
        fine = (worker[0] != "plain" and leasable(env, b, low, high)
                and all(o[1] < high - low for o in ops_of(worker)))
    elif worker[0] != "plain":
        return False
    elif op == "share":
        new = {**env, y: ("handle", None, worker[1]) + held[1:] + (code[4],)}
        fine = old.borrows(worker[1]) and not leases(env) and old.lendable(env, b, code[4])
    else:
        new = {**env, x: ("spent",), y: ("handle", None, worker[1]) + held[1:] + (0,)}
        fine = not old.borrows(worker[1]) and whole(env, b)
    return (fine and accepts(workers, {**env, e: ("fault", SPAWN)}, g, failed)
            and accepts(workers, new, g, rest))


def result(task, outcome):
    return ["result", task, ["encodable", outcome]]


def run(workers, code, script):
    """The observation of an accepted program, and whether every decision was used."""
    allocations, creations, refused_in = list(script[0]), list(script[1]), set(script[2])
    env, g, child, trace = {}, 1, 1, []

    def done():
        return trace, not (allocations or creations or refused_in)

    while code[0] != "ret":
        op = code[0]
        if op == "alloc":
            _, x, v, e, failed, rest = code
            if allocations.pop(0) if allocations else True:
                env[x] = ("buffer", g, v)
                trace.append(["bufferAllocated", 0, g, v])
                g, code = g + 1, rest
            else:
                env[e] = ("fault", ALLOC)
                trace.append(["bufferAllocationFailed", 0])
                code = failed
        elif op == "drop":
            trace.append(["bufferDropped", 0, env[code[1]][1]])
            env[code[1]] = ("spent",)
            code = code[2]
        elif op == "read":
            _, b, v = env[code[2]]
            env[code[1]] = ("int", v)
            trace.append(["bufferRead", 0, b, v])
            code = code[3]
        elif op == "readByte":
            _, b, v = env[code[2]]
            env[code[1]] = ("int", get_byte(v, code[3]))
            trace.append(["bufferByteRead", 0, b, code[3], get_byte(v, code[3])])
            code = code[4]
        elif op == "take":
            env[code[1]] = ("buffer",) + env[code[2]][2:]
            env[code[2]] = ("spent",)
            code = code[3]
        elif op == "write":
            value, b = old.operand(env, code[3]), env[code[2]][1]
            env[code[2]], env[code[1]] = ("buffer", b, value), ("unit",)
            trace.append(["bufferWritten", 0, b, value])
            code = code[4]
        elif op in ("spawn", "share", "lease"):
            h, w, x = code[1:4]
            e, failed, rest = code[-3:]
            if not (creations.pop(0) if creations else True):
                env[e] = ("fault", SPAWN)
                trace.append(["createFailed", w])
                code = failed
                continue
            worker, held = workers[w], env[x]
            trace.append(["spawn", child, w])
            if op == "lease":
                env[h] = ("lessee", child, custody(worker), ops_of(worker), x, held[1], code[4:6])
                trace.append(["bufferLeased", child, held[1], *code[4:6]])
            else:
                env[h] = ("handle", child, worker[1]) + held[1:] + (0,)
                if op == "share":
                    trace.append(["bufferLoaned", child, held[1]])
                else:
                    env[x] = ("spent",)
            child, code = child + 1, rest
        else:
            handle = env[code[2]]
            c, leased = handle[1], handle[0] == "lessee"
            worker, b, v, env = close(env, code[2])
            if leased:
                x, (low, _) = handle[4], handle[6]
                # What the accesses did, told again from the payload before them.
                trace += told(trace, handle, b, low)
            else:
                trace += [["bufferRead", c, b, v]] * worker[1]
            no = old.attempts(worker) and c in refused_in
            refused_in -= {c} if no else set()
            if no:
                trace.append(["bufferAllocationFailed", c])
            elif old.attempts(worker):
                own = c * 2 ** 32 + 1
                trace += [["bufferAllocated", c, own, worker[2]], ["bufferDropped", c, own]]
            end = old.finish(worker, no)
            if end == "yield":
                trace.append(["bufferByteRead", c, b, low, v] if leased else ["bufferRead", c, b, v])
            if end in ("release", "yield", "raise") and not old.borrows(worker):
                trace.append(["bufferDropped", c, b])
            outcome = {"keep": ["buffer", b], "release": "unit", "yield": ["i32", v],
                       "raise": ["error", WORKER], "surrender": ["errorWithBuffer", 4, b]}
            trace += [result(c, outcome[end]), ["join", c]]
            if leased:
                trace.append(["bufferLeaseReturned", c, b])
            elif old.borrows(worker):
                trace.append(["bufferReturned", c, b])
            fails = end in ("raise", "surrender")
            if op == "join" and fails:
                trace.append(result(0, ["error", WORKER]))
                return done()
            env[code[3] if fails else code[1]] = old.result(end, b, v)
            code = code[3] if op == "join" else code[4] if fails else code[5]
    trace.append(result(0, old.end_value(env, code[1])))
    return done()


def told(trace, handle, b, low):
    """The accesses of one lease holder, from the payload the events so far left."""
    value = 0
    for event in trace:
        if event[0] in ("bufferAllocated", "bufferWritten") and event[2] == b:
            value = event[3]
        elif event[0] == "bufferByteWritten" and event[2] == b:
            value = put_byte(value, event[3], event[4])
    return access(handle[3], handle[1], b, low, value)[0]


def accepted(workers, body):
    return all(map(well_formed, workers)) and accepts(workers, {}, 1, body)


REFUSED_EVENTS = ("bufferLeased", "bufferLeaseReturned", "bufferByteWritten", "bufferByteRead")


def lower(workers, body, script):
    if not accepted(workers, body):
        return "refused"
    trace, used = run(workers, body, script)
    if not used:
        return "unused"
    stops = [i for i, event in enumerate(trace) if event[0] in REFUSED_EVENTS]
    events = cons([node(event) for event in trace])
    return {"ctor": "stopped", "args": [events, stops[0]]} if stops else \
        {"ctor": "encoded", "args": [events]}


# -- rows -------------------------------------------------------------------

def node(value):
    if isinstance(value, (list, tuple)):
        return {"ctor": value[0], "args": [node(v) for v in value[1:]]}
    return value


def cons(items):
    out = "nil"
    for item in reversed(items):
        out = {"ctor": "cons", "args": [item, out]}
    return out


def worker_node(worker):
    if worker[0] == "plain":
        return {"ctor": "plain", "args": [node(worker[1])]}
    return {"ctor": worker[0], "args": [cons([node(op) for op in worker[1]]), *worker[2:]]}


def row(ident, workers, body, script=NO):
    allocations, creations, refused_in = script
    flags = [cons(["true" if b else "false" for b in bits]) for bits in (allocations, creations)]
    return {
        "id": ident,
        "input": {
            "workers": cons([worker_node(w) for w in workers]),
            "body": node(body),
            "script": {"ctor": "mk", "args": flags + [cons(sorted(refused_in))]},
        },
        "expected": lower(workers, body, script),
    }


# -- programs ---------------------------------------------------------------

DONE = ("writer", [], "done")
FREE = ("drop", 0, lit(1))


def one(low, high, during=lambda rest: rest, worker=0, after=FREE, value=16909060):
    """One lease of the Buffer 0; its handle is 1. 16909060 has the bytes 4 3 2 1."""
    return ("alloc", 0, value, 9, reraise(9), (
        "lease", 1, worker, 0, low, high, 8, ("drop", 0, reraise(8)),
        during(("join", 2, 1, after))))


def two(first, second, rest=("join", 2, 1, ("join", 4, 3, FREE)), workers=(0, 0)):
    """Two leases at once; `rest` starts with both handles open."""
    return one(*first, lambda _: (
        "lease", 3, workers[1], 0, *second, 7, ("join", 10, 1, ("drop", 0, reraise(7))), rest),
        worker=workers[0])


def range_rows():
    for low in range(6):
        for high in range(6):
            if low <= high:
                yield [DONE], one(low, high), NO
    yield [DONE], one(3, 1), NO
    spans = [(a, b) for a in range(4) for b in range(a + 1, 5)]
    for first in spans:
        for second in spans:
            if first <= second:
                yield [DONE], two(first, second), NO
    yield [DONE], two((2, 4), (0, 2)), NO
    yield [DONE], two((2, 4), (1, 3)), NO
    # Three at once, and a third after the first is back.
    third = ("lease", 5, 0, 0, 2, 3, 6, ("join", 11, 1, ("join", 12, 3, ("drop", 0, reraise(6)))),
             ("join", 13, 5, ("join", 2, 1, ("join", 4, 3, FREE))))
    yield [DONE], two((0, 1), (1, 2), third), NO
    for low, high in ((0, 1), (2, 4), (0, 2), (1, 2)):
        again = ("join", 2, 1, ("lease", 5, 0, 0, low, high, 6, ("join", 11, 3, ("drop", 0, reraise(6))),
                                ("join", 13, 5, ("join", 4, 3, FREE))))
        yield [DONE], two((0, 1), (1, 2), again), NO


def footprint_rows():
    look = ("read", 5, 0, ("readByte", 6, 0, 0, ("readByte", 7, 0, 3, ("drop", 0, ("ret", ("var", 5))))))
    for low, high in ((0, 4), (1, 3), (2, 3), (3, 4)):
        extent = high - low
        for index in sorted({0, extent - 1, extent, 4}):
            for op in (("read", index), ("write", index, 200)):
                yield [("writer", [op], "done")], one(low, high, after=look), NO
    for value in (0, 127, 128, 255, 256, 511, LIMIT - 1, LIMIT):
        yield [("writer", [("write", 0, value), ("read", 0)], "value")], one(3, 4, after=look), NO
    for index in (3, 4, 7, LIMIT - 1, LIMIT):
        # A worker no creation uses may name any index an i32 has.
        yield [DONE, ("writer", [("read", index)], "done")], one(0, 4), NO
    for index in (0, 1, 2, 3, 4, LIMIT):
        yield [DONE], one(0, 4, after=("readByte", 5, 0, index, ("drop", 0, ("ret", ("var", 5))))), NO


def writer_rows():
    ops = [("write", 1, 7), ("read", 0), ("write", 0, 9)]
    shapes = [("writer", o, r) for o in ([], ops) for r in old.REPLIES] + \
        [("writerAttempt", ops, 7, a, b) for a in old.REPLIES for b in old.REPLIES]
    for worker in shapes:
        good = ("read", 6, 0, ("drop", 0, ("ret", ("var", 6))))
        for how in ("join", "collect"):
            collected = ("join", 2, 1, good) if how == "join" else \
                ("collect", 2, 1, 3, ("read", 7, 0, ("drop", 0, reraise(3))), good)
            body = one(1, 3, lambda _: collected)
            scripts = [NO]
            if accepted([worker], body):
                scripts += [((), (), (1,)), ((), (False,), ())]
            for script in scripts:
                yield [worker], body, script


def under_rows():
    workers = [DONE, ("plain", ("reader", 1, "done")), ("plain", ("leaf", 0, "release")),
               ("writer", [("write", 0, 5)], "value")]
    uses = {
        "read": lambda rest: ("read", 20, 0, rest),
        "byte": lambda rest: ("readByte", 20, 0, 3, rest),
        "write": lambda rest: ("write", 20, 0, ("lit", 7), rest),
        "drop": lambda rest: ("drop", 0, rest),
        "move": lambda rest: ("spawn", 20, 2, 0, 21, ("join", 22, 1, ("drop", 0, reraise(21))),
                              ("join", 23, 20, rest)),
        "share": lambda rest: ("share", 20, 1, 0, 512, 21, ("join", 22, 1, ("drop", 0, reraise(21))),
                               ("join", 23, 20, rest)),
    }
    for name, use in uses.items():
        gone = name in ("drop", "move")
        yield workers, one(0, 2, use, after=lit(1) if gone else FREE), NO
        yield workers, one(0, 2, after=use(lit(1) if gone else FREE)), NO
        # One lease is back, the other still out.
        yield workers, two((0, 2), (2, 4), ("join", 2, 1, use(
            ("join", 4, 3, lit(1) if gone else FREE)))), NO
        # Before the lease, on a Buffer still whole.
        if not gone:
            early = {"move": None, "share": lambda rest: (
                "share", 20, 1, 0, 512, 21, ("drop", 0, reraise(21)), ("join", 23, 20, rest))}.get(name, use)
            yield workers, ("alloc", 0, 5, 9, reraise(9), early(one(0, 2)[5])), NO
    # A lease beside a loan of the same Buffer.
    yield workers, ("alloc", 0, 5, 9, reraise(9), (
        "share", 1, 1, 0, 512, 8, ("drop", 0, reraise(8)), (
            "lease", 3, 0, 0, 0, 2, 7, ("join", 10, 1, ("drop", 0, reraise(7))),
            ("join", 2, 1, ("join", 4, 3, FREE))))), NO

    def pair(first, second, during=lambda rest: rest):
        """The Buffers 0 and 10, a child for each, both out at once."""
        def create(kind, h, x, e, failed, rest):
            return {"lease": ("lease", h, 3, x, 1, 3, e, failed, rest),
                    "share": ("share", h, 1, x, 512, e, failed, rest),
                    "spawn": ("spawn", h, 2, x, e, failed, rest)}[kind]
        def freed(names, end):
            for x in names:
                end = ("drop", x, end)
            return end
        kept = [x for x, kind in ((0, first), (10, second)) if kind != "spawn"]
        return ("alloc", 0, 42, 9, reraise(9), ("alloc", 10, 43, 11, ("drop", 0, reraise(11)), create(
            first, 1, 0, 8, ("drop", 0, ("drop", 10, reraise(8))), create(
                second, 3, 10, 7, ("join", 4, 1, freed(set(kept) | {10}, reraise(7))),
                during(("join", 5, 1, ("join", 6, 3, freed(kept, lit(1)))))))))

    kinds = ("lease", "share", "spawn")
    for first in kinds:
        for second in kinds:
            if "lease" in (first, second):
                yield workers, pair(first, second), NO
    # The other Buffer stays its creator's.
    for use in ("read", "byte", "write"):
        yield workers, ("alloc", 0, 5, 9, reraise(9), ("alloc", 10, 6, 11, ("drop", 0, reraise(11)), (
            "lease", 1, 0, 10, 0, 2, 8, ("drop", 0, ("drop", 10, reraise(8))),
            uses[use](("join", 2, 1, ("drop", 0, ("drop", 10, lit(1)))))))), NO
    # The wrong worker for the capture, both ways round.
    yield workers, one(0, 2, worker=1), NO
    yield workers, one(0, 2, worker=2), NO
    yield workers, one(0, 2, worker=9), NO
    yield workers, ("alloc", 0, 5, 9, reraise(9), (
        "share", 1, 0, 0, 512, 8, ("drop", 0, reraise(8)), ("join", 2, 1, FREE))), NO
    yield workers, ("alloc", 0, 5, 9, reraise(9), (
        "spawn", 1, 0, 0, 8, ("drop", 0, reraise(8)), ("join", 2, 1, lit(1)))), NO
    # Not joined at the end, and the Buffer not released.
    yield workers, one(0, 2, lambda _: FREE), NO
    yield workers, one(0, 2, lambda _: lit(1)), NO
    yield workers, one(0, 2, after=lit(1)), NO


class Builder(old.Builder):
    """A random accepted program: every arm settles what it still owns."""

    def __init__(self, rng):
        super().__init__(rng)
        self.workers = [("plain", rng.choice(self.workers))]
        for _ in range(rng.randrange(1, 4)):
            ops = [rng.choice([("read", rng.randrange(3)), ("write", rng.randrange(3), rng.randrange(600))])
                   for _ in range(rng.randrange(4))]
            replies = list(old.REPLIES)
            worker = ("writer", ops, rng.choice(replies)) if rng.random() < 0.5 else \
                ("writerAttempt", ops, rng.randrange(90), rng.choice(replies), rng.choice(replies))
            if well_formed(worker):
                self.workers.append(worker)

    def collect(self, env, h, budget):
        worker, g, v, left = close(env, h)
        y = self.fresh()
        good = {**left, y: old.returned(worker, g, v)}
        fallible = old.finishes(worker) & {"raise", "surrender"}
        if not fallible or (fallible == {"raise"} and settled(left) and self.rng.random() < 0.5):
            return ("join", y, h, self.body(good, budget))
        e = self.fresh()
        return ("collect", y, h, e, self.body({**left, e: old.raised(worker, g, v)}, 0),
                self.body(good, budget))

    def leases(self, env, buffers):
        return [(w, x, low, high) for w, worker in enumerate(self.workers) if worker[0] != "plain"
                for x in buffers for low in range(4) for high in range(low + 1, 5)
                if leasable(env, env[x][1], low, high)
                and all(o[1] < high - low for o in ops_of(worker))]

    def body(self, env, budget):
        rng = self.rng
        buffers = [n for n, b in env.items() if b[0] == "buffer"]
        calm = [n for n in buffers if not leases(env, env[n][1])]
        free = [n for n in buffers if whole(env, env[n][1])]
        open_ = [n for n, b in env.items() if b[0] in ("handle", "lessee")]
        held = [n for n, b in env.items() if b[0] == "held"]
        if held:
            y = self.fresh()
            return ("take", y, held[0], self.body(
                {**env, held[0]: ("spent",), y: ("buffer",) + env[held[0]][2:]}, budget))
        if budget <= 0:
            if open_:
                return self.collect(env, rng.choice(open_), 0)
            if buffers:
                x = rng.choice(buffers)
                return ("drop", x, self.body({**env, x: ("spent",)}, 0))
            return self.end(env)
        few = len(open_) < 3
        borrows = old.borrows(self.workers[0][1])
        lent = [n for n in buffers if not leases(env) and old.lendable(env, env[n][1], 1)]
        ready = self.leases(env, buffers) if few else []
        given = (lent if borrows else free) if few else []
        move = rng.choice(["alloc"] * (3 if not buffers else 1) + ["lease"] * (6 * bool(ready)) +
                          ["give"] * bool(given) + ["write"] * bool(free) + ["read"] * bool(calm) +
                          ["readByte"] * bool(calm) + ["join"] * (2 * bool(open_)))
        if move == "join":
            return self.collect(env, rng.choice(open_), budget - 1)
        if move == "alloc":
            x, e = self.fresh(), self.fresh()
            v = rng.choice([rng.randrange(90), rng.randrange(LIMIT)])
            return ("alloc", x, v, e, self.body({**env, e: ("fault", ALLOC)}, 0),
                    self.body({**env, x: ("buffer", x, v)}, budget - 1))
        y = self.fresh()
        if move == "read":
            x = rng.choice(calm)
            return ("read", y, x, self.body({**env, y: ("int", env[x][2])}, budget - 1))
        if move == "readByte":
            x, i = rng.choice(calm), rng.randrange(4)
            return ("readByte", y, x, i, self.body(
                {**env, y: ("int", get_byte(env[x][2], i))}, budget - 1))
        if move == "write":
            x = rng.choice(free)
            ints = [n for n, b in env.items() if b[0] == "int"]
            value = ("var", rng.choice(ints)) if ints and rng.random() < 0.5 else \
                ("lit", rng.randrange(LIMIT))
            return ("write", y, x, value, self.body(
                {**env, x: ("buffer", env[x][1], old.operand(env, value)), y: ("unit",)}, budget - 1))
        e = self.fresh()
        failed = self.body({**env, e: ("fault", SPAWN)}, 0)
        if move == "lease":
            w, x, low, high = rng.choice(ready)
            worker = self.workers[w]
            return ("lease", y, w, x, low, high, e, failed, self.body({**env, y: (
                "lessee", None, custody(worker), ops_of(worker), x, env[x][1], (low, high))}, budget - 1))
        x = rng.choice(given)
        handle = ("handle", None, self.workers[0][1]) + env[x][1:]
        if borrows:
            share = rng.randrange(1, 1025 - sum(loans(env, env[x][1])))
            return ("share", y, 0, x, share, e, failed,
                    self.body({**env, y: handle + (share,)}, budget - 1))
        return ("spawn", y, 0, x, e, failed,
                self.body({**env, x: ("spent",), y: handle + (0,)}, budget - 1))


def binders(code):
    if code[0] == "readByte":
        return [code[1]]
    if code[0] == "lease":
        return [code[1], code[6]]
    return old.binders(code)


def one_edit(rng, body):
    path = rng.choice(list(old.nodes(body)))
    here = old.at(body, path)
    names = [n for p in old.nodes(body) for n in binders(old.at(body, p))]
    if here[0] == "lease":
        how = rng.choice(["bounds", "bounds", "retarget", "delete", "worker"])
        if how == "bounds":
            low = rng.randrange(5)
            return old.replace(body, path, here[:4] + (low, rng.randrange(low, 6)) + here[6:])
        if how == "worker":
            return old.replace(body, path, here[:2] + (rng.randrange(4),) + here[3:])
        if how == "delete":
            return old.replace(body, path, here[-1])
        return old.replace(body, path, here[:3] + (rng.choice(names),) + here[4:])
    if here[0] == "readByte":
        return old.replace(body, path, rng.choice([
            here[-1], here[:3] + (rng.randrange(6),) + here[4:],
            here[:2] + (rng.choice(names),) + here[3:]]))
    if here[0] == "ret":
        return old.replace(body, path,
                           ("ret", (rng.choice(["var", "raise"]), rng.choice(names or [0]))))
    how = rng.choice(["delete", "retarget", "swap"])
    if how == "swap" and here[0] in ("alloc", "spawn", "share", "collect"):
        return old.replace(body, path, here[:-2] + (here[-1], here[-2]))
    slot = {"read": 2, "drop": 1, "take": 2, "spawn": 3, "share": 3, "write": 2, "join": 2,
            "collect": 2}.get(here[0])
    if how == "delete" or slot is None:
        return old.replace(body, path, here[-1])
    return old.replace(body, path, here[:slot] + (rng.choice(names),) + here[slot + 1:])


def random_script(rng, workers, body):
    """Decisions the run does ask for, and now and then one it does not."""
    allocations = [rng.random() < 0.8 for _ in range(rng.randrange(4))]
    creations = [rng.random() < 0.7 for _ in range(rng.randrange(4))]
    refused_in = {c for c in (1, 2, 3) if rng.random() < 0.4}
    script = (allocations, creations, refused_in)
    if rng.random() < 0.9:
        for _ in range(12):
            if run(workers, body, script)[1]:
                break
            rng.choice([p for p in script if p]).pop()
    return tuple(tuple(sorted(p) if isinstance(p, set) else p) for p in script)


def named_rows():
    returns = ("writer", [], "value")
    halves = two((0, 2), (2, 4), ("join", 2, 1, ("join", 4, 3, (
        "read", 5, 0, ("drop", 0, ("ret", ("var", 5)))))))
    exercise = two((0, 2), (2, 4), ("join", 2, 1, ("join", 4, 3, (
        "readByte", 5, 0, 0, ("readByte", 6, 0, 2, ("drop", 0, ("ret", ("var", 6))))))))
    writer = ("writer", [("write", 0, 9)], "done")
    # Card WRITE-LEND-TASKS: authority held; WRITE-LEND-TASKS-EXERCISE: and used.
    for name, script in (("", NO), ("_first_refused", ((), (False,), ())),
                         ("_second_refused", ((), (True, False), ())),
                         ("_allocation_refused", ((False,), (), ())),
                         ("_unused_decision", ((), (True, True, True), ()))):
        yield f"held{name}", [returns], halves, script
        yield f"used{name}", [writer], exercise, script
    # The last byte carries the sign; the children are joined in either order.
    sign = [("writer", [("write", 1, 128)], "done"), ("writer", [("write", 1, 255)], "raise")]
    end = ("read", 5, 0, ("write", 6, 0, ("var", 5), ("drop", 0, ("ret", ("var", 5)))))
    for name, rest in (("in_order", ("join", 2, 1, ("collect", 4, 3, 12, end, ("drop", 0, lit(1))))),
                       ("reversed", ("collect", 4, 3, 12, ("join", 2, 1, end),
                                     ("join", 13, 1, ("drop", 0, lit(1)))))):
        yield f"sign_{name}", sign, two((0, 2), (2, 4), rest, (0, 1)), NO
    # One child writes what the next one reads, at another base.
    relay = [("writer", [("write", 2, 77)], "done"), ("writer", [("read", 0)], "value")]
    yield "relay", relay, one(0, 3, after=(
        "lease", 3, 1, 0, 2, 4, 7, ("drop", 0, reraise(7)), (
            "join", 4, 3, ("drop", 0, ("ret", ("var", 4)))))), NO
    # `?` on a lease holder that raises leaves the Buffer unreleased.
    yield "raise_past_the_buffer", [("writer", [], "raise")], one(0, 4), NO
    yield "owner_byte_first", [DONE], ("alloc", 0, 5, 9, reraise(9), (
        "readByte", 20, 0, 0, one(0, 4)[5])), NO
    yield "owner_byte_only", [], ("alloc", 0, 5, 9, reraise(9), ("readByte", 20, 0, 0, FREE)), NO


def main():
    rng = random.Random(1159)
    tables = []

    def table(name, rows):
        tables.append({
            "name": name, "lean_fn": "lowerCase", "call_style": "struct",
            "lean_input_type": "Case", "lean_output_type": "Verdict",
            "fields": [{"name": n, "lean_kind": "ctor"} for n in ("workers", "body", "script")],
            "output_kind": "ctor", "expected_count": len(rows), "vectors": rows,
        })

    def chunked(name, cases, chunk=26):
        rows = [row(f"{name}_{i}", *case) for i, case in enumerate(cases)]
        for n, i in enumerate(range(0, len(rows), chunk)):
            table(f"{name}_{n}", rows[i:i + chunk])

    chunked("ranges", list(range_rows()))
    chunked("footprints", list(footprint_rows()))
    chunked("writers", list(writer_rows()))
    chunked("under", list(under_rows()))

    bases, seen = [], set()
    while len(bases) < 78:
        builder = Builder(rng)
        body = builder.body({}, rng.randrange(4, 8))
        if "'lease'" not in repr(body) or not 5 <= old.size(body) <= 34 or repr(body) in seen:
            continue
        seen.add(repr(body))
        assert accepted(builder.workers, body), (builder.workers, body)
        bases.append((builder.workers, body))
    chunked("random", [(w, b, random_script(rng, w, b)) for w, b in bases for _ in range(2)])

    defective = []
    while len(defective) < 104:
        workers, body = rng.choice(bases)
        body = one_edit(rng, body)
        if repr(body) in seen:
            continue
        seen.add(repr(body))
        script = random_script(rng, workers, body) if accepted(workers, body) else NO
        defective.append((workers, body, script))
    chunked("defective", defective)
    table("named", [row(f"named_{name}", *case) for name, *case in named_rows()])

    head = {"schema_version": 1, "module": "source_task_leases",
            "lean_module": "QCore.SourceTaskLeases", "lean_audit": "AuditSourceTaskFailures.lean"}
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
    kinds = {}
    for t in json.loads(text)["tables"]:
        for r in t["vectors"]:
            kind = r["expected"] if isinstance(r["expected"], str) else r["expected"]["ctor"]
            by = kinds.setdefault(t["name"].split("_")[0], {})
            by[kind] = by.get(kind, 0) + 1
    print(kinds, {k: sum(b.get(k, 0) for b in kinds.values())
                  for k in ("stopped", "encoded", "unused", "refused")}, file=sys.stderr)


if __name__ == "__main__":
    main()
