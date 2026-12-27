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

Cards MUTEX-SOURCE-TRACE-FRAGMENT, MUTEX-RAISE-CONTINUES-THE-TRACE and
MUTEX-SOURCE-TRACE-WIDER-FRAGMENT; MUTEX-FACT-USE-AFTER-OPEN-WRITE ends a fact at a
write. The rows are programs of the fragment
`QCore.SourceMutexTrace.Program`; `expected` is this script's own transcription
of `lower`. Neither side trusts it: `proof/QCore/Vectors/SourceMutexTraceVectors.lean`
decides every row against the Lean `lower`, and
`compiler/tests/source_mutex_trace_vectors.rs` renders every row to source text
and compares the compiled lowering and the checker's decision.

Tables: `short_*` every critical section of at most three statements without a
fact, and `facts_*` every one with a fact, exhaustive over the statements below
(the placements take turns: entry or worker, normal exit or raise, one payload
or two); `accepted_*` random accepted programs; `edited_*` one edit away from an
accepted program; `named` hand-picked boundaries.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import json
import random
import sys

LIMIT = 4294967296
# Each list element nests two JSON levels, and the Rust reader stops at 128.
LONGEST = 48
OPEN, CLOSE, UNCHANGED = ("openRegion",), ("closeRegion",), ("closeUnchanged",)


def read(r):
    return "touch", r, "read"


def write(r):
    return "touch", r, "write"


class Refused(Exception):
    """The lowering states no trace."""


def raises(item):
    return item[0] == "locked" and item[3]


