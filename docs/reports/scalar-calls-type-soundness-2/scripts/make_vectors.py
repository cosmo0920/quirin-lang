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

"""Generate scalar_calls_constructs.vectors.json and scalar_calls_admission.vectors.json
(card SCALAR-CALLS-TYPE-SOUNDNESS, second slice).

A row is a `QCore.ScalarCallsConstructs.Module`: a program with typed errors,
records or both, an entry and its arguments; `expected` is `model.py`'s decision.

Tables: `uses_*` every way to use a call against every callee and caller row
(exhaustive); `variants_*` each operation raising each error it can;
`throwing_*` and `records_*` hand-picked boundaries; `random_*` generated
accepted programs; `edited_*` one edit away from one of those.

The admission file holds recursive programs: `runs_*` are runs as above; a row of
the other tables names an entry, or none for a library, and expects the admission.
`guards_*` crosses the parts of a measured function, `rules_*` is hand-picked,
`cyclic_*` is generated.

Usage: python3 make_vectors.py constructs|admission > <vectors.json>   (deterministic)
"""

import json
import random
import sys

from model import (MAX_FIELDS, UNIT, Checker, Refused, Stop, admit, cons, decide, is_record,
                   j_module, option)

INTS = ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"]
QUIET, THROWS, MUT, BOTH = (False, False), (True, False), (False, True), (True, True)
VARIANTS = ["overflow", "divisionByZero", "outOfRange"]
ONE, ZERO, S0, S1, S2 = ("int", 1), ("int", 0), ("slot", 0), ("slot", 1), ("slot", 2)


def row(ident, target, records, program, entry=0, args=()):
    return {"id": ident,
            "input": {**j_module(target, records, program), "entry": entry,
                      "arguments": cons(list(args))},
            "expected": decide(target, records, program, entry, list(args))}


def ret(e=None, *body):
    return ("ret", list(body), e)


def let(e, ty=None):
    return ("bind", ty, e)


# Typed errors ---------------------------------------------------------------

def use_rows():
    """Callee 1 raises on 0, callee 2 raises and returns `unit`, callee 3 is plain."""
    reciprocal = ("binary", "div", ONE, S0)
    callees = [(THROWS, ["i32"], "i32", ret(reciprocal)),
               (THROWS, ["i32"], UNIT, ret(None, let(reciprocal))),
               (None, ["i32"], "i32", ret(S0))]
    n = 0
    for f in (1, 2, 3):
        value = UNIT if f == 2 else "i32"
        call, attempt = ("call", f, S0), ("try", f, S0)
        blocks = [(value, ret(call)), (value, ret(attempt)),
                  ("i32", ret(ONE, ("discard", call))), ("i32", ret(ONE, ("discard", attempt))),
                  ("i32", ret(S1, let(call))), ("i32", ret(S1, let(attempt)))]
        for first in (True, False):
            for err in (ret(("int", -1)), ("raise", [], ("bound", 0)),
                        ("raise", [], ("variant", "outOfRange")), ("raise", [], ("bound", 1))):
                blocks.append(("i32", ("handle", [], f, [S0], first, ret(S1), err)))
        for caller in (None, QUIET, THROWS):
            for result, block in blocks:
                program = [(caller, ["i32"], result, block), *callees]
                for arg in (0, 1):
                    yield row(f"use_{n}", None, [], program, 0, [arg])
                    n += 1


def variant_rows():
    """Each fault, raised, propagated once and handed on by a `match`."""
    n = 0
    for ty in INTS:
        lo = -(1 << int(ty[1:]) - 1) if ty[0] == "i" else 0
        hi = (1 << int(ty[1:]) - (ty[0] == "i")) - 1
        binary = [("add", hi, 1), ("sub", lo, 1), ("mul", hi, 2), ("div", hi, 0), ("rem", hi, 0)]
        binary += [("div", lo, -1), ("rem", lo, -1)] if lo else []
        cases = [(("binary", op, S0, S1), a, b) for op, a, b in binary]
        cases += [(("neg", S0), lo or 1, 0),
                  (("convert", ("convert", S0, "i8" if lo == 0 else "u8"), ty), lo or hi, 0)]
        for e, a, b in cases:
            program = [
                (THROWS, [ty, ty], ty, ("handle", [], 1, [S0, S1], n % 2 == 0, ret(S2),
                                        ("raise", [], ("bound", 0)))),
                (THROWS, [ty, ty], ty, ret(S2, let(("try", 2, S0, S1)))),
                (THROWS, [ty, ty], ty, ret(e))]
            yield row(f"variant_{n}", None, [], program, 0, [a, b])
            n += 1


