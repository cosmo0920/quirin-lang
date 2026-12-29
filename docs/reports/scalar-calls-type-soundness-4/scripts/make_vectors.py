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
"""Generate scalar_calls_floats.vectors.json (card SCALAR-CALLS-TYPE-SOUNDNESS, fourth
slice).

A row is a `QCore.ScalarCallsConstructs.Module` with `f32` and `f64`, and `expected` is
the outcome, a NaN in it the quiet one, and the output that `float_model.py` computes.

Tables: `literals_*` crosses both formats with spellings at the rounding, overflow and
underflow boundaries; `texts_*` the `hex` text of chosen patterns; `operations_*` and
`comparisons_*` chosen and sampled operands; `conversions_*` the boundaries of every
integer type; `effects_*` every comparison effect under every row, in the function or in
a callee (exhaustive); `named_*` hand-picked; `random_*` generated accepted programs;
`edited_*` one edit away from one of those; `admissions` self-recursion beside a float. No range of numbers is enumerated.

Usage: python3 make_vectors.py > <vectors.json>   (deterministic)
"""

import random

import float_model as fm
from float_model import FORMATS, UNIT, cons, ctor, model, observe, second

INTS, let, ret = second.INTS, second.let, second.ret
ONE, S0, S1, ZERO = second.ONE, second.S0, second.S1, second.ZERO
OPS, CMPS = ["add", "sub", "mul", "div"], ["eq", "ne", "lt", "le", "gt", "ge"]
QUIET = (False,) * 5
THROWS, IO = (True, *QUIET[1:]), (False, False, True, False, False)
EQ, ORD, BOTH = (*QUIET[:3], True, False), (*QUIET[:4], True), (*QUIET[:3], True, True)
OTHER = (None, [], UNIT, ret())


def row(ident, target, records, program, entry=0, args=()):
    # The generated Lean file wants one arity: every listed row states its five effects.
    stated = [(r and (*r, *QUIET)[:5], *rest) for r, *rest in program]
    return {"id": ident,
            "input": {**model.j_module(target, records, stated), "entry": entry,
                      "arguments": cons(list(args))},
            "expected": observe(target, records, stated, entry, list(args))}


def lit(text):
    return "float", text


def hexed(e, sink=None):
    return "discard", ("line", sink, "hex", e)


def power(ty, exponent, more=0, negative=False):
    """The pattern of `±2^exponent`, plus `more` units of its last place."""
    return fm.encode(ty, (negative, fm.Fraction(2) ** exponent)) + more


def patterns(ty):
    """Values with a name, for each format."""
    p, low, high, width = FORMATS[ty]
    sign, infinity = 1 << (width - 1), fm.encode(ty, (False, None))
    return {"zero": 0, "minus_zero": sign, "least": 1, "minus_least": sign | 1,
            "greatest_subnormal": (1 << (p - 1)) - 1, "least_normal": 1 << (p - 1),
            "one": power(ty, 0), "minus_one": power(ty, 0) | sign, "after_one": power(ty, 0, 1),
            "before_one": power(ty, 0, -1), "two": power(ty, 1), "half_unit": power(ty, -p),
            "largest": infinity - 1, "minus_largest": sign | infinity - 1,
            "infinity": infinity, "minus_infinity": sign | infinity,
            "nan": fm.encode(ty, fm.NAN), "signalling": infinity | 1,
            "minus_nan": sign | infinity | (1 << (p - 1)) - 1}