class Lowering:
    """Names are declaration numbers, from 1."""

    def __init__(self, sizes):
        self.sizes, self.payloads = sizes, 0
        self.guards = {}      # mutex -> payload
        self.about, self.current = {}, {}
        self.trace, self.ok = [], True
        self.guard = self.borrow = self.task = self.fact = 1

    def cell(self, r):
        return "mk", r, 0, self.sizes[r - 1]

    def resolve(self, r, reach):
        if not 1 <= r <= self.payloads or reach not in (None, r):
            raise Refused
        return self.cell(r)

    def mint(self):
        self.fact += 1
        return self.fact - 1

    def section(self, task, reach, mutex, body, raises):
        if mutex not in self.guards:
            raise Refused
        guard, own = self.guard, self.guards[mutex]
        self.guard += 1
        self.trace.append(("lock", task, mutex, guard))
        region, wrote, bound, live, known = None, False, set(), {}, set()
        for act in body:
            op = act[0]
            if op in ("closeRegion", "closeUnchanged"):
                if op == "closeRegion":
                    self.ok &= region is not None
                    self.trace.append(("closeInvariant", task, guard, mutex))
                else:
                    if region is not True:
                        raise Refused
                    self.trace.append(("closeUnwritten", task, guard))
                known = set() if wrote else known
                region, wrote = None, False
                continue
            if op == "useFact":
                if act[1] not in self.current:
                    raise Refused
                self.ok &= act[1] in known
                self.trace.append(("useFact", task, self.current[act[1]]))
                continue
            if op == "touch" and act[2] == "read":
                cell = self.resolve(act[1], reach)
                self.ok &= act[1] == own
                self.trace.append(("access", task, cell, "read", ("some", guard)))
                continue
            if op == "openRegion":
                self.ok &= region is None
                region = True
                self.trace.append(("openInvariant", task, guard))
                continue
            # Everything below ends the read-only reading of the region.
            if op == "touch":
                cell = self.resolve(act[1], reach)
                self.ok &= act[1] == own and region is not None
                wrote, known = True, set()
                self.trace.append(("access", task, cell, "write", ("some", guard)))
            elif op == "borrow":
                if act[1] in bound:
                    raise Refused
                cell = self.resolve(act[2], reach)
                self.ok &= act[2] == own
                bound.add(act[1])
                live[act[1]] = self.borrow
                self.trace.append(("borrowUnderGuard", task, guard, cell, self.borrow))
                self.borrow += 1
            elif op == "drop":
                if act[1] not in live:
                    raise Refused
                self.trace.append(("endBorrow", task, live.pop(act[1])))
            else:
                assert op == "assertFact"
                if act[1] not in self.about:
                    raise Refused
                self.ok &= self.about[act[1]] == own
                self.current[act[1]] = self.mint()
                known.add(act[1])
                self.trace.append(("assertFact", task, guard, self.cell(self.about[act[1]]),
                                   self.current[act[1]]))
            region = None if region is None else False
        self.ok &= region is None and not live
        self.trace.append(("errorExit" if raises else "unlock", task, guard))

    def items(self, task, reach, items):
        """One task's statements. A raise ends the task: nothing may follow."""
        for i, item in enumerate(items):
            self.item(task, reach, item)
            if raises(item) and i + 1 < len(items):
                raise Refused

    def item(self, task, reach, item):
        if item[0] == "bare":
            cell = self.resolve(item[1], reach)
            self.ok &= task == 0 and item[1] not in self.guards.values()
            self.trace.append(("access", task, cell, item[2], "none"))
        elif item[0] == "useFact":
            if item[1] not in self.current:
                raise Refused
            self.ok = False
            self.trace.append(("useFact", task, self.current[item[1]]))
        else:
            self.section(task, reach, *item[1:])

    def program(self, body):
        for i, stmt in enumerate(body):
            if stmt[0] == "payload":
                self.payloads += 1
            elif stmt[0] == "mutex":
                cell = self.resolve(stmt[1], None)
                self.ok &= stmt[1] not in self.guards.values()
                mutex = len(self.guards) + 1
                self.guards[mutex] = stmt[1]
                self.trace.append(("createMutex", 0, mutex, [cell], mutex))
            elif stmt[0] == "fact":
                self.resolve(stmt[1], None)
                name = len(self.about) + 1
                self.about[name], self.current[name] = stmt[1], self.mint()
            elif stmt[0] == "own":
                self.item(0, None, stmt[1])
                if raises(stmt[1]) and i + 1 < len(body):
                    raise Refused
            else:
                reach = None
                if stmt[1] != "plain":
                    _, reach, mutex = stmt[1]
                    if self.guards.get(mutex) != reach:
                        raise Refused
                child = self.task
                self.task += 1
                self.trace.append(("spawn", 0, child))
                self.items(child, reach, stmt[2])
                self.trace.append(("join", 0, child))
        self.trace += [("destroyMutex", 0, m) for m in reversed(self.guards)]
        self.trace += [("destroy", 0, r) for r in range(self.payloads, 0, -1)]


def lower(body):
    sizes = [s[1] for s in body if s[0] == "payload"]
    if not all(0 < size < LIMIT for size in sizes):
        return None
    state = Lowering(sizes)
    try:
        state.program(body)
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


def row(ident, body):
    result = lower(body)
    return {
        "id": ident,
        "input": {"body": encode(body)},
        "expected": "none" if result is None else encode(("some", ("mk", *result))),
    }


def short_sections(facts):
    """Every section of at most three statements; borrow i binds name i. With
    `facts`, the ones over the smaller alphabet that state a fact statement."""
    def grow(prefix, names):
        if not facts or any(a[0].endswith("Fact") for a in prefix):
            yield prefix
        if len(prefix) == 3:
            return
        i = len(prefix)
        for act in [OPEN, CLOSE, UNCHANGED, read(0), write(0)]:
            yield from grow(prefix + [act], names)
        if facts:
            yield from grow(prefix + [("assertFact", 1)], names)
            yield from grow(prefix + [("useFact", 1)], names)
            return
        yield from grow(prefix + [("borrow", i, 0)], names + [i])
        for x in names or [0]:
            yield from grow(prefix + [("drop", x)], names)
    yield from grow([], [])