def throwing_rows():
    div = (THROWS, ["i32", "i32"], "i32", ret(("binary", "div", S0, S1)))
    boom = (THROWS, [], "i32", ("raise", [], ("variant", "overflow")))
    plain = (None, ["i32", "i32"], "i32", ret(("binary", "div", S0, S1)))

    def handle(args, ok, err, first=True, body=(), f=1):
        return ("handle", list(body), f, args, first, ok, err)

    raise0 = ("raise", [], ("bound", 0))
    nested = handle([S0, S1], ret(S2), handle([ONE, S1], ret(ONE), ("raise", [], ("bound", 1))))
    cases = [
        ("raise_undeclared", [(None, [], "i32", ("raise", [], ("variant", "overflow")))]),
        ("raise_undeclared_row", [(QUIET, [], "i32", ("raise", [], ("variant", "overflow")))]),
        *((f"raise_{v}", [(THROWS, [], "i32", ("raise", [], ("variant", v)))]) for v in VARIANTS),
        ("raise_from_unit", [(THROWS, [], UNIT, ("raise", [], ("variant", "overflow")))]),
        ("raise_unbound", [(THROWS, [], "i32", raise0)]),
        ("raise_after_statements",
         [(THROWS, ["i32", "i32"], "i32", ("raise", [("discard", ("try", 1, S0, S1))],
                                           ("variant", "outOfRange"))), div], [1, 0]),
        ("fault_inside_plain_callee_is_not_caught",
         [(None, ["i32"], "i32", handle([S0], ret(S1), ret(ZERO))),
          (THROWS, ["i32"], "i32", ret(("call", 2, ONE, S0))), plain], [0]),
        ("argument_error_is_not_the_calls",
         [(THROWS, ["i32", "i32"], "i32", handle([("try", 1, S0, S1), ONE], ret(ONE), ret(ZERO))),
          div], [1, 0]),
        ("argument_operation_raises_before_the_match",
         [(THROWS, ["i32", "i32"], "i32",
           handle([("binary", "rem", S0, S1), ONE], ret(ONE), ret(ZERO))), div], [1, 0]),
        ("argument_operation_faults_before_the_match",
         [(None, ["i32", "i32"], "i32",
           handle([("binary", "rem", S0, S1), ONE], ret(ONE), ret(ZERO))), div], [1, 0]),
        ("nested_match_rebinds", [(THROWS, ["i32", "i32"], "i32", nested), div], [1, 0]),
        ("nested_match_first_error",
         [(THROWS, ["i32", "i32"], "i32",
           handle([S0, S1], ret(S2), handle([], ret(ONE), raise0, f=2))), div, boom], [1, 0]),
        ("nested_match_second_error",
         [(THROWS, ["i32", "i32"], "i32",
           handle([S0, S1], ret(S2), handle([], ret(ONE), ("raise", [], ("bound", 1)), f=2))),
          div, boom], [1, 0]),
        ("error_is_not_in_the_ok_arm",
         [(THROWS, ["i32", "i32"], "i32", handle([S0, S1], raise0, ret(ONE))), div], [1, 1]),
        ("error_is_not_in_the_ok_arm_written_second",
         [(THROWS, ["i32", "i32"], "i32", handle([S0, S1], raise0, ret(ONE), False)), div], [1, 1]),
        ("value_is_not_in_the_error_arm",
         [(THROWS, ["i32", "i32"], "i32", handle([S0, S1], ret(S2), ret(S2))), div], [1, 0]),
        ("arms_bind_the_same_slot",
         [(None, ["i32", "i32"], "i32",
           handle([S0, S1], ret(S2, let(ONE)), ret(S2, let(("int", 5))))), div], [1, 0]),
        ("arms_bind_the_same_slot_err_first",
         [(None, ["i32", "i32"], "i32",
           handle([S0, S1], ret(("slot", 3), let(("int", 6))), ret(S2, let(("int", 5))), False)),
          div], [1, 1]),
        ("statements_run_before_the_match",
         [(None, ["i32"], "i32", handle([S1, S0], ret(S2), ret(ZERO), body=[let(("int", 9))])),
          div], [3]),
        ("arm_of_another_type",
         [(None, ["i32", "i32"], "bool", handle([S0, S1], ret(S2), ret(("bool", True)))), div],
         [1, 1]),
        ("match_argument_count", [(None, ["i32"], "i32", handle([S0], ret(ONE), ret(ONE))), div]),
        ("match_unknown_callee", [(None, [], "i32", handle([], ret(ONE), ret(ONE), f=7))]),
        ("propagate_unknown_callee", [(THROWS, [], "i32", ret(("try", 7)))]),
        ("propagate_wrong_type", [(THROWS, ["i32"], "bool", ret(("try", 1, S0, S0))), div], [1]),
        ("propagate_argument_type",
         [(THROWS, ["u8"], "i32", ret(("try", 1, S0, S0))), div], [1]),
        ("propagate_inside_an_operation",
         [(THROWS, ["i32", "i32"], "i32", ret(("binary", "add", ("try", 1, S0, S1), ONE))), div],
         [6, 2]),
        ("left_error_wins",
         [(THROWS, ["i32", "i32"], "i32",
           ret(("binary", "add", ("try", 2), ("binary", "div", S0, S1)))), div, boom], [1, 0]),
        ("constant_fault_refuses_where_errors_are_declared",
         [(THROWS, [], "i32", ret(("binary", "div", ONE, ZERO)))]),
        ("unit_callee_matched",
         [(None, [], "i32", handle([], ret(ONE), ret(ONE))), (THROWS, [], UNIT, ret())]),
        ("unit_callee_propagated",
         [(THROWS, [], UNIT, ret(None, ("discard", ("try", 1)))), (THROWS, [], UNIT, ret())]),
        ("declared_and_never_raised", [(THROWS, ["i32"], "i32", ret(S0))], [4]),
        ("bool_result_raised", [(THROWS, [], "bool", handle([], ret(S0), raise0)),
                                (THROWS, [], "bool", ("raise", [], ("variant", "outOfRange")))]),
    ]
    for case in cases:
        yield row(case[0], None, [], case[1], 0, case[2] if len(case) > 2 else [])


# Records --------------------------------------------------------------------

P, Q = ("record", 0), ("record", 1)
PAIRS = [[(0, "i32"), (1, "u8")], [(2, P), (3, "bool")]]


def point(a, b=ONE):
    return ("construct", 0, [(0, a), (1, b)])


def box(p, c=("bool", True)):
    return ("construct", 1, [(2, p), (3, c)])


def field(e, *path):
    return ("field", e, list(path))


def write(slot, path, e):
    return ("write", slot, list(path), e)


