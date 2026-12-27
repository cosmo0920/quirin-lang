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

"""Generate crates/qcore-core/tests/vectors/task_mutex_discipline.vectors.json.

Card TASK-MUTEX-CONCURRENT-EMISSION-REACH. Each row is one path of
`source.task-mutex.v1`; `expected` is the pair (the discipline holds, the
checkers admit this order), from this script's own transcription of both.
Neither side trusts it: `proof/QCore/Vectors/TaskMutexAdmissionVectors.lean`
decides every row against `QCore.TaskMutexAdmission.decisions`, and
`compiler/tests/task_mutex_discipline_vectors.rs` runs every row through
`check_discipline` and `check_task_mutex_share`.

Tables: `named` hand-picked paths, one or more for each premise; `merged_*`
the same small programs in random orders; `edited_*` one edit away from one.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import json
import random

# The notation: A/D buffer; P mutex buffer; X mutex; E/Q scope;
# S child scope buffer.mutex...; F/J child; L task mutex guard;
# O/N/U task guard; C task guard invariant; R/W task buffer guard (0: none).


def parse(text):
    events = []
    for part in filter(None, (p.strip() for p in text.split(";"))):
        kind, *rest = part.split()
        if kind == "S":
            shares = tuple(tuple(int(n) for n in s.split(".")) for s in rest[2:])
            events.append((kind, int(rest[0]), int(rest[1]), shares))
        else:
            events.append((kind, *map(int, rest)))
    return events


def actor(e):
    return 0 if e[0] in "ADPXEQSJ" else e[1]


def section_step(env, sec, e):
    """The section after `e`, () when it was left, or None when refused."""
    kind = e[0]
    if kind == "L":
        return (e[3], e[2], False, False) if sec == () and any(m == e[2] for m, _ in env) else None
    if sec == () or e[2 if kind in "OCNU" else 3] != sec[0]:
        return None
    guard, mutex, opened, wrote = sec
    if kind == "O":
        return None if opened else (guard, mutex, True, wrote)
    if kind == "C":
        # Every generation here has its own identity as its invariant.
        ok = opened and e[3] == mutex and any(m == mutex for m, _ in env)
        return (guard, mutex, False, False) if ok else None
    if kind == "N":
        return (guard, mutex, False, False) if opened and not wrote else None
    if kind == "U":
        return None if opened else ()
    ok = (mutex, e[2]) in env and (kind == "R" or opened)
    return (guard, mutex, opened, wrote or kind == "W") if ok else None


def sectional(e):
    return e[0] in "LOCNU" or e[0] in "RW" and e[3] != 0


def child_ok(env, body):
    sec = ()
    for i, e in enumerate(body):
        if e[0] == "F":
            return sec == () and i == len(body) - 1
        sec = section_step(env, sec, e) if sectional(e) else None
        if sec is None:
            return False
    return False


def disciplined(path):
    guards = [e[3] for e in path if e[0] == "L"]
    created = {0} | {e[1] for e in path if e[0] == "S"}
    if len(set(guards)) != len(guards) or not all(actor(e) in created for e in path):
        return False
    acquired, custody, minted, gens = set(), set(), set(), []
    entered, scopes, spawned, live, sec = set(), [], set(), {}, ()
    for e in (e for e in path if actor(e) == 0):
        kind = e[0]
        if sectional(e):
            sec = section_step(gens, sec, e)
            if sec is None:
                return False
            continue
        if sec != () and kind not in "RW":
            return False
        free = lambda b: b in custody and all(o != b for _, o in gens)
        if kind == "A":
            ok = e[1] not in acquired
            acquired.add(e[1])
            custody.add(e[1])
        elif kind == "E":
            ok = e[1] not in entered
            entered.add(e[1])
            scopes.append(e[1])
        elif kind == "Q":
            ok = scopes[-1:] == [e[1]] and all(sc != e[1] for sc, _ in live.values())
            scopes = scopes[:-1]
        elif kind == "P":
            ok = free(e[2]) and e[1] not in minted
            minted.add(e[1])
            gens.append((e[1], e[2]))
        elif kind == "S":
            _, c, sc, shares = e
            ok = (c != 0 and c not in spawned and scopes[-1:] == [sc]
                  and len({b for b, _ in shares}) == len(shares)
                  and all((m, b) in gens for b, m in shares)
                  and child_ok([(m, b) for b, m in shares], [x for x in path if actor(x) == c]))
            spawned.add(c)
            live[c] = (sc, shares)
        elif kind in "RW":
            ok = free(e[2])
        elif kind == "J":
            ok = live.pop(e[1], None) is not None
        elif kind == "X":
            ok = any(m == e[1] for m, _ in gens) and not any(
                m == e[1] for _, shares in live.values() for _, m in shares)
            gens = [g for g in gens if g[0] != e[1]]
        elif kind == "D":
            ok = free(e[1])
            custody.discard(e[1])
        else:
            ok = False
        if not ok:
            return False
    return sec == () and not (custody or gens or scopes or live)


def admits(path):
    """check_task_mutex_share: ledger, custody, mutex model and clocks."""
    status, acquired, custody, entered = {0: "active"}, set(), set(), set()
    opened, handles, gens, minted, shares = [], {}, {}, set(), {}
    held, guards_minted, reaches = {}, set(), []
    clock, release = {0: {}}, {}

    def tick(t):
        clock[t] = {**clock[t], t: clock[t].get(t, 0) + 1}

    def merge(t, other):
        mine = clock[t]
        clock[t] = {k: max(mine.get(k, 0), other.get(k, 0)) for k in {*mine, *other}}

    def before(a, b):
        return all(n <= b.get(t, 0) for t, n in a.items())

    def protector(b):
        return next((m for m, own in gens.items() if own == b), None)

    for e in path:
        kind, t = e[0], actor(e)
        if status.get(t) != "active":
            return False
        if kind == "A":
            if e[1] in acquired:
                return False
            acquired.add(e[1])
            custody.add(e[1])
        elif kind == "E":
            if e[1] in entered:
                return False
            entered.add(e[1])
            opened.append(e[1])
        elif kind == "Q":
            if opened[-1:] != [e[1]] or e[1] in handles.values():
                return False
            opened.pop()
        elif kind == "P":
            if e[2] not in custody or e[1] in minted or protector(e[2]) is not None:
                return False
            minted.add(e[1])
            gens[e[1]] = e[2]
            release[e[1]] = {}
            tick(0)
        elif kind == "S":
            _, c, sc, own = e
            if (opened[-1:] != [sc] or c in status or len({b for b, _ in own}) != len(own)
                    or any(gens.get(m) != b or b not in custody for b, m in own)):
                return False
            status[c], handles[c], shares[c] = "active", sc, own
            tick(0)
            clock[c] = clock[0]
        elif kind == "L":
            if e[2] not in gens or e[3] in guards_minted or any(m == e[2] for _, m, _, _ in held.values()):
                return False
            guards_minted.add(e[3])
            held[e[3]] = (t, e[2], False, False)
            merge(t, release[e[2]])
            tick(t)
        elif sectional(e):
            guard = held.get(e[2] if kind in "OCNU" else e[3])
            if guard is None or guard[0] != t:
                return False
            _, m, is_open, wrote = guard
            if kind == "O":
                after = None if is_open else (t, m, True, wrote)
            elif kind == "C":
                after = (t, m, False, False) if is_open and e[3] == m else None
            elif kind == "N":
                after = (t, m, False, False) if is_open and not wrote else None
            elif kind == "U":
                after = None if is_open else ()
            else:
                declared = t == 0 and e[2] in custody or (e[2] in [b for b, _ in shares.get(t, ())])
                ok = declared and protector(e[2]) == m and (kind == "R" or is_open)
                after = (t, m, is_open, wrote or kind == "W") if ok else None
            if after is None:
                return False
            tick(t)
            name = e[2] if kind in "OCNU" else e[3]
            if after == ():
                del held[name]
                release[m] = clock[t]
            else:
                held[name] = after
        elif kind in "RW":
            if t != 0 or e[2] not in custody or protector(e[2]) is not None:
                return False
            tick(t)
        elif kind == "F":
            if t == 0:
                return False
            status[t] = "completed"
        elif kind == "J":
            c = e[1]
            if (c not in handles or handles[c] not in opened or status[c] != "completed"
                    or any(g[0] in (0, c) for g in held.values())):
                return False
            status[c] = "joined"
            del handles[c], shares[c]
            merge(0, clock[c])
            tick(0)
        elif kind == "X":
            if (e[1] not in gens or any(m == e[1] for own in shares.values() for _, m in own)
                    or any(m == e[1] for _, m, _, _ in held.values())
                    or not all(before(c, clock[0]) for _, b, _, c in reaches if b == gens[e[1]])):
                return False
            del gens[e[1]]
            tick(0)
        elif kind == "D":
            if (e[1] not in custody or protector(e[1]) is not None
                    or any(b == e[1] for own in shares.values() for b, _ in own)
                    or not all(before(c, clock[0]) for _, b, _, c in reaches if b == e[1])):
                return False
            custody.discard(e[1])
            tick(0)
        if kind in "RW":
            write = kind == "W"
            if not all(u == t or b != e[2] or not (w or write) or before(c, clock[t])
                       for u, b, w, c in reaches):
                return False
            reaches.append((t, e[2], write, clock[t]))
    return not (custody or gens or opened or handles or held)


def merged(rng, path):
    """A random order of the tasks' own events that the synchronization allows."""
    left = {}
    for e in path:
        left.setdefault(actor(e), []).append(e)
    out, started, done, held = [], {0}, set(), {}
    while any(left.values()):
        can = [t for t, own in left.items() if own and t in started
               and not (own[0][0] == "L" and own[0][2] in held.values())
               and not (own[0][0] == "J" and own[0][1] not in done)]
        if not can:
            return None
        e = left[rng.choice(can)].pop(0)
        out.append(e)
        if e[0] == "S":
            started.add(e[1])
        elif e[0] == "F":
            done.add(e[1])
        elif e[0] == "L":
            held[e[3]] = e[2]
        elif e[0] == "U":
            held.pop(e[2], None)
    return out