def placed(index, body):
    """Mutex 1 guards payload 1, or payload 2 beside a second mutex."""
    two = index // 8 % 2 == 1
    r = 2 if two else 1
    body = [(*a[:-1], r) if a[0] == "borrow" else (a[0], r, a[2]) if a[0] == "touch" else a
            for a in body]
    front = [("payload", 8), ("payload", 4), ("mutex", 2), ("mutex", 1)] if two else \
        [("payload", 4), ("mutex", 1)]
    if any(a[0].endswith("Fact") for a in body):
        front.append(("fact", r))
    section = ("locked", 1, body, index % 4 >= 2)
    crossing = ("share", r, 1) if index % 8 >= 4 else "plain"
    return front + [("own", section) if index % 2 == 0 else ("worker", crossing, [section])]


def random_section(rng, mutex, own, facts):
    """An accepted section. `own` is None where nothing may be reached."""
    body, region, wrote, names, live, known = [], None, False, 0, [], set()
    if own is None:
        return "locked", mutex, [OPEN, UNCHANGED] * rng.randrange(2), False
    for _ in range(rng.randrange(1, 7)):
        moves = [read(own), "borrow"] + ["drop"] * (2 * bool(live))
        moves += [OPEN, OPEN] if region is None else [write(own), write(own), CLOSE]
        moves += [UNCHANGED] * (2 * (region is True))
        moves += [("assertFact", f) for f in facts] + [("useFact", f) for f in sorted(known)] * 2
        move = rng.choice(moves)
        if move == "borrow":
            body.append(("borrow", names, own))
            live.append(names)
            names += 1
        elif move == "drop":
            body.append(("drop", live.pop(rng.randrange(len(live)))))
        else:
            body.append(move)
        if move[0] == "assertFact":
            known.add(move[1])
        if move == OPEN:
            region = True
        elif move in (CLOSE, UNCHANGED):
            known = set() if wrote else known
            region, wrote = None, False
        elif move != read(own) and move[0] != "useFact" and region is not None:
            region = False
            if move == write(own):
                wrote, known = True, set()
    if region is not None:
        body.append(rng.choice([CLOSE, UNCHANGED]) if region else CLOSE)
        # Only a drop may follow.
    while live:
        body.append(("drop", live.pop(rng.randrange(len(live)))))
    return "locked", mutex, body, rng.random() < 0.25


def settle(item):
    return (*item[:3], False) if raises(item) else item


def random_accepted(rng):
    body, guards, facts, payloads = [], {}, [], 0

    def section(reach=None):
        mutex = rng.choice(sorted(guards))
        own = guards[mutex]
        if reach not in (None, own):
            own = None
        return random_section(rng, mutex, own,
                              [f for f, r in enumerate(facts, 1) if r == own])

    for _ in range(rng.randrange(5, 11)):
        free = [r for r in range(1, payloads + 1) if r not in guards.values()]
        moves = ["payload"] * (1 + 3 * (payloads == 0))
        moves += ["mutex"] * (4 * bool(free)) + ["bare"] * (2 * bool(free))
        moves += ["fact"] * (2 * bool(payloads)) + ["own", "own", "worker", "worker"] * bool(guards)
        move = rng.choice(moves)
        if move == "payload":
            payloads += 1
            body.append(("payload", rng.randrange(1, 65)))
        elif move == "mutex":
            guards[len(guards) + 1] = rng.choice(free)
            body.append(("mutex", guards[len(guards)]))
        elif move == "bare":
            body.append(("own", ("bare", rng.choice(free), rng.choice(["read", "write"]))))
        elif move == "fact":
            facts.append(rng.randrange(1, payloads + 1))
            body.append(("fact", facts[-1]))
        elif move == "own":
            body.append(("own", section()))
        else:
            mutex = rng.choice(sorted(guards))
            shared = rng.random() < 0.5
            crossing = ("share", guards[mutex], mutex) if shared else "plain"
            items = [section(guards[mutex] if shared else None) for _ in range(rng.randrange(3))]
            body.append(("worker", crossing, [settle(i) for i in items[:-1]] + items[-1:]))
    return [("own", settle(s[1])) if s[0] == "own" and n + 1 < len(body) else s
            for n, s in enumerate(body)]


