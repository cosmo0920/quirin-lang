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

"""Generate crates/qcore-core/tests/vectors/task_ledger.vectors.json.

Card TASK-TRACE-LEDGER-ACCEPTANCE. A row is a list of ledger steps on a new
ledger; `expected` is every step's reply, and then the state of each probed
identity as a resource and as a task. A refused step changes nothing and the row
goes on. `expected` is this script's own transcription of `ScopedTaskLedger`.
Neither side trusts it: `QCore.Vectors.TaskLedgerVectors` decides every row in
Lean, and `compiler/tests/task_ledger_vectors.rs` in Rust.

Tables: `named_*` one short history per refusal and per boundary; `random_*`
random histories, two thirds of whose steps are chosen to fit the state.

Usage: python3 make_ledger_vectors.py > <vectors.json>   (deterministic)
"""

import copy
import json
import random
import sys

WHOLE, READERS, WRITERS = 1024, 2, 2


class Refused(Exception):
    pass


def refuse(*reason):
    raise Refused(list(reason))


def holder_key(entry):
    return (entry[0][0] == "pending", entry[0][1])


class Ledger:
    def __init__(self):
        self.tasks = {0: {"phase": "active", "scopes": [], "capsule": None}}
        self.scopes, self.reservations, self.handles, self.resources = {}, {}, {}, {}

    # -- shared checks
    def active(self, t):
        if t not in self.tasks:
            refuse("unknownTask", t)
        if self.tasks[t]["phase"] != "active":
            refuse("inactiveTask", t)

    def owned_scope(self, t, s):
        self.active(t)
        if s not in self.scopes:
            refuse("unknownScope", s)
        if self.scopes[s]["owner"] != t:
            refuse("wrongScopeOwner", s)
        if not self.scopes[s]["active"]:
            refuse("closedScope", s)

    def pending(self, t, n):
        self.active(t)
        if n not in self.reservations:
            refuse("unknownReservation", n)
        record = self.reservations[n]
        if record["creator"] != t:
            refuse("wrongCreator")
        if record["state"] != "pending":
            refuse("reservationResolved", n)
        self.owned_scope(t, record["scope"])
        return record

    @staticmethod
    def out(kind, r, state):
        committed = [h[1] for h, _ in state[2] if h[0] == "borrower"]
        if kind == "loaned":
            return ["loanOutstanding", r, sum(s for _, s in state[2]), committed]
        return ["leaseOutstanding", r, [g for _, g in state[2]], committed]

    # -- shares and leases
    def transfer(self, kind, creator, holder, r, amount):
        """Record one share or lease; the two differ in what they admit."""
        other = {"loaned": "leased", "leased": "loaned"}[kind]
        if kind == "loaned" and not 0 < amount <= WHOLE:
            refuse("invalidShare", r, amount)
        if kind == "leased" and amount[1] <= amount[0]:
            refuse("invalidLease", r, amount)
        state = self.resources.get(r)
        if state == ["live", ["task", creator]]:
            held = []
        elif state and state[0] == kind and state[1] == creator:
            held = state[2]
        elif state and state[0] == other and state[1] == creator:
            refuse(*self.out(other, r, state))
        else:
            refuse("notCustodian", creator, r)
        if kind == "loaned":
            if len(held) >= READERS:
                refuse("tooManyReaders", r)
            lent = sum(s for _, s in held)
            if lent + amount > WHOLE:
                refuse("shareExceedsAuthority", r, lent, amount)
        else:
            if len(held) >= WRITERS:
                refuse("tooManyWriters", r)
            for _, (low, high) in held:
                if max(low, amount[0]) < min(high, amount[1]):
                    refuse("overlappingLeases", r, amount, (low, high))
        if any(h == holder for h, _ in held):
            refuse("duplicateCapture", r)
        self.resources[r] = [kind, creator, sorted(held + [(holder, amount)], key=holder_key)]

    def reclaim(self, kind, owner, holder, r, amount):
        state = self.resources.get(r)
        if not (state and state[0] == kind and state[1] == owner and (holder, amount) in state[2]):
            refuse({"loaned": "loanNotOutstanding", "leased": "leaseNotOutstanding"}[kind], r)
        rest = [e for e in state[2] if e != (holder, amount)]
        self.resources[r] = [kind, owner, rest] if rest else ["live", ["task", owner]]

    def give(self, resources, custodian):
        for r in resources:
            self.resources[r] = ["live", custodian]

    @staticmethod
    def unique(resources):
        for i, r in enumerate(resources):
            if r in resources[:i]:
                refuse("duplicateCapture", r)

    # -- steps
    def use(self, t, r):
        self.active(t)
        state = self.resources.get(r)
        if state and state[0] in ("loaned", "leased"):
            refuse(*self.out(state[0], r, state))
        if state != ["live", ["task", t]]:
            refuse("notCustodian", t, r)

    def read(self, t, r):
        self.active(t)
        state = self.resources.get(r)
        if state == ["live", ["task", t]]:
            return
        if state and state[0] == "loaned":
            if any(h == ("borrower", t) for h, _ in state[2]):
                return
            if state[1] == t and all(h[0] == "borrower" for h, _ in state[2]):
                return
        if state and state[0] == "leased":
            refuse(*self.out("leased", r, state))
        refuse("notReadable", t, r)

    def acquire(self, t, r):
        self.active(t)
        if r in self.resources:
            refuse("duplicateResource", r)
        self.give([r], ["task", t])

    def drop(self, t, r):
        self.use(t, r)
        self.resources[r] = ["dropped"]

    def enterScope(self, t, s):
        self.active(t)
        if s in self.scopes:
            refuse("duplicateScope", s)
        self.scopes[s] = {"owner": t, "active": True}
        self.tasks[t]["scopes"].append(s)

    def innermost(self, t, s):
        self.owned_scope(t, s)
        if self.tasks[t]["scopes"][-1:] != [s]:
            refuse("scopeNotInnermost", s)

    def exitScope(self, t, s):
        self.innermost(t, s)
        if any(n["scope"] == s and n["state"] == "pending" for n in self.reservations.values()) or \
                any(h["scope"] == s and not h["consumed"] for h in self.handles.values()):
            refuse("scopeBusy", s)
        self.scopes[s]["active"] = False
        self.tasks[t]["scopes"].pop()

    def reserve(self, t, s, n, moves, loans, leases):
        self.innermost(t, s)
        if n in self.reservations:
            refuse("duplicateReservation", n)
        self.unique(moves + [r for r, _ in loans] + [r for r, _ in leases])
        for r in moves:
            self.use(t, r)
        for kind, entries in (("loaned", loans), ("leased", leases)):
            for r, amount in entries:
                self.transfer(kind, t, ("pending", n), r, amount)
        self.give(moves, ["reservation", n])
        self.reservations[n] = {"creator": t, "scope": s, "moves": moves, "loaned": loans,
                                "leased": leases, "state": "pending"}

    def rollback(self, t, n):
        record = self.pending(t, n)
        for kind in ("loaned", "leased"):
            for r, amount in record[kind]:
                self.reclaim(kind, t, ("pending", n), r, amount)
        self.give(record["moves"], ["task", t])
        record["state"] = "rolledBack"

    def commit(self, t, n, child, h):
        record = self.pending(t, n)
        if child in self.tasks:
            refuse("duplicateTask", child)
        if h in self.handles:
            refuse("duplicateHandle", h)
        self.tasks[child] = {"phase": "active", "scopes": [], "capsule": None}
        self.handles[h] = {"creator": t, "scope": record["scope"], "child": child, "failed": False,
                           "consumed": False, "loaned": record["loaned"], "leased": record["leased"]}
        self.give(record["moves"], ["task", child])
        for kind in ("loaned", "leased"):
            for r, amount in record[kind]:
                self.reclaim(kind, t, ("pending", n), r, amount)
                self.transfer(kind, t, ("borrower", child), r, amount)
        record["state"] = "committed"

    def held(self, t):
        return sorted(r for r, s in self.resources.items() if s == ["live", ["task", t]])

    def complete(self, t, outcome, resources):
        self.active(t)
        if t == 0:
            refuse("rootCompletion")
        kind = outcome[0]
        if kind in ("error", "errorWithBuffer") and outcome[1] == 0:
            refuse("emptyErrorLabel")
        if self.tasks[t]["scopes"] or \
                any(n["creator"] == t and n["state"] == "pending" for n in self.reservations.values()) or \
                any(h["creator"] == t and not h["consumed"] for h in self.handles.values()):
            refuse("taskBusy", t)
        named = {"buffer": outcome[1:], "errorWithBuffer": outcome[2:]}.get(kind)
        if kind == "record":
            if any(leaf[0] == "other" for leaf in outcome[1]):
                refuse("completionResourceMismatch")
            named = [leaf[1] for leaf in outcome[1] if leaf[0] == "buffer"]
        if named is not None and list(named) != resources:
            refuse("completionResourceMismatch")
        self.unique(resources)
        if sorted(resources) != self.held(t):
            refuse("completionResourceMismatch")
        self.give(resources, ["capsule", t])
        self.tasks[t].update(phase="completed", capsule=(outcome, resources))

    def joinable(self, t, h):
        self.active(t)
        if h not in self.handles:
            refuse("unknownHandle", h)
        record = self.handles[h]
        if record["creator"] != t:
            refuse("wrongCreator")
        if record["consumed"]:
            refuse("handleConsumed", h)
        if record["failed"]:
            refuse("joinFailed", h)
        self.owned_scope(t, record["scope"])
        return record

    def join(self, t, h):
        record = self.joinable(t, h)
        child = self.tasks[record["child"]]
        if child["phase"] != "completed":
            refuse("childNotCompleted", record["child"])
        for kind in ("loaned", "leased"):
            for r, amount in record[kind]:
                self.reclaim(kind, t, ("borrower", record["child"]), r, amount)
        capsule = child["capsule"]
        child.update(phase="joined", capsule=None)
        self.give(capsule[1], ["task", t])
        record["consumed"] = True
        return capsule

    def failJoin(self, t, h):
        self.joinable(t, h)["failed"] = True


