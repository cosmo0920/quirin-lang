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

"""Generate crates/qcore-core/tests/vectors/source_mutex_trace.vectors.json.

Card MUTEX-SOURCE-TRACE-FRAGMENT. The rows are programs of the fragment
`QCore.SourceMutexTrace.Program`; `expected` is this script's own transcription
of `lower`. Card MUTEX-RAISE-CONTINUES-THE-TRACE added the refusal of a
statement after a raising section, and its rows. Neither side trusts it: `proof/QCore/Vectors/SourceMutexTraceVectors.lean`
decides every row against the Lean `lower`, and
`compiler/tests/source_mutex_trace_vectors.rs` renders every row to source text
and compares the compiled lowering and the checker's decision.

Tables: `short_*` every critical section of at most three statements
(exhaustive over the statements below; the four placements, entry or worker and
normal exit or raise, take turns); `accepted_*` random accepted programs;
`edited_*` one edit away from an accepted program; `named` hand-picked
boundaries.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import json
import random
import sys

LIMIT = 4294967296
OPEN, CLOSE, UNCHANGED = ("openRegion",), ("closeRegion",), ("closeUnchanged",)
READ, WRITE = ("touch", "read"), ("touch", "write")


class Refused(Exception):
    """The lowering states no trace."""


def raises(item):
    return item[0] == "locked" and item[2]


class Lowering:
    def __init__(self, size):
        self.cell = ("mk", 1, 0, size)
        self.trace, self.ok = [], True
        self.guard = self.borrow = self.task = 1

    def section(self, task, body, raises):
        guard = self.guard
        self.guard += 1
        self.trace.append(("lock", task, 1, guard))
        region, bound, live = None, set(), {}
        for act in body:
            op = act[0]
            if op == "openRegion":
                self.ok &= region is None
                region = True
                self.trace.append(("openInvariant", task, guard))
            elif op == "closeRegion":
                self.ok &= region is not None
                region = None
                self.trace.append(("closeInvariant", task, guard, 1))
            elif op == "closeUnchanged":
                if region is not True:
                    raise Refused
                region = None
                self.trace.append(("closeUnwritten", task, guard))
            elif op == "touch":
                if act[1] == "write":
                    self.ok &= region is not None
                    region = None if region is None else False
                self.trace.append(("access", task, self.cell, act[1], ("some", guard)))
            else:
                region = None if region is None else False
                if op == "borrow":
                    if act[1] in bound:
                        raise Refused
                    bound.add(act[1])
                    live[act[1]] = self.borrow
                    self.trace.append(
                        ("borrowUnderGuard", task, guard, self.cell, self.borrow))
                    self.borrow += 1
                else:
                    if act[1] not in live:
                        raise Refused
                    self.trace.append(("endBorrow", task, live.pop(act[1])))
        self.ok &= region is None and not live
        self.trace.append(("errorExit" if raises else "unlock", task, guard))

    def items(self, task, items):
        """One task's statements. A raise ends the task: nothing may follow."""
        for i, item in enumerate(items):
            self.item(task, item)
            if raises(item) and i + 1 < len(items):
                raise Refused

    def item(self, task, item):
        if item[0] == "bare":
            self.ok = False
            self.trace.append(("access", task, self.cell, item[1], "none"))
        else:
            self.section(task, item[1], item[2])

    def program(self, before, body):
        self.trace += [("access", 0, self.cell, kind, "none") for kind in before]
        self.trace.append(("createMutex", 0, 1, [self.cell], 1))
        for i, stmt in enumerate(body):
            if stmt[0] == "own":
                self.item(0, stmt[1])
                if raises(stmt[1]) and i + 1 < len(body):
                    raise Refused
            else:
                child = self.task
                self.task += 1
                self.trace.append(("spawn", 0, child))
                self.items(child, stmt[2])
                self.trace.append(("join", 0, child))
        self.trace += [("destroyMutex", 0, 1), ("destroy", 0, 1)]


def lower(program):
    size, before, body = program
    if not 0 < size < LIMIT:
        return None
    state = Lowering(size)
    try:
        state.program(before, body)
    except Refused:
        return None
    return state.ok, state.trace


def encode(value):
    """A tuple is a constructor, a list a `cons`/`nil` list."""
    if isinstance(value, tuple):
        if len(value) == 1:
            return value[0]
        return {"ctor": value[0], "args": [encode(v) for v in value[1:]]}
    if isinstance(value, list):
        out = "nil"
        for item in reversed(value):
            out = {"ctor": "cons", "args": [encode(item), out]}
        return out
    return value


def row(ident, program):
    size, before, body = program
    result = lower(program)
    return {
        "id": ident,
        "input": {"bytes": size, "before": encode(before), "body": encode(body)},
        "expected": "none" if result is None else encode(("some", ("mk", *result))),
    }


