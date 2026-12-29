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

Cards MUTEX-SOURCE-TRACE-FRAGMENT, MUTEX-RAISE-CONTINUES-THE-TRACE,
MUTEX-SOURCE-TRACE-WIDER-FRAGMENT, MUTEX-SOURCE-TRACE-NESTED-FORMS and
MUTEX-SOURCE-TRACE-REMAINING-FORMS;
MUTEX-FACT-USE-AFTER-OPEN-WRITE ends a fact at a write, and
MUTEX-SHARE-CHILD-FACT-REACH holds an assertion to a declared crossing. The rows are programs of the fragment
`QCore.SourceMutexTrace.Program`; `expected` is this script's own transcription
of `lower`. Neither side trusts it: `proof/QCore/Vectors/SourceMutexTraceVectors.lean`
decides every row against the Lean `lower`, and
`compiler/tests/source_mutex_trace_vectors.rs` renders every row to source text
and compares the compiled lowering and the checker's decision.

Tables: `short_*` every critical section of at most three statements without a
fact, and `facts_*` every one with a fact, exhaustive over the statements below
(the placements take turns: entry or worker, normal exit or raise, one payload
or two); `accepted_*` random accepted programs; `edited_*` one edit away from an
accepted program. The same with declared lock ranks and nested sections:
`nested_*` one nested section with a statement or two before, in and after it,
drawn from every such combination; `ranked_*` random accepted programs up to three
sections deep; `reranked_*` one edit away from one. `waits_*` such programs with one
to three announcements put in anywhere. `grows_*` random programs whose entry grows
a mutex over further payloads, most statements accepted. `workers_*` programs of the
earlier tables with workers put inside workers. `named` hand-picked boundaries.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import json
import random
import sys

LIMIT = 4294967296
# Each list element nests two JSON levels, and the Rust reader stops at 128.
LONGEST = 48
DEEPEST = 120
OPEN, CLOSE, UNCHANGED = ("openRegion",), ("closeRegion",), ("closeUnchanged",)


def read(r):
    return "touch", r, "read"


def write(r):
    return "touch", r, "write"


class Refused(Exception):
    """The lowering states no trace."""


def ends(line, ranked):
    """The statement ends its task: a section that raises, or holds one that does.
    Without ranks a nested section is never entered."""
    if line[0] == "locked":
        return line[3] or any(ends(x, ranked) for x in line[2])
    if line[0] == "nested":
        return ranked and (line[3] or any(ends(x, ranked) for x in line[2]))
    return False


def ranks_of(body):
    declared = [s[2] if len(s) > 2 else None for s in body if s[0] == "mutex"]
    return {m: rank for m, rank in enumerate(declared, 1) if rank is not None}