def serve(steps):
    ledger, replies = Ledger(), []
    for step in steps:
        after = copy.deepcopy(ledger)
        try:
            found = getattr(after, step[0])(*step[1:])
            replies.append(["collected", found] if step[0] == "join" else ["done"])
            ledger = after
        except Refused as reason:
            replies.append(["refused", reason.args[0]])
    return replies, ledger


# -- rows ---------------------------------------------------------------------

def ctor(name, *args):
    return {"ctor": name, "args": list(args)} if args else name


def cons(values):
    out = "nil"
    for item in reversed(list(values)):
        out = ctor("cons", item, out)
    return out


def pair(a, b):
    return ctor("mk", a, b)


def outcome_ctor(outcome):
    if outcome[0] == "record":
        return ctor("record", cons(ctor(*leaf) for leaf in outcome[1]))
    return ctor(*outcome)


def step_ctor(step):
    if step[0] == "reserve":
        t, s, n, moves, loans, leases = step[1:]
        return ctor("reserve", t, s, n, cons(moves), cons(pair(*loan) for loan in loans),
                    cons(pair(r, pair(*g)) for r, g in leases))
    if step[0] == "complete":
        return ctor("complete", step[1], outcome_ctor(step[2]), cons(step[3]))
    return ctor(*step)


def capsule_ctor(capsule):
    return pair(outcome_ctor(capsule[0]), cons(capsule[1]))