def one_edit(rng, body):
    """One edit of one section statement, or of one task or scope statement."""
    # Mutable copies of the lists only; statements stay tuples.
    body = [("own", (*s[1][:2], list(s[1][2]), s[1][3])) if s[0] == "own" and s[1][0] == "locked"
            else (*s[:2], [(*i[:2], list(i[2]), i[3]) for i in s[2]]) if s[0] == "worker"
            else s for s in body]
    lists = [s[2] for s in body if s[0] == "worker"]
    sections = [s[1] for s in body if s[0] == "own" and s[1][0] == "locked"]
    sections += [i for items in lists for i in items]
    acts = [s[2] for s in sections if s[2]]
    names = range(1, 4)
    if acts and rng.random() < 0.6:
        chosen = rng.choice(acts)
        i = rng.randrange(len(chosen))
        how = rng.choice(["delete", "again", "swap", "replace", "rename"])
        if how == "delete":
            del chosen[i]
        elif how == "again":
            chosen.insert(i, chosen[i])
        elif how == "swap":
            j = rng.randrange(len(chosen))
            chosen[i], chosen[j] = chosen[j], chosen[i]
        elif how == "rename" and chosen[i][0] in ("touch", "assertFact", "useFact"):
            chosen[i] = (chosen[i][0], rng.choice(names), *chosen[i][2:])
        else:
            chosen[i] = rng.choice([OPEN, CLOSE, UNCHANGED, read(1), write(1), read(2),
                                    ("assertFact", 1), ("useFact", 1), ("borrow", 9, 1)])
        return body
    how = rng.choice(["delete", "swap", "insert", "mutex", "crossing", "inside"])
    i = rng.randrange(len(body))
    if how == "delete":
        del body[i]
    elif how == "swap":
        j = rng.randrange(len(body))
        body[i], body[j] = body[j], body[i]
    elif how == "inside" and lists:
        items = rng.choice(lists)
        items.insert(rng.randrange(len(items) + 1),
                     rng.choice([("bare", rng.choice(names), "read"),
                                 ("bare", rng.choice(names), "write"),
                                 ("useFact", rng.choice(names))]))
    elif how == "mutex" and sections:
        old = rng.choice(sections)
        new = ("locked", rng.choice(names), *old[2:])
        for n, s in enumerate(body):
            if s[0] == "own" and s[1] is old:
                body[n] = ("own", new)
        for items in lists:
            items[:] = [new if item is old else item for item in items]
    elif how == "crossing" and lists:
        n = rng.choice([n for n, s in enumerate(body) if s[0] == "worker"])
        body[n] = ("worker", rng.choice(["plain", ("share", rng.choice(names),
                                                   rng.choice(names))]), body[n][2])
    else:
        body.insert(i, rng.choice([("mutex", rng.choice(names)), ("fact", rng.choice(names)),
                                   ("payload", 4), ("own", ("useFact", rng.choice(names))),
                                   ("own", ("bare", rng.choice(names), "read")),
                                   ("own", ("bare", rng.choice(names), "write"))]))
    return body


