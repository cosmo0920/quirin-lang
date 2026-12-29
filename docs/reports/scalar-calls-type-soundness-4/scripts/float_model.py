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

"""Floats on top of the third slice's `printing_model.py`, for `make_vectors.py`.

Neither side trusts it: Lean decides every row and the Rust test runs every row.

A float is its bit pattern, and every operation here is exact rational arithmetic
followed by one rounding: neither the host's floats nor the Lean or the Rust text of the
operations is used. ("float", text) is a literal, and a row is None or
(throws, mut, io, partial_eq, partial_ord).
"""

import re
import sys
from fractions import Fraction
from pathlib import Path

THIRD = Path(__file__).resolve().parents[2] / "scalar-calls-type-soundness-3/scripts"
sys.path.insert(0, str(THIRD))
import printing_model as pm  # noqa: E402

model, second = pm.model, pm.second
UNIT, Refused, cons, ctor, option = pm.UNIT, pm.Refused, pm.cons, pm.ctor, pm.option

# The significant bits, the exponent of the least unit, the largest exponent, the width.
FORMATS = {"f32": (24, -149, 127, 32), "f64": (53, -1074, 1023, 64)}
NAN = "nan"


# Values: NAN, or (negative, magnitude) with a magnitude of None for an infinity. ---------

def decode(ty, bits):
    p, low, _, width = FORMATS[ty]
    negative, rest = bits >> (width - 1) & 1 == 1, bits & (1 << (width - 1)) - 1
    exponent, fraction = rest >> (p - 1), rest & (1 << (p - 1)) - 1
    if exponent == (1 << (width - p)) - 1:
        return NAN if fraction else (negative, None)
    if exponent:
        fraction += 1 << (p - 1)
    return negative, fraction * Fraction(2) ** (low + max(exponent, 1) - 1)


def encode(ty, value):
    """The nearest value's pattern, ties to even."""
    p, low, high, width = FORMATS[ty]
    top = (1 << (width - p)) - 1
    if value == NAN:
        return top << (p - 1) | 1 << (p - 2)
    negative, magnitude = value
    sign = int(negative) << (width - 1)
    if magnitude is None:
        return sign | top << (p - 1)
    unit = low
    while magnitude / Fraction(2) ** unit >= 1 << p:
        unit += max(1, (magnitude / Fraction(2) ** unit).__floor__().bit_length() - p)
    digits = round(magnitude / Fraction(2) ** unit)  # ties to even
    if digits == 1 << p:
        digits, unit = digits >> 1, unit + 1
    if digits and unit + p - 1 > high:
        return sign | top << (p - 1)
    if digits < 1 << (p - 1):
        return sign | digits
    return sign | (unit - low + 1) << (p - 1) | digits - (1 << (p - 1))


def canonical(ty, bits):
    return encode(ty, NAN) if decode(ty, bits) == NAN else bits


def operate(op, ty, a, b):
    x, y = decode(ty, a), decode(ty, b)
    if NAN in (x, y):
        return encode(ty, NAN)
    if op == "sub":
        op, y = "add", (not y[0], y[1])
    (s, m), (t, n) = x, y
    if op == "add":
        if m is None or n is None:
            return encode(ty, NAN if m is n and s != t else x if m is None else y)
        total = (-m if s else m) + (-n if t else n)
        return encode(ty, (total < 0 if total else s and t, abs(total)))
    sign = s != t
    if op == "mul":
        if m is None or n is None:
            return encode(ty, NAN if 0 in (m, n) else (sign, None))
        return encode(ty, (sign, m * n))
    if m is None or n is None:
        return encode(ty, NAN if m is n else (sign, None) if m is None else (sign, Fraction(0)))
    if n == 0:
        return encode(ty, NAN if m == 0 else (sign, None))
    return encode(ty, (sign, m / n))


def order(ty, bits):
    x = decode(ty, bits)
    if x == NAN:
        return None
    size = Fraction(2) ** 2000 if x[1] is None else x[1]
    return -size if x[0] else size


def compared(c, ty, a, b):
    x, y = order(ty, a), order(ty, b)
    if x is None or y is None:
        return int(c == "ne")
    return int(first_holds(c, x, y))


def is_float(ty):
    return ty in FORMATS


