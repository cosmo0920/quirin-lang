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

"""Generate scalar_calls_printing.vectors.json (card SCALAR-CALLS-TYPE-SOUNDNESS,
third slice).

A row is a `QCore.ScalarCallsConstructs.Module`, and `expected` is the outcome and
the output that `printing_model.py` computes.

Tables: `texts_*` crosses every scalar type, both renderings and the boundary values,
and every sink; `rows_*` every printing statement, in the function or in a callee,
under every row (exhaustive); `numbers_*` `print(EXPR);` beside each newer construct;
`named_*` hand-picked; `random_*` generated accepted programs with printing;
`edited_*` one edit away from one of those.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import random

import printing_model as pm
from printing_model import cons, model, observe, second

INTS, UNIT, let, ret = second.INTS, second.UNIT, second.let, second.ret
MUT, QUIET, THROWS = second.MUT, second.QUIET, second.THROWS
ONE, S0, S1, ZERO = second.ONE, second.S0, second.S1, second.ZERO

IO, FULL = (False, False, True), (True, True, True)
LEVELS = ["trace", "debug", "info", "warn", "error", "fatal"]
FLUSH = ("discard", ("flush",))


def row(ident, target, records, program, entry=0, args=()):
    # The generated Lean file wants one arity: every listed row states its `io`.
    stated = [(r if r is None else (*r, False)[:3], *rest) for r, *rest in program]
    return {"id": ident,
            "input": {**model.j_module(target, records, stated), "entry": entry,
                      "arguments": cons(list(args))},
            "expected": observe(target, records, program, entry, list(args))}


def number(e):
    return "discard", ("print", e)


def line(e, rendering="dec", sink=None):
    return "discard", ("line", sink, rendering, e)


def text_rows():
    """Closed entries, so that the compiler publishes each text as well."""
    def shown(ty, value, rendering, sink):
        value = ("bool", value == 1) if ty == "bool" else ("int", value)
        return [(None, [], UNIT, ret(None, ("discard", ("call", 1, value)))),
                (None, [ty], UNIT, ret(None, line(S0, rendering, sink)))]

    n = 0
    for ty in ["bool", *INTS, "isize", "usize"]:
        for target in (["w32", "w64", None] if ty.endswith("size") else [None]):
            limit = model.limits(target, ty)
            lo, hi = limit or (0, 1)
            for rendering in ("dec", "hex"):
                for value in sorted({v for v in (-1, 0, 1, 10, 171) if lo <= v <= hi}
                                    | {lo, hi}) if limit and hi > 1 else [0, 1]:
                    sink = [None, *LEVELS][n % 7]
                    yield row(f"text_{n}", target, [], shown(ty, value, rendering, sink))
                    n += 1
    for sink in [None, *LEVELS]:
        for rendering in ("dec", "hex"):
            yield row(f"text_{n}", None, [], shown("i32", -2, rendering, sink))
            n += 1


def io_rows():
    n = 0
    shows = [[number(S0)], [line(S0)], [line(S0, "hex", "warn")], [FLUSH], []]
    for show in shows:
        for outer in (None, QUIET, IO, MUT, (False, True, True)):
            yield row(f"row_{n}", None, [], [(outer, ["i32"], UNIT, ret(None, *show))], 0, [3])
            n += 1
            for inner in (None, QUIET, IO):
                call = ("discard", ("call", 1, S0))
                yield row(f"row_{n}", None, [], [(outer, ["i32"], UNIT, ret(None, call)),
                                                 (inner, ["i32"], UNIT, ret(None, *show))], 0, [3])
                n += 1


def number_rows():
    """`print(EXPR);` beside one construct, in the same function and in another."""
    raising = (THROWS, [], "i32", ("raise", [], ("variant", "overflow")))
    p = ("construct", 0, [(0, ONE)])
    beside = [
        ("nothing", [], []), ("arithmetic", [let(("neg", ("binary", "rem", S0, ("int", 5))))], []),
        ("call", [let(("call", 1, S0))], [(None, ["i32"], "i32", ret(S0))]),
        ("unit_call", [("discard", ("call", 1))], [(None, [], UNIT, ret())]),
        ("record_declared", [], []), ("i32_annotation", [let(ONE, "i32")], []),
        ("bool", [let(("bool", True))], []), ("u8", [let(ONE, "u8")], []),
        ("compare", [let(("compare", "lt", S0, ONE))], []),
        ("convert_to_i32", [let(("convert", S0, "i32"))], []),
        ("record", [let(p)], []), ("field", [let(("field", p, [0]))], []),
        ("write", [let(p), ("write", 1, [0], ONE)], []),
        ("line", [line(S0)], []), ("flush", [FLUSH], []),
        ("bool_parameter", [], [(None, ["bool"], UNIT, ret())]),
        ("u8_result", [], [(None, [], "u8", ret(ONE))]),
        ("record_parameter", [], [(None, [("record", 0)], UNIT, ret())]),
        ("throws_row", [], [(THROWS, [], "i32", ret(ONE))]),
        ("io_row", [], [(IO, [], "i32", ret(ONE))]), ("mut_row", [], [(MUT, [], "i32", ret(ONE))]),
        ("raise", [], [raising]),
        ("match", [], [(None, [], "i32", ("handle", [], 2, [], True, ret(ZERO), ret(ONE))),
                       raising]),
        ("propagate", [], [(THROWS, [], "i32", ret(("try", 2))), raising]),
        ("line_elsewhere", [], [(None, [], UNIT, ret(None, line(ONE)))]),
        ("flush_elsewhere", [], [(None, [], UNIT, ret(None, FLUSH))]),
    ]
    for name, statements, others in beside:
        records = [[(0, "i32")]] if "record" in name or name in ("field", "write") else []
        # A second function, so that no row is `source.buffer.v1`'s.
        others = others or [(None, [], UNIT, ret())]
        yield row(f"number_{name}", None, records,
                  [(None, ["i32"], UNIT, ret(None, *statements, number(S0))), *others], 0, [41])


def named_rows():
    big = ("int", 2147483647)
    div = ("binary", "div", ONE, S0)
    raising = (THROWS + (True,), ["i32"], "i32", ret(div, line(S0), FLUSH, line(ONE, "hex", "error")))
    handler = (None, ["i32"], "i32", ("handle", [line(("int", 5))], 1, [S0], True,
                                      ret(S1, line(S1, "dec", "info")),
                                      ret(ZERO, line(("int", -7), "hex"))))
    calls = ("binary", "add", ("call", 1, S0), ("call", 1, ONE))
    noisy = (None, ["i32"], "i32", ret(S0, number(S0)))
    cases = [
        ("number_sum", [(None, ["i32"], UNIT, ret(None, number(("binary", "add", S0, ONE))))], [4]),
        ("number_faults", [(None, ["i32"], UNIT, ret(None, number(ONE),
                            number(("binary", "add", S0, big))))], [4]),
        ("number_maximum", [(None, [], UNIT, ret(None, number(big), number(("neg", big))))], []),
        ("number_out_of_range", [(None, [], UNIT, ret(None, number(("int", 2147483648))))], []),
        ("number_bool", [(None, [], UNIT, ret(None, number(("bool", True))))], []),
        ("number_u8", [(None, ["u8"], UNIT, ret(None, number(S0)))], [1]),
        ("number_unit", [(None, [], UNIT, ret(None, number(("call", 1)))),
                         (None, [], UNIT, ret())], []),
        ("number_unbound", [(None, [], UNIT, ret(None, number(S0)))], []),
        ("number_constant_fault", [(None, [], UNIT, ret(None, number(("binary", "div", ONE, ZERO))))],
         []),
        ("numbers_in_call_order", [(None, ["i32"], "i32", ret(calls, number(ZERO))), noisy], [7]),
        ("numbers_in_argument_order", [(None, ["i32"], "i32", ret(("call", 2, ("call", 1, S0),
                                                                  ("call", 1, ONE)))), noisy,
                                       (None, ["i32", "i32"], "i32",
                                        ret(S1, number(S1), number(S0)))], [7]),
        ("number_printed_in_print", [(None, ["i32"], UNIT, ret(None, number(calls))), noisy], [7]),
        ("print_twice_through_calls", [(IO, [], "i32", ret(("call", 1), number(ONE))),
                                       (IO, [], "i32", ret(("call", 2), number(("int", 2)))),
                                       (IO, [], "i32", ret(ZERO, number(("int", 3))))], []),
        ("io_lost_in_the_middle", [(IO, [], "i32", ret(("call", 1), number(ONE))),
                                   (QUIET, [], "i32", ret(("call", 2))),
                                   (IO, [], "i32", ret(ZERO, number(("int", 3))))], []),
        ("io_lost_in_an_argument", [(QUIET, ["i32"], "i32", ret(("call", 2, ("call", 1, S0)))),
                                    noisy, (None, ["i32"], "i32", ret(S0))], [1]),
        ("raise_keeps_the_lines", [raising], [0]),
        ("return_after_the_lines", [raising], [3]),
        ("match_ok_prints", [handler, raising], [1]),
        ("match_err_prints", [handler, raising], [0]),
        ("propagated_lines", [(FULL, ["i32"], "i32", ret(S1, line(ONE), let(("try", 1, S0)),
                                                        line(S1))), raising], [0]),
        ("propagated_lines_return", [(FULL, ["i32"], "i32", ret(S1, line(ONE), let(("try", 1, S0)),
                                                               line(S1))), raising], [1]),
        ("match_under_a_row_without_io", [(QUIET, *handler[1:]), raising], [1]),
        ("error_arm_prints_without_io", [(QUIET, ["i32"], "i32", (
            "handle", [], 1, [S0], False, ret(S1), ret(ZERO, line(ONE)))),
            (THROWS, ["i32"], "i32", ret(div))], [1]),
        ("raise_block_prints_without_io", [(THROWS, [], "i32", (
            "raise", [line(ONE)], ("variant", "overflow")))], []),
        ("raise_block_prints", [(FULL, [], "i32", (
            "raise", [line(ONE)], ("variant", "overflow")))], []),
        ("fault_loses_the_lines", [(None, ["i32"], "i32", ret(div, line(ONE)))], [0]),
        ("line_literal_minimum", [(None, [], UNIT, ret(None, line(("int", -2147483648), "hex"),
                                                      line(("int", -2147483648))))], []),
        ("line_literal_out_of_range", [(None, [], UNIT, ret(None, line(("int", 2147483648))))], []),
        ("line_unbound", [(None, [], UNIT, ret(None, line(S0)))], []),
        ("line_expression", [(None, ["u8"], UNIT, ret(None, line(("binary", "add", S0, ONE), "hex")))],
         [254]),
        ("line_expression_faults", [(None, ["u8"], UNIT, ret(None, line(("binary", "add", S0, ONE))))],
         [255]),
        ("line_comparison", [(None, ["u8"], UNIT, ret(None, line(("compare", "lt", S0, ONE))))], [0]),
        ("line_comparison_hex", [(None, ["u8"], UNIT, ret(None, line(("compare", "lt", S0, ONE), "hex")))],
         [0]),
        ("line_of_a_call", [(None, [], UNIT, ret(None, line(("call", 1), "hex"))),
                            (None, [], "i64", ret(("int", -1), line(ONE)))], []),
        ("line_of_unit", [(None, [], UNIT, ret(None, line(("call", 1)))),
                          (None, [], UNIT, ret())], []),
        ("line_shares_the_step", [(None, [], UNIT, ret(None, *[line(ONE)] * 12))], []),
        ("bad_argument_prints_nothing", [(None, ["u8"], UNIT, ret(None, line(S0)))], [256]),
    ]
    for name, program, args in cases:
        yield row(name, None, [], program, 0, args)
    pair = [[(0, "u8"), (1, "bool")]]
    make = let(("construct", 0, [(0, ("int", 200)), (1, ("bool", True))]))
    other = (None, [], UNIT, ret())
    for name, statements in [
            ("line_of_a_record", [line(S0)]), ("line_of_a_field", [line(("field", S0, [0]), "hex")]),
            ("line_of_a_bool_field", [line(("field", S0, [1]))]),
            ("line_after_a_write", [("write", 0, [0], ("int", 9)), let(("field", S0, [0])), line(S1)])]:
        yield row(name, None, pair, [(None, [], UNIT, ret(None, make, *statements)), other])
    cycle = [(QUIET, ["i32"], UNIT, ret(None, ("discard", ("call", 1, S0)))),
             (None, ["i32"], UNIT, ret(None, ("discard", ("call", 0, S0)), number(ONE)))]
    yield row("io_in_a_cycle", None, [], cycle, 0, [1])


# Generated programs ---------------------------------------------------------

def widened_rows(rng, program):
    """The program with `io` in some rows, and printing statements over its names."""
    def body(params, block):
        env, out = list(params), []

        def shown():
            slot = rng.randrange(-1, len(env))
            if slot < 0 or env[slot] is None:
                return line(("int", rng.randrange(-300, 300)), rng.choice(["dec", "hex"]), sink())
            rendering = "dec" if env[slot] == "bool" else rng.choice(["dec", "hex"])
            return line(("slot", slot), rendering, sink())

        def sink():
            return rng.choice([None, None, *LEVELS])

        def maybe():
            if rng.random() < 0.4:
                out.append(shown() if rng.random() < 0.9 else FLUSH)

        maybe()
        for s in block[1]:
            out.append(s)
            if s[0] == "bind":
                # Only an annotation says what a name's type is here.
                env.append(None if s[1] is None or model.is_record(s[1]) else s[1])
            maybe()
        if block[0] == "handle":
            f = block[2]
            value = program[f][2]
            return (*block[:1], out, *block[2:5], body([*env, value], block[5]), body(env, block[6]))
        return (block[0], out, *block[2:])

    changed = []
    for r, params, result, block in program:
        known = [None if model.is_record(t) else t for t in params]
        r = r if r is None or rng.random() < 0.05 else (*r, True)
        changed.append((r, params, result, body(known, block)))
    return changed


def edit(rng, target, records, program, entry, args):
    """One change: to a row's `io`, to a printing statement, or as in the second slice."""
    if rng.random() < 0.4:
        return second.edit(rng, target, records, program, entry, args)
    shows = [(p, x) for p, x in second.leaves_of(program) if x and x[0] in pm.SHOWS]
    rows = [f for f, x in enumerate(program) if x[0] is not None]
    if rows and (not shows or rng.random() < 0.5):
        f = rng.choice(rows)
        r = program[f][0]
        new = r[:2] if len(r) == 3 else (*r, True)
        return target, records, second.replaced(program, (f, 0), new), entry, args
    if not shows:
        return second.edit(rng, target, records, program, entry, args)
    path, x = rng.choice(shows)
    slot = ("slot", rng.randrange(5))
    new = ("line", None, "hex", slot) if x[0] != "line" else rng.choice([
        ("print", x[3]), (*x[:3], slot), (*x[:2], "hex" if x[2] == "dec" else "dec", x[3]),
        ("flush",)])
    return target, records, second.replaced(program, path, new), entry, args