def short_sections():
    """Every section of at most three statements; borrow i binds name i."""
    def grow(prefix, names):
        yield prefix
        if len(prefix) == 3:
            return
        i = len(prefix)
        for act in [OPEN, CLOSE, UNCHANGED, READ, WRITE]:
            yield from grow(prefix + [act], names)
        yield from grow(prefix + [("borrow", i)], names + [i])
        for x in names or [0]:
            yield from grow(prefix + [("drop", x)], names)
    yield from grow([], [])


def placed(index, body):
    section = ("locked", body, index % 4 >= 2)
    stmt = ("own", section) if index % 2 == 0 else ("worker", index % 8 >= 4, [section])
    return 4, [], [stmt]


def random_section(rng):
    body, region, names, live = [], None, 0, []
    for _ in range(rng.randrange(1, 6)):
        moves = [READ, "borrow"] + ["drop"] * (2 * bool(live))
        moves += [OPEN, OPEN] if region is None else [WRITE, WRITE, CLOSE]
        moves += [UNCHANGED] * (2 * (region is True))
        move = rng.choice(moves)
        if move == "borrow":
            body.append(("borrow", names))
            live.append(names)
            names += 1
        elif move == "drop":
            body.append(("drop", live.pop(rng.randrange(len(live)))))
        else:
            body.append(move)
        if move == OPEN:
            region = True
        elif move in (CLOSE, UNCHANGED):
            region = None
        elif move != READ and region is not None:
            region = False
    if region is not None:
        body.append(rng.choice([CLOSE, UNCHANGED]) if region else CLOSE)
        # Only a drop may follow.
    while live:
        body.append(("drop", live.pop(rng.randrange(len(live)))))
    return ("locked", body, rng.random() < 0.25)


def raise_last(items):
    """Clear every raise but one in the last place, drawing nothing."""
    return [i if n + 1 == len(items) or not raises(i) else (*i[:2], False)
            for n, i in enumerate(items)]


def random_accepted(rng):
    body = []
    for _ in range(rng.randrange(1, 4)):
        if rng.random() < 0.5:
            body.append(("own", random_section(rng)))
        else:
            body.append(("worker", rng.random() < 0.5,
                         raise_last([random_section(rng) for _ in range(rng.randrange(3))])))
    body = [("own", (*s[1][:2], False)) if s[0] == "own" and raises(s[1]) and n + 1 < len(body)
            else s for n, s in enumerate(body)]
    before = [rng.choice(["read", "write"]) for _ in range(rng.randrange(3))]
    return rng.randrange(1, 65), before, body


def one_edit(rng, program):
    """Delete, repeat, swap or replace one section statement, or drop a guard."""
    size, before, body = json.loads(json.dumps(program))
    def thaw(value):
        """Undo the round trip: only statement lists stay lists."""
        head = value[0]
        if head == "own":
            return "own", thaw(value[1])
        if head == "worker":
            return "worker", value[1], [thaw(v) for v in value[2]]
        if head == "locked":
            return "locked", [tuple(a) for a in value[1]], value[2]
        return tuple(value)
    body = [thaw(s) for s in body]
    lists = [s[2] for s in body if s[0] == "worker"]
    sections = [s[1] for s in body if s[0] == "own"] + [i for items in lists for i in items]
    acts = [s[1] for s in sections if s[1]]
    if lists and rng.random() < 0.15 or not acts:
        bare = ("bare", rng.choice(["read", "write"]))
        if lists:
            items = rng.choice(lists)
            items.insert(rng.randrange(len(items) + 1), bare)
        else:
            body.insert(rng.randrange(len(body) + 1), ("own", bare))
        return size, before, body
    chosen = rng.choice(acts)
    i = rng.randrange(len(chosen))
    how = rng.choice(["delete", "again", "swap", "replace"])
    if how == "delete":
        del chosen[i]
    elif how == "again":
        chosen.insert(i, chosen[i])
    elif how == "swap":
        j = rng.randrange(len(chosen))
        chosen[i], chosen[j] = chosen[j], chosen[i]
    else:
        chosen[i] = rng.choice([OPEN, CLOSE, UNCHANGED, READ, WRITE])
    return size, before, body