def literal_rows():
    texts = [
        "0.0", "0e5", "0.000E+400", "1.0", "1e0", "1E0", "1.5e+3", "1.5E-3", "00012.50", "0.1",
        "3.4028234663852886e38", "3.4028235677973366e38", "3.4028235677973365e38", "1e39",
        "1.7976931348623157e308", "1.7976931348623158e308", "1.7976931348623159e308", "2e308",
        "1e400", "1.401298464324817e-45", "7.006492321624085e-46", "7.006492321624086e-46",
        "1e-46", "4.9406564584124654e-324", "2.4703282292062327e-324", "2.4703282292062328e-324",
        "1e-400", "1.1754943508222875e-38", "1.1754942807573643e-38", "2.2250738585072014e-308",
        "2.2250738585072011e-308", "16777217.0", "16777219.0", "9007199254740993.0",
        "9007199254740995.0", "1.00000005960464477539062500", "1.00000005960464477539062501",
        "0.3333333333333333333333333333333333333333", "123456789012345678901234567890.0",
        # Rounding twice, through `f64`, gives another `f32`.
        "1.000000178813934326171875001", "1.", ".5", "1e", "1e+", "1.0f", "1_0.0",
    ]
    for n, text in enumerate(texts):
        for ty in FORMATS:
            yield row(f"literal_{n}_{ty}", None, [], [(None, [], ty, ret(lit(text)))])
    for n, text in enumerate(("0.1", "1.000000178813934326171875001", "1e39", "1e-46")):
        for name, e in [("convert", ("convert", lit(text), "f32")),
                        ("negated", ("convert", ("neg", lit(text)), "f32")),
                        ("twice", ("convert", ("convert", lit(text), "f64"), "f32"))]:
            yield row(f"literal_{name}_{n}", None, [], [(None, [], "f32", ret(e))])


def text_rows():
    for ty in FORMATS:
        shown = (None, [ty], UNIT, ret(None, hexed(S0)))
        more = [power(ty, 10, 1), power(ty, -10) | 1 << 20, power(ty, 4), power(ty, 100)]
        for name, bits in [*patterns(ty).items(), *((f"more_{i}", b) for i, b in enumerate(more))]:
            yield row(f"text_{ty}_{name}", None, [], [shown], 0, [bits])
        for n, text in enumerate(("1.5", "0.1", "0.0")):
            # Closed, so that the compiler publishes the text.
            yield row(f"text_{ty}_closed_{n}", None, [], [
                (None, [], UNIT, ret(None, ("discard", ("call", 1, ("neg", lit(text)))))), shown])


def operand_pairs(ty, rng):
    v = patterns(ty)
    chosen = [("one", "half_unit"), ("after_one", "half_unit"), ("largest", "largest"),
              ("largest", "minus_largest"), ("least", "least"), ("least", "two"),
              ("least_normal", "least"), ("least_normal", "two"), ("one", "zero"),
              ("one", "minus_zero"), ("zero", "minus_zero"), ("minus_zero", "minus_zero"),
              ("infinity", "infinity"), ("infinity", "minus_infinity"), ("infinity", "zero"),
              ("minus_one", "infinity"), ("nan", "one"), ("two", "minus_nan"),
              ("signalling", "infinity"), ("before_one", "after_one")]
    pairs = [(f"{a}_{b}", v[a], v[b]) for a, b in chosen]
    width = FORMATS[ty][3]
    for n in range(4):
        near = power(ty, rng.randrange(-30, 30), rng.randrange(1 << 20))
        other = power(ty, rng.randrange(-30, 30), rng.randrange(1 << 20), rng.random() < 0.5)
        pairs.append((f"near_{n}", near, other))
        pairs.append((f"any_{n}", rng.getrandbits(width), rng.getrandbits(width)))
    return pairs


def operation_rows():
    rng = random.Random(1)
    for ty in FORMATS:
        for op in OPS:
            f = (None, [ty, ty], ty, ret(("binary", op, S0, S1)))
            for name, a, b in operand_pairs(ty, rng):
                yield row(f"{op}_{ty}_{name}", None, [], [f], 0, [a, b])
        for name, bits in patterns(ty).items():
            if name in ("zero", "minus_zero", "least", "infinity", "nan", "minus_nan", "one"):
                yield row(f"neg_{ty}_{name}", None, [], [(None, [ty], ty, ret(("neg", S0)))], 0,
                          [bits])