def kind_of(m):
    x = observe(*m)["args"][0]
    return x if isinstance(x, str) else x["ctor"]


def generated():
    rng = random.Random(20261229)
    accepted, edited, seen, tally = [], [], set(), {}
    quota = {"value": 35, "record": 10, "raised": 35, "unit": 10, "fault": 10}
    while len(accepted) < sum(quota.values()):
        target, records, program, entry, args = second.random_module(rng)
        m = target, records, widened_rows(rng, program), entry, args
        if len(repr(m[2])) > 1500 or repr(m) in seen:
            continue
        kind = kind_of(m)
        written = observe(*m)["args"][1] != "nil"
        if tally.get(kind, 0) >= quota.get(kind, 0) or not written and kind != "fault":
            continue
        tally[kind] = tally.get(kind, 0) + 1
        seen.add(repr(m))
        accepted.append(m)
    refused = 0
    while len(edited) < 120:
        m = edit(rng, *rng.choice(accepted))
        if repr(m) in seen or not second.ascending(m[2]):
            continue
        gone = kind_of(m) == "refused"
        if gone and refused == 80 or not gone and len(edited) - refused == 40:
            continue
        refused += gone
        seen.add(repr(m))
        edited.append(m)
    return ([row(f"random_{i}", *m) for i, m in enumerate(accepted)],
            [row(f"edited_{i}", *m) for i, m in enumerate(edited)])


if __name__ == "__main__":
    tables = []
    random_, edited_ = generated()
    for name, rows, size in [
            ("texts", text_rows(), 40), ("rows", io_rows(), 40), ("numbers", number_rows(), 40),
            ("named", named_rows(), 24), ("random", random_, 20), ("edited", edited_, 20)]:
        rows = list(rows)
        for n, i in enumerate(range(0, len(rows), size)):
            tables.append(second.table(f"{name}_{n}", "observe", "ScalarCallsConstructs.Module",
                                       "Observed", "nat", rows[i:i + size]))
    second.emit("scalar_calls_printing", "ScalarCallsPrinting", tables)