def record_rows():
    trivial = [(None, [], "i32", ret(ONE))]

    def chain(depth, width=1):
        """Record i holds `width` of record i + 1; the last holds an i32."""
        return [[(n, ("record", i + 1)) for n in range(width)] for i in range(depth - 1)] + \
            [[(0, "i32")]]

    declarations = [
        ("empty", None, [[]]),
        ("one", None, [[(0, "i32")]]),
        ("same_name_twice", None, [[(0, "i32"), (0, "u8")]]),
        ("unit_field", None, [[(0, UNIT)]]),
        ("undeclared_field", None, [[(0, ("record", 4))]]),
        ("contains_itself", None, [[(0, ("record", 0))]]),
        ("contains_itself_through_another", None, [[(0, Q)], [(0, P)]]),
        ("declared_later", None, [[(0, Q)], [(0, "i32")]]),
        ("nested_8", None, chain(8)),
        ("nested_9", None, chain(9)),
        ("fields_32", None, [[(n, "bool") for n in range(MAX_FIELDS)]]),
        ("fields_33", None, [[(n, "bool") for n in range(MAX_FIELDS + 1)]]),
        ("usize_without_target", None, [[(0, "usize")]]),
        ("usize_with_target", "w32", [[(0, "usize")]]),
    ]
    for name, target, records in declarations:
        yield row(f"declared_{name}", target, records, trivial)

    make = (None, ["i32"], Q, ret(box(point(S0, ("int", 7)))))
    deep = field(S1, 2, 0)
    boom = (THROWS, [], "i32", ("raise", [], ("variant", "overflow")))
    range_ = (THROWS, [], "u8", ("raise", [], ("variant", "outOfRange")))

    def body(e, *statements, result="i32", caller=None, params=("i32",)):
        return (caller, list(params), result, ret(e, *statements))

    cases = [
        ("construct", [body(point(S0), result=P)], [5]),
        ("construct_nested", [make], [5]),
        ("construct_in_another_order",
         [body(("construct", 0, [(1, ONE), (0, S0)]), result=P)], [5]),
        ("construct_missing", [body(("construct", 0, [(0, S0)]), result=P)], [5]),
        ("construct_twice", [body(("construct", 0, [(0, S0), (0, S0)]), result=P)], [5]),
        ("construct_twice_beside_all",
         [body(("construct", 0, [(0, S0), (1, ONE), (0, S0)]), result=P)], [5]),
        ("construct_unknown",
         [body(("construct", 0, [(0, S0), (1, ONE), (2, ONE)]), result=P)], [5]),
        ("construct_swapped_names",
         [body(("construct", 0, [(1, S0), (0, ONE)]), result=P)], [5]),
        ("construct_literal_outside", [body(point(S0, ("int", 256)), result=P)], [5]),
        ("construct_undeclared", [body(("construct", 5, []), result=P)], [5]),
        ("construct_of_another_type", [body(point(S0), result=Q)], [5]),
        ("construct_as_a_scalar", [body(point(S0))], [5]),
        ("construct_field_is_another_record",
         [body(box(box(point(S0))), result=Q)], [5]),
        ("construct_field_raises",
         [body(point(("binary", "add", S0, ONE)), result=P)], [2147483647]),
        # Declared order: field 0 runs first although field 1 is written first.
        ("construct_runs_in_declared_order",
         [body(field(S1, 0), let(("construct", 0, [(1, ("try", 2)), (0, ("try", 1))])),
               caller=THROWS), boom, range_], [5]),
        ("read", [body(field(S1, 0), let(point(S0)))], [5]),
        ("read_second", [body(field(S1, 1), let(point(S0, ("int", 9))), result="u8")], [5]),
        ("read_nested", [body(deep, let(("call", 1, S0))), make], [5]),
        ("read_in_two_steps",
         [body(field(field(S1, 2), 0), let(("call", 1, S0))), make], [5]),
        ("read_a_record", [body(field(S1, 2), let(("call", 1, S0)), result=P), make], [5]),
        ("read_after_a_record",
         [body(field(S1, 3), let(("call", 1, S0)), result="bool"), make], [5]),
        ("read_of_a_call", [body(field(("call", 1, S0), 2, 1), result="u8"), make], [5]),
        ("read_of_a_construction", [body(field(point(S0), 0))], [5]),
        ("read_unknown", [body(field(S1, 2), let(point(S0)))], [5]),
        ("read_of_another_type", [body(field(S1, 1), let(point(S0)))], [5]),
        ("read_through_a_scalar", [body(field(S1, 0, 0), let(point(S0)))], [5]),
        ("read_of_a_scalar", [body(field(S0, 0))], [5]),
        ("read_of_a_literal", [body(field(ONE, 0))], [5]),
        ("read_of_unit", [body(field(("call", 1), 0)), (None, [], UNIT, ret())], [5]),
        ("record_added", [body(("binary", "add", S1, S1), let(point(S0)), result=P)], [5]),
        ("record_negated", [body(("neg", S1), let(point(S0)), result=P)], [5]),
        ("record_compared", [body(("compare", "eq", S1, S1), let(point(S0)), result="bool")], [5]),
        ("record_compared_with_literal",
         [body(("compare", "eq", S1, ONE), let(point(S0)), result="bool")], [5]),
        ("record_converted", [body(("convert", S1, "i32"), let(point(S0)))], [5]),
        ("record_annotated", [body(field(S1, 0), let(point(S0), P))], [5]),
        ("record_annotated_as_another", [body(ONE, let(point(S0), Q))], [5]),
        ("record_annotated_as_scalar", [body(ONE, let(point(S0), "i32"))], [5]),
        ("literal_annotated_as_record", [body(ONE, let(ONE, P))], [5]),
        ("record_discarded", [body(ONE, ("discard", ("call", 1, S0))), make], [5]),
        ("record_argument",
         [body(("call", 1, point(S0))), (None, [P], "i32", ret(field(S0, 0)))], [5]),
        ("record_argument_of_another_type",
         [body(("call", 1, box(point(S0)))), (None, [P], "i32", ret(field(S0, 0)))], [5]),
        ("record_argument_literal",
         [body(("call", 1, ONE)), (None, [P], "i32", ret(field(S0, 0)))], [5]),
        ("record_entry_parameter", [(None, [P], "i32", ret(field(S0, 0)))], [5]),
        ("record_parameter_undeclared", [(None, [("record", 6)], "i32", ret(ONE))], [5]),
        ("record_result_undeclared", [body(ONE, result=("record", 6))], [5]),
        ("record_result_where_errors_are_declared",
         [body(point(S0), result=P, caller=THROWS)], [5]),
        ("record_argument_where_errors_are_declared",
         [body(("try", 1, point(S0)), caller=THROWS),
          (THROWS, [P], "i32", ret(("binary", "div", ONE, field(S0, 0))))], [0]),
        ("write", [body(field(S1, 0), let(point(S0)), write(1, [0], ("int", 8)))], [5]),
        ("write_keeps_the_others",
         [body(S1, let(point(S0)), write(1, [1], ("int", 8)), result=P)], [5]),
        ("write_nested", [body(S1, let(("call", 1, S0)), write(1, [2, 0], ("int", 8)), result=Q),
                          make], [5]),
        ("write_after_a_record",
         [body(S1, let(("call", 1, S0)), write(1, [3], ("bool", False)), result=Q), make], [5]),
        ("write_reads_itself",
         [body(field(S1, 0), let(point(S0)), write(1, [0], ("binary", "add", field(S1, 0), ONE)))],
         [5]),
        ("write_faults",
         [body(field(S1, 0), let(point(S0)), write(1, [0], ("binary", "add", field(S1, 0), ONE)))],
         [2147483647]),
        ("write_raises",
         [body(field(S1, 0), let(point(S0)), write(1, [0], ("binary", "add", field(S1, 0), ONE)),
               caller=BOTH)], [2147483647]),
        ("write_a_whole_record",
         [body(S1, let(("call", 1, S0)), write(1, [2], point(ONE)), result=Q), make], [5]),
        ("write_unknown", [body(ONE, let(point(S0)), write(1, [4], ONE))], [5]),
        ("write_through_a_scalar", [body(ONE, let(point(S0)), write(1, [0, 0], ONE))], [5]),
        ("write_to_a_scalar", [body(ONE, write(0, [0], ONE))], [5]),
        ("write_to_an_unbound_name", [body(ONE, write(4, [0], ONE))], [5]),
        ("write_of_another_type", [body(ONE, let(point(S0)), write(1, [1], S0))], [5]),
        ("write_of_a_bool", [body(ONE, let(point(S0)), write(1, [0], ("bool", True)))], [5]),
        ("write_literal_outside", [body(ONE, let(point(S0)), write(1, [1], ("int", 256)))], [5]),
        ("write_literal_largest",
         [body(field(S1, 1), let(point(S0)), write(1, [1], ("int", 255)), result="u8")], [5]),
        ("write_to_a_copy",
         [body(field(S1, 0), let(point(S0)), let(S1), write(2, [0], ONE))], [5]),
        ("callee_writes_its_own_copy",
         [body(("binary", "sub", field(S1, 0), ("call", 1, S1)), let(point(S0))),
          (None, [P], "i32", ret(field(S0, 0), write(0, [0], ONE)))], [5]),
    ]
    writer = (None, [], "i32", ret(field(S0, 0), let(point(ONE)), write(0, [0], ("int", 3))))
    for name, caller in (("absent", None), ("without_mut", QUIET), ("throws_without_mut", THROWS),
                         ("with_mut", MUT), ("throws_with_mut", BOTH)):
        own = (caller, *writer[1:])
        cases.append((f"row_{name}_writes", [own]))
        cases.append((f"row_{name}_calls_a_writer", [(caller, [], "i32", ret(("call", 1))), writer]))
        cases.append((f"row_{name}_reaches_a_writer",
                      [(caller, [], "i32", ret(("call", 1))),
                       (None, [], "i32", ret(("call", 2))), writer]))
        cases.append((f"row_{name}_beside_a_writer", [(caller, [], "i32", ret(ONE)), writer]))
        cases.append((f"row_{name}_writes_in_an_arm",
                      [(caller, [], "i32",
                        ("handle", [let(point(ONE))], 1, [], True, ret(S1),
                         ret(field(S0, 0), write(0, [0], ("int", 3))))), boom]))
    for case in cases:
        yield row(case[0], None, PAIRS, case[1], 0, case[2] if len(case) > 2 else [])


