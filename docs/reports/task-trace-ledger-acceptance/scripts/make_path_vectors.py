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

"""Generate crates/qcore-core/tests/vectors/task_ledger_paths.vectors.json.

Card TASK-TRACE-LEDGER-ACCEPTANCE. The rows are the distinct programs of
`source_task_failure.vectors.json` and `source_task_sharing.vectors.json`: every
accepted one outside the random tables, every second random one, and every fourth
refused one. `expected` is this script's own
transcription of `QCore.TaskLedgerPaths`: the ledger steps of every path of every
function, with what each join collects and what leaves with the result. Neither side trusts it:
`QCore.Vectors.TaskLedgerPathsVectors` decides every row in Lean, and
`compiler/tests/source_task_failure_vectors.rs` compares the steps the compiler's
own check records.

Usage: python3 make_path_vectors.py > <vectors.json>   (deterministic)
"""

import json
import re
import sys
from pathlib import Path

VECTORS = Path(__file__).resolve().parents[4] / "crates/qcore-core/tests/vectors"
WORKER, RECOVERY = 3, 4
SCOPE = 0


# -- reading programs ---------------------------------------------------------

def plain(value):
    if isinstance(value, dict):
        return (value["ctor"], *map(plain, value["args"]))
    return value


def items(value):
    out = []
    while value != "nil":
        _, first, value = value
        out.append(first)
    return out


# -- workers ------------------------------------------------------------------

REPLIES = {"done": "release", "value": "yield", "raise": "raise"}


def borrows(worker):
    return worker[0] in ("reader", "readerAttempt")


def ends(worker):
    """The normal-allocation end, then the refused one."""
    found = worker[3:5] if worker[0] in ("attempt", "readerAttempt") else (worker[2],) * 2
    return [REPLIES[end] for end in found] if borrows(worker) else list(found)


def exits(worker):
    found = ends(worker)
    if {"keep", "surrender"} & set(found):
        return list(dict.fromkeys(found))
    normal = "yield" if "yield" in found else "release"
    return [normal] + ["raise"] * ("raise" in found)


def worker_paths(worker):
    own = [["acquire", 0, 2], ["use", 0, 2], ["drop", 0, 2]]
    found, start = [], [["acquire", 0, 1]] + [["read", 0, 1]] * worker[1]
    for granted, end in zip((True, False), ends(worker)):
        middle = own if granted and worker[0] in ("attempt", "readerAttempt") else []
        if borrows(worker):
            found.append((middle, [], []))
        elif end in ("keep", "surrender"):
            found.append((start + middle + [["use", 0, 1]], [], [1]))
        else:
            last = [["read", 0, 1]] * (end == "yield")
            found.append((start + middle + last + [["use", 0, 1], ["drop", 0, 1]], [], []))
    return found if worker[0] in ("attempt", "readerAttempt") else found[:1]


# -- the entry ----------------------------------------------------------------

OUTCOMES = {
    "keep": lambda r: ["buffer", r], "release": lambda r: "unit", "yield": lambda r: ["scalar", 0],
    "raise": lambda r: ["error", WORKER], "surrender": lambda r: ["errorWithBuffer", RECOVERY, r],
}
CARRIES = ("keep", "surrender")
FAILS = ("raise", "surrender")


def entry_paths(workers, body):
    """Depth first, iterative: each path is one list of steps built as it goes."""
    done = []

    def walk(code, env, fresh, steps, collected):
        op = code[0]
        if op == "ret":
            done.append((steps + [["exitScope", 0, SCOPE]], collected, []))
        elif op == "read":
            walk(code[3], {**env, code[1]: None}, fresh,
                 steps + [["read", 0, env[code[2]]]], collected)
        elif op == "write":
            walk(code[4], {**env, code[1]: None}, fresh,
                 steps + [["use", 0, env[code[2]]]], collected)
        elif op == "drop":
            walk(code[2], {**env, code[1]: None}, fresh,
                 steps + [["use", 0, env[code[1]]], ["drop", 0, env[code[1]]]], collected)
        elif op == "take":
            walk(code[3], {**env, code[2]: None, code[1]: env[code[2]]}, fresh, steps, collected)
        elif op == "alloc":
            _, x, _, e, failed, rest = code
            walk(rest, {**env, x: fresh}, fresh + 1, steps + [["acquire", 0, fresh]], collected)
            walk(failed, {**env, e: None}, fresh, steps, collected)
        elif op in ("spawn", "share"):
            h, w, x = code[1:4]
            e, failed, rest = code[-3:]
            worker, r = workers[w], env[x]
            moves = [r] if op == "spawn" else []
            loans = [(r, code[4])] if op == "share" else []
            steps = steps + [["use", 0, r]] * len(moves) + [["reserve", 0, SCOPE, fresh, moves, loans, []]]
            for end in reversed(exits(worker)):
                child = [["commit", 0, fresh, fresh, fresh]]
                if moves and end not in CARRIES:
                    child.append(["drop", fresh, r])
                child.append(["complete", fresh, OUTCOMES[end](r), [r] if end in CARRIES else []])
                after = {**env, h: (fresh, worker, r, end)}
                if moves:
                    after[x] = None
                walk(rest, after, fresh + 1, steps + child, collected)
            walk(failed, {**env, e: None}, fresh + 1, steps + [["rollback", 0, fresh]], collected)
        else:
            y, h = code[1:3]
            child, worker, r, end = env[h]
            carried = [r] if end in CARRIES else []
            env = {**env, h: None}
            steps = steps + [["join", 0, child]]
            collected = collected + [carried]
            leave = (steps + [["exitScope", 0, SCOPE]], collected, [])
            failed = (lambda value: walk(code[4], {**env, code[3]: value}, fresh, steps, collected)) \
                if op == "collect" else (lambda value: done.append(leave))
            if end in FAILS:
                failed(carried[0] if carried else None)
                return
            walk(code[-1], {**env, y: carried[0] if carried else None}, fresh, steps, collected)
            # A normal exit without a Buffer: the checker keeps both arms open,
            # unless the declared error row carries one.
            declared = set(ends(worker))
            if not carried and "surrender" not in declared and (op == "collect" or "raise" in declared):
                failed(None)

    walk(body, {}, 1, [["enterScope", 0, SCOPE]], [])
    return done