def edited(rng, path):
    """Delete, repeat, move or renumber one event."""
    path = list(path)
    i, j = rng.randrange(len(path)), rng.randrange(len(path))
    how = rng.choice(["delete", "repeat", "move", "number", "number"])
    if how == "delete":
        del path[i]
    elif how == "repeat":
        path.insert(j, path[i])
    elif how == "move":
        path.insert(j, path.pop(i))
    else:
        e = list(path[i])
        k = rng.randrange(1, len(e))
        if isinstance(e[k], tuple):
            e[k] = rng.choice([(), ((1, 1),), ((2, 2),), ((1, 2),), ((1, 1), (2, 2))])
        else:
            e[k] = rng.randrange(4)
        path[i] = tuple(e)
    return path


SHARED = "A 1; P 1 1; E 1; S 1 1 1.1;"
END = "F 1; J 1; Q 1; X 1; D 1;"
TWO = "A 1; P 1 1; A 2; P 2 2; E 1; S 1 1 1.1 2.2;"
TWO_END = "F 1; J 1; Q 1; X 2; X 1; D 2; D 1;"
WRITE1 = "L 1 1 1; O 1 1; W 1 1 1; C 1 1 1; U 1 1;"

PROGRAMS = [
    # CT46's normal path and its failed creation.
    f"{SHARED} {WRITE1} F 1; L 0 1 2; R 0 1 2; U 0 2; J 1; Q 1; X 1; D 1;",
    "A 1; P 1 1; E 1; Q 1; X 1; D 1;",
    # Two workers and the creator.
    f"{SHARED} {WRITE1} F 1; S 2 1 1.1; L 2 1 2; O 2 2; R 2 1 2; N 2 2; U 2 2; F 2; "
    "L 0 1 3; R 0 1 3; U 0 3; J 2; J 1; Q 1; X 1; D 1;",
    # Two generations, one worker over both, and an unprotected Buffer.
    f"{TWO} {WRITE1} L 1 2 2; R 1 2 2; U 1 2; F 1; A 3; L 0 2 3; W 0 3 0; O 0 3; W 0 2 3; "
    "R 0 2 3; C 0 3 2; U 0 3; R 0 3 0; J 1; Q 1; X 2; D 2; X 1; D 3; D 1;",
    # Nested scopes and a worker that does nothing.
    f"A 1; P 1 1; E 1; E 2; S 1 2 1.1; {WRITE1} F 1; J 1; Q 2; S 2 1; F 2; L 0 1 4; U 0 4; "
    "J 2; Q 1; X 1; D 1;",
]