# Generated programs ---------------------------------------------------------

def random_module(rng, cyclic=False):
    """Type-directed, so most are accepted. Calls go to later functions, or to any."""
    pool = ["bool", "i32", "i32", "u8", "i64"]
    records = [[(n, rng.choice(pool)) for n in range(rng.randrange(1, 4))]]
    records.append([(n + 4, rng.choice(pool + [P, P])) for n in range(rng.randrange(1, 4))])
    use_records = rng.random() < 0.7
    if not use_records:
        records = []
    kinds = pool + [P, Q] * (2 if use_records else 0)
    count = rng.randrange(2, 5)
    sigs = []
    for f in range(count):
        r = rng.choice([None, None, THROWS, THROWS, THROWS, BOTH, MUT])
        result = rng.choice(kinds + [UNIT])
        if r and r[0] and is_record(result):
            result = "i32"
        inputs = pool if f == 0 else kinds
        sigs.append((r, [rng.choice(inputs) for _ in range(rng.randrange(3))], result))

    def paths(ty, want):
        for n, t in records[ty[1]]:
            if t == want:
                yield [n]
            if is_record(t):
                yield from ([n, *p] for p in paths(t, want))

    def expr(ty, env, f, depth):
        throws = bool(sigs[f][0] and sigs[f][0][0])
        slots = [("slot", i) for i, t in enumerate(env) if t == ty]
        reads = [("field", ("slot", i), p) for i, t in enumerate(env) if is_record(t)
                 for p in paths(t, ty)]
        callees = [g for g in range(0 if cyclic else f + 1, count) if sigs[g][2] == ty and
                   (throws or not (sigs[g][0] and sigs[g][0][0]))]
        choices = ["slot"] * (3 * bool(slots)) + ["read"] * (4 * bool(reads))
        if callees and depth:
            choices += ["call"] * 4
        if ty == UNIT:
            choices = ["call"] if callees else []
        elif is_record(ty):
            choices += ["construct"] * (2 if depth else 1)
        elif depth:
            choices += ["compare"] * 2 if ty == "bool" else ["binary"] * 3 + ["neg", "convert"]
        if ty != UNIT and not is_record(ty) and not (choices and depth):
            choices.append("literal")
        if not choices:
            return None
        k = rng.choice(choices)
        if k == "literal":
            return ("bool", rng.random() < 0.5) if ty == "bool" else ("int", rng.randrange(1, 9))
        if k in ("slot", "read"):
            return rng.choice(slots if k == "slot" else reads)
        lower = max(depth - 1, 0)
        if k == "call":
            g = rng.choice(callees)
            how = "try" if sigs[g][0] and sigs[g][0][0] else "call"
            return (how, g, *[expr(t, env, f, lower) for t in sigs[g][1]])
        if k == "construct":
            fields = [(n, expr(t, env, f, lower)) for n, t in records[ty[1]]]
            rng.shuffle(fields)
            return ("construct", ty[1], fields)
        if k == "neg":
            return ("neg", expr(ty, env, f, lower))
        if k == "convert":
            src = rng.choice([t for t in env if t not in ("bool", ty) and not is_record(t)] or
                             ["i32"])
            return ("convert", expr(src, env, f, lower), ty)
        inner = ty if k == "binary" else rng.choice([t for t in env if not is_record(t)] or ["i32"])
        ops = ["add", "sub", "mul", "div", "rem"] if k == "binary" else \
            ["eq", "ne"] if inner == "bool" else ["eq", "ne", "lt", "le", "gt", "ge"]
        return (k, rng.choice(ops), expr(inner, env, f, lower), expr(inner, env, f, lower))

    def block(f, env, errors, depth):
        r, _, result = sigs[f]
        env, body = list(env), []
        for _ in range(rng.randrange(3)):
            held = [(i, p, t) for i, ty in enumerate(env) if is_record(ty)
                    for t in ("bool", "i32", "u8", "i64") for p in paths(ty, t)]
            if held and (r is None or r[1]) and rng.random() < 0.5:
                i, p, t = rng.choice(held)
                body.append(("write", i, p, expr(t, env, f, 1)))
            else:
                ty = rng.choice(kinds)
                body.append(("bind", rng.choice([None, ty]), expr(ty, env, f, 2)))
                env.append(ty)
        matched = [g for g in range(0 if cyclic else f + 1, count) if sigs[g][0] and sigs[g][0][0] and
                   sigs[g][2] != UNIT]
        if matched and depth and rng.random() < 0.6:
            g = rng.choice(matched)
            args = [expr(t, env, f, 1) for t in sigs[g][1]]
            return ("handle", body, g, args, rng.random() < 0.5,
                    block(f, env + [sigs[g][2]], errors, depth - 1),
                    block(f, env, errors + 1, depth - 1))
        if r and r[0] and rng.random() < (0.4 if errors else 0.1):
            return ("raise", body, rng.choice(
                [("bound", i) for i in range(errors)] + [("variant", rng.choice(VARIANTS))]))
        return "ret", body, expr(result, env, f, 2)

    program = [(sigs[f][0], sigs[f][1], sigs[f][2], block(f, sigs[f][1], 0, 2))
               for f in range(count)]
    args = [rng.choice([0, 1]) if t == "bool" else
            rng.choice([0, 1, 2, 5, 100, {"u8": 255, "i32": 2147483647}.get(t, 1 << 40)])
            for t in sigs[0][1]]
    return None, records, program, 0, args