# -- rows ---------------------------------------------------------------------

def value(v):
    """A list is a constructor with arguments, except where `cons` made one."""
    if isinstance(v, list):
        return {"ctor": v[0], "args": [value(a) for a in v[1:]]}
    return v


def cons(values):
    out = "nil"
    for item in reversed(values):
        out = {"ctor": "cons", "args": [item, out]}
    return out


def step(s):
    if s[0] == "reserve":
        loans = [{"ctor": "mk", "args": list(loan)} for loan in s[5]]
        return {"ctor": "reserve", "args": s[1:4] + [cons(s[4]), cons(loans), cons(s[6])]}
    if s[0] == "complete":
        return {"ctor": "complete", "args": [s[1], value(s[2]), cons(s[3])]}
    return value(s)


def path(p):
    steps, collected, kept = p
    return {"ctor": "mk", "args": [cons([step(s) for s in steps]),
                                   cons([cons(c) for c in collected]), cons(kept)]}


def decision(workers, body):
    workers = items(plain(workers))
    inner = [cons([path(p) for p in worker_paths(w)]) for w in workers]
    return {"ctor": "paths", "args": [cons(inner), cons([path(p) for p in entry_paths(
        workers, plain(body))])]}


def programs():
    seen, refused, random = set(), 0, 0
    for name in ("failure", "sharing"):
        spec = json.loads((VECTORS / f"source_task_{name}.vectors.json").read_text())
        for table in spec["tables"]:
            for row in table["vectors"]:
                given = {k: row["input"][k] for k in ("workers", "body")}
                key = json.dumps(given)
                if key in seen:
                    continue
                seen.add(key)
                if row["expected"] == "refused":
                    refused += 1
                    if refused % 4 == 0:
                        yield "refused", row["id"], given, "refused"
                else:
                    group = re.sub(r"_\d+$", "", table["name"])
                    random += group == "random"
                    if group == "random" and random % 2:
                        continue
                    yield group, row["id"], given, decision(given["workers"], given["body"])


def main():
    groups = {}
    for group, ident, given, expected in programs():
        rows = groups.setdefault(group, [])
        rows.append({"id": f"{group}_{len(rows)}_of_{ident}", "input": given, "expected": expected})
    head = {"schema_version": 1, "module": "task_ledger_paths",
            "lean_module": "QCore.TaskLedgerPaths", "lean_audit": "AuditTaskLedger.lean"}
    out = ["{"] + [f"  {json.dumps(k)}: {json.dumps(v)}," for k, v in head.items()]
    out.append('  "tables": [')
    tables = [(f"{g}_{i // 20}", rows[i:i + 20]) for g, rows in groups.items()
              for i in range(0, len(rows), 20)]
    for i, (name, rows) in enumerate(tables):
        table = {
            "name": name, "lean_fn": "decideCase", "call_style": "struct",
            "lean_input_type": "Case", "lean_output_type": "Decision",
            "fields": [{"name": n, "lean_kind": "ctor"} for n in ("workers", "body")],
            "output_kind": "ctor", "expected_count": len(rows),
        }
        out.append("    " + json.dumps(table)[:-1] + ', "vectors": [')
        out.append(",\n".join("      " + json.dumps(r) for r in rows))
        out.append("    ]}" + ("," if i + 1 < len(tables) else ""))
    out += ["  ]", "}"]
    sys.stdout.write("\n".join(out) + "\n")
    print({g: len(rows) for g, rows in groups.items()}, file=sys.stderr)


if __name__ == "__main__":
    main()