class Lowering:
    """Names are declaration numbers, from 1."""

    def __init__(self, sizes, ranks):
        self.sizes, self.payloads, self.ranks = sizes, 0, ranks
        self.guards = {}      # mutex -> its payloads, the declared one first
        self.predicate, self.minted = {}, 0  # mutex -> its invariant, latest
        self.about, self.current = {}, {}
        self.trace, self.ok = [], True
        self.guard = self.borrow = self.task = self.fact = 1
        self.waiting = set()  # (task, mutex): announced and not yet acquired

    def cell(self, r):
        return "mk", r, 0, self.sizes[r - 1]

    def resolve(self, r, reach):
        if not 1 <= r <= self.payloads or reach not in (None, r):
            raise Refused
        return self.cell(r)

    def guarded(self, r):
        return any(r in own for own in self.guards.values())

    def state(self, mutex):
        """The next invariant identity, now the one `mutex` closes with."""
        self.minted += 1
        self.predicate[mutex] = self.minted
        return self.minted

    def mint(self):
        self.fact += 1
        return self.fact - 1

    def names_resolve(self, mutex, body, visible):
        """All that is asked of a nested section in a program without ranks."""
        if mutex not in self.guards:
            raise Refused
        here = set()
        for line in body:
            if line[0] == "nested":
                self.names_resolve(line[1], line[2], visible | here)
            elif line[0] in ("touch", "grow"):
                self.resolve(line[1], None)
            elif line[0] == "borrow":
                if line[1] in here:
                    raise Refused
                self.resolve(line[2], None)
                here.add(line[1])
            elif line[0] == "drop" and line[1] not in visible | here:
                raise Refused
            elif line[0].endswith("Fact") and line[1] not in self.about:
                raise Refused
            elif line[0].startswith("wait") and line[1] not in self.guards:
                raise Refused

    def wait(self, task, mutex):
        if mutex not in self.guards:
            raise Refused
        self.waiting.add((task, mutex))
        self.trace.append(("registerWaiter", task, mutex))

    def section(self, task, reach, mutex, body, raises, held=(), relied=frozenset()):
        """`held` are the enclosing sections' mutexes, `relied` their facts."""
        if mutex not in self.guards:
            raise Refused
        if held:
            mine = self.ranks.get(mutex)
            self.ok &= mine is not None and all(
                h in self.ranks and self.ranks[h] < mine for h in held)
        guard, own = self.guard, self.guards[mutex]
        self.guard += 1
        self.waiting.discard((task, mutex))
        self.trace.append(("lock", task, mutex, guard))
        region, wrote, bound, live, known = None, set(), set(), {}, set()
        for at, act in enumerate(body):
            op = act[0]
            if op in ("closeRegion", "closeUnchanged"):
                if op == "closeRegion":
                    self.ok &= region is not None
                    self.trace.append(("closeInvariant", task, guard, self.predicate[mutex]))
                else:
                    if region is not True:
                        raise Refused
                    self.trace.append(("closeUnwritten", task, guard))
                known = {f for f in known if self.about[f] not in wrote}
                region, wrote = None, set()
                continue
            if op == "useFact":
                if act[1] not in self.current:
                    raise Refused
                self.ok &= act[1] in known | relied
                self.trace.append(("useFact", task, self.current[act[1]]))
                continue
            if op == "touch" and act[2] == "read":
                cell = self.resolve(act[1], reach)
                self.ok &= act[1] in own
                self.trace.append(("access", task, cell, "read", ("some", guard)))
                continue
            if op == "openRegion":
                self.ok &= region is None
                region = True
                self.trace.append(("openInvariant", task, guard))
                continue
            # Everything below ends the read-only reading of the region.
            if op == "nested":
                if self.ranks:
                    self.section(task, reach, *act[1:], held=(*held, mutex),
                                 relied=relied | known)
                    if ends(act, True) and (raises or at + 1 < len(body)):
                        raise Refused
                else:
                    self.names_resolve(act[1], act[2], bound)
                    self.ok = False
                    self.trace.append(("unsupportedConstruct", task))
            elif op == "touch":
                cell = self.resolve(act[1], reach)
                self.ok &= act[1] in own and region is not None
                wrote.add(act[1])
                known = {f for f in known if self.about[f] != act[1]}
                self.trace.append(("access", task, cell, "write", ("some", guard)))
            elif op == "borrow":
                if act[1] in bound:
                    raise Refused
                cell = self.resolve(act[2], reach)
                self.ok &= act[2] in own
                bound.add(act[1])
                live[act[1]] = self.borrow
                self.trace.append(("borrowUnderGuard", task, guard, cell, self.borrow))
                self.borrow += 1
            elif op == "drop":
                if act[1] not in live:
                    raise Refused
                self.trace.append(("endBorrow", task, live.pop(act[1])))
            elif op == "grow":
                cell = self.resolve(act[1], reach)
                self.ok &= task == 0 and region is not None and not self.guarded(act[1])
                own.append(act[1])
                wrote.add(act[1])
                known = {f for f in known if self.about[f] != act[1]}
                self.trace.append(("growProtection", task, guard, cell, self.state(mutex)))
            elif op == "wait":
                self.wait(task, act[1])
            elif op == "waitWith":
                if act[1] not in self.guards:
                    raise Refused
                self.ok = False
                self.trace.append(("unsupportedConstruct", task))
            else:
                assert op == "assertFact"
                if act[1] not in self.about:
                    raise Refused
                cell = self.resolve(self.about[act[1]], reach)
                self.ok &= self.about[act[1]] in own
                self.current[act[1]] = self.mint()
                known.add(act[1])
                self.trace.append(("assertFact", task, guard, cell, self.current[act[1]]))
            region = None if region is None else False
        self.ok &= region is None and not live
        self.trace.append(("errorExit" if raises else "unlock", task, guard))

    def items(self, task, reach, items):
        """One task's statements. A raise ends the task: nothing may follow."""
        for i, item in enumerate(items):
            self.item(task, reach, item)
            if ends(item, self.ranks) and i + 1 < len(items):
                raise Refused

    def item(self, task, reach, item):
        if item[0] == "bare":
            cell = self.resolve(item[1], reach)
            self.ok &= task == 0 and not self.guarded(item[1])
            self.trace.append(("access", task, cell, item[2], "none"))
        elif item[0] == "useFact":
            if item[1] not in self.current:
                raise Refused
            self.ok = False
            self.trace.append(("useFact", task, self.current[item[1]]))
        elif item[0] == "wait":
            self.wait(task, item[1])
        elif item[0] == "worker":
            if item[1] != "plain":
                _, named, mutex = item[1]
                if reach is not None or self.guards.get(mutex, [None])[0] != named:
                    raise Refused
                reach = named
            child = self.task
            self.task += 1
            self.trace.append(("spawn", task, child))
            self.items(child, reach, item[2])
            self.trace.append(("join", task, child))
        else:
            self.section(task, reach, *item[1:])

    def program(self, body):
        for i, stmt in enumerate(body):
            if stmt[0] == "payload":
                self.payloads += 1
            elif stmt[0] == "mutex":
                cell = self.resolve(stmt[1], None)
                self.ok &= not self.guarded(stmt[1])
                mutex = len(self.guards) + 1
                self.ok &= not self.ranks or mutex in self.ranks
                self.guards[mutex] = [stmt[1]]
                self.trace.append(("createMutex", 0, mutex, [cell], self.state(mutex)))
            elif stmt[0] == "fact":
                self.resolve(stmt[1], None)
                name = len(self.about) + 1
                self.about[name], self.current[name] = stmt[1], self.mint()
            elif stmt[0] == "own":
                self.item(0, None, stmt[1])
                if ends(stmt[1], self.ranks) and i + 1 < len(body):
                    raise Refused
            else:
                self.item(0, None, stmt)
        self.trace += [("destroyMutex", 0, m) for m in reversed(self.guards)]
        self.trace += [("destroy", 0, r) for r in range(self.payloads, 0, -1)]


def lower(body):
    sizes = [s[1] for s in body if s[0] == "payload"]
    ranks = ranks_of(body)
    if not all(0 < size < LIMIT for size in sizes) or any(k >= LIMIT for k in ranks.values()):
        return None
    state = Lowering(sizes, ranks)
    try:
        state.program(body)
    except Refused:
        return None
    return state.ok and not state.waiting, state.trace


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


def lines(body):
    """The Lean `List Line`: a nested section, or a plain statement."""
    return [("nested", x[1], lines(x[2]), x[3]) if x[0] == "nested" else ("act", x)
            for x in body]


def program(body):
    """The Lean `Program.body` of the short form this script works on."""
    def item(x):
        if x[0] == "worker":
            return *x[:2], [item(y) for y in x[2]]
        return ("locked", x[1], lines(x[2]), x[3]) if x[0] == "locked" else x

    def stmt(s):
        if s[0] == "mutex":
            rank = s[2] if len(s) > 2 else None
            return "mutex", s[1], "none" if rank is None else ("some", rank)
        if s[0] == "own":
            return "own", item(s[1])
        return item(s) if s[0] == "worker" else s
    return [stmt(s) for s in body]


def depth(value):
    if isinstance(value, dict):
        return 1 + depth(value["args"])
    return 1 + max(map(depth, value), default=0) if isinstance(value, list) else 0