def leaves_of(x, path=()):
    """Every tuple and list of a program, with its path."""
    if isinstance(x, (tuple, list)):
        yield path, x
        for i, y in enumerate(x):
            yield from leaves_of(y, (*path, i))


def replaced(x, path, new):
    if not path:
        return new
    return type(x)(replaced(y, path[1:], new) if i == path[0] else y for i, y in enumerate(x))


EXPRS = {"int", "bool", "slot", "neg", "binary", "compare", "convert", "call", "try", "construct",
         "field"}


def edit(rng, target, records, program, entry, args):
    """One change to one node of the program."""
    sites = [(p, x) for p, x in leaves_of(program) if len(p) == 1 or isinstance(x, tuple) and x
             and isinstance(x[0], str) and x[0] in EXPRS | {"ret", "raise", "handle", "bind", "write"}]
    path, x = rng.choice(sites)
    slot = ("slot", rng.randrange(5))
    if len(path) == 1:
        r, params, result, block = x
        new = rng.choice([
            (rng.choice([None, QUIET, THROWS, MUT, BOTH]), params, result, block),
            (r, params, rng.choice(["i32", "bool", UNIT, "u8"]), block),
            (r, params[:-1] or ["i32"], result, block)])
    elif x[0] == "call" or x[0] == "try":
        new = rng.choice([("try" if x[0] == "call" else "call", *x[1:]), x[:-1] if len(x) > 2 else
                          (*x, ONE), (x[0], rng.randrange(len(program) + 1), *x[2:])])
    elif x[0] == "construct":
        new = (*x[:2], rng.choice([x[2][1:], x[2] + [(rng.randrange(8), ONE)],
                                   [(rng.randrange(8), e) for _, e in x[2]]]))
    elif x[0] == "field":
        new = (*x[:2], rng.choice([[rng.randrange(8)], x[2] + [rng.randrange(8)]]))
    elif x[0] == "write":
        new = rng.choice([(x[0], rng.randrange(4), *x[2:]), (*x[:2], [rng.randrange(8)], x[3]),
                          (*x[:3], ("bool", True))])
    elif x[0] == "bind":
        new = (x[0], rng.choice([None, "i32", "u8", "bool", P]), x[2])
    elif x[0] == "ret":
        new = rng.choice([("raise", x[1], ("bound", 0)), ("raise", x[1], ("variant", "overflow")),
                          ("ret", x[1], None), ("ret", x[1][:-1], x[2])])
    elif x[0] == "raise":
        new = (*x[:2], ("bound", rng.randrange(3)))
    elif x[0] == "handle":
        new = rng.choice([(*x[:5], x[6], x[5]), (*x[:4], not x[4], *x[5:]),
                          (*x[:2], rng.randrange(len(program) + 1), *x[3:])])
    else:
        new = rng.choice([slot, ("bool", False), ("int", 300), ("neg", x), ("convert", x, "u8"),
                          ("field", x, [0])])
    return target, records, replaced(program, path, new), entry, args


def ascending(program):
    """No call goes to the function itself or an earlier one."""
    return all(not (x and x[0] in ("call", "try") and x[1] <= p[0] or
                    x and x[0] == "handle" and x[2] <= p[0])
               for p, x in leaves_of(program) if p)


def generated():
    rng = random.Random(20261228)
    accepted, edited, seen, tally = [], [], set(), {}
    quota = {"value": 35, "record": 25, "raised": 45, "fault": 20, "unit": 5}
    while len(accepted) < sum(quota.values()):
        m = random_module(rng)
        if len(repr(m[2])) > 1300 or repr(m) in seen:
            continue
        result = decide(*m)
        kind = result if isinstance(result, str) else result["ctor"]
        if tally.get(kind, 0) >= quota.get(kind, 0):
            continue
        tally[kind] = tally.get(kind, 0) + 1
        seen.add(repr(m))
        accepted.append(m)
    refused = 0
    while len(edited) < 130:
        m = edit(rng, *rng.choice(accepted))
        if repr(m) in seen or not ascending(m[2]):
            continue
        gone = decide(*m) == "refused"
        if gone and refused == 95 or not gone and len(edited) - refused == 35:
            continue
        refused += gone
        seen.add(repr(m))
        edited.append(m)
    return ([row(f"random_{i}", *m) for i, m in enumerate(accepted)],
            [row(f"edited_{i}", *m) for i, m in enumerate(edited)])


