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

"""Generate crates/qcore-core/tests/vectors/source_task_failure.vectors.json.

Card TASK-TRACE-FAILURE-SCRIPTS. The rows are programs of the fragment
`QCore.SourceTaskFailures.Program` with a `Script`; `expected` is this script's
own transcription of `lower`. Neither side trusts it:
`proof/QCore/Vectors/SourceTaskFailuresVectors.lean` decides every row against
the Lean `lowerCase`, and `compiler/tests/source_task_failure_vectors.rs`
renders every row to source text and compares the compiler's acceptance and
scripted reference run.

Tables: `workers_*` every worker shape under `?` and under `match`, each
accepted one with every script of its decisions; `arms_*` every short body in
each failure arm of one program; `random_*` random accepted programs with
random scripts; `defective_*` one edit away from one of those; `named`
hand-picked boundaries.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import itertools
import json
import random
import sys

LIMIT = 2147483648
FINISHES = ["keep", "release", "yield", "raise", "surrender"]
ALLOC, SPAWN, WORKER, RECOVERY = 1, 2, 3, 4


# -- the transcription of `accepts`, `run` and `lower` ----------------------

def finish(worker, refused):
    return worker[2] if worker[0] == "leaf" else worker[4 if refused else 3]


def finishes(worker):
    return {finish(worker, False), finish(worker, True)}


def well_formed(worker):
    ends = finishes(worker)
    return (len(ends & {"keep", "release", "yield"}) <= 1 and not {"raise", "surrender"} <= ends
            and (worker[0] == "leaf" or worker[2] < LIMIT))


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
            "spawn": (3, "buffer"), "join": (2, "handle"), "collect": (2, "handle")}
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
        return accepts(workers, {**env, code[1]: ("spent",)}, g, code[2])
    y = code[1]
    if y in env:
        return False
    if op == "read":
        return accepts(workers, {**env, y: ("int", held[2])}, g, code[3])
    spent = {**env, code[3 if op == "spawn" else 2]: ("spent",)}
    if op == "take":
        return accepts(workers, {**spent, y: ("buffer",) + held[2:]}, g, code[3])
    if op == "spawn":
        _, h, w, x, e, failed, rest = code
        return (w < len(workers) and e not in env
                and accepts(workers, {**env, e: ("fault", SPAWN)}, g, failed)
                and accepts(workers, {**spent, h: ("handle", None, workers[w]) + held[1:]}, g, rest))
    _, _, worker, b, v = held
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
        elif op == "spawn":
            _, h, w, x, e, failed, rest = code
            if creations.pop(0) if creations else True:
                env[x] = ("spent",)
                env[h] = ("handle", child, workers[w]) + held[1:]
                trace.append(["spawned", child, w])
                child, code = child + 1, rest
            else:
                env[e] = ("fault", SPAWN)
                trace.append(["creationFailed", w])
                code = failed
        else:
            _, c, worker, b, v = held
            no = worker[0] == "attempt" and c in refused_in
            if no:
                refused_in.discard(c)
            env[code[2]] = ("spent",)
            trace += [["read", c, b, v]] * worker[1]
            if no:
                trace.append(["allocationFailed", c])
            elif worker[0] == "attempt":
                own = c * 2 ** 32 + 1
                trace += [["allocated", c, own, worker[2]], ["dropped", c, own]]
            end = finish(worker, no)
            if end == "yield":
                trace.append(["read", c, b, v])
            if end in ("release", "yield", "raise"):
                trace.append(["dropped", c, b])
            outcome = {"keep": ["buffer", b], "release": "unit", "yield": ["i32", v],
                       "raise": ["error", WORKER], "surrender": ["errorWithBuffer", RECOVERY, b]}
            trace += [["completed", c, outcome[end]], ["joined", c]]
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


def worker_program(worker, how):
    good = settle(returned(worker, 1, 42), 2, 7, lit(1))
    if how == "join":
        collected = ("join", 2, 1, good)
    else:
        bad = raised(worker, 1, 42)
        collected = ("collect", 2, 1, 3, settle(bad, 3, 6, reraise(3) if bad[0] == "fault"
                                                else lit(0)), good)
    return [worker], ("alloc", 0, 42, 9, reraise(9),
                      ("spawn", 1, 0, 0, 8, ("drop", 0, reraise(8)), collected))


def worker_rows():
    shapes = [("leaf", 1, f) for f in FINISHES] + \
        [("attempt", 0, 7, a, b) for a in FINISHES for b in FINISHES]
    for worker in shapes:
        for how in ("join", "collect"):
            workers, body = worker_program(worker, how)
            scripts = [((), (), ())]
            if accepted(workers, body):
                scripts += [((), (), (1,))]
                if worker[0] == "leaf":
                    scripts += [((False,), (), ()), ((), (False,), ()), ((False,), (False,), ())]
            for script in scripts:
                yield workers, body, script


def short_arms(names, fresh, error):
    """Every body of at most two statements over `names`, then an end."""
    ends = [lit(0), reraise(error)]
    moves = [m for x in names for m in (("drop", x), ("read", fresh, x), ("join", fresh, x),
                                        ("take", fresh, x))]
    yield from ends
    for m in moves:
        for end in ends:
            yield m + (end,)
    for m, x in itertools.product(moves, names):
        yield m + (("drop", x, ends[1]),)


def arm_rows():
    """One failure arm at a time, in a program whose other arms are right."""
    workers = [("leaf", 0, "keep"), ("attempt", 0, 7, "release", "raise")]

    def program(first=None, second=None, creation=None, error=None):
        return ("alloc", 0, 5, 9, first or reraise(9),
                ("alloc", 1, 6, 8, second or ("drop", 0, reraise(8)),
                 ("spawn", 2, 1, 0, 7, creation or ("drop", 0, ("drop", 1, reraise(7))),
                  ("collect", 3, 2, 6, error or ("drop", 1, reraise(6)),
                   ("drop", 1, lit(1))))))

    for arm in short_arms([0], 20, 9):
        yield workers, program(first=arm), ((False,), (), ())
    for arm in short_arms([0], 20, 8):
        yield workers, program(second=arm), ((True, False), (), ())
    for arm in short_arms([0, 1], 20, 7):
        yield workers, program(creation=arm), ((), (False,), ())
    for arm in short_arms([1, 6], 20, 6):
        yield workers, program(error=arm), ((), (), (1,))
    # The error still owes the Buffer the worker raised with.
    for arm in short_arms([0, 3], 20, 3):
        yield [("attempt", 0, 7, "release", "surrender")], (
            "alloc", 0, 42, 9, reraise(9),
            ("spawn", 1, 0, 0, 8, ("drop", 0, reraise(8)),
             ("collect", 2, 1, 3, arm, lit(1)))), ((), (), (1,))


class Builder:
    """A random accepted program: every arm settles what it still owns."""

    def __init__(self, rng):
        self.rng, self.name = rng, 0
        menu = [("leaf", rng.randrange(2), f) for f in FINISHES[:4]] + \
            [("attempt", rng.randrange(2), rng.randrange(90), a, b)
             for a in FINISHES for b in FINISHES]
        menu = [w for w in menu if well_formed(w) and
                (may_return(w) if "surrender" in finishes(w) else True)]
        self.workers = [rng.choice(menu) for _ in range(rng.randrange(1, 4))]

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
        _, worker = env[h]
        env = {**env, h: ("spent",)}
        y = self.fresh()
        good = {**env, y: returned(worker, 0, 0)[:1]}
        fallible = finishes(worker) & {"raise", "surrender"}
        if not fallible or (fallible == {"raise"} and settled(env) and self.rng.random() < 0.5):
            return ("join", y, h, self.body(good, budget))
        e = self.fresh()
        bad = {**env, e: raised(worker, 0, 0)[:1]}
        return ("collect", y, h, e, self.body(bad, 0), self.body(good, budget))

    def body(self, env, budget):
        buffers = [n for n, b in env.items() if b[0] == "buffer"]
        handles = [n for n, b in env.items() if b[0] == "handle"]
        held = [n for n, b in env.items() if b[0] == "held"]
        if held:
            y = self.fresh()
            return ("take", y, held[0], self.body({**env, held[0]: ("spent",), y: ("buffer",)},
                                                  budget))
        if budget <= 0:
            if handles:
                return self.collect(env, self.rng.choice(handles), 0)
            if buffers:
                x = self.rng.choice(buffers)
                return ("drop", x, self.body({**env, x: ("spent",)}, 0))
            return self.end(env)
        move = self.rng.choice(["alloc"] + ["spawn"] * (4 * bool(buffers) * (len(handles) < 2)) +
                               ["read"] * bool(buffers) + ["drop"] * bool(buffers) +
                               ["join"] * (2 * bool(handles)))
        if move == "join":
            return self.collect(env, self.rng.choice(handles), budget - 1)
        if move == "alloc":
            x, e = self.fresh(), self.fresh()
            retry = budget - 2 if self.rng.random() < 0.3 else 0
            return ("alloc", x, self.rng.randrange(90), e,
                    self.body({**env, e: ("fault",)}, retry),
                    self.body({**env, x: ("buffer",)}, budget - 1))
        x = self.rng.choice(buffers)
        if move == "drop":
            return ("drop", x, self.body({**env, x: ("spent",)}, budget - 1))
        if move == "read":
            y = self.fresh()
            return ("read", y, x, self.body({**env, y: ("int",)}, budget - 1))
        h, e, w = self.fresh(), self.fresh(), self.rng.randrange(len(self.workers))
        return ("spawn", h, w, x, e, self.body({**env, e: ("fault",)}, 0),
                self.body({**env, x: ("spent",), h: ("handle", self.workers[w])}, budget - 1))


def size(code):
    return 1 + sum(size(c) for c in code[1:] if isinstance(c, tuple) and code[0] != "ret")


def nodes(code, path=()):
    yield path
    for i, part in enumerate(code):
        if isinstance(part, tuple) and code[0] != "ret":
            yield from nodes(part, path + (i,))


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
    how = rng.choice(["delete", "retarget", "swap"])
    if how == "delete":
        return replace(body, path, node[-1])
    if how == "swap" and node[0] in ("alloc", "spawn", "collect"):
        return replace(body, path, node[:-2] + (node[-1], node[-2]))
    slot = {"read": 2, "drop": 1, "take": 2, "alloc": None, "spawn": 3, "join": 2,
            "collect": 2}[node[0]]
    if slot is None:
        return body
    return replace(body, path, node[:slot] + (rng.choice(names),) + node[slot + 1:])


def binders(node):
    return {"ret": lambda: [], "drop": lambda: [], "read": lambda: [node[1]],
            "take": lambda: [node[1]], "join": lambda: [node[1]],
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
    rng = random.Random(20261227)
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

    chunked("workers", list(worker_rows()))
    chunked("arms", list(arm_rows()))

    bases, seen = [], set()
    while len(bases) < 78:
        builder = Builder(rng)
        body = builder.body({}, rng.randrange(3, 7))
        if not 4 <= size(body) <= 30 or repr(body) in seen:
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

    keep, reject = [("leaf", 0, "keep")], [("leaf", 0, "raise")]
    ct12 = ("alloc", 0, 42, 9, reraise(9),
            ("spawn", 1, 0, 0, 8, ("read", 4, 0, ("drop", 0, ("ret", ("var", 4)))),
             ("join", 2, 1, ("read", 3, 2, ("drop", 2, ("ret", ("var", 3)))))))
    ct17 = ([("attempt", 1, 7, "yield", "surrender")],
            ("alloc", 0, 42, 9, reraise(9),
             ("spawn", 1, 0, 0, 8, ("drop", 0, reraise(8)),
              ("collect", 2, 1, 3,
               ("take", 4, 3, ("read", 5, 4, ("drop", 4, ("ret", ("var", 5))))),
               ("ret", ("var", 2))))))
    retry = ("alloc", 0, 5, 9, ("alloc", 1, 6, 8, reraise(9), ("drop", 1, lit(2))),
             ("drop", 0, lit(1)))
    recreate = ("alloc", 0, 5, 9, reraise(9),
                ("spawn", 1, 0, 0, 8,
                 ("spawn", 3, 0, 0, 7, ("drop", 0, reraise(7)), ("join", 4, 3, ("drop", 4, lit(2)))),
                 ("join", 2, 1, ("drop", 2, lit(1)))))
    two = ([("attempt", 0, 3, "release", "raise")],
           ("alloc", 0, 5, 9, reraise(9), ("alloc", 1, 6, 8, ("drop", 0, reraise(8)),
            ("spawn", 2, 0, 0, 7, ("drop", 0, ("drop", 1, reraise(7))),
             ("spawn", 3, 0, 1, 10, ("drop", 1, ("collect", 11, 2, 12, reraise(10), reraise(10))),
              ("collect", 4, 3, 5, ("collect", 13, 2, 14, reraise(5), reraise(5)),
               ("collect", 15, 2, 16, reraise(16), lit(1))))))))
    past = ("alloc", 0, LIMIT, 9, reraise(9), ("drop", 0, lit(0)))
    named = [
        ("ct12", keep, ct12, ((), (), ())),
        ("ct12_creation_refused", keep, ct12, ((), (False,), ())),
        ("ct12_allocation_refused", keep, ct12, ((False,), (), ())),
        ("ct12_both_refused", keep, ct12, ((False,), (False,), ())),
        ("ct12_explicit_success", keep, ct12, ((True,), (True,), ())),
        ("ct12_no_such_child", keep, ct12, ((), (), (2,))),
        ("leaf_child_never_asks", keep, ct12, ((), (), (1,))),
        ("ct17_returned", *ct17, ((), (), ())),
        ("ct17_payload_recovered", *ct17, ((), (), (1,))),
        ("ct17_payload_read_and_kept", ct17[0], replace(ct17[1], (5, 6, 4, 3, 3), lit(0)),
         ((), (), (1,))),
        ("ct17_creation_refused", *ct17, ((), (False,), ())),
        ("retry_first_refused", keep, retry, ((False,), (), ())),
        ("retry_both_refused", keep, retry, ((False, False), (), ())),
        ("recreate_first_refused", keep, recreate, ((), (False,), ())),
        ("recreate_both_refused", keep, recreate, ((), (False, False), ())),
        ("two_children_first_raises", *two, ((), (), (1,))),
        ("two_children_second_raises", *two, ((), (), (2,))),
        ("two_children_both_raise", *two, ((), (), (1, 2))),
        ("two_children_second_never_created", *two, ((), (True, False), ())),
        ("two_children_second_never_created_first_raises", *two, ((), (True, False), (1,))),
        ("two_children_second_never_created_but_named", *two, ((), (True, False), (2,))),
        ("payload_past_largest", keep, past, ((False,), (), ())),
        ("worker_payload_largest", [("attempt", 0, LIMIT - 1, "release", "release")],
         worker_program(("leaf", 0, "release"), "join")[1], ((), (), ())),
        ("worker_payload_past_largest", [("attempt", 0, LIMIT, "release", "release")],
         worker_program(("leaf", 0, "release"), "join")[1], ((), (), (1,))),
        ("unused_worker_is_checked", [("leaf", 0, "keep"), ("attempt", 0, 1, "keep", "yield")],
         lit(0), ((), (), ())),
        ("missing_worker", keep, ("alloc", 0, 5, 9, reraise(9),
                                  ("spawn", 1, 1, 0, 8, ("drop", 0, reraise(8)),
                                   ("join", 2, 1, lit(0)))), ((), (), ())),
        ("propagated_error_leaks", reject,
         ("alloc", 0, 5, 9, reraise(9), ("alloc", 1, 6, 8, ("drop", 0, reraise(8)),
          ("spawn", 2, 0, 0, 7, ("drop", 0, ("drop", 1, reraise(7))),
           ("join", 3, 2, ("drop", 1, lit(0)))))), ((), (), ())),
        ("error_is_no_value", reject, ("alloc", 0, 5, 9, ("ret", ("var", 9)), ("drop", 0, lit(0))),
         ((), (), ())),
    ]
    table("named", [row(*case) for case in named])

    head = {"schema_version": 1, "module": "source_task_failure",
            "lean_module": "QCore.SourceTaskFailures", "lean_audit": "AuditSourceTaskFailures.lean"}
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