def comparison_rows():
    rng = random.Random(2)
    for ty in FORMATS:
        v = patterns(ty)
        pairs = [("nan", "nan"), ("one", "minus_nan"), ("signalling", "zero"),
                 ("zero", "minus_zero"), ("infinity", "largest"), ("minus_infinity", "infinity"),
                 ("minus_one", "minus_least"), ("one", "one"), ("one", "after_one")]
        pairs = [(f"{a}_{b}", v[a], v[b]) for a, b in pairs]
        pairs.append(("any", rng.getrandbits(FORMATS[ty][3]), rng.getrandbits(FORMATS[ty][3])))
        for c in CMPS:
            f = (BOTH, [ty, ty], "bool", ret(("compare", c, S0, S1)))
            for name, a, b in pairs:
                yield row(f"{c}_{ty}_{name}", None, [], [f], 0, [a, b])


def conversion_rows():
    f = fm.Fraction

    def nearest(ty, value):
        return fm.encode(ty, (value < 0, abs(f(value))))

    for src in FORMATS:
        for dst in [*INTS, "isize", "usize"]:
            target = "w32" if dst == "usize" else "w64" if dst == "isize" else None
            low, high = model.limits(target, dst)
            program = [(None, [src], dst, ret(("convert", S0, dst)))]
            values = [nearest(src, f(low) - f(1, 2)), nearest(src, low - 1), nearest(src, high),
                      nearest(src, high + 1), nearest(src, high) - 1]
            for n, bits in enumerate(values):
                yield row(f"{src}_{dst}_{n}", target, [], program, 0, [bits])
        dst = "i32"
        for name in ("nan", "infinity", "minus_infinity", "minus_zero", "least"):
            yield row(f"{src}_i32_{name}", None, [],
                      [(THROWS, [src], dst, ret(("convert", S0, dst)))], 0, [patterns(src)[name]])
        yield row(f"{src}_usize_unknown", None, [],
                  [(None, [src], "usize", ret(("convert", S0, "usize")))], 0, [0])
        yield row(f"{src}_bool", None, [], [(None, [src], "bool", ret(("convert", S0, "bool")))])
        yield row(f"bool_{src}", None, [], [(None, ["bool"], src, ret(("convert", S0, src)))])
    for dst in FORMATS:
        p = FORMATS[dst][0]
        for src, values in [("i64", [0, -1, (1 << p) + 1, (1 << p) + 3, -(1 << p) - 1, -(1 << 63)]),
                            ("u64", [(1 << 64) - 1, (1 << 63) + (1 << (63 - p)),
                                     (1 << 63) + (1 << (63 - p)) + 1]),
                            ("i32", [-(1 << 31), (1 << 31) - 1]), ("u8", [255])]:
            for value in values:
                name = str(value).replace("-", "minus_")
                yield row(f"{src}_{dst}_{name}", None, [],
                          [(None, [src], dst, ret(("convert", S0, dst)))], 0, [value])
    for src, dst in [("f32", "f64"), ("f64", "f32"), ("f32", "f32"), ("f64", "f64")]:
        for name in ("one", "minus_zero", "least", "largest", "minus_infinity", "signalling",
                     "after_one", "least_normal"):
            yield row(f"{src}_{dst}_{name}", None, [],
                      [(None, [src], dst, ret(("convert", S0, dst)))], 0, [patterns(src)[name]])
    for name, value in [("tie", f(1) + f(1, 1 << 24)), ("above_tie", f(1) + f(1, 1 << 24) + f(1, 1 << 52)),
                        ("overflow_tie", f((1 << 25) - 1) * f(2) ** 103),
                        ("underflow_tie", f(2) ** -150), ("subnormal", f(3) * f(2) ** -150)]:
        yield row(f"f64_f32_{name}", None, [], [(None, ["f64"], "f32", ret(("convert", S0, "f32")))],
                  0, [nearest("f64", value)])