def table(name, fn, input_type, output_type, entry_kind, rows):
    kinds = [("target", "ctor"), ("records", "ctor"), ("program", "ctor"), ("entry", entry_kind),
             ("arguments", "ctor")]
    return {"name": name, "lean_fn": fn, "call_style": "struct", "lean_input_type": input_type,
            "lean_output_type": output_type,
            "fields": [{"name": n, "lean_kind": k} for n, k in kinds if n in rows[0]["input"]],
            "output_kind": "ctor", "expected_count": len(rows), "vectors": rows}


def emit(module, lean_module, tables):
    head = {"schema_version": 1, "module": module, "lean_module": f"QCore.{lean_module}",
            "lean_audit": f"Audit{lean_module}.lean"}
    # One row per line: the nested constructors would indent to megabytes.
    out = ["{"] + [f"  {json.dumps(k)}: {json.dumps(v)}," for k, v in head.items()]
    out.append('  "tables": [')
    tally = {}
    for i, t in enumerate(tables):
        rows = t.pop("vectors")
        out.append("    " + json.dumps(t)[:-1] + ', "vectors": [')
        out.append(",\n".join("      " + json.dumps(r) for r in rows))
        out.append("    ]}" + ("," if i + 1 < len(tables) else ""))
        for r in rows:
            x = r["expected"]
            x = x if isinstance(x, str) else x["ctor"]
            tally[x] = tally.get(x, 0) + 1
    print("\n".join([*out, "  ]", "}"]))
    print(sum(tally.values()), "rows:", dict(sorted(tally.items())), file=sys.stderr)


# Recursion --------------------------------------------------------------------

def question(ident, target, records, program, entry):
    return {"id": ident,
            "input": {**j_module(target, records, program), "entry": option(entry)},
            "expected": admit(target, records, program, entry)}


def guard_function(ty, kind, c):
    e = {"n+c": ("binary", "add", S0, ("int", c)), "c+n": ("binary", "add", ("int", c), S0),
         "n-c": ("binary", "sub", S0, ("int", c)), "c-n": ("binary", "sub", ("int", c), S0),
         "c/n": ("binary", "div", ("int", c), S0), "c%n": ("binary", "rem", ("int", c), S0),
         "n/c": ("binary", "div", S0, ("int", c)), "n": S0}[kind]
    return (THROWS, [ty], ty, ret(e))


def descent(ty, step, base, cap=None, where="before"):
    """Function 0 calls itself with `n - step` where `base` completes; `cap` is
    called around that."""
    down = ("try", 0, ("binary", "sub", S0, ("int", step)))
    capped = [("discard", ("try", 2, S0))] if cap else []
    ok = ret(("slot", 1), *capped, ("discard", down)) if where == "inside" else \
        ret(("slot", 1), ("discard", down), *capped) if where == "after" else ret(down)
    err = ret(down) if where == "error arm" else ret(ZERO)
    program = [(THROWS, [ty], ty, ("handle", capped if where in ("before", "error arm") else [], 1, [S0], True,
                                   ok, err)),
               guard_function(ty, *base)]
    return program + ([guard_function(ty, *cap)] if cap else [])


def guard_rows():
    n = 0
    for ty, cap in (("u8", ("n+c", 193)), ("i8", ("n+c", 65)), ("i32", ("n+c", 2147483585)),
                    ("u8", None), ("i8", None)):
        # A signed measure needs a guard well above the least value.
        first = {"u8": 1, "i8": 126, "i32": 2147483646}[ty]
        for step in (0, 1, 2, 5):
            for base in (("n-c", first), ("n-c", first + 1), ("c/n", 1), ("c%n", 7)):
                yield question(f"guard_{n}", None, [], descent(ty, step, base, cap), None)
                n += 1
    for kind, c in (("n+c", 193), ("n+c", 192), ("n+c", 194), ("c+n", 193), ("c-n", 62),
                    ("n/c", 1), ("n", 0)):
        yield question(f"guard_{n}", None, [], descent("u8", 1, ("n-c", 1), (kind, c)), None)
        n += 1
    for base in (("n+c", 0), ("c-n", 9), ("n/c", 2), ("n", 0), ("n-c", 0)):
        yield question(f"guard_{n}", None, [], descent("u8", 1, base, ("n+c", 193)), None)
        n += 1
    for where in ("inside", "after", "error arm"):
        yield question(f"guard_{n}", None, [],
                       descent("u8", 1, ("n-c", 1), ("n+c", 193), where), None)
        n += 1