def converted(target, src, dst, v):
    """The value, or None when it is out of range."""
    if is_float(src):
        x = decode(src, v)
        if is_float(dst):
            return encode(dst, x)
        if x == NAN or x[1] is None:
            return None
        v = x[1].__floor__() * (-1 if x[0] else 1)
    elif is_float(dst):
        return encode(dst, (v < 0, Fraction(abs(v))))
    return v if first_fits(target, dst, v) else None


SPELLING = re.compile(r"([0-9]+)(?:\.([0-9]+)(?:[eE]([+-]?[0-9]+))?|[eE]([+-]?[0-9]+))")


def literal(text, ty):
    m = SPELLING.fullmatch(text)
    if m is None:
        raise Refused
    whole, fraction = m[1], m[2] or ""
    value = int(whole + fraction) * Fraction(10) ** (int(m[3] or m[4] or 0) - len(fraction))
    bits = encode(ty, (False, value))
    if decode(ty, bits)[1] is None or value and not bits:
        raise Refused
    return bits


def hexadecimal(ty, bits):
    x = decode(ty, bits)
    if x == NAN:
        return "nan"
    sign = "-" if x[0] else ""
    if x[1] is None:
        return sign + "inf"
    if x[1] == 0:
        return sign + "0x0p+0"
    m, e = x[1], 0
    while m >= 2:
        m, e = m / 2, e + 1
    while m < 1:
        m, e = m * 2, e - 1
    digits, m = "", m - 1
    while m:
        digits += f"{(m * 16).__floor__():x}"
        m = m * 16 % 1
    return f"{sign}0x1{'.' + digits if digits else ''}p{e:+d}"


# The tables of the earlier models, with floats. --------------------------------------------

first_limits, first_fits, first_arith, first_holds, third_render = (
    model.limits, model.fits, model.arith, model.holds, pm.render)


def limits(target, ty):
    return (0, (1 << FORMATS[ty][3]) - 1) if is_float(ty) else first_limits(target, ty)


def fits(target, ty, n):
    low, high = limits(target, ty) or (1, 0)
    return low <= n <= high


def arith(target, op, ty, a, b):
    return operate(op, ty, a, b) if is_float(ty) else first_arith(target, op, ty, a, b)


def render(target, rendering, ty, n):
    if is_float(ty):
        assert rendering == "hex"
        return hexadecimal(ty, n)
    return third_render(target, rendering, ty, n)


model.limits, model.fits, model.arith, pm.render = limits, fits, arith, render


class Outside(Exception):
    """The only defect is a `dec` line of a float."""


def has_float(e):
    if e[0] == "float":
        return True
    return e[0] in ("neg", "binary") and any(has_float(x) for x in e[1:] if isinstance(x, tuple))