def effect_rows():
    half = lit("0.5")
    bodies = [("eq", ("compare", "eq", S0, half)), ("ord", ("compare", "lt", S0, half)),
              ("both", ("compare", "ne", ("compare", "ne", S0, half), ("compare", "ge", S0, half))),
              ("integer", ("compare", "lt", ("convert", S0, "i32"), ONE))]
    rows = [("absent", None), ("none", QUIET), ("eq", EQ), ("ord", ORD), ("both", BOTH)]
    for body, e in bodies:
        for own, r in rows:
            yield row(f"effect_{body}_{own}", None, [], [(r, ["f64"], "bool", ret(e))], 0, [0])
            for callee, inner in rows[2:]:
                yield row(f"effect_{body}_{own}_{callee}", None, [], [
                    (r, ["f64"], "bool", ret(("call", 1, S0))), (inner, ["f64"], "bool", ret(e))],
                    0, [0])


def named_rows():
    one, half, big = lit("1.0"), lit("0.5"), lit("1e308")
    quiet, minus = patterns("f64")["nan"], patterns("f64")["minus_nan"]
    f64 = patterns("f64")
    add = ("binary", "add", S0, S1)
    to_int = (THROWS, ["f64"], "i32", ret(("convert", S0, "i32")))
    raising = (THROWS, ["f64"], "f64", ret(("convert", ("convert", S0, "i32"), "f64")))

    def cycle(last):
        """1 compares and calls 2 while `n` lowers, and 2 calls 1 under the row `last`."""
        params, itself = ["u8", "f64"], ("compare", "eq", S1, S1)
        return [(EQ, [], UNIT, ("handle", [], 1, [("int", 2), half], True, ret(), ret())),
                ((True, *EQ[1:]), params, "bool", ("handle", [], 3, [S0], True, ret(
                    ("compare", "eq", ("try", 2, ("slot", 2), S1), itself)), ret(itself))),
                ((True, *last[1:]), params, "bool", ret(("try", 1, S0, S1))),
                (THROWS, ["u8"], "u8", ret(("binary", "sub", S0, ONE)))]

    cases = [
        ("integer_literal", [(None, [], "f64", ret(ONE))], []),
        ("float_literal_as_integer", [(None, [], "i32", ret(one))], []),
        ("float_literal_as_bool", [(None, [], "bool", ret(one))], []),
        ("mixed_literals", [(None, [], "f64", ret(("binary", "add", one, ONE)))], []),
        ("literal_with_integer_name", [(None, ["i32"], "f64", ret(("binary", "add", S0, one)))], [1]),
        ("integer_with_float_name", [(None, ["f64"], "f64", ret(("binary", "add", S0, ONE)))], [0]),
        ("mixed_formats", [(None, ["f32", "f64"], "f64", ret(add))], [0, 0]),
        ("formats_are_not_implicit", [(None, ["f32"], "f64", ret(S0))], [0]),
        ("remainder", [(None, ["f64"], "f64", ret(("binary", "rem", S0, one)))], [0]),
        ("remainder_of_literals", [(None, [], "f64", ret(("binary", "rem", one, one)))], []),
        ("constant_overflow_is_infinity", [
            (None, [], "f64", ret(("binary", "mul", big, lit("10.0"))))], []),
        ("constant_nan", [(None, [], "f64", ret(("binary", "div", lit("0.0"), lit("0.0"))))], []),
        ("constant_conversion", [(None, [], "i32", ret(("convert", lit("2.9"), "i32")))], []),
        ("constant_conversion_out_of_range", [(None, [], "u8", ret(("convert", lit("256.0"), "u8")))],
         []),
        ("negated_conversion", [(None, [], "u8", ret(("convert", ("neg", half), "u8")))], []),
        ("literal_defaults_to_f64", [(None, [], "f64", ret(S0, let(one)))], []),
        ("literal_is_not_f32", [(None, [], "f32", ret(S0, let(one)))], []),
        ("annotated_literal", [(None, [], "f32", ret(S0, let(one, "f32")))], []),
        ("annotated_integer_literal", [(None, [], "f32", ret(S0, let(ONE, "f32")))], []),
        ("discarded_literal", [(None, [], UNIT, ret(None, ("discard", ("neg", one))))], []),
        ("discarded_overflow", [(None, [], UNIT, ret(None, ("discard", lit("1e309"))))], []),
        ("default_is_not_f32", [(None, [], UNIT, ret(None, ("discard", lit("1e39"))))], []),
        ("compare_literals", [(ORD, [], "bool", ret(("compare", "lt", half, one)))], []),
        ("compare_mixed_literals", [(BOTH, [], "bool", ret(("compare", "lt", half, ONE)))], []),
        ("compare_name_with_integer", [(BOTH, ["f64"], "bool", ret(("compare", "lt", S0, ONE)))],
         [0]),
        ("compare_formats", [(BOTH, ["f32", "f64"], "bool", ret(("compare", "lt", S0, S1)))],
         [0, 0]),
        ("compare_at_the_names_type", [(EQ, ["f32"], "bool", ret(("compare", "eq", S0, lit("0.1"))))],
         [0x3DCCCCCD]),
        ("nan_is_not_itself", [(EQ, ["f64"], "bool", ret(("compare", "eq", S0, S0)))], [minus]),
        ("nan_passes_through", [(None, ["f64"], "f64", ret(("call", 1, S0))),
                                (None, ["f64"], "f64", ret(S1, let(S0)))], [minus]),
        ("nan_negated", [(None, ["f64"], "f64", ret(("neg", S0)))], [quiet]),
        ("steps_of_a_sum", [(None, ["f64", "f64"], "f64", ret(("binary", "sub", add, S1)))],
         [f64["one"], power("f64", 60)]),
        ("argument_too_wide", [(None, ["f32"], "f32", ret(S0))], [1 << 32]),
        ("argument_negative", [(None, ["f64"], "f64", ret(S0))], [-1]),
        ("raised_conversion", [to_int], [quiet]),
        ("truncated_conversion", [to_int], [power("f64", 0, 1 << 51, True)]),
        ("match_binds_a_float", [(None, ["f64"], "f64", ("handle", [], 1, [S0], True, ret(S1),
                                                       ret(half))), raising], [f64["two"]]),
        ("match_handles_a_nan", [(None, ["f64"], "f64", ("handle", [], 1, [S0], True, ret(S1),
                                                       ret(half))), raising], [minus]),
        ("propagated", [(THROWS, ["f64"], "f64", ret(("neg", ("try", 1, S0)))), raising],
         [f64["infinity"]]),
        ("effect_in_a_cycle", cycle(EQ), []),
        ("effect_missing_in_a_cycle", cycle(QUIET), []),
        ("effect_in_an_argument", [(None, ["f64"], "bool", ret(("call", 1, ("compare", "eq", S0,
                                    S0)))), (None, ["bool"], "bool", ret(S0))], [0]),
        ("print_beside_a_float", [(None, ["f64"], UNIT, ret(None, ("discard", ("print", ONE))))],
         [0]),
        ("print_beside_a_declared_effect", [(ORD, [], "i32", ret(ONE)), (None, [], UNIT, ret(None, (
            "discard", ("print", ONE))))], []),
        ("print_of_a_float", [(None, ["f64"], UNIT, ret(None, ("discard", ("print", S0))))], [0]),
        ("hex_literal", [(None, [], UNIT, ret(None, hexed(lit("0.1")), hexed(("neg", half),
                                                                             "warn")))], []),
        ("hex_of_a_sum", [(None, ["f32", "f32"], UNIT, ret(None, hexed(add)))],
         [power("f32", 0), power("f32", -24, 1)]),
        ("hex_of_a_nan", [(None, ["f32"], UNIT, ret(None, hexed(S0)))], [0xFFC00001]),
        ("hex_without_io", [(QUIET, ["f32"], UNIT, ret(None, hexed(S0)))], [0]),
        ("dec_of_a_float", [(None, ["f64"], UNIT, ret(None, ("discard", (
            "line", None, "dec", S0))))], [0]),
        ("dec_of_a_float_literal", [(None, [], UNIT, ret(None, ("discard", (
            "line", "info", "dec", half))))], []),
        ("dec_of_a_float_in_a_callee", [(None, [], "i32", ret(("call", 1, one))), (
            IO, ["f64"], "i32", ret(ONE, ("discard", ("line", None, "dec", S0))))], []),
        ("dec_of_a_float_without_io", [(QUIET, ["f64"], UNIT, ret(None, ("discard", (
            "line", None, "dec", S0))))], [0]),
        ("dec_of_an_integer_beside", [(None, ["f64"], UNIT, ret(None, hexed(S0), ("discard", (
            "line", None, "dec", ONE))))], [0]),
    ]
    for name, program, args in cases:
        yield row(name, None, [], program, 0, args)
    pair = [[(0, "f32"), (1, "f64"), (2, "bool")]]
    make = ("construct", 0, [(1, S1), (0, S0), (2, ("bool", True))])
    whole = ("record", 0)
    f32nan = patterns("f32")["minus_nan"]
    for name, program, args in [
            ("record_of_floats", [(None, ["f32", "f64"], whole, ret(make)), OTHER],
             [power("f32", 3), 1]),
            ("record_of_nans", [(None, ["f32", "f64"], whole, ret(make)), OTHER], [f32nan, minus]),
            ("record_field_type", [(None, ["f64", "f32"], whole, ret(make)), OTHER], [0, 0]),
            ("written_float", [(None, ["f32", "f64"], whole, ret(("slot", 2), let(make), (
                "write", 2, [0], ("binary", "div", S0, S0)), ("write", 2, [1], half))),
                OTHER], [0, 0]),
            ("written_integer", [(None, ["f32", "f64"], whole, ret(("slot", 2), let(make), (
                "write", 2, [0], ONE))), OTHER], [0, 0]),
            ("read_float", [(None, ["f32", "f64"], "f64", ret(("binary", "mul", (
                "field", make, [1]), lit("3.0")))), OTHER], [0, f64["after_one"]])]:
        yield row(name, None, pair, program, 0, args)