def rule_rows():
    capped, open_ = descent("u8", 1, ("n-c", 1), ("n+c", 200)), descent("u8", 1, ("n-c", 1))
    one, cap = capped[1], capped[2]

    def moved(program, by):
        """The program with every callee renumbered."""
        def go(x):
            if isinstance(x, tuple) and x and x[0] in ("call", "try"):
                return (x[0], x[1] + by, *map(go, x[2:]))
            if isinstance(x, tuple) and x and x[0] == "handle":
                return (x[0], go(x[1]), x[2] + by, *map(go, x[3:]))
            return type(x)(map(go, x)) if isinstance(x, (tuple, list)) else x
        return [go(f) for f in program]

    def main(e=ZERO, *body, r=None):
        return (r, [], "i32", ret(e, *body))

    def calling(f, n):
        return main(ZERO, ("discard", ("try", f, ("int", n))), r=THROWS)

    def two(body, params=("u8", "u8")):
        return [(THROWS, list(params), "u8", body), one, cap]

    down = ("binary", "sub", S0, ONE)
    even_odd = [(None, ["u32"], "bool", ("handle", [], 2, [S0], True, ret(("call", 1, S1)),
                                         ret(("bool", True)))),
                (None, ["u32"], "bool", ("handle", [], 2, [S0], True, ret(("call", 0, S1)),
                                         ret(("bool", False)))),
                (THROWS, ["u32"], "u32", ret(down))]
    shifted, shifted_open = moved(capped, 1), moved(open_, 1)
    guarded = [("discard", ("try", 1, S0)), ("discard", ("try", 2, S0))]
    wide = descent("u8", 1, ("n-c", 1), ("n+c", 193))
    leaf = (None, [], UNIT, ret())
    noisy = (THROWS, ["u8"], "u8", ret(cap[3][2], ("discard", ("call", 3))))
    rows = [
        ("library_capped", capped, None),
        ("library_uncapped", open_, None),
        ("library_self_call", [(None, [], "i32", ret(("call", 0)))], None),
        ("library_mutual", even_odd, None),
        ("library_acyclic", [one], None),
        ("library_one_of_two_unmeasured", capped + [(None, [], "i32", ret(("call", 3)))], None),
        ("library_64_frames", wide, None),
        ("library_64_frames_under_a_caller",
         moved(wide, 1)[:0] + [main(ZERO, ("discard", ("try", 1, ONE)), r=THROWS)] + moved(wide, 1),
         None),
        ("library_guard_with_a_callee", [*wide[:2], noisy, leaf], None),
        ("statement_guards", [(THROWS, ["u8"], "u8", ret(("try", 0, down), *guarded)), one, cap],
         None),
        ("statement_guard_bound",
         [(THROWS, ["u8"], "u8", ret(("try", 0, down), let(("try", 1, S0)), let(("try", 2, S0)))),
          one, cap], None),
        ("guard_nested_in_an_operation",
         [(THROWS, ["u8"], "u8", ret(("try", 0, down), let(("binary", "add", ("try", 1, S0), ONE)),
                                     guarded[1])), one, cap], None),
        ("guard_not_propagated_result_of_another_slot",
         two(ret(("try", 0, down, S1), ("discard", ("try", 1, S1)), guarded[1])), None),
        ("guard_on_a_copy",
         [(THROWS, ["u8"], "u8", ret(("try", 0, down), let(S0), ("discard", ("try", 1, S1)),
                                     guarded[1])), one, cap], None),
        ("lowers_a_copy",
         [(THROWS, ["u8"], "u8", ret(("try", 0, ("binary", "sub", S1, ONE)), let(S0), *guarded)),
          one, cap], None),
        ("lowered_before_the_call",
         [(THROWS, ["u8"], "u8", ret(("try", 0, S1), let(down), *guarded)), one, cap], None),
        ("lowered_twice",
         [(THROWS, ["u8"], "u8", ret(("try", 0, ("binary", "sub", down, ONE)), *guarded)),
          one, cap], None),
        ("lowered_by_a_constant_operation",
         [(THROWS, ["u8"], "u8", ret(("try", 0, ("binary", "sub", S0, ("binary", "sub", ("int", 3),
                                                                       ("int", 2)))), *guarded)),
          one, cap], None),
        ("lowered_by_a_parameter",
         two(ret(("try", 0, ("binary", "sub", S0, S1), S1), *guarded)), None),
        ("second_parameter_measures",
         [(THROWS, ["bool", "u8"], "u8", ret(("try", 0, S0, ("binary", "sub", S1, ONE)),
                                             ("discard", ("try", 1, S1)),
                                             ("discard", ("try", 2, S1)))), one, cap], None),
        ("parameters_swapped", two(ret(("try", 0, S1, down), *guarded)), None),
        ("second_call_not_lowered",
         [(THROWS, ["u8"], "u8", ret(("binary", "add", ("try", 0, down), ("try", 0, S0)),
                                     *guarded)), one, cap], None),
        ("two_calls_two_steps",
         [(THROWS, ["u8"], "u8", ret(("binary", "add", ("try", 0, down),
                                      ("try", 0, ("binary", "sub", S0, ("int", 3)))),
                                     *guarded, ("discard", ("try", 3, S0)))), one, cap,
          guard_function("u8", "n-c", 3)], None),
        ("two_calls_one_step_unguarded",
         [(THROWS, ["u8"], "u8", ret(("binary", "add", ("try", 0, down),
                                      ("try", 0, ("binary", "sub", S0, ("int", 3)))), *guarded)),
          one, cap], None),
        ("call_in_its_own_argument",
         [(THROWS, ["u8"], "u8", ret(("try", 0, ("binary", "sub", S0, ("try", 0, down))),
                                     *guarded)), one, cap], None),
        ("matched_self_call",
         [(THROWS, ["u8"], "u8", ("handle", guarded, 0, [down], True, ret(S1), ret(S0))),
          one, cap], None),
        ("usize_is_no_measure", descent("usize", 1, ("n-c", 1), ("n+c", 4294967240)), None, "w32"),
        ("run_mutual", [main(ONE, ("discard", ("call", 1, ("int", 4)))), *moved(even_odd, 1)], 0),
        ("run_never_reaches", [main(), *shifted], 0),
        ("run_never_reaches_unmeasured", [main(), *shifted_open], 0),
        ("run_reaches_capped", [calling(1, 3), *shifted], 0),
        ("run_reaches_uncapped", [calling(1, 3), *shifted_open], 0),
        ("run_raises", [calling(1, 200), *shifted], 0),
        ("run_faults", [main(("binary", "div", ONE, ("call", 1))), (None, [], "i32", ret(ZERO)),
                        *moved(capped, 2)], 0),
        ("run_entry_with_a_parameter", capped, 0),
        ("run_acyclic", [main(ONE)], 0),
        ("run_leaves_a_mutual_cycle", [main(), *moved(even_odd, 1)], 0),
        ("run_leaves_a_caller_of_a_cycle",
         [calling(2, 1), (THROWS, ["u8"], "u8", ret(("try", 2, S0))), *moved(open_, 2)], 0),
        ("run_leaves_a_caller_of_an_unreached_cycle",
         [main(), (THROWS, ["u8"], "u8", ret(("try", 2, S0))), *moved(open_, 2)], 0),
        ("run_leaves_one_cycle", [calling(1, 2), *shifted_open, *moved(open_, 3)], 0),
        ("run_leaves_one_measured_cycle", [calling(1, 2), *shifted_open, *moved(capped, 3)], 0),
        ("run_through_records",
         [main(field(("call", 1, box(point(("int", 3)))), 2, 0)),
          (None, [Q], Q, ("handle", [("write", 0, [3], ("bool", False))], 2, [field(S0, 2, 0)],
                          True, ret(("call", 1, box(point(ZERO), field(S0, 3)))), ret(S0))),
          (THROWS, ["i32"], "i32", ret(("binary", "div", ONE, S0)))], 0),
        ("cycle_writes_under_a_row_without_mut",
         [(QUIET, [], UNIT, ret(("call", 1))),
          (None, [], UNIT, ret(("call", 0), let(point(ONE)), write(0, [0], ZERO)))], None),
        ("cycle_writes_under_rows_with_mut",
         [(MUT, [], UNIT, ret(("call", 1))),
          (None, [], UNIT, ret(("call", 0), let(point(ONE)), write(0, [0], ZERO)))], None),
        ("cycle_calls_a_writer_under_a_row_without_mut",
         [(None, [], UNIT, ret(("call", 1))), (QUIET, [], UNIT, ret(("call", 0), let(("call", 2)))),
          (None, [], "i32", ret(field(S0, 0), let(point(ONE)), write(0, [0], ZERO)))], None),
    ]
    for name, program, entry, *target in rows:
        yield question(name, target[0] if target else None, PAIRS, program, entry)