def refusal_ctor(reason):
    name, *args = reason
    if name == "loanOutstanding":
        return ctor(name, *args[:2], cons(args[2]))
    if name == "leaseOutstanding":
        return ctor(name, args[0], cons(pair(*g) for g in args[1]), cons(args[2]))
    if name in ("overlappingLeases", "invalidLease"):
        return ctor(name, args[0], *(pair(*g) for g in args[1:]))
    return ctor(name, *args)


def reply_ctor(reply):
    if reply[0] == "collected":
        return ctor("collected", capsule_ctor(reply[1]))
    return ctor("refused", refusal_ctor(reply[1])) if reply[0] == "refused" else "done"


def resource_ctor(state):
    if state is None:
        return "none"
    if state[0] == "live":
        return ctor("some", ctor("live", ctor(*state[1])))
    if state[0] == "dropped":
        return ctor("some", "dropped")
    amount = (lambda s: s) if state[0] == "loaned" else (lambda g: pair(*g))
    return ctor("some", ctor(state[0], state[1], cons(
        pair(ctor(*h), amount(a)) for h, a in state[2])))


def row(ident, steps, coverage):
    replies, ledger = serve(steps)
    for step, reply in zip(steps, replies):
        name = reply[1][0] if reply[0] == "refused" else f"{step[0]} done"
        coverage[name] = coverage.get(name, 0) + 1
    probes = sorted({0, *ledger.resources, *ledger.tasks})[:9] + [99]
    return {
        "id": ident,
        "input": {"steps": cons(map(step_ctor, steps)), "probes": cons(probes)},
        "expected": ctor(
            "mk", cons(map(reply_ctor, replies)),
            cons(resource_ctor(ledger.resources.get(p)) for p in probes),
            cons(ctor("some", ledger.tasks[p]["phase"]) if p in ledger.tasks else "none"
                 for p in probes)),
    }