def main():
    rng = random.Random(20261227)
    tables = []

    def table(name, rows):
        tables.append({
            "name": name, "lean_fn": "lower", "call_style": "struct",
            "lean_input_type": "Program", "lean_output_type": "Option Lowered",
            "fields": [{"name": "body", "lean_kind": "ctor"}],
            "output_kind": "ctor", "expected_count": len(rows), "vectors": rows,
        })

    def chunked(name, programs, size=26):
        rows = [row(f"{name}_{i}", p) for i, p in enumerate(programs)]
        for n, i in enumerate(range(0, len(rows), size)):
            table(f"{name}_{n}", rows[i:i + size])

    short = [placed(i, b) for i, b in enumerate(short_sections(False))]
    facts = [placed(i, b) for i, b in enumerate(short_sections(True))]
    chunked("short", short)
    chunked("facts", facts)

    seen = set()

    def fresh(p):
        """A new program of this route, short enough for the vector reader."""
        if repr(p) in seen or not any(s[0] == "mutex" for s in p):
            return False
        seen.add(repr(p))
        result = lower(p)
        return result is None or len(result[1]) <= LONGEST

    accepted = []
    while len(accepted) < 78:
        p = random_accepted(rng)
        if fresh(p):
            assert lower(p)[0], p
            accepted.append(p)
    chunked("accepted", accepted)

    edited = []
    while len(edited) < 182:
        p = one_edit(rng, rng.choice(accepted))
        if fresh(p):
            edited.append(p)
    chunked("edited", edited)

    def lock(mutex, *body, raises=False):
        return "locked", mutex, list(body), raises

    def own(*body, mutex=1, raises=False):
        return "own", lock(mutex, *body, raises=raises)

    def worker(*items, declared=True):
        return "worker", ("share", 1, 1) if declared else "plain", list(items)

    def share(r, m, *items):
        return "worker", ("share", r, m), list(items)

    def bare(r, kind):
        return "bare", r, kind

    one = [("payload", 4), ("mutex", 1)]
    two = [("payload", 4), ("payload", 8), ("mutex", 1), ("mutex", 2)]
    fact = [*one, ("fact", 1)]
    known = ("assertFact", 1)
    use = ("useFact", 1)
    guarded = lock(1, OPEN, write(1), CLOSE)
    named = [
        ("guarded_write_then_read", [*one, own(OPEN, write(1), CLOSE, read(1))]),
        ("nothing_after_the_mutex", one),
        ("initialised_before_sharing",
         [("payload", 8), ("own", bare(1, "write")), ("own", bare(1, "read")), ("mutex", 1),
          own(read(1))]),
        ("bytes_zero", [("payload", 0), ("mutex", 1)]),
        ("bytes_largest", [("payload", LIMIT - 1), ("mutex", 1), own(read(1))]),
        ("bytes_past_largest", [("payload", LIMIT), ("mutex", 1)]),
        ("empty_section", [*one, own()]),
        ("empty_worker", [*one, worker()]),
        ("worker_then_entry", [*one, worker(guarded), own(read(1))]),
        ("undeclared_worker", [*one, worker(guarded, declared=False)]),
        ("two_workers", [*one, worker(guarded), worker(guarded, guarded)]),
        ("worker_raises", [*one, worker(lock(1, read(1), raises=True)), own(read(1))]),
        ("raise_then_another_section", [*one, own(raises=True), own(read(1))]),
        ("section_then_a_raise", [*one, own(read(1)), own(raises=True)]),
        ("raise_then_a_second_raise", [*one, own(raises=True), own(raises=True)]),
        ("raise_then_a_worker", [*one, own(raises=True), worker(guarded)]),
        ("raise_then_a_bare_read", [*one, own(raises=True), ("own", bare(1, "read"))]),
        ("open_region_raise_then_another_section",
         [*one, own(OPEN, raises=True), own(read(1))]),
        ("worker_then_a_raise", [*one, worker(guarded), own(raises=True)]),
        ("worker_raises_last", [*one, worker(guarded, lock(1, read(1), raises=True))]),
        ("worker_raises_then_its_own_section",
         [*one, worker(lock(1, read(1), raises=True), guarded)]),
        ("worker_raises_then_its_own_bare_read",
         [*one, worker(lock(1, read(1), raises=True), bare(1, "read"))]),
        ("worker_raises_then_another_worker",
         [*one, worker(lock(1, read(1), raises=True)), worker(guarded)]),
        ("worker_and_entry_raise",
         [*one, worker(lock(1, read(1), raises=True)), own(raises=True)]),
        ("bare_read_after_the_mutex", [*one, ("own", bare(1, "read"))]),
        ("bare_write_in_a_worker", [*one, worker(guarded, bare(1, "write"))]),
        ("read_only_region_twice", [*one, own(OPEN, read(1), UNCHANGED, OPEN, UNCHANGED)]),
        ("write_then_read_only_region",
         [*one, own(OPEN, write(1), CLOSE, OPEN, read(1), UNCHANGED)]),
        ("borrow_spoils_the_region",
         [*one, own(OPEN, ("borrow", 0, 1), UNCHANGED, ("drop", 0))]),
        ("borrow_name_reused_in_one_section",
         [*one, own(("borrow", 0, 1), ("drop", 0), ("borrow", 0, 1), ("drop", 0))]),
        ("borrow_name_reused_across_sections",
         [*one, own(("borrow", 0, 1), ("drop", 0)), own(("borrow", 0, 1), ("drop", 0))]),
        ("borrow_dropped_in_another_section", [*one, own(("borrow", 0, 1)), own(("drop", 0))]),
        ("borrows_dropped_in_either_order",
         [*one, own(("borrow", 0, 1), ("borrow", 1, 1), ("drop", 0), ("drop", 1)),
          own(("borrow", 0, 1), ("borrow", 1, 1), ("drop", 1), ("drop", 0))]),
        # Several payloads and mutexes.
        ("no_declaration", []),
        ("payloads_without_a_mutex",
         [("payload", 4), ("payload", 8), ("own", bare(2, "write")), ("own", bare(1, "read"))]),
        ("each_mutex_reaches_its_payload",
         [*two, own(read(1)), own(OPEN, write(2), CLOSE, mutex=2)]),
        ("mutexes_over_payloads_crosswise",
         [("payload", 4), ("payload", 8), ("mutex", 2), ("mutex", 1), own(read(2)),
          own(read(1), mutex=2)]),
        ("read_under_the_other_mutex", [*two, own(read(2))]),
        ("write_under_the_other_mutex", [*two, own(OPEN, write(2), CLOSE)]),
        ("borrow_under_the_other_mutex", [*two, own(("borrow", 0, 2), ("drop", 0))]),
        ("read_of_an_unguarded_payload_with_a_guard",
         [("payload", 4), ("payload", 8), ("mutex", 1), own(read(2))]),
        ("bare_access_beside_a_mutex",
         [("payload", 4), ("payload", 8), ("mutex", 1), ("own", bare(2, "write")),
          own(read(1)), ("own", bare(2, "read"))]),
        ("bare_access_of_the_second_guarded_payload", [*two, ("own", bare(2, "read"))]),
        ("worker_reads_an_unguarded_payload",
         [("payload", 4), ("payload", 8), ("mutex", 1), worker(bare(2, "read"),
                                                               declared=False)]),
        ("two_mutexes_over_one_payload", [*one, ("mutex", 1)]),
        ("mutex_declared_after_a_worker",
         [*one, worker(guarded), ("payload", 8), ("mutex", 2), own(read(2), mutex=2)]),
        ("payload_used_before_its_declaration",
         [*one, ("own", bare(2, "read")), ("payload", 8)]),
        ("mutex_used_before_its_declaration",
         [("payload", 4), own(read(1)), ("mutex", 1)]),
        ("mutex_over_a_later_payload", [("mutex", 1), ("payload", 4)]),
        ("declaration_after_a_raise", [*one, own(raises=True), ("payload", 8)]),
        ("share_names_the_other_mutex", [*two, share(1, 2)]),
        ("share_names_no_mutex", [*two, share(1, 3)]),
        ("share_names_no_payload", [*two, share(3, 1)]),
        ("share_reads_another_payload", [*two, share(1, 1, lock(2, read(2)))]),
        ("share_locks_another_mutex", [*two, share(1, 1, lock(2, OPEN, UNCHANGED))]),
        ("share_reads_another_payload_bare",
         [("payload", 4), ("payload", 8), ("mutex", 1), share(1, 1, bare(2, "read"))]),
        ("plain_worker_uses_both_mutexes",
         [*two, worker(lock(1, read(1)), lock(2, read(2)), declared=False)]),
        # Guard-scoped facts.
        ("fact_used_in_its_section", [*fact, own(known, use)]),
        ("fact_never_asserted", [*fact, own(use)]),
        ("fact_used_after_its_section", [*fact, own(known), own(use)]),
        ("fact_used_outside_every_section", [*fact, own(known), ("own", use)]),
        ("fact_reasserted_after_reacquisition", [*fact, own(known), own(known, use)]),
        ("fact_asserted_twice", [*fact, own(known, known, use)]),
        ("fact_survives_an_unwritten_region",
         [*fact, own(known, OPEN, read(1), UNCHANGED, use)]),
        ("fact_survives_a_declared_close_without_a_write",
         [*fact, own(known, OPEN, read(1), CLOSE, use)]),
        ("fact_ends_at_a_written_close", [*fact, own(known, OPEN, write(1), CLOSE, use)]),
        ("fact_used_after_a_write_in_the_open_region",
         [*fact, own(known, OPEN, write(1), use, CLOSE)]),
        ("fact_reasserted_after_a_write_in_the_open_region",
         [*fact, own(known, OPEN, write(1), known, use, CLOSE)]),
        ("fact_used_after_a_second_write",
         [*fact, own(OPEN, write(1), known, write(1), use, CLOSE)]),
        ("fact_used_between_the_open_and_the_write",
         [*fact, own(known, OPEN, use, write(1), CLOSE)]),
        ("fact_not_reasserted_beside_one_that_is",
         [*fact, ("fact", 1), own(known, ("assertFact", 2), OPEN, write(1), known, use,
                                  ("useFact", 2), CLOSE)]),
        ("fact_about_another_payload_survives_a_write",
         [*two, ("fact", 1), own(known, use), own(OPEN, write(2), CLOSE, mutex=2),
          own(known, use)]),
        ("fact_asserted_after_a_write_ends_at_the_close",
         [*fact, own(OPEN, write(1), known, CLOSE, use)]),
        ("fact_reasserted_after_a_written_close",
         [*fact, own(known, OPEN, write(1), CLOSE, known, use)]),
        ("fact_use_keeps_the_region_read_only", [*fact, own(known, OPEN, use, UNCHANGED)]),
        ("fact_assertion_spoils_the_region", [*fact, own(OPEN, known, UNCHANGED)]),
        ("fact_about_the_other_payload", [*two, ("fact", 2), own(known)]),
        ("fact_under_the_second_mutex", [*two, ("fact", 2), own(known, use, mutex=2)]),
        ("fact_before_its_mutex", [("payload", 4), ("fact", 1), ("mutex", 1), own(known, use)]),
        ("fact_about_an_unguarded_payload",
         [("payload", 4), ("payload", 8), ("mutex", 1), ("fact", 2), own(known)]),
        ("fact_about_no_payload", [*one, ("fact", 2)]),
        ("fact_not_declared", [*one, own(known)]),
        ("two_facts_about_one_payload",
         [*fact, ("fact", 1), own(known, ("assertFact", 2), use, ("useFact", 2))]),
        ("one_of_two_facts_asserted", [*fact, ("fact", 1), own(known, ("useFact", 2))]),
        ("fact_asserted_by_a_worker_used_by_the_entry", [*fact, worker(lock(1, known)), own(use)]),
        ("fact_asserted_by_the_entry_used_by_a_worker", [*fact, own(known), worker(lock(1, use))]),
        ("fact_used_by_a_worker", [*fact, worker(lock(1, known, use))]),
        ("fact_used_by_a_worker_outside_its_section", [*fact, worker(lock(1, known), use)]),
        ("share_asserts_a_fact_about_another_payload",
         [*two, ("fact", 2), share(1, 1, lock(2, known, use))]),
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
    programs = short + facts + accepted + edited + [p for _, p in named]
    results = [lower(p) for p in programs]
    print(f"{len(results)} rows: {sum(r is not None and r[0] for r in results)} accepted, "
          f"{sum(r is not None and not r[0] for r in results)} lowered and refused, "
          f"{sum(r is None for r in results)} not lowered", file=sys.stderr)


if __name__ == "__main__":
    main()