NAMED = [
    ("empty", ""),
    ("reach_outside_its_guard", f"{SHARED} R 1 1 0; {END}"),
    ("release_before_the_join", f"{SHARED} L 1 1 1; U 1 1; F 1; X 1; J 1; Q 1; D 1;"),
    ("drop_before_the_join", f"{SHARED} F 1; D 1; J 1; Q 1; X 1;"),
    ("guard_of_another_generation", f"{TWO} L 1 1 1; R 1 2 1; U 1 1; {TWO_END}"),
    ("undeclared_lock", "A 1; E 1; S 1 1; P 1 1; L 1 1 1; U 1 1; F 1; J 1; X 1; Q 1; D 1;"),
    ("undeclared_lock_early",
     "A 1; E 1; S 1 1; L 1 1 1; U 1 1; P 1 1; F 1; J 1; X 1; Q 1; D 1;"),
    ("undeclared_lock_protected_before",
     "A 1; P 1 1; E 1; S 1 1; L 1 1 1; U 1 1; F 1; J 1; Q 1; X 1; D 1;"),
    ("guard_reused", f"{SHARED} L 1 1 1; U 1 1; L 1 1 1; U 1 1; {END}"),
    ("nested_sections", f"{TWO} L 1 1 1; L 1 2 2; U 1 2; U 1 1; {TWO_END}"),
    ("join_inside_a_section", f"{SHARED} F 1; L 0 1 1; J 1; U 0 1; Q 1; X 1; D 1;"),
    ("another_guard", f"{SHARED} L 1 1 1; R 1 1 2; U 1 1; {END}"),
    ("write_while_closed", f"{SHARED} L 1 1 1; W 1 1 1; U 1 1; {END}"),
    ("read_while_closed", f"{SHARED} L 1 1 1; R 1 1 1; U 1 1; {END}"),
    ("opened_twice", f"{SHARED} L 1 1 1; O 1 1; O 1 1; N 1 1; U 1 1; {END}"),
    ("another_invariant", f"{SHARED} L 1 1 1; O 1 1; C 1 1 2; U 1 1; {END}"),
    ("unchanged_after_a_write", f"{SHARED} L 1 1 1; O 1 1; W 1 1 1; N 1 1; U 1 1; {END}"),
    ("written_then_reopened_unchanged",
     f"{SHARED} L 1 1 1; O 1 1; W 1 1 1; C 1 1 1; O 1 1; R 1 1 1; N 1 1; U 1 1; {END}"),
    ("open_at_the_unlock", f"{SHARED} L 1 1 1; O 1 1; U 1 1; {END}"),
    ("no_completion", f"{SHARED} J 1; Q 1; X 1; D 1;"),
    ("section_after_the_completion", f"{SHARED} F 1; L 1 1 1; U 1 1; J 1; Q 1; X 1; D 1;"),
    ("held_at_the_completion", f"{SHARED} L 1 1 1; {END}"),
    ("held_at_the_release", "A 1; P 1 1; L 0 1 1; X 1; D 1;"),
    ("buffer_twice", "A 1; A 1; D 1;"),
    ("scope_twice", "E 1; Q 1; E 1; Q 1;"),
    ("generation_twice", "A 1; P 1 1; X 1; P 1 1; X 1; D 1;"),
    ("protected_again", "A 1; P 1 1; X 1; P 2 1; X 2; D 1;"),
    ("child_twice", "E 1; S 1 1; F 1; J 1; S 1 1; J 1; Q 1;"),
    ("scopes_crossed", "E 1; E 2; Q 1; Q 2;"),
    ("creation_in_an_outer_scope", "E 1; E 2; S 1 1; F 1; J 1; Q 2; Q 1;"),
    ("exit_before_the_join", "E 1; S 1 1; F 1; Q 1; J 1;"),
    ("reach_of_nothing", "R 0 1 0;"),
    ("unguarded_reach_by_the_creator", "A 1; P 1 1; R 0 1 0; X 1; D 1;"),
    ("protected_twice", "A 1; P 1 1; P 2 1; X 2; X 1; D 1;"),
    ("dropped_while_protected", "A 1; P 1 1; D 1; X 1;"),
    ("two_shares_of_one_buffer", "A 1; P 1 1; E 1; S 1 1 1.1 1.1; F 1; J 1; Q 1; X 1; D 1;"),
    ("share_under_no_generation", "A 1; P 1 1; E 1; S 1 1 1.2; F 1; J 1; Q 1; X 1; D 1;"),
    ("share_under_another_generation", f"A 1; P 1 1; A 2; P 2 2; E 1; S 1 1 1.2; {TWO_END}"),
    ("creator_completes", "F 0;"),
    ("nothing_released", "A 1; P 1 1;"),
    ("scope_not_exited", "E 1;"),
    ("child_not_joined", "E 1; S 1 1; F 1; Q 1;"),
    ("no_such_child", "E 1; J 1; Q 1;"),
    ("reach_beside_a_section", "A 1; P 1 1; A 2; L 0 1 1; W 0 2 0; U 0 1; X 1; D 1; D 2;"),
]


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