# -- histories ----------------------------------------------------------------

OPEN = [("enterScope", 0, 10), ("acquire", 0, 1), ("acquire", 0, 2)]


def child(n, moves=(), loans=(), leases=(), t=0, s=10):
    return [("reserve", t, s, n, list(moves), list(loans), list(leases)), ("commit", t, n, n, n)]


def named():
    unit = ("unit",)
    lent, leased = child(3, loans=[(1, 512)]), child(3, leases=[(1, (0, 8))])
    pending = [("reserve", 0, 10, 3, [2], [(1, 512)], [])]
    probe = [("use", 0, 1), ("read", 0, 1), ("drop", 0, 1)]
    done = [("complete", 3, unit, []), ("join", 0, 3)]
    yield "whole_life", OPEN + child(3, [1]) + [
        ("complete", 3, ("buffer", 1), [1]), ("join", 0, 3), ("drop", 0, 1), ("drop", 0, 2),
        ("exitScope", 0, 10)]
    yield "moved_and_lent_then_refused", OPEN + pending + probe + [
        ("use", 0, 2), ("rollback", 0, 3)] + probe + [("use", 0, 2), ("rollback", 0, 3),
                                                      ("commit", 0, 3, 3, 3), ("exitScope", 0, 10)]
    yield "a_pending_creation_keeps_the_scope", OPEN + pending + [
        ("exitScope", 0, 10), ("commit", 0, 3, 3, 3), ("exitScope", 0, 10)]
    yield "lent", OPEN + lent + probe + [("read", 3, 1), ("use", 3, 1), ("read", 4, 1)] + done + probe
    yield "leased", OPEN + leased + probe + [("read", 3, 1), ("use", 3, 1)] + done + probe
    yield "pending_lease", OPEN + [("reserve", 0, 10, 3, [], [], [(1, (0, 8))])] + probe + [
        ("rollback", 0, 3)] + probe
    yield "two_readers", OPEN + lent + child(4, loans=[(1, 512)]) + [("use", 0, 1)] + child(
        5, loans=[(1, 1)]) + done + [("use", 0, 1), ("read", 0, 1)] + child(5, loans=[(1, 513)]) + \
        child(6, loans=[(1, 512)])
    yield "readers_in_the_other_order", OPEN + child(4, loans=[(1, 1)]) + child(
        3, loans=[(1, 2)]) + [("use", 0, 1), ("reserve", 0, 10, 5, [], [(1, 3)], []),
                              ("complete", 4, unit, []), ("join", 0, 4), ("use", 0, 1)]
    yield "pending_beside_a_reader", OPEN + child(4, loans=[(1, 1)]) + [
        ("reserve", 0, 10, 3, [], [(1, 2)], []), ("read", 0, 1), ("read", 4, 1), ("use", 0, 1),
        ("rollback", 0, 3), ("read", 0, 1)]
    for share in (0, 1, WHOLE, WHOLE + 1):
        yield f"share_of_{share}", OPEN + child(3, loans=[(1, share)]) + [("use", 0, 1)]
    for low, high in ((0, 0), (9, 8), (7, 9), (8, 9)):
        yield f"second_lease_{low}_{high}", OPEN + leased + child(4, leases=[(1, (low, high))]) + probe
    yield "three_writers", OPEN + leased + child(4, leases=[(1, (8, 9))]) + child(
        5, leases=[(1, (9, 10))]) + done + child(5, leases=[(1, (8, 10))]) + child(
        5, leases=[(1, (0, 8))]) + probe
    yield "loan_beside_a_lease", OPEN + leased + child(4, loans=[(1, 1)])
    yield "lease_beside_a_loan", OPEN + lent + child(4, leases=[(1, (0, 1))])
    yield "one_resource_twice", OPEN + child(3, [1, 1]) + child(3, [1], [(1, 1)]) + child(
        3, [], [(1, 1), (1, 1)]) + child(3, [], [(1, 1)], [(1, (0, 1))])
    yield "a_refused_lend_undoes_the_first", OPEN + child(3, [], [(1, 1), (2, 0)]) + probe
    yield "tasks", OPEN + [("acquire", 9, 5), ("complete", 0, unit, [])] + child(3) + [
        ("join", 0, 3), ("complete", 3, unit, []), ("acquire", 3, 5), ("join", 0, 3), ("join", 0, 3),
        ("use", 3, 1), ("commit", 0, 3, 4, 4)]
    yield "identities", OPEN + child(3) + [
        ("acquire", 0, 1), ("enterScope", 0, 10), ("reserve", 0, 10, 3, [], [], []),
        ("reserve", 0, 10, 4, [], [], []), ("commit", 0, 4, 3, 4), ("commit", 0, 4, 4, 3),
        ("commit", 0, 5, 5, 5), ("join", 0, 9), ("drop", 0, 1), ("acquire", 0, 1), ("drop", 0, 1),
        ("commit", 0, 4, 4, 4)]
    yield "scopes", OPEN + [
        ("exitScope", 0, 11), ("enterScope", 0, 11), ("exitScope", 0, 10),
        ("reserve", 0, 10, 3, [1], [], []), ("exitScope", 0, 11), ("exitScope", 0, 11)] + child(
        3, [1]) + [("exitScope", 3, 10), ("exitScope", 0, 10), ("enterScope", 3, 12),
                   ("complete", 3, unit, [1]), ("exitScope", 3, 12), ("complete", 3, unit, [1])]
    yield "outer_scope_reservation", OPEN + [
        ("reserve", 0, 10, 3, [1], [], []), ("enterScope", 0, 11), ("exitScope", 0, 11),
        ("enterScope", 0, 12), ("commit", 0, 3, 3, 3), ("complete", 3, unit, [1]), ("join", 0, 3)]
    yield "other_creator", OPEN + child(3) + [
        ("reserve", 0, 10, 4, [1], [], []), ("rollback", 3, 4), ("commit", 3, 4, 5, 5),
        ("join", 3, 3), ("failJoin", 3, 3), ("reserve", 3, 10, 5, [], [], [])]
    yield "nested_child_blocks_its_creator", OPEN + child(3, [1]) + [("enterScope", 3, 11)] + child(
        4, [1], t=3, s=11) + [
        ("complete", 3, unit, []), ("exitScope", 3, 11), ("complete", 4, ("buffer", 1), [1]),
        ("join", 3, 4), ("exitScope", 3, 11), ("complete", 3, ("errorWithBuffer", 4, 1), [1]),
        ("join", 0, 3), ("use", 0, 1)]
    yield "failed_join_is_final", OPEN + lent + [
        ("complete", 3, unit, []), ("failJoin", 0, 3), ("join", 0, 3), ("failJoin", 0, 3),
        ("use", 0, 1), ("exitScope", 0, 10)]
    yield "failed_join_of_a_running_child", OPEN + child(3, [1]) + [
        ("failJoin", 0, 9), ("failJoin", 0, 3), ("complete", 3, unit, [1]), ("join", 0, 3)]
    for name, outcome, resources in (
            ("empty_label", ("error", 0), [1]), ("label", ("error", 3), [1]),
            ("empty_label_with_buffer", ("errorWithBuffer", 0, 1), [1]),
            ("error_with_buffer", ("errorWithBuffer", 4, 1), [1]),
            ("error_with_another", ("errorWithBuffer", 4, 2), [1]),
            ("another_buffer", ("buffer", 2), [1]), ("buffer_not_listed", ("buffer", 1), []),
            ("not_everything", ("scalar", 7), []), ("not_its_own", unit, [1, 2]),
            ("listed_twice", unit, [1, 1]), ("aborted", ("aborted", 3), [1]),
            ("scalar", ("scalar", -7), [1]),
            ("record", ("record", [("scalar", 5), ("buffer", 1)]), [1]),
            ("record_without_it", ("record", [("scalar", 5)]), [1]),
            ("record_with_another", ("record", [("buffer", 2)]), [1]),
            ("record_of_other", ("record", [("buffer", 1), ("other",)]), [1])):
        yield f"complete_{name}", OPEN + child(3, [1]) + [("complete", 3, outcome, resources),
                                                         ("join", 0, 3), ("use", 0, 1)]
    yield "record_order", OPEN + child(3, [1, 2]) + [
        ("complete", 3, ("record", [("buffer", 2), ("buffer", 1)]), [1, 2]),
        ("complete", 3, ("record", [("buffer", 2), ("buffer", 1)]), [2, 1]), ("join", 0, 3)]