def row(ident, body):
    result = lower(body)
    return {
        "id": ident,
        "input": {"body": encode(program(body))},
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
    return (*item[:3], False) if ends(item, False) else item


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


def nested_shapes():
    """One nested section, with up to two statements before it, up to two in it and
    one after it. Mutexes 1 and 2 guard payloads 1 and 2, with a fact about each."""
    known, use = ("assertFact", 1), ("useFact", 1)
    before = [[], [OPEN], [known], [("borrow", 0, 1)], [OPEN, write(1)], [known, OPEN],
              [OPEN, known]]
    alphabet = [OPEN, CLOSE, UNCHANGED, read(2), write(2), read(1), use, known,
                ("assertFact", 2), ("borrow", 0, 2), ("drop", 0)]
    inside = [[]] + [[a] for a in alphabet] + [[a, b] for a in alphabet for b in alphabet]
    after = [[], [CLOSE], [UNCHANGED], [use], [("useFact", 2)], [read(1)], [("drop", 0)],
             [CLOSE, use]]
    for front in before:
        for body in inside:
            for back in after:
                for inner in (False, True):
                    yield [*front, ("nested", 2, body, inner), *back]


def placed_nested(rng, body):
    """In the entry or a worker, usually under a fitting pair of ranks."""
    ranks = rng.choice([(1, 2)] * 8 + [(2, 1), (3, 3), (1, None), (None, 1), (None, None)])
    front = [("payload", 4), ("payload", 8), ("mutex", 1, ranks[0]), ("mutex", 2, ranks[1]),
             ("fact", 1), ("fact", 2)]
    section = ("locked", 1, body, rng.random() < 0.15)
    where = rng.choice(["own", "own", "plain", ("share", 1, 1)])
    return front + [("own", section) if where == "own" else ("worker", where, [section])]


def random_ranked(rng):
    """An accepted program whose mutexes are ranked and whose sections nest."""
    count = rng.randrange(2, 5)
    about = list(range(1, count + 1))
    rng.shuffle(about)
    ranks = rng.sample(range(10), count)
    facts = [rng.randrange(1, count + 1) for _ in range(rng.randrange(3))]
    body = [("payload", rng.randrange(1, 65)) for _ in range(count)]
    body += [("mutex", r, k) for r, k in zip(about, ranks)] + [("fact", r) for r in facts]

    def section(tag, mutex, reach, last, level, relied):
        """`last` allows the section to end its task."""
        own = about[mutex - 1] if reach in (None, about[mutex - 1]) else None
        above = [m for m in range(1, count + 1) if ranks[m - 1] > ranks[mutex - 1]]
        mine = [f for f, r in enumerate(facts, 1) if r == own]
        out, region, wrote, names, live, known = [], None, False, 0, [], set()

        def nest(last):
            return section("nested", rng.choice(above), reach, last, level + 1, relied | known)

        for _ in range(rng.randrange(4)):
            moves = [OPEN] if region is None else [CLOSE]
            moves += [UNCHANGED] * (region is True)
            moves += [("useFact", f) for f in sorted(known | relied)] * 2
            moves += ["nested"] * (3 * bool(above) * (level < 3))
            if own is not None:
                moves += [read(own), "borrow"] + ["drop"] * (2 * bool(live))
                moves += [write(own)] * (2 * (region is not None))
                moves += [("assertFact", f) for f in mine] * 2
            move = rng.choice(moves)
            if move == "nested":
                out.append(nest(False))
            elif move == "borrow":
                out.append(("borrow", names, own))
                live.append(names)
                names += 1
            elif move == "drop":
                out.append(("drop", live.pop()))
            else:
                out.append(move)
            if move == OPEN:
                region = True
            elif move in (CLOSE, UNCHANGED):
                known = set() if wrote else known
                region, wrote = None, False
            elif move[0] not in ("useFact",) and move != ("touch", own, "read"):
                region = None if region is None else False
                if move[0] == "touch":
                    wrote, known = True, set()
            if move[0] == "assertFact":
                known.add(move[1])
        if region is not None:
            out.append(CLOSE)
            known = set() if wrote else known
        out += [("drop", x) for x in live]
        if last and above and level < 3 and rng.random() < 0.4:
            return tag, mutex, [*out, nest(True)], False
        return tag, mutex, out, last and rng.random() < 0.4

    for n in range(tasks := rng.randrange(1, 4)):
        mutex = rng.randrange(1, count + 1)
        if rng.random() < 0.5:
            body.append(("own", section("locked", mutex, None, n + 1 == tasks, 1, frozenset())))
            continue
        shared = rng.random() < 0.3
        reach = about[mutex - 1] if shared else None
        size = rng.randrange(1, 3)
        body.append(("worker", ("share", reach, mutex) if shared else "plain",
                     [section("locked", rng.randrange(1, count + 1), reach, i + 1 == size, 1,
                              frozenset()) for i in range(size)]))
    return body


def nested_edit(rng, body):
    """One edit of a statement, a section or a rank of a ranked program."""
    def thaw(x):
        return [*x[:2], [thaw(y) for y in x[2]], x[3]] if x[0] in ("locked", "nested") else x

    def freeze(x):
        return (*x[:2], [freeze(y) for y in x[2]], x[3]) if isinstance(x, list) else x

    def inside(x):
        return [x] + [z for y in x[2] if isinstance(y, list) for z in inside(y)]

    out = [("own", thaw(s[1])) if s[0] == "own" else
           (*s[:2], [thaw(i) for i in s[2]]) if s[0] == "worker" else s for s in body]
    tasks = [[s[1]] if s[0] == "own" else s[2] for s in out if s[0] in ("own", "worker")]
    sections = [x for items in tasks for item in items for x in inside(item)]
    chosen = rng.choice(sections)
    how = rng.choice(["rank", "unrank", "unrank all", "mutex", "raise", "delete", "swap",
                      "insert", "insert", "insert", "wrap"])
    ranked = [i for i, s in enumerate(out) if s[0] == "mutex"]
    acts = chosen[2]
    if how == "rank":
        i = rng.choice(ranked)
        out[i] = (*out[i][:2], rng.randrange(10))
    elif how == "unrank":
        i = rng.choice(ranked)
        out[i] = out[i][:2]
    elif how == "unrank all":
        out = [s[:2] if s[0] == "mutex" else s for s in out]
    elif how == "mutex":
        chosen[1] = rng.randrange(1, len(ranked) + 1)
    elif how == "raise":
        chosen[3] = not chosen[3]
    elif how == "delete" and acts:
        del acts[rng.randrange(len(acts))]
    elif how == "swap" and len(acts) > 1:
        i, j = rng.sample(range(len(acts)), 2)
        acts[i], acts[j] = acts[j], acts[i]
    elif how == "wrap" and acts:
        i = rng.randrange(len(acts))
        acts[i] = ["nested", rng.randrange(1, len(ranked) + 1), [acts[i]], False]
    else:
        acts.insert(rng.randrange(len(acts) + 1), rng.choice(
            [OPEN, CLOSE, UNCHANGED, read(1), write(1), read(2), write(2), ("assertFact", 1),
             ("useFact", 1), ("useFact", 2), ("borrow", 0, 1), ("drop", 0)]))
    return [("own", freeze(s[1])) if s[0] == "own" else
            (*s[:2], [freeze(i) for i in s[2]]) if s[0] == "worker" else s for s in out]


def with_waits(rng, body):
    """One to three announcements put into a program, at any place it has."""
    def thaw(x):
        return [*x[:2], [thaw(y) for y in x[2]], x[3]] if x[0] in ("locked", "nested") else x

    def freeze(x):
        return (*x[:2], [freeze(y) for y in x[2]], x[3]) if isinstance(x, list) else x

    def bodies(x):
        return [x[2]] + [z for y in x[2] if isinstance(y, list) for z in bodies(y)]

    out = [["own", [thaw(s[1])]] if s[0] == "own" else
           [*s[:2], [thaw(i) for i in s[2]]] if s[0] == "worker" else s for s in body]
    mutexes = sum(s[0] == "mutex" for s in body)
    for _ in range(rng.choice([1, 1, 2, 3])):
        tasks = [s[-1] for s in out if isinstance(s, list)]
        sections = [z for items in tasks for x in items if isinstance(x, list)
                    for z in bodies(x)]
        act = ("wait", rng.randrange(1, mutexes + 1))
        if sections and rng.random() < 0.15:
            act = ("waitWith", act[1])
        elif rng.random() < 0.05:
            act = ("wait", mutexes + 1)
        if not tasks or (act[0] == "wait" and rng.random() < 0.2):
            out.insert(rng.randrange(len(out) + 1), ["own", [act]])
            continue
        where = rng.choice(sections) if sections and (act[0] == "waitWith" or
                                                      rng.random() < 0.5) else rng.choice(tasks)
        where.insert(rng.randrange(len(where) + 1), act)
    result = []
    for s in out:
        if s[0] == "own":
            result += [("own", freeze(x)) for x in s[1]]
        else:
            result.append((*s[:2], [freeze(x) for x in s[2]]) if s[0] == "worker" else s)
    return result


def random_growing(rng):
    """Two mutexes, or one, and more payloads than they are declared over. Statements
    are proposed at random and nearly always kept only where the fragment accepts
    the program so far; the ones about growth and the facts are proposed most."""
    payloads, mutexes = rng.randrange(2, 5), rng.randrange(1, 3)
    mutexes = min(mutexes, payloads - 1)
    ranked = rng.random() < 0.6
    front = [("payload", rng.randrange(1, 65)) for _ in range(payloads)]
    front += [("mutex", r, r) if ranked else ("mutex", r) for r in range(1, mutexes + 1)]
    front += [("fact", r) for r in range(1, payloads + 1)]

    def act():
        r = rng.randrange(1, payloads + 1)
        return rng.choice([OPEN, OPEN, CLOSE, UNCHANGED, read(r), write(r), ("grow", r),
                           ("grow", r), ("assertFact", r), ("assertFact", r), ("useFact", r),
                           ("useFact", r), ("borrow", rng.randrange(9), r),
                           ("drop", rng.randrange(9))])

    def tidy(body):
        """The section with its region closed and its borrows dropped."""
        region = [a for a in body if a in (OPEN, CLOSE, UNCHANGED)][-1:] == [OPEN]
        dropped = {a[1] for a in body if a[0] == "drop"}
        return body + [CLOSE] * region + [("drop", a[1]) for a in body
                                          if a[0] == "borrow" and a[1] not in dropped]

    def section(tag, mutex, wrap, size):
        body = []
        for _ in range(size):
            new = act()
            if tag == "locked" and mutex < mutexes and rng.random() < 0.15:
                new = section("nested", mutex + 1, lambda x, b=tuple(body): wrap(
                    ("locked", mutex, tidy([*b, x]), False)), 6)
            result = lower(wrap((tag, mutex, tidy([*body, new]), False)))
            if result and result[0] or rng.random() < 0.004:
                body.append(new)
        return tag, mutex, tidy(body), False

    out = list(front)
    for _ in range(rng.randrange(1, 4)):
        mutex = rng.randrange(1, mutexes + 1)
        if rng.random() < 0.7:
            out.append(("own", section("locked", mutex, lambda x: [*out, ("own", x)], 24)))
        else:
            crossing = rng.choice(["plain", "plain", ("share", mutex, mutex)])
            out.append(("worker", crossing, [section(
                "locked", mutex, lambda x: [*out, ("worker", crossing, [x])], 10)]))
    return out


def with_workers(rng, body):
    """One to three times, part of a worker's statements moved into a worker of its
    own; then, in half of them, one crossing or one statement changed."""
    def thaw(x):
        return [*x[:2], [thaw(y) for y in x[2]]] if x[0] == "worker" else x

    def freeze(x):
        return (*x[:2], [freeze(y) for y in x[2]]) if x[0] == "worker" else x

    def workers(items):
        return [z for x in items if x[0] == "worker" for z in [x, *workers(x[2])]]

    out = [thaw(s) for s in body]
    mutexes = [s[1] for s in body if s[0] == "mutex"]
    for _ in range(rng.randrange(1, 4)):
        chosen = rng.choice(workers(out))
        i, j = sorted(rng.choices(range(len(chosen[2]) + 1), k=2))
        chosen[2][i:j] = [["worker", "plain", chosen[2][i:j]]]
    if rng.random() < 0.5:
        chosen = rng.choice(workers(out))
        m = rng.randrange(1, len(mutexes) + 1)
        r = mutexes[m - 1] if rng.random() < 0.8 else rng.randrange(1, 4)
        if rng.random() < 0.6:
            chosen[1] = rng.choice(["plain", ("share", r, m), ("share", r, m)])
        else:
            chosen[2].insert(rng.randrange(len(chosen[2]) + 1), rng.choice(
                [("bare", r, "read"), ("wait", m), ("useFact", 1), ("locked", m, [], True),
                 ("locked", m, [read(r)], False)]))
    return [freeze(s) for s in out]


def grows(program):
    def inside(x):
        return x[0] == "grow" or x[0] in ("locked", "nested") and any(map(inside, x[2]))
    return any(inside(x) for s in program if s[0] in ("own", "worker")
               for x in ([s[1]] if s[0] == "own" else s[2]))


def main():
    rng = random.Random(20261227)
    tables = []

    def table(name, rows):
        tables.append({
            "name": name, "lean_fn": "lower", "call_style": "struct",
            "lean_input_type": "Program", "lean_output_type": "Option Lowered",
            "fields": [{"name": "body", "lean_kind": "ctor"}],
            "output_kind": "ctor", "lean_decide": "kernel", "expected_count": len(rows),
            "vectors": rows,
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
        return (result is None or len(result[1]) <= LONGEST) and \
            depth(encode(program(p))) <= DEEPEST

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

    # A stream of its own: the rows above keep their programs.
    rng = random.Random(20261228)
    shapes = list(nested_shapes())
    # Most combinations are refused, so each outcome has a quota.
    nested, quota = [], {True: 52, False: 104, None: 52}
    while any(quota.values()):
        p = placed_nested(rng, rng.choice(shapes))
        result = lower(p)
        outcome = result and result[0]
        if quota[outcome] and fresh(p):
            quota[outcome] -= 1
            nested.append(p)
    chunked("nested", nested)

    ranked = []
    while len(ranked) < 104:
        p = random_ranked(rng)
        deep = any(x[0] == "nested" for s in p if s[0] in ("own", "worker")
                   for item in ([s[1]] if s[0] == "own" else s[2]) for x in item[2])
        if deep and fresh(p):
            assert lower(p)[0], p
            ranked.append(p)
    chunked("ranked", ranked)

    reranked = []
    while len(reranked) < 208:
        p = nested_edit(rng, rng.choice(ranked))
        if fresh(p):
            reranked.append(p)
    chunked("reranked", reranked)

    # A stream of its own again.
    rng = random.Random(20261229)
    waits, quota = [], {True: 78, False: 104, None: 26}
    while any(quota.values()):
        p = with_waits(rng, rng.choice(accepted + ranked))
        result = lower(p)
        outcome = result and result[0]
        if quota[outcome] and fresh(p):
            quota[outcome] -= 1
            waits.append(p)
    chunked("waits", waits)

    # And again.
    rng = random.Random(20261230)
    growing, quota = [], {True: 104, False: 104, None: 26}
    grown = []
    while any(quota.values()):
        p = random_growing(rng)
        if grown and rng.random() < 0.7:
            p = nested_edit(rng, rng.choice(grown))
        result = lower(p)
        outcome = result and result[0]
        if grows(p) and quota[outcome] and fresh(p):
            quota[outcome] -= 1
            growing.append(p)
        if outcome and grows(p):
            grown.append(p)
    chunked("grows", growing)

    # And again.
    rng = random.Random(20261231)
    employing = [p for p in accepted + ranked + waits + growing
                 if any(s[0] == "worker" for s in p)]
    employed, quota = [], {True: 78, False: 78, None: 52}
    while any(quota.values()):
        p = with_workers(rng, rng.choice(employing))
        result = lower(p)
        outcome = result and result[0]
        if quota[outcome] and fresh(p):
            quota[outcome] -= 1
            employed.append(p)
    chunked("workers", employed)

    def nest(mutex, *body, raises=False):
        return "nested", mutex, list(body), raises

    def lock(mutex, *body, raises=False):
        return "locked", mutex, list(body), raises

    def own(*body, mutex=1, raises=False):
        return "own", lock(mutex, *body, raises=raises)

    def worker(*items, declared=True):
        return "worker", ("share", 1, 1) if declared else "plain", list(items)

    def share(r, m, *items):
        return "worker", ("share", r, m), list(items)

    def plain(*items):
        return worker(*items, declared=False)

    def bare(r, kind):
        return "bare", r, kind

    def wait(m):
        return "wait", m

    one = [("payload", 4), ("mutex", 1)]
    two = [("payload", 4), ("payload", 8), ("mutex", 1), ("mutex", 2)]
    fact = [*one, ("fact", 1)]
    # Ranks 1, 2, 3 on mutexes 1, 2, 3, and a fact about each payload.
    order = [*[("payload", 4)] * 3, *[("mutex", i, i) for i in (1, 2, 3)],
             *[("fact", i) for i in (1, 2, 3)]]
    flat = [*two, ("fact", 1), ("fact", 2)]
    known = ("assertFact", 1)
    use = ("useFact", 1)
    order2 = [*[("payload", 4)] * 3, ("mutex", 1, 1), ("mutex", 2, 2),
              *[("fact", i) for i in (1, 2, 3)]]
    grow, about3, use3 = ("grow", 3), ("assertFact", 3), ("useFact", 3)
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
        ("share_asserts_a_fact_about_its_payload",
         [*two, ("fact", 1), share(1, 1, lock(1, known, use))]),
        ("plain_worker_asserts_a_fact_about_either_payload",
         [*two, ("fact", 2), worker(lock(2, known, use), declared=False)]),
        ("share_asserts_a_fact_about_another_payload_in_a_nested_section",
         [*order, share(1, 1, lock(1, known, nest(2, ("assertFact", 2))))]),
        ("share_uses_its_fact_in_a_nested_section",
         [*order, share(1, 1, lock(1, known, nest(2, use)))]),
        # Lock ranks.
        ("ranked_without_nesting", [*order, own(read(1)), own(read(2), mutex=2)]),
        ("rank_zero_and_rank_largest",
         [*two[:2], ("mutex", 1, 0), ("mutex", 2, LIMIT - 1), own(nest(2))]),
        ("rank_past_largest", [("payload", 4), ("mutex", 1, LIMIT)]),
        ("ranks_equal", [*two[:2], ("mutex", 1, 7), ("mutex", 2, 7), own(nest(2))]),
        ("ranks_equal_without_nesting",
         [*two[:2], ("mutex", 1, 7), ("mutex", 2, 7), own(), own(mutex=2)]),
        ("ranks_fall", [*order, own(nest(1), mutex=2)]),
        ("first_mutex_unranked", [*two[:2], ("mutex", 1), ("mutex", 2, 1), own()]),
        ("last_mutex_unranked", [*two[:2], ("mutex", 1, 1), ("mutex", 2), own()]),
        ("nesting_without_a_rank", [*two, own(nest(2, read(2)))]),
        ("nesting_without_a_rank_names_no_mutex", [*two, own(nest(3))]),
        ("nesting_without_a_rank_reads_no_payload", [*two, own(nest(2, read(3)))]),
        ("nesting_without_a_rank_names_no_fact", [*two, own(nest(2, use))]),
        ("nesting_without_a_rank_checks_names_only",
         [*flat, own(nest(2, CLOSE, UNCHANGED, write(1), use, raises=True), read(1))]),
        ("nesting_without_a_rank_drops_an_outer_borrow",
         [*two, own(("borrow", 0, 1), nest(2, ("drop", 0)), ("drop", 0))]),
        ("nesting_without_a_rank_spoils_the_region", [*two, own(OPEN, nest(2), UNCHANGED)]),
        # Nested sections.
        ("three_deep", [*order, own(read(1), nest(2, read(2), nest(3, read(3)), read(2)),
                                    read(1))]),
        ("three_deep_past_a_middle_rank", [*order, own(nest(3, nest(2)))]),
        ("the_innermost_rank_is_compared_with_every_held_one",
         [*order, own(nest(3), nest(2, nest(3)), nest(2), mutex=1)]),
        ("nested_twice_in_a_row", [*order, own(nest(2), nest(2), nest(3))]),
        ("nested_in_the_same_mutex", [*order, own(nest(1))]),
        ("nested_under_an_undeclared_mutex", [*order, own(nest(4))]),
        ("nested_inside_an_open_region",
         [*order, own(OPEN, write(1), nest(2, OPEN, write(2), CLOSE), write(1), CLOSE)]),
        ("nested_spoils_the_region", [*order, own(OPEN, nest(2), UNCHANGED)]),
        ("nested_section_leaves_its_region_open", [*order, own(nest(2, OPEN))]),
        ("nested_section_writes_through_the_outer_region",
         [*order, own(OPEN, nest(2, write(2)), CLOSE)]),
        ("nested_section_reads_the_outer_payload", [*order, own(nest(2, read(1)))]),
        ("nested_section_reads_no_payload", [*order, own(nest(2, read(4)))]),
        ("nested_borrow_reuses_a_name",
         [*order, own(("borrow", 0, 1), nest(2, ("borrow", 0, 2), ("drop", 0)), ("drop", 0))]),
        ("nested_section_drops_the_outer_borrow",
         [*order, own(("borrow", 0, 1), nest(2, ("drop", 0)))]),
        ("nested_section_keeps_a_borrow", [*order, own(nest(2, ("borrow", 0, 2)))]),
        ("nested_fact_rests_on_the_enclosing_guard", [*order, own(known, nest(2, use))]),
        ("nested_fact_rests_on_the_outermost_guard",
         [*order, own(known, nest(2, nest(3, use)), use)]),
        ("nested_fact_the_enclosing_section_overwrote",
         [*order, own(known, OPEN, write(1), nest(2, use), CLOSE)]),
        ("nested_fact_reasserted_before_nesting",
         [*order, own(known, OPEN, write(1), known, nest(2, use), use, CLOSE)]),
        ("nested_fact_outlives_an_inner_write",
         [*order, own(known, nest(2, OPEN, write(2), use, CLOSE, use), use)]),
        ("nested_fact_does_not_outlive_its_section",
         [*order, own(nest(2, ("assertFact", 2)), ("useFact", 2))]),
        ("nested_fact_of_a_sibling_section",
         [*order, own(nest(2, ("assertFact", 2)), nest(3, ("useFact", 2)))]),
        ("nested_section_asserts_about_the_outer_payload", [*order, own(nest(2, known))]),
        # A raise inside a nested section.
        ("nested_raise_unwinds", [*order, own(nest(2, nest(3, raises=True)))]),
        ("nested_raise_in_a_worker_then_the_entry",
         [*order, worker(lock(1, nest(2, raises=True)), declared=False), own(nest(3))]),
        ("nested_raise_then_a_statement", [*order, own(nest(2, raises=True), read(1))]),
        ("nested_raise_then_a_nested_section",
         [*order, own(nest(2, raises=True), nest(3))]),
        ("nested_raise_then_a_statement_one_level_up",
         [*order, own(nest(2, nest(3, raises=True)), read(1))]),
        ("nested_raise_then_the_enclosing_raise",
         [*order, own(nest(2, raises=True), raises=True)]),
        ("nested_raise_then_the_raise_of_the_section_between",
         [*order, own(nest(2, nest(3, raises=True), raises=True))]),
        ("nested_raise_then_another_section", [*order, own(nest(2, raises=True)), own()]),
        ("nested_raise_then_the_worker_goes_on",
         [*order, worker(lock(1, nest(2, raises=True)), lock(1), declared=False)]),
        ("nested_raise_in_an_open_region", [*order, own(OPEN, nest(2, raises=True))]),
        ("nested_raise_under_a_live_borrow",
         [*order, own(("borrow", 0, 1), nest(2, raises=True))]),
        ("enclosing_raise_after_a_nested_section", [*order, own(nest(2), raises=True)]),
        # Announced acquisitions.
        ("wait_then_acquire", [*one, ("own", wait(1)), own(read(1))]),
        ("wait_twice_then_acquire", [*one, ("own", wait(1)), ("own", wait(1)), own()]),
        ("wait_never_acquired", [*one, ("own", wait(1))]),
        ("wait_after_the_last_section", [*one, own(), ("own", wait(1))]),
        ("wait_then_acquire_another_mutex", [*two, ("own", wait(1)), own(mutex=2)]),
        ("wait_for_two_mutexes",
         [*two, ("own", wait(1)), ("own", wait(2)), own(mutex=2), own()]),
        ("wait_before_the_mutex", [("payload", 4), ("own", wait(1)), ("mutex", 1), own()]),
        ("wait_by_the_entry_acquired_by_a_worker", [*one, ("own", wait(1)), worker(lock(1))]),
        ("wait_by_a_worker_acquired_by_the_entry", [*one, worker(wait(1)), own()]),
        ("wait_by_a_worker_acquired_by_another", [*one, worker(wait(1)), worker(lock(1))]),
        ("wait_by_two_tasks_both_acquire",
         [*one, ("own", wait(1)), worker(wait(1), lock(1)), own()]),
        ("wait_by_two_tasks_one_acquires",
         [*one, ("own", wait(1)), worker(wait(1), lock(1))]),
        ("wait_under_a_crossing_for_another_mutex",
         [*two, share(1, 1, wait(2), lock(2, OPEN, UNCHANGED))]),
        ("wait_then_a_section_that_raises", [*one, ("own", wait(1)), own(raises=True)]),
        ("wait_after_a_raise", [*one, own(raises=True), ("own", wait(1))]),
        ("wait_in_a_section_for_the_held_mutex", [*one, own(wait(1))]),
        ("wait_in_a_section_acquired_later", [*one, own(wait(1)), own()]),
        ("wait_in_a_section_for_the_other_mutex", [*two, own(wait(2)), own(mutex=2)]),
        ("wait_spoils_the_region", [*one, own(OPEN, wait(1), UNCHANGED), own()]),
        ("wait_in_an_open_region_with_a_declared_close",
         [*one, own(OPEN, wait(1), CLOSE), own()]),
        ("wait_then_a_nested_section", [*order, own(wait(2), nest(2, read(2)))]),
        ("wait_in_a_nested_section", [*order, own(nest(2, wait(3), nest(3)))]),
        ("wait_in_a_nested_section_never_acquired", [*order, own(nest(2, wait(3)))]),
        ("wait_does_not_change_the_rank_rule", [*order, own(wait(1), nest(1), mutex=2)]),
        ("wait_in_a_nested_section_without_a_rank", [*two, own(nest(2, wait(1)))]),
        ("wait_in_a_nested_section_without_a_rank_names_no_mutex",
         [*two, own(nest(2, wait(3)))]),
        ("condition_wait", [*one, own(("waitWith", 1))]),
        ("condition_wait_for_another_mutex", [*two, own(("waitWith", 2))]),
        ("condition_wait_names_no_mutex", [*one, own(("waitWith", 2))]),
        ("condition_wait_spoils_the_region", [*one, own(OPEN, ("waitWith", 1), UNCHANGED)]),
        ("condition_wait_in_a_nested_section_without_a_rank",
         [*two, own(nest(2, ("waitWith", 1)), ("waitWith", 1))]),
        # Growth. Mutexes 1 and 2 guard payloads 1 and 2; payload 3 is free.
        ("growth_keeps_a_fact_about_the_declared_payload",
         [*order2, own(known, OPEN, grow, use, CLOSE, use)]),
        ("growth_then_a_write_of_the_declared_payload",
         [*order2, own(known, OPEN, grow, write(1), use, CLOSE)]),
        ("growth_write_of_the_grown_payload_keeps_the_other_fact",
         [*order2, own(known, OPEN, grow, write(3), use, CLOSE, use)]),
        ("growth_then_a_fact_about_the_grown_payload",
         [*order2, own(OPEN, grow, about3, use3, CLOSE)]),
        ("growth_fact_ends_at_the_close", [*order2, own(OPEN, grow, about3, CLOSE, use3)]),
        ("growth_fact_ends_at_a_write", [*order2, own(OPEN, grow, about3, write(3), use3, CLOSE)]),
        ("growth_fact_outlives_a_later_write_of_the_other_payload",
         [*order2, own(OPEN, grow, CLOSE, about3, OPEN, write(1), use3, CLOSE, use3)]),
        ("growth_fact_before_the_growth", [*order2, own(about3, OPEN, grow, CLOSE)]),
        ("growth_in_a_closed_region", [*order2, own(grow)]),
        ("growth_after_the_close", [*order2, own(OPEN, CLOSE, grow)]),
        ("growth_without_a_close", [*order2, own(OPEN, grow)]),
        ("growth_is_no_read", [*order2, own(OPEN, grow, UNCHANGED)]),
        ("growth_over_the_own_payload", [*order2, own(OPEN, ("grow", 1), CLOSE)]),
        ("growth_over_another_mutex_payload", [*order2, own(OPEN, ("grow", 2), CLOSE)]),
        ("growth_twice", [*order2, own(OPEN, grow, grow, CLOSE)]),
        ("growth_again_in_a_later_section", [*order2, own(OPEN, grow, CLOSE),
                                             own(OPEN, grow, CLOSE)]),
        ("growth_over_no_payload", [*order2, own(OPEN, ("grow", 4), CLOSE)]),
        ("growth_over_a_payload_declared_later",
         [*one, own(OPEN, ("grow", 2), CLOSE), ("payload", 4)]),
        ("growth_by_a_worker", [*order2, worker(lock(1, OPEN, grow, CLOSE), declared=False)]),
        ("growth_by_a_worker_with_a_crossing", [*order2, worker(lock(1, OPEN, grow, CLOSE))]),
        ("growth_then_a_later_section_reads", [*order2, own(OPEN, grow, CLOSE), own(read(3))]),
        ("growth_then_a_worker_writes",
         [*order2, own(OPEN, grow, CLOSE),
          worker(lock(1, OPEN, write(3), CLOSE), declared=False)]),
        ("growth_then_the_other_mutex_reads",
         [*order2, own(OPEN, grow, CLOSE), own(read(3), mutex=2)]),
        ("growth_then_a_bare_read", [*order2, own(OPEN, grow, CLOSE), ("own", bare(3, "read"))]),
        ("growth_after_a_bare_write", [*order2, ("own", bare(3, "write")), own(OPEN, grow, CLOSE)]),
        ("growth_then_a_mutex_over_the_grown_payload",
         [*two, ("payload", 4), own(OPEN, grow, CLOSE), ("mutex", 3)]),
        ("growth_then_a_later_mutex",
         [*two, ("payload", 4), ("payload", 4), own(OPEN, grow, CLOSE), ("mutex", 4),
          own(OPEN, CLOSE, mutex=3), own(OPEN, CLOSE)]),
        ("growth_then_a_crossing_for_the_declared_payload",
         [*order2, own(OPEN, grow, CLOSE), worker(lock(1, read(1)))]),
        ("growth_then_a_crossing_for_the_grown_payload",
         [*order2, own(OPEN, grow, CLOSE), share(3, 1, lock(1, read(3)))]),
        ("growth_then_a_crossing_that_reads_the_grown_payload",
         [*order2, own(OPEN, grow, CLOSE), worker(lock(1, read(3)))]),
        ("growth_borrow_of_the_grown_payload",
         [*order2, own(OPEN, grow, ("borrow", 0, 3), CLOSE, ("drop", 0))]),
        ("growth_under_a_live_borrow",
         [*order2, own(("borrow", 0, 1), OPEN, grow, CLOSE, ("drop", 0))]),
        ("growth_then_a_raise", [*order2, own(OPEN, grow, CLOSE, raises=True)]),
        ("growth_in_a_nested_section",
         [*order2, own(OPEN, nest(2, OPEN, grow, CLOSE), CLOSE), own(read(3), mutex=2)]),
        ("growth_in_a_nested_section_then_the_outer_reads",
         [*order2, own(nest(2, OPEN, grow, CLOSE), read(3))]),
        ("growth_before_a_nested_section",
         [*order2, own(OPEN, grow, about3, nest(2, use3), use3, CLOSE)]),
        ("growth_in_a_nested_section_without_a_rank",
         [*two, own(nest(2, OPEN, ("grow", 2), CLOSE))]),
        ("growth_in_a_nested_section_without_a_rank_over_no_payload",
         [*two, own(nest(2, OPEN, grow, CLOSE))]),
        # Workers inside workers.
        ("worker_in_a_worker", [*one, plain(plain(guarded), lock(1, read(1)))]),
        ("worker_in_an_empty_worker", [*one, plain(plain())]),
        ("worker_three_deep_then_each_creator",
         [*one, plain(plain(plain(guarded), guarded), guarded), own(read(1))]),
        ("worker_siblings_in_a_worker", [*one, plain(plain(guarded), plain(guarded))]),
        ("worker_in_a_worker_raises_and_its_creator_goes_on",
         [*one, plain(plain(lock(1, raises=True)), guarded), own(read(1))]),
        ("worker_in_a_worker_goes_on_after_a_raise",
         [*one, plain(plain(lock(1, raises=True), guarded))]),
        ("worker_raises_then_creates_a_worker", [*one, plain(lock(1, raises=True), plain())]),
        ("worker_in_a_declaring_worker_reaches_its_payload", [*one, worker(plain(guarded))]),
        ("worker_in_a_declaring_worker_reaches_another_payload",
         [*two, worker(plain(lock(2, read(2))))]),
        ("worker_in_a_declaring_worker_asserts_about_another_payload",
         [*flat, worker(plain(lock(2, ("assertFact", 2))))]),
        ("worker_two_below_a_declaring_worker_reaches_another_payload",
         [*two, worker(plain(plain(lock(2, read(2)))))]),
        ("worker_in_a_declaring_worker_takes_the_other_mutex",
         [*two, worker(plain(lock(2, OPEN, UNCHANGED)))]),
        ("worker_declares_the_crossing_of_its_creator", [*one, worker(worker(guarded))]),
        ("worker_two_below_a_declaring_worker_declares",
         [*one, worker(plain(worker(guarded)))]),
        ("worker_in_a_plain_worker_declares", [*two, plain(worker(guarded), lock(2, read(2)))]),
        ("worker_in_a_plain_worker_declares_and_reaches_another_payload",
         [*two, plain(worker(lock(2, read(2))))]),
        ("worker_in_a_plain_worker_declares_the_wrong_mutex", [*two, plain(share(1, 2))]),
        ("worker_in_a_worker_reads_without_a_guard", [*one, plain(plain(bare(1, "read")))]),
        ("worker_in_a_worker_reads_an_unguarded_payload",
         [*one, ("payload", 4), plain(plain(bare(2, "read")))]),
        ("worker_in_a_worker_uses_a_fact", [*fact, plain(plain(use))]),
        ("worker_in_a_worker_announces_and_acquires", [*one, plain(plain(wait(1), lock(1)))]),
        ("worker_in_a_worker_announces_for_its_creator",
         [*one, plain(plain(wait(1)), lock(1))]),
        ("worker_announces_for_the_worker_it_creates",
         [*one, plain(wait(1), plain(lock(1)))]),
        ("worker_announces_around_the_worker_it_creates",
         [*one, plain(wait(1), plain(lock(1)), lock(1))]),
        ("worker_in_a_worker_grows",
         [*order2, plain(plain(lock(1, OPEN, grow, CLOSE)))]),
        ("worker_in_a_worker_nests_sections", [*order, plain(plain(lock(1, nest(2, read(2)))))]),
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
    programs = short + facts + accepted + edited + nested + ranked + reranked + \
        waits + growing + employed + [p for _, p in named]
    results = [lower(p) for p in programs]
    print(f"{len(results)} rows: {sum(r is not None and r[0] for r in results)} accepted, "
          f"{sum(r is not None and not r[0] for r in results)} lowered and refused, "
          f"{sum(r is None for r in results)} not lowered", file=sys.stderr)


if __name__ == "__main__":
    main()