def admission_rows():
    """Self-recursion beside a float: only an integer parameter is a measure."""
    for ty in FORMATS:
        def module(n, step):
            again = ("try", 0, ("binary", "sub", S0, step), ("binary", "mul", S1, lit("2.0")))
            down = (THROWS, [n, ty], ty, ("handle", [], 1, [S0], True, ret(
                ("binary", "add", S1, again)), ret(S1)))
            less = ("binary", "sub", S0, step)
            if fm.is_float(n):  # it never fails, so the conversion raises instead
                less = ("convert", ("convert", less, "u8"), n)
            return [down, (THROWS, [n], n, ret(less))]

        eight = ("int", 8)
        start = (THROWS, [], "i32", ret(("convert", ("try", 0, ("int", 40), lit("0.1")), "i32")))
        for name, program, entry in [
                ("integer_measure", module("u8", eight), None),
                ("deep_integer_measure", module("u16", eight), None),
                ("float_measure", module(ty, lit("8.0")), None),
                ("run", [*module("u16", eight), start], 2)]:
            stated = [((*r, *QUIET)[:5], *rest) for r, *rest in program]
            yield {"id": f"{name}_{ty}",
                   "input": {**model.j_module(None, [], stated), "entry": model.option(entry)},
                   "expected": model.admit(None, [], stated, entry)}