class History:
    """Random steps; `fitting` ones are likely, not certain, to be admitted."""

    def __init__(self, rng):
        self.rng, self.steps, self.ledger, self.fresh = rng, [], Ledger(), 0

    def new(self):
        self.fresh += 1
        return self.fresh

    def some(self, pool):
        return self.rng.choice(sorted(pool) or [self.rng.randrange(8)])

    def add(self, step):
        self.steps.append(step)
        after = copy.deepcopy(self.ledger)
        try:
            getattr(after, step[0])(*step[1:])
            self.ledger = after
        except Refused:
            pass

    def range(self):
        low = self.rng.randrange(4)
        return (low, low + self.rng.choice([0, 1, 1, 2, 3]))

    def outcome(self, held):
        rng = self.rng
        if len(held) == 1:
            return rng.choice([("unit",), ("buffer", held[0]), ("errorWithBuffer", 4, held[0]),
                               ("record", [("scalar", 1), ("buffer", held[0])])])
        return rng.choice([("unit",), ("scalar", 5), ("error", 3),
                           ("record", [("buffer", r) for r in held])])

    def fitting(self):
        rng, ledger = self.rng, self.ledger
        active = [t for t, task in ledger.tasks.items() if task["phase"] == "active"]
        t = rng.choice([0] + active)
        scopes, held = ledger.tasks[t]["scopes"], ledger.held(t)
        waiting = [n for n, r in ledger.reservations.items() if r["state"] == "pending"]
        handles = [h for h, r in ledger.handles.items() if not (r["consumed"] or r["failed"])
                   and (ledger.tasks[r["child"]]["phase"] == "completed" or rng.random() < 0.1)]
        lent = [r for r, s in ledger.resources.items() if s[0] in ("loaned", "leased") and s[1] == t]
        moves = ["acquire"] + ["enterScope"] * (4 if not scopes else rng.random() < 0.1)
        moves += ["reserve"] * (5 * bool(scopes)) + ["drop", "use"] * bool(held)
        moves += ["resolve"] * (6 * bool(waiting)) + ["join"] * (3 * bool(handles))
        moves += ["complete"] * (4 * (t != 0)) + ["read"] * bool(ledger.resources)
        moves += ["exitScope"] * bool(scopes)
        move = rng.choice(moves)
        if move == "acquire":
            return ("acquire", t, self.new())
        if move == "enterScope":
            return ("enterScope", t, self.new())
        if move == "exitScope":
            return ("exitScope", t, scopes[-1])
        if move in ("drop", "use"):
            return (move, t, rng.choice(held))
        if move == "read":
            return ("read", rng.choice(active), self.some(ledger.resources))
        if move == "complete":
            return ("complete", t, self.outcome(held), held)
        if move == "join":
            h = rng.choice(handles)
            return ("failJoin" if rng.random() < 0.08 else "join", ledger.handles[h]["creator"], h)
        if move == "resolve":
            n = rng.choice(waiting)
            creator = ledger.reservations[n]["creator"]
            if rng.random() < 0.25:
                return ("rollback", creator, n)
            c = self.new()
            return ("commit", creator, n, c, c)
        parts = ([], [], [])
        for r in rng.sample(held + lent, min(len(held + lent), rng.randrange(1, 3))):
            kind = rng.choice([0, 1, 2]) if r in held else rng.choice([1, 2])
            parts[kind].append([r, (r, rng.choice([1, 512, 512, 1023, 1024])), (r, self.range())][kind])
        return ("reserve", t, scopes[-1], self.new(), *parts)

    def arbitrary(self):
        rng, ledger = self.rng, self.ledger
        t = self.some([*ledger.tasks, *ledger.tasks, 9])
        s, n = self.some([*ledger.scopes, 9]), self.some([*ledger.reservations, 9])
        r, h = self.some([*ledger.resources, 9]), self.some([*ledger.handles, 9])
        q = self.some([*ledger.resources, 9])
        return rng.choice([
            ("acquire", t, r), ("use", t, r), ("read", t, r), ("drop", t, r), ("enterScope", t, s),
            ("exitScope", t, s), ("reserve", t, s, rng.choice([n, self.new()]), [r],
                                  [(q, rng.choice([0, 1, 600, 1025]))], []),
            ("reserve", t, s, self.new(), [], [(r, 600)], [(q, self.range())]),
            ("rollback", t, n), ("commit", t, n, self.some(ledger.tasks), h),
            ("commit", t, n, self.new(), h), ("complete", t, self.outcome([r]), [r]),
            ("complete", t, ("scalar", 1), []), ("join", t, h), ("failJoin", t, h)])