def main():
    rng = random.Random(20261227)
    tables = []

    def table(name, rows):
        tables.append({
            "name": name, "lean_fn": "lower", "call_style": "struct",
            "lean_input_type": "Program", "lean_output_type": "Option Lowered",
            "fields": [{"name": "bytes", "lean_kind": "int"},
                       {"name": "before", "lean_kind": "ctor"},
                       {"name": "body", "lean_kind": "ctor"}],
            "output_kind": "ctor", "expected_count": len(rows), "vectors": rows,
        })

    def chunked(name, rows, size=26):
        for n, i in enumerate(range(0, len(rows), size)):
            table(f"{name}_{n}", rows[i:i + size])

    chunked("short", [row(f"short_{i}", placed(i, b)) for i, b in enumerate(short_sections())])

    accepted, seen = [], set()
    while len(accepted) < 52:
        p = random_accepted(rng)
        if repr(p) not in seen:
            seen.add(repr(p))
            assert lower(p)[0]
            accepted.append(p)
    chunked("accepted", [row(f"accepted_{i}", p) for i, p in enumerate(accepted)])

    edited = []
    while len(edited) < 78:
        p = one_edit(rng, rng.choice(accepted))
        if repr(p) not in seen:
            seen.add(repr(p))
            edited.append(p)
    chunked("edited", [row(f"edited_{i}", p) for i, p in enumerate(edited)])

    def own(*body, raises=False):
        return "own", ("locked", list(body), raises)

    def worker(*items, declared=True):
        return "worker", declared, list(items)

    guarded = ("locked", [OPEN, WRITE, CLOSE], False)
    named = [
        ("guarded_write_then_read", (4, [], [own(OPEN, WRITE, CLOSE, READ)])),
        ("nothing_after_the_mutex", (4, [], [])),
        ("initialised_before_sharing", (8, ["write", "read"], [own(READ)])),
        ("bytes_zero", (0, [], [])),
        ("bytes_largest", (LIMIT - 1, [], [own(READ)])),
        ("bytes_past_largest", (LIMIT, [], [])),
        ("empty_section", (4, [], [own()])),
        ("empty_worker", (4, [], [worker()])),
        ("worker_then_entry", (4, [], [worker(guarded), own(READ)])),
        ("undeclared_worker", (4, [], [worker(guarded, declared=False)])),
        ("two_workers", (4, [], [worker(guarded), worker(guarded, guarded)])),
        ("worker_raises", (4, [], [worker(("locked", [READ], True)), own(READ)])),
        ("raise_then_another_section", (4, [], [own(raises=True), own(READ)])),
        ("section_then_a_raise", (4, [], [own(READ), own(raises=True)])),
        ("raise_then_a_second_raise", (4, [], [own(raises=True), own(raises=True)])),
        ("raise_then_a_worker", (4, [], [own(raises=True), worker(guarded)])),
        ("raise_then_a_bare_read", (4, [], [own(raises=True), ("own", ("bare", "read"))])),
        ("open_region_raise_then_another_section",
         (4, [], [own(OPEN, raises=True), own(READ)])),
        ("worker_then_a_raise", (4, [], [worker(guarded), own(raises=True)])),
        ("worker_raises_last", (4, [], [worker(guarded, ("locked", [READ], True))])),
        ("worker_raises_then_its_own_section",
         (4, [], [worker(("locked", [READ], True), guarded)])),
        ("worker_raises_then_its_own_bare_read",
         (4, [], [worker(("locked", [READ], True), ("bare", "read"))])),
        ("worker_raises_then_another_worker",
         (4, [], [worker(("locked", [READ], True)), worker(guarded)])),
        ("worker_and_entry_raise", (4, [], [worker(("locked", [READ], True)), own(raises=True)])),
        ("bare_read_after_the_mutex", (4, [], [("own", ("bare", "read"))])),
        ("bare_write_in_a_worker", (4, [], [worker(guarded, ("bare", "write"))])),
        ("read_only_region_twice", (4, [], [own(OPEN, READ, UNCHANGED, OPEN, UNCHANGED)])),
        ("write_then_read_only_region",
         (4, [], [own(OPEN, WRITE, CLOSE, OPEN, READ, UNCHANGED)])),
        ("borrow_spoils_the_region", (4, [], [own(OPEN, ("borrow", 0), UNCHANGED, ("drop", 0))])),
        ("borrow_name_reused_in_one_section",
         (4, [], [own(("borrow", 0), ("drop", 0), ("borrow", 0), ("drop", 0))])),
        ("borrow_name_reused_across_sections",
         (4, [], [own(("borrow", 0), ("drop", 0)), own(("borrow", 0), ("drop", 0))])),
        ("borrow_dropped_in_another_section", (4, [], [own(("borrow", 0)), own(("drop", 0))])),
        ("borrows_dropped_in_either_order",
         (4, [], [own(("borrow", 0), ("borrow", 1), ("drop", 0), ("drop", 1)),
                  own(("borrow", 0), ("borrow", 1), ("drop", 1), ("drop", 0))])),
    ]
    table("named", [row(i, p) for i, p in named])

    head = {"schema_version": 1, "module": "source_mutex_trace",
            "lean_module": "QCore.SourceMutexTrace", "lean_audit": "AuditSourceMutexTrace.lean"}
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
    json.loads(text)
    sys.stdout.write(text)
    programs = [placed(i, b) for i, b in enumerate(short_sections())]
    programs += accepted + edited + [p for _, p in named]
    results = [lower(p) for p in programs]
    print(f"{len(results)} rows: {sum(r is not None and r[0] for r in results)} accepted, "
          f"{sum(r is not None and not r[0] for r in results)} lowered and refused, "
          f"{sum(r is None for r in results)} not lowered", file=sys.stderr)


if __name__ == "__main__":
    main()