# Generated programs ---------------------------------------------------------

POOL = ["f32", "f64", "f64", "i32", "u8", "bool"]
RECORD = [[(0, "f32"), (1, "f64"), (2, "i32")]]


def argument(rng, ty):
    if fm.is_float(ty):
        return rng.choice([rng.choice(list(patterns(ty).values())),
                           power(ty, rng.randrange(-6, 9), rng.randrange(1 << 21),
                                 rng.random() < 0.3)])
    return rng.choice([0, 1] if ty == "bool" else [0, 1, 7, 200])


def random_module(rng):
    count = rng.randrange(2, 4)
    sigs = []
    for f in range(count):
        row_ = rng.choice([BOTH, BOTH, (True, *BOTH[1:]), (True, *BOTH[1:]), (True, True, True, True,
                                                                             True), None])
        result = rng.choice(["f32", "f64", "i32", "bool", ("record", 0)])
        if row_ and row_[0] and model.is_record(result):
            result = "f64"
        sigs.append((row_, [rng.choice(POOL) for _ in range(rng.randrange(1, 3))], result))

    def expr(ty, env, f, depth):
        throws = bool(sigs[f][0] and sigs[f][0][0])
        slots = [("slot", i) for i, t in enumerate(env) if t == ty]
        reads = [("field", ("slot", i), [n]) for i, t in enumerate(env) if model.is_record(t)
                 for n, u in RECORD[0] if u == ty]
        callees = [g for g in range(f + 1, count) if sigs[g][2] == ty and
                   (throws or not (sigs[g][0] and sigs[g][0][0]))]
        kinds = ["slot"] * (4 * bool(slots)) + ["read"] * (4 * bool(reads))
        if depth:
            kinds += ["call"] * (4 * bool(callees))
            kinds += ["construct"] * 2 if model.is_record(ty) else ["compare"] * 3 if ty == "bool" \
                else ["binary"] * 4 + ["neg", "convert", "convert"]
        if not kinds or not depth and not model.is_record(ty):
            kinds.append("literal")
        k = rng.choice(kinds)
        lower = max(depth - 1, 0)
        if k == "literal" and model.is_record(ty):
            k = "construct"
        if k == "literal":
            return ("bool", rng.random() < 0.5) if ty == "bool" else \
                lit(rng.choice(["0.0", "0.1", "1.5", "2e3", "1e-3", "3.0", "1e30"])) \
                if fm.is_float(ty) else ("int", rng.randrange(1, 9))
        if k in ("slot", "read"):
            return rng.choice(slots if k == "slot" else reads)
        if k == "call":
            g = rng.choice(callees)
            return ("try" if sigs[g][0] and sigs[g][0][0] else "call", g,
                    *[expr(t, env, f, lower) for t in sigs[g][1]])
        if k == "construct":
            return ("construct", 0, [(n, expr(t, env, f, lower)) for n, t in RECORD[0]])
        if k == "neg":
            return ("neg", expr(ty, env, f, lower))
        numbers = [t for t in env if t != "bool" and not model.is_record(t)] or ["f64"]
        if k == "convert":
            return ("convert", expr(rng.choice([t for t in numbers if t != ty] or ["f64"]), env, f,
                                    lower), ty)
        inner = ty if k == "binary" else rng.choice(numbers)
        return (k, rng.choice(OPS if k == "binary" else CMPS), expr(inner, env, f, lower),
                expr(inner, env, f, lower))

    def block(f, env, depth):
        r, _, result = sigs[f]
        env, body = list(env), []
        for _ in range(rng.randrange(3)):
            shown = [i for i, t in enumerate(env) if fm.is_float(t)]
            held = [i for i, t in enumerate(env) if model.is_record(t)]
            k = rng.random()
            if shown and k < 0.35 and (r is None or r[2]):
                body.append(hexed(("slot", rng.choice(shown)), rng.choice([None, "info"])))
            elif held and k < 0.7 and (r is None or r[1]):
                n, ty = rng.choice(RECORD[0])
                body.append(("write", rng.choice(held), [n], expr(ty, env, f, 1)))
            else:
                ty = rng.choice([*POOL, ("record", 0)])
                body.append(("bind", rng.choice([None, ty]), expr(ty, env, f, 2)))
                env.append(ty)
        matched = [g for g in range(f + 1, count) if sigs[g][0] and sigs[g][0][0]]
        if matched and depth and rng.random() < 0.6:
            g = rng.choice(matched)
            return ("handle", body, g, [expr(t, env, f, 1) for t in sigs[g][1]],
                    rng.random() < 0.5, block(f, env + [sigs[g][2]], depth - 1),
                    block(f, env, depth - 1))
        return "ret", body, expr(result, env, f, 2)

    program = [(*sigs[f], block(f, sigs[f][1], 1)) for f in range(count)]
    return None, RECORD, program, 0, [argument(rng, t) for t in sigs[0][1]]