def main():
    coverage = {}
    tables = [("named", [row(name, steps, coverage) for name, steps in named()])]
    rng = random.Random(1163)
    rows = []
    for i in range(120):
        history = History(rng)
        history.add(("enterScope", 0, history.new()))
        while len(history.steps) < 14 + i % 9:
            history.add(history.fitting() if rng.random() < 0.67 else history.arbitrary())
        rows.append(row(f"random_{i}", history.steps, coverage))
    tables += [(f"random_{i // 20}", rows[i:i + 20]) for i in range(0, len(rows), 20)]
    head = {"schema_version": 1, "module": "task_ledger", "lean_module": "QCore.TaskLedger",
            "lean_audit": "AuditTaskLedger.lean"}
    out = ["{"] + [f"  {json.dumps(k)}: {json.dumps(v)}," for k, v in head.items()]
    out.append('  "tables": [')
    for i, (name, rows) in enumerate(tables):
        table = {
            "name": name, "lean_fn": "decideCase", "call_style": "struct",
            "lean_input_type": "Case", "lean_output_type": "Decision",
            "fields": [{"name": n, "lean_kind": "ctor"} for n in ("steps", "probes")],
            "output_kind": "ctor", "expected_count": len(rows),
        }
        out.append("    " + json.dumps(table)[:-1] + ', "vectors": [')
        out.append(",\n".join("      " + json.dumps(r) for r in rows))
        out.append("    ]}" + ("," if i + 1 < len(tables) else ""))
    out += ["  ]", "}"]
    sys.stdout.write("\n".join(out) + "\n")
    for name, count in sorted(coverage.items()):
        print(f"{count:5} {name}", file=sys.stderr)


if __name__ == "__main__":
    main()
