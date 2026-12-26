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

"""Generate crates/qcore-core/tests/vectors/source_task_trace.vectors.json.

Card CONF-SOURCE-TRACE-REFINEMENT. The rows are programs of the fragment
`QCore.SourceTaskTrace.Program`; `expected` is this script's own transcription
of `lower`. Neither side trusts it: `proof/QCore/Vectors/SourceTaskTraceVectors.lean`
decides every row against the Lean `lower`, and
`compiler/tests/source_task_trace_vectors.rs` renders every row to source text
and compares the compiler's acceptance and reference trace.

Tables: `short_0..` every body of at most three statements over the names bound
so far (exhaustive); `accepted_*` random accepted bodies; `defective_*` one edit
away from an accepted body; `named` hand-picked boundaries.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import json
import random
import sys

LIMIT = 2147483648
WORKERS = [(0, "keep"), (0, "release"), (0, "yield")]


def binder(stmt):
    return None if stmt[0] == "drop" else stmt[1]


def lower(workers, body, result):
    env, trace, gen, child = {}, [], 1, 1
    for s in body:
        op = s[0]
        name = binder(s)
        if name is not None and name in env:
            return None
        if op == "alloc":
            if s[2] >= LIMIT:
                return None
            env[name] = ("buffer", gen, s[2])
            trace.append(["allocated", 0, gen, s[2]])
            gen += 1
        elif op == "spawn":
            held = env.get(s[3], ("unbound",))
            if s[2] >= len(workers) or held[0] != "buffer":
                return None
            env[s[3]] = ("spent",)
            env[name] = ("handle", child, workers[s[2]], held[1], held[2])
            trace.append(["spawned", child, s[2]])
            child += 1
        elif op == "join":
            held = env.get(s[2], ("unbound",))
            if held[0] != "handle":
                return None
            _, c, (reads, finish), g, v = held
            env[s[2]] = ("spent",)
            trace += [["read", c, g, v]] * (reads + (finish == "yield"))
            if finish == "keep":
                env[name] = ("buffer", g, v)
                outcome = ["buffer", g]
            else:
                trace.append(["dropped", c, g])
                env[name] = ("unit",) if finish == "release" else ("int", v)
                outcome = "unit" if finish == "release" else ["i32", v]
            trace += [["completed", c, outcome], ["joined", c]]
        else:
            held = env.get(s[2] if op == "read" else s[1], ("unbound",))
            if held[0] != "buffer":
                return None
            if op == "read":
                env[name] = ("int", held[2])
                trace.append(["read", 0, held[1], held[2]])
            else:
                env[s[1]] = ("spent",)
                trace.append(["dropped", 0, held[1]])
    if any(b[0] in ("buffer", "handle") for b in env.values()):
        return None
    if result[0] == "lit":
        if result[1] >= LIMIT:
            return None
        value = result[1]
    else:
        held = env.get(result[1], ("unbound",))
        if held[0] != "int":
            return None
        value = held[1]
    return trace + [["completed", 0, ["i32", value]]]


def ctor(value):
    if isinstance(value, (list, tuple)):
        return {"ctor": value[0], "args": [ctor(v) if isinstance(v, (list, tuple)) else v
                                          for v in value[1:]]}
    return value


def cons(items):
    out = "nil"
    for item in reversed(items):
        out = {"ctor": "cons", "args": [ctor(item), out]}
    return out


def row(ident, workers, body, result):
    trace = lower(workers, body, result)
    return {
        "id": ident,
        "input": {
            "workers": cons([("leaf", reads, finish) for reads, finish in workers]),
            "body": cons(body),
            "result": ctor(result),
        },
        "expected": "none" if trace is None else {"ctor": "some", "args": [cons(trace)]},
    }


def short_bodies():
    """Every body of length at most 3; statement i binds name i."""
    def grow(prefix, names):
        yield prefix
        if len(prefix) == 3:
            return
        i = len(prefix)
        moves = [("alloc", i, 5 + i)]
        for x in names or [0]:
            if names:
                moves += [("spawn", i, w, x) for w in range(3)]
            moves += [("join", i + (not names), x), ("read", i + (not names), x), ("drop", x)]
        for m in moves:
            b = binder(m)
            yield from grow(prefix + [m], names + ([b] if b is not None else []))
    yield from grow([], [])


def random_accepted(rng):
    workers = [(rng.randrange(3), rng.choice(["keep", "release", "yield"]))
               for _ in range(rng.randrange(1, 4))]
    body, buffers, handles, ints, name = [], [], {}, [], 0
    def finish_join(h):
        nonlocal name
        w = handles.pop(h)
        body.append(("join", name, h))
        if workers[w][1] == "keep":
            buffers.append(name)
        elif workers[w][1] == "yield":
            ints.append(name)
        name += 1
    for _ in range(rng.randrange(4, 9)):
        moves = ["alloc"] + ["spawn"] * (3 * bool(buffers)) + ["read"] * bool(buffers) + \
            ["drop"] * bool(buffers) + ["join"] * (2 * bool(handles))
        m = rng.choice(moves)
        if m == "alloc":
            body.append(("alloc", name, rng.randrange(100)))
            buffers.append(name)
            name += 1
        elif m == "spawn":
            x = buffers.pop(rng.randrange(len(buffers)))
            w = rng.randrange(len(workers))
            body.append(("spawn", name, w, x))
            handles[name] = w
            name += 1
        elif m == "read":
            body.append(("read", name, rng.choice(buffers)))
            ints.append(name)
            name += 1
        elif m == "drop":
            body.append(("drop", buffers.pop(rng.randrange(len(buffers)))))
        else:
            finish_join(rng.choice(sorted(handles)))
    while handles:
        finish_join(rng.choice(sorted(handles)))
    while buffers:
        body.append(("drop", buffers.pop(rng.randrange(len(buffers)))))
    result = ("var", rng.choice(ints)) if ints and rng.random() < 0.7 else ("lit", rng.randrange(100))
    return workers, body, result


def one_edit(rng, workers, body, result):
    body = list(body)
    how = rng.choice(["delete", "swap", "retarget", "result", "again"])
    i = rng.randrange(len(body))
    if how == "delete":
        del body[i]
    elif how == "swap":
        j = rng.randrange(len(body))
        body[i], body[j] = body[j], body[i]
    elif how == "retarget":
        s = body[i]
        if s[0] != "alloc":
            body[i] = s[:-1] + (rng.randrange(len(body)),)
    elif how == "again":
        s = body[i]
        if s[0] in ("drop", "join", "spawn"):
            body.insert(rng.randrange(i + 1, len(body) + 1),
                        s if s[0] == "drop" else (s[0], 90) + s[2:])
    else:
        result = ("var", rng.randrange(len(body)))
    return workers, body, result


def main():
    rng = random.Random(20261226)
    tables = []

    def table(name, rows):
        tables.append({
            "name": name, "lean_fn": "lower", "call_style": "struct",
            "lean_input_type": "Program", "lean_output_type": "Option (List TaskTraceRelation.Event)",
            "fields": [{"name": n, "lean_kind": "ctor"} for n in ("workers", "body", "result")],
            "output_kind": "ctor", "expected_count": len(rows), "vectors": rows,
        })

    def chunked(name, rows, size=26):
        for n, i in enumerate(range(0, len(rows), size)):
            table(f"{name}_{n}", rows[i:i + size])

    short = [row(f"short_{i}", WORKERS, b, ("lit", 0)) for i, b in enumerate(short_bodies())]
    chunked("short", short)

    accepted, seen = [], set()
    while len(accepted) < 52:
        p = random_accepted(rng)
        if len(p[1]) <= 13 and repr(p) not in seen:
            seen.add(repr(p))
            assert lower(*p) is not None
            accepted.append(p)
    chunked("accepted", [row(f"accepted_{i}", *p) for i, p in enumerate(accepted)])

    defective = []
    while len(defective) < 52:
        base = rng.choice(accepted)
        p = one_edit(rng, *base)
        binders = [binder(s) for s in p[1] if binder(s) is not None]
        # An edit that changes nothing, and a reused name, are not defects here:
        # name reuse is decided by the `named` rows.
        if repr(p) in seen or len(set(binders)) != len(binders):
            continue
        seen.add(repr(p))
        defective.append(p)
    chunked("defective", [row(f"defective_{i}", *p) for i, p in enumerate(defective)])

    keep, release, yields = [(0, "keep")], [(0, "release")], [(0, "yield")]
    move = [("alloc", 0, 42), ("spawn", 1, 0, 0), ("join", 2, 1)]
    named = [
        ("ct01", keep, move + [("read", 3, 2), ("drop", 2)], ("var", 3)),
        ("f02_concurrent", [(1, "keep")],
         [("alloc", 0, 42), ("alloc", 1, 7), ("spawn", 2, 0, 0), ("read", 3, 1), ("drop", 1),
          ("join", 4, 2), ("read", 5, 4), ("drop", 4)], ("var", 5)),
        ("literal_largest", keep, [], ("lit", LIMIT - 1)),
        ("literal_past_largest", keep, [], ("lit", LIMIT)),
        ("payload_largest", yields, [("alloc", 0, LIMIT - 1)] + move[1:], ("var", 2)),
        ("payload_past_largest", keep, [("alloc", 0, LIMIT), ("drop", 0)], ("lit", 0)),
        ("root_reads_twice", keep,
         [("alloc", 0, 5), ("read", 1, 0), ("read", 2, 0), ("drop", 0)], ("var", 2)),
        ("child_reads_twice", [(2, "release")], move, ("lit", 1)),
        ("reads_across_the_join", [(1, "keep")],
         [("alloc", 0, 5), ("read", 3, 0), ("spawn", 1, 0, 0), ("join", 2, 1), ("read", 4, 2),
          ("drop", 2)], ("var", 4)),
        ("missing_worker", keep, [("alloc", 0, 5), ("spawn", 1, 1, 0), ("join", 2, 1)], ("lit", 0)),
        ("same_block_name_reuse", keep,
         [("alloc", 0, 5), ("read", 1, 0), ("read", 1, 0), ("drop", 0)], ("var", 1)),
        ("unit_returned", release, move, ("var", 2)),
        ("buffer_returned", keep, move, ("var", 2)),
        ("value_never_bound", keep, [], ("var", 0)),
        ("one_buffer_through_two_workers", [(1, "keep"), (0, "yield")],
         move + [("spawn", 3, 1, 2), ("join", 4, 3)], ("var", 4)),
        ("joins_out_of_creation_order", [(0, "keep"), (1, "yield")],
         [("alloc", 0, 1), ("alloc", 1, 2), ("spawn", 2, 0, 0), ("spawn", 3, 1, 1),
          ("join", 4, 3), ("join", 5, 2), ("drop", 5)], ("var", 4)),
    ]
    table("named", [row(i, w, b, r) for i, w, b, r in named])

    head = {"schema_version": 1, "module": "source_task_trace",
            "lean_module": "QCore.SourceTaskTrace", "lean_audit": "AuditSourceTaskTrace.lean"}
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
    rows = [r for t in json.loads(text)["tables"] for r in t["vectors"]]
    admitted = sum(r["expected"] != "none" for r in rows)
    print(f"{len(rows)} rows: {admitted} accepted, {len(rows) - admitted} refused", file=sys.stderr)


if __name__ == "__main__":
    main()