def edit(rng, target, records, program, entry, args):
    """One change: an effect of a row, a type, a literal or a rendering, or as in the
    second slice."""
    rows = [f for f, x in enumerate(program) if x[0] is not None]
    if rows and rng.random() < 0.35:
        f = rng.choice(rows)
        r = list(program[f][0])
        n = rng.choice([0, 2, 3, 3, 4, 4])
        r[n] = not r[n]
        return target, records, second.replaced(program, (f, 0), tuple(r)), entry, args
    sites = [(p, x) for p, x in second.leaves_of(program) if isinstance(x, tuple) and x
             and x[0] in ("float", "int", "convert", "line", "binary", "bind")]
    if not sites or rng.random() < 0.3:
        return second.edit(rng, target, records, program, entry, args)
    path, x = rng.choice(sites)
    if x[0] in ("float", "int"):
        new = rng.choice([ONE, lit("1.0"), lit("1e39"), lit("1e-50"), lit("1e309")])
    elif x[0] == "convert":
        new = rng.choice([x[1], (*x[:2], rng.choice(POOL))])
    elif x[0] == "line":
        new = (*x[:2], "dec", x[3])
    elif x[0] == "binary":
        new = (x[0], rng.choice(["rem", *OPS]), *x[2:])
    else:
        new = (x[0], rng.choice([None, *POOL]), x[2])
    return target, records, second.replaced(program, path, new), entry, args