def event(e):
    kind = e[0]
    if kind == "P":
        return ("protect", 0, e[1], e[2], e[1])
    if kind == "S":
        return ("spawn", 0, e[2], e[1], [("mk", b, m) for b, m in e[3]])
    if kind in "RW":
        guard = ("some", e[3]) if e[3] else ("none",)
        return ("access", e[1], e[2], ("read",) if kind == "R" else ("write",), guard)
    if kind in "AF":
        return ({"A": "acquire", "F": "complete"}[kind], e[1])
    name = {"D": "drop", "X": "unprotect", "E": "enterScope", "Q": "exitScope", "J": "join",
            "L": "lock", "O": "openInvariant", "C": "closeInvariant", "N": "closeUnwritten",
            "U": "unlock"}[kind]
    return (name, *((0,) if kind in "DXEQJ" else ()), *e[1:])


def row(ident, path):
    return {"id": ident, "input": {"path": encode([event(e) for e in path])},
            "expected": encode(("mk", disciplined(path), admits(path)))}


def main():
    rng = random.Random(20261227)
    tables = []

    def table(name, rows):
        tables.append({
            "name": name, "lean_fn": "decisions", "call_style": "args",
            "lean_output_type": "Bool × Bool",
            "fields": [{"name": "path", "lean_kind": "ctor",
                        "lean_type": "List QCore.TaskMutexShare.CEvent"}],
            "output_kind": "ctor", "expected_count": len(rows), "vectors": rows,
        })

    def chunked(name, paths, size=20):
        for n, i in enumerate(range(0, len(paths), size)):
            table(f"{name}_{n}",
                  [row(f"{name}_{i + k}", p) for k, p in enumerate(paths[i:i + size])])

    programs = [parse(p) for p in PROGRAMS]
    table("named", [row(f"program_{i}", p) for i, p in enumerate(programs)]
          + [row(name, parse(p)) for name, p in NAMED])
    seen = {repr(p) for p in programs}

    def fresh(count, make):
        found = []
        while len(found) < count:
            path = make()
            if path is not None and repr(path) not in seen:
                seen.add(repr(path))
                found.append(path)
        return found

    orders = fresh(60, lambda: merged(rng, rng.choice(programs)))
    assert all(disciplined(p) and admits(p) for p in programs + orders)
    chunked("merged", orders)
    chunked("edited", fresh(160, lambda: edited(rng, rng.choice(programs + orders))))

    out = ['{', '  "schema_version": 1,', '  "module": "task_mutex_discipline",',
           '  "lean_module": "QCore.TaskMutexAdmission",',
           '  "lean_audit": "AuditTaskMutexAdmission.lean",', '  "tables": [']
    for i, t in enumerate(tables):
        rows = t.pop("vectors")
        out.append("    " + json.dumps(t, ensure_ascii=False)[:-1] + ', "vectors": [')
        out += ["      " + json.dumps(r) + ("," if r is not rows[-1] else "") for r in rows]
        out.append("    ]}" + ("," if i < len(tables) - 1 else ""))
    out += ["  ]", "}"]
    print("\n".join(out))


if __name__ == "__main__":
    main()