def run_rows():
    u32 = "u32"
    down = ("binary", "sub", S0, ONE)
    minus = (THROWS, [u32], u32, ret(down))
    fact = [(None, [u32], u32, ("handle", [], 1, [S0], True,
                                ret(("binary", "mul", S0, ("call", 0, S1))), ret(ONE))), minus]
    fib = [(None, [u32], u32, ("handle", [], 1, [S0], True,
                               ("handle", [], 1, [S1], True,
                                ret(("binary", "add", ("call", 0, S1), ("call", 0, S2))), ret(S0)),
                               ret(S0))), minus]
    raising = [(THROWS, ["i32"], "i32", ret(("try", 0, down),
                                            let(("binary", "div", ("int", 6), S0))))]
    caught = [(THROWS, ["i32"], "i32", ("handle", [let(("binary", "rem", ("int", 6), S0))], 0,
                                        [down], True, ret(S2),
                                        ret(("binary", "add", S0, S1))))]
    parity = [(None, [u32], "bool", ("handle", [], 2, [S0], True, ret(("call", 1, S1)),
                                     ret(("bool", True)))),
              (None, [u32], "bool", ("handle", [], 2, [S0], True, ret(("call", 0, S1)),
                                     ret(("bool", False)))), minus]
    record = [(None, [u32], P, ("handle", [], 1, [S0], True,
                                ret(S2, let(("call", 0, S1)),
                                    write(2, [0], ("binary", "add", field(S2, 0), ("int", 2)))),
                                ret(point(ZERO)))), minus]
    for name, program, inputs in (("factorial", fact, (0, 1, 5, 7)), ("fibonacci", fib, (0, 1, 5)),
                                  ("raising", raising, (0, 1, 4)), ("caught", caught, (0, 1, 3)),
                                  ("parity", parity, (0, 3, 6)), ("record", record, (0, 1, 4))):
        for n in inputs:
            yield row(f"{name}_{n}", None, PAIRS, program, 0, [n])


def short_run(m, args):
    """Whether Lean can decide the run within its default recursion limit."""
    try:
        c = Checker(*m[:3])
        c.run(m[3], args)
    except Refused:
        return True
    except Stop:
        pass
    return c.deepest <= 8 and c.steps > 100000 - 150


def cyclic_rows():
    rng = random.Random(20261229)
    rows, seen, tally = [], set(), {}
    quota = {"refused": 15, "library": 25, "admitted": 25, "run": 10, "unreached": 25}
    while sum(tally.values()) < sum(quota.values()):
        m = random_module(rng, True)
        if rng.random() < 0.5:  # A closed entry, so that a run is not refused for its arguments.
            m = (*m[:2], [(m[2][0][0], [], "i32", ret(ONE)), *m[2][1:]], 0, [])
        else:
            m = (*m[:3], None, [])
        if rng.random() < 0.3:
            m = edit(rng, *m)
        if len(repr(m[2])) > 1300 or repr(m) in seen or m[3] == 0 and not short_run(m, []):
            continue
        kind = admit(*m[:4])
        if kind != "refused" and not any(
                map(Checker(*m[:3]).recursive, range(len(m[2])))) and rng.random() < 0.95:
            continue
        if tally.get(kind, 0) >= quota[kind]:
            continue
        tally[kind] = tally.get(kind, 0) + 1
        seen.add(repr(m))
        rows.append(question(f"cyclic_{len(rows)}", *m[:4]))
    return rows


def admission():
    tables = []

    def chunked(name, rows, size, *signature):
        rows = list(rows)
        for n, i in enumerate(range(0, len(rows), size)):
            tables.append(table(f"{name}_{n}", *signature, rows[i:i + size]))

    ask = ("decideAdmission", "Question", "Admission", "ctor")
    chunked("runs", run_rows(), 20, "ScalarCallsConstructs.decideModule",
            "ScalarCallsConstructs.Module", "ScalarCallsTyping.Outcome", "nat")
    chunked("guards", guard_rows(), 20, *ask)
    chunked("rules", rule_rows(), 20, *ask)
    chunked("cyclic", cyclic_rows(), 20, *ask)
    emit("scalar_calls_admission", "ScalarCallsAdmission", tables)


def constructs():
    tables = []

    def chunked(name, rows, size):
        rows = list(rows)
        for n, i in enumerate(range(0, len(rows), size)):
            tables.append(table(f"{name}_{n}", "decideModule", "Module",
                                "ScalarCallsTyping.Outcome", "nat", rows[i:i + size]))

    random_, edited = generated()
    chunked("uses", use_rows(), 42)
    chunked("variants", variant_rows(), 40)
    chunked("throwing", throwing_rows(), 40)
    chunked("records", record_rows(), 35)
    chunked("random", random_, 20)
    chunked("edited", edited, 20)
    emit("scalar_calls_constructs", "ScalarCallsConstructs", tables)


if __name__ == "__main__":
    {"constructs": constructs, "admission": admission}[sys.argv[1]]()