class Floats(pm.Printing):
    def __init__(self, target, records, program):
        self.outside, self.uses = False, []
        self.declared = [set() if r is None else
                         {n for n, on in zip(("partial_eq", "partial_ord"), r[3:]) if on}
                         for r, *_ in program]
        super().__init__(target, records, [(r and r[:3], *rest) for r, *rest in program])
        for f, declared in enumerate(self.declared):
            if any(self.uses[g] - declared for g in self.reach[f]):
                raise Refused
        if self.outside:
            raise Outside

    def function(self, f):
        self.uses.append(set())
        if self.declared[len(self.uses) - 1]:
            self.newer = True
        return super().function(f)

    def defaulted(self, env, e, ty="f64"):
        """`e` at `ty` when only literals are in it, one of them a float."""
        return ("at", ty, e) if has_float(e) and self.synth(env, e) is None else e

    def block(self, b, result, env, errors):
        # `super().block` defaults to `i32`, so a statement of float literals gets its type.
        names, body = list(env), []
        for s in b[1]:
            e = s[-1]
            if s[0] in ("bind", "discard") and e[0] not in pm.SHOWS and not (s[0] == "bind" and s[1]):
                e = self.defaulted(names, e)
            body.append((*s[:-1], e))
            if s[0] == "bind":
                names.append(s[1] or self.synth(names, e) or "i32")
        return super().block((b[0], body, *b[2:]), result, env, errors)

    def synth(self, env, e):
        if e[0] == "at":
            return e[1]
        return None if e[0] == "float" else super().synth(env, e)

    def elab(self, env, e, want):
        k = e[0]
        if want in FORMATS or k in ("compare", "convert"):
            self.newer = True
        if k == "at":
            if want != e[1]:
                raise Refused
            return self.elab(env, e[2], want)
        if k == "float":
            if not is_float(want):
                raise Refused
            bits = literal(e[1], want)
            return ("int", bits), bits
        if k == "line":
            _, sink, rendering, x = e
            x = self.defaulted(env, x)
            if rendering == "dec" and is_float(self.synth(env, x)):
                self.elab(env, x, self.synth(env, x))
                self.outside = self.prints[-1] = self.newer = True
                return ("flush",), None
            return super().elab(env, ("line", sink, rendering, x), want)
        if is_float(want) and k == "int":
            raise Refused
        if is_float(want) and k == "neg":
            self.synth(env, e)
            x, const = self.elab(env, e[1], want)
            flip = 1 << (FORMATS[want][3] - 1)
            return ("fneg", flip, x), None if const is None else const ^ flip
        if is_float(want) and k == "binary" and e[1] == "rem":
            raise Refused
        if k == "compare":
            parts = e[2:]
            if all(self.synth(env, x) is None for x in parts):
                parts = [self.defaulted(env, x) for x in parts]
            types = {self.synth(env, x) for x in parts} - {None}
            if want == "bool" and len(types) == 1 and is_float(*types):
                ty = types.pop()
                self.uses[-1].add("partial_eq" if e[1] in ("eq", "ne") else "partial_ord")
                (a, x), (b, y) = [self.elab(env, z, ty) for z in parts]
                const = None if None in (x, y) else compared(e[1], ty, x, y)
                return ("fcompare", e[1], ty, a, b), const
            return super().elab(env, ("compare", e[1], *parts), want)
        if k == "convert":
            if want != e[2]:
                raise Refused
            x = self.defaulted(env, e[1], want if is_float(want) else "f64")
            src = self.synth(env, x) or "i32"
            if is_float(src) or is_float(want):
                self.integer(src), self.integer(want)
                x, const = self.elab(env, x, src)
                if const is not None:
                    const = converted(self.target, src, want, const)
                    if const is None:
                        raise Refused
                return ("fconvert", src, want, x), const
        return super().elab(env, e, want)

    def eval(self, env, e, throws, depth):
        if e[0] not in ("fneg", "fcompare", "fconvert"):
            return super().eval(env, e, throws, depth)
        if self.steps == 0:
            raise model.Stop("steps")
        self.steps -= 1
        if e[0] == "fcompare":
            a = self.eval(env, e[3], throws, depth)
            return compared(e[1], e[2], a, self.eval(env, e[4], throws, depth))
        v = self.eval(env, e[-1], throws, depth)
        if e[0] == "fneg":
            return v ^ e[1]
        v = converted(self.target, e[1], e[2], v)
        if v is None:
            raise model.Stop("raised" if throws else "fault", "outOfRange")
        return v


model.Checker = Floats


def leaves(records, ty):
    if not model.is_record(ty):
        return [ty]
    return [s for _, t in records[ty[1]] for s in leaves(records, t)]


def observe(target, records, program, entry, args):
    """The outcome, a NaN in it the quiet one, and the output."""
    try:
        seen = pm.observe(target, records, program, entry, args)
    except Outside:
        return ctor("mk", "outside", "nil")
    outcome, output = seen["args"]
    if not isinstance(outcome, str) and outcome["ctor"] in ("value", "record"):
        types = leaves(records, program[entry][2])
        values, x = [], outcome["args"][0]
        while outcome["ctor"] == "record" and x != "nil":
            values.append(x["args"][0])
            x = x["args"][1]
        values = [canonical(t, v) if is_float(t) else v for t, v in zip(types, values or [x])]
        outcome = ctor(outcome["ctor"], cons(values) if outcome["ctor"] == "record" else values[0])
    return ctor("mk", outcome, output)


third_expr = model.j_expr


def j_expr(e):
    return ctor("float", cons([ord(c) for c in e[1]])) if e[0] == "float" else third_expr(e)


model.j_expr = j_expr