def kind_of(m):
    x = observe(*m)["args"][0]
    return x if isinstance(x, str) else x["ctor"]


def generated():
    rng = random.Random(20261230)
    accepted, edited, seen, tally = [], [], set(), {}
    quota = {"value": 60, "record": 20, "raised": 20, "fault": 10}
    while len(accepted) < sum(quota.values()):
        m = random_module(rng)
        if len(repr(m[2])) > 1100 or repr(m) in seen:
            continue
        kind = kind_of(m)
        if tally.get(kind, 0) >= quota.get(kind, 0):
            continue
        tally[kind] = tally.get(kind, 0) + 1
        seen.add(repr(m))
        accepted.append(m)
    left = {"refused": 80, "outside": 10, "accepted": 30}
    while any(left.values()):
        m = edit(rng, *rng.choice(accepted))
        if repr(m) in seen or not second.ascending(m[2]):
            continue
        kind = kind_of(m)
        kind = kind if kind in left else "accepted"
        if not left[kind]:
            continue
        left[kind] -= 1
        seen.add(repr(m))
        edited.append(m)
    return ([row(f"random_{i}", *m) for i, m in enumerate(accepted)],
            [row(f"edited_{i}", *m) for i, m in enumerate(edited)])


if __name__ == "__main__":
    tables = []
    random_, edited_ = generated()
    for name, rows, size in [
            ("literals", literal_rows(), 40), ("texts", text_rows(), 40),
            ("operations", operation_rows(), 40), ("comparisons", comparison_rows(), 40),
            ("conversions", conversion_rows(), 40), ("effects", effect_rows(), 40),
            ("named", named_rows(), 24), ("random", random_, 20), ("edited", edited_, 20)]:
        rows = list(rows)
        for n, i in enumerate(range(0, len(rows), size)):
            tables.append({**second.table(f"{name}_{n}", "observeFloats",
                                          "ScalarCallsConstructs.Module",
                                          "ScalarCallsPrinting.Observed", "nat", rows[i:i + size]),
                           "lean_decide": "kernel"})
    tables.append({**second.table("admissions", "ScalarCallsAdmission.decideAdmission",
                                  "ScalarCallsAdmission.Question",
                                  "ScalarCallsAdmission.Admission", "ctor", list(admission_rows())),
                   "lean_decide": "kernel"})
    second.emit("scalar_calls_floats", "ScalarCallsFloatPrograms", tables)
