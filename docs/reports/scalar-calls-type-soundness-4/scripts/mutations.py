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

"""Mutation check for the fourth slice of SCALAR-CALLS-TYPE-SOUNDNESS.

Each mutation is one wrong rule about floats. A `rust` one must fail
`scalar_calls_typing_vectors.rs`. A `lean` one must make vector theorems of
`ScalarCallsFloatProgramsVectors` false. A `proof` one must break a proof. A mutant that
does not compile is INVALID, not caught. Files are restored by rewriting their bytes,
and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME|SIDE...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CORE = "crates/qcore-core/src/scalar_calls.rs"
FLOATS = "crates/qcore-core/src/scalar_floats.rs"
READER = "crates/qcore-frontend/src/source_scalar_calls.rs"
TEXT = "proof/QCore/FloatText.lean"
SCALARS = "proof/QCore/ScalarCallsFloats.lean"
TYPING = "proof/QCore/ScalarCallsTyping.lean"
PROGRAMS = "proof/QCore/ScalarCallsFloatPrograms.lean"

# name, side, file, old, new (the first occurrence)
MUTATIONS = [
    # A NaN
    ("a_nan_is_compared_by_its_bits", "rust", FLOATS,
     "    if is_nan(ty, value) {\n        canonical_nan(ty)",
     "    if false && is_nan(ty, value) {\n        canonical_nan(ty)"),
    ("a_nan_equals_itself", "rust", FLOATS,
     "    let (a, b) = (wide(ty, a)?, wide(ty, b)?);",
     "    if a == b && cmp == Cmp::Eq {\n        return Some(true);\n    }\n"
     "    let (a, b) = (wide(ty, a)?, wide(ty, b)?);"),
    ("a_nan_converts_to_zero", "rust", FLOATS,
     "            let truncated = wide(from, value).ok_or(out)?.trunc();",
     "            let truncated = wide(from, value).ok_or(out)?.trunc();\n"
     "            let truncated = if truncated.is_nan() { 0.0 } else { truncated };"),
    # Operations
    ("negation_subtracts_from_zero", "rust", FLOATS,
     "of_f64(-f64_of(a)?)", "of_f64(0.0 - f64_of(a)?)"),
    ("conversion_rounds_to_nearest", "rust", FLOATS, "ok_or(out)?.trunc()", "ok_or(out)?.round()"),
    ("f32_quotient_is_rounded_twice", "rust", FLOATS,
     "                Op::Div => a / b,", "                Op::Div => a * (1.0 / b),"),
    ("integers_go_to_f32_through_f64", "rust", FLOATS,
     "Ok(of_f32(value as f32))", "Ok(of_f32(value as f64 as f32))"),
    # Literals
    ("literal_is_rounded_twice", "rust", FLOATS,
     "let v: f32 = text.parse()", "let v = text.parse::<f64>().map(|v| v as f32)"),
    ("literal_overflow_is_infinity", "rust", FLOATS,
     "    if infinite {\n        return Err", "    if false && infinite {\n        return Err"),
    ("literal_underflow_is_zero", "rust", FLOATS,
     "    if zero && nonzero {", "    if false && zero && nonzero {"),
    ("literals_default_to_i32", "rust", CORE, "    if has_float(e) {", "    if false && has_float(e) {"),
    ("converted_literal_is_an_f64_first", "rust", CORE,
     "if to.is_float() && default.numeric()", "if false && to.is_float() && default.numeric()"),
    ("remainder_is_admitted", "rust", CORE,
     "if ty.is_float() && *op == Op::Rem {", "if false && ty.is_float() && *op == Op::Rem {"),
    # The comparison effects
    ("own_comparison_needs_no_effect", "rust", CORE,
     "if !self.declared_effects.contains(&effect) {",
     "if false && !self.declared_effects.contains(&effect) {"),
    ("callee_comparison_needs_no_effect", "rust", CORE,
     "if !program.functions[id].float_effects.contains(&effect) {",
     "if false && !program.functions[id].float_effects.contains(&effect) {"),
    ("effects_stop_at_a_cycle", "rust", CORE,
     "let derived = if inside(callee) {\n                    unit.clone()",
     "let derived = if inside(callee) {\n                    BTreeSet::new()"),
    ("declared_effect_is_not_newer", "rust", CORE,
     "        if !f.float_effects.is_empty() {\n            widened = true;",
     "        if false && !f.float_effects.is_empty() {\n            widened = true;"),
    ("reader_drops_an_effect", "rust", READER,
     "is_some_and(|float| float_effects.insert(float))",
     "is_some_and(|float| float == FloatEffect::PartialEq || float_effects.insert(float))"),
    # The `hex` text
    ("hex_keeps_trailing_zeros", "rust", FLOATS,
     "    while digits.ends_with('0') {", "    while false && digits.ends_with('0') {"),
    ("hex_of_an_f32_is_not_aligned", "rust", FLOATS,
     "fraction << (hex_digits * 4 - fraction_bits)", "fraction"),
    ("hex_of_a_subnormal_is_not_normalised", "rust", FLOATS,
     "        while fraction & (1u64 << fraction_bits) == 0 {",
     "        while false && fraction & (1u64 << fraction_bits) == 0 {"),
    # Lean
    ("lean_compares_a_nan_by_its_bits", "lean", PROGRAMS,
     "    | .nan => Ieee754.encode f .nan\n", "    | .nan => n\n"),
    ("lean_effects_are_not_checked", "lean", TYPING, "cmpOk tp = true ∧ ", ""),
    ("lean_absent_row_permits_comparisons", "lean", TYPING,
     "  | .absent, _ => false\n", "  | .absent, _ => true\n"),
    ("lean_partial_ord_permits_equality", "lean", TYPING,
     "  | .listed _ _ _ e _, .partialEq => e\n  | .listed _ _ _ _ o, .partialOrd => o",
     "  | .listed _ _ _ e o, .partialEq => e || o\n  | .listed _ _ _ _ o, .partialOrd => o"),
    ("lean_declared_effect_is_not_newer", "lean", TYPING,
     "(f.row.compares .partialEq || f.row.compares .partialOrd) || ", ""),
    ("lean_converted_literal_is_an_f64_first", "lean", TYPING,
     "if dst.isFloat && e.hasFloat then", "if false && e.hasFloat then"),
    ("lean_ordering_needs_partial_eq", "lean", SCALARS,
     "some (ieeeCmp c).effect", "some (Ieee754.Cmp.eq).effect"),
    ("lean_integer_literal_is_a_float", "lean", TYPING,
     "if s.isFloat = false ∧ fits", "if fits"),
    ("lean_dec_of_a_float_is_refused", "lean", TYPING,
     "if (checkWith true w program).isSome then .outside else .refused", ".refused"),
    ("lean_underflow_is_zero", "lean", TEXT, "if N = 0 ∧ l.digits ≠ 0 then", "if False then"),
    ("lean_remainder_is_admitted", "lean", SCALARS,
     "numeric t s && !(decide (op = .rem) && s.isFloat)", "numeric t s"),
    ("lean_negation_subtracts_from_zero", "lean", SCALARS,
     "  | .float f => .ok (Ieee754.negBits f a.toNat)",
     "  | .float f => .ok (Ieee754.arithBits f .sub 0 a.toNat)"),
    ("lean_hex_is_a_digit_short", "lean", TEXT, "(f.tw + 3) / 4", "f.tw / 4"),
    # Proofs
    ("soundness_without_the_effect_rows", "proof", TYPING, "cmpOk tp = true ∧ ", ""),
    ("soundness_with_a_dec_line", "proof", TYPING,
     "Option (List TFunction) := checkWith false", "Option (List TFunction) := checkWith true"),
    ("soundness_with_a_remainder", "proof", SCALARS,
     "numeric t s && !(decide (op = .rem) && s.isFloat)", "numeric t s"),
    ("soundness_with_an_unchecked_literal", "proof", TYPING,
     "if s.isFloat = false ∧ fits S.world.target s n = true then", "if s.isFloat = false then"),
    ("nan_payload_is_observed", "proof", SCALARS,
     "  | .float f, .float g => .ok (Ieee754.convertBits f g v.toNat)",
     "  | .float f, .float g => .ok (if f = g then v else Ieee754.convertBits f g v.toNat)"),
    ("a_float_is_a_measure", "proof", SCALARS,
     "  | .exact ty => ty.range none\n  | .float _ => none",
     "  | .exact ty => ty.range none\n  | .float f => some (0, 2 ^ f.width - 1)"),
    ("literal_reads_a_digit_late", "proof", TEXT,
     "some ⟨number 10 (whole ++ fraction), -(fraction.length : Int)⟩",
     "some ⟨number 10 (whole ++ fraction), 1 - (fraction.length : Int)⟩"),
    ("hex_is_a_digit_short", "proof", TEXT, "(f.tw + 3) / 4", "f.tw / 4"),
]

RUST_TESTS = "running 18 tests"


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run([sys.executable, "scripts/gate_slot.py", "build", "--", "cargo", "test",
                          *config, "-p", "qcore-compiler", "--test", "scalar_calls_typing_vectors",
                          "--", "--test-threads", "2"], cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    found = sorted(set(re.findall(r"(\d+ of \d+ rows differ)[^\n]*\n(\w+)", text)))
    other = re.search(r"panicked at ([^\n]*\n[^\n]*)", text)
    detail = "; ".join(f"{a}, first {b}" for a, b in found) or (other[1] if other else "")
    return run.returncode, RUST_TESTS in text, detail.replace("\n", " ")[:300]


def lake(source):
    scratch = ROOT / "private/mutation-floats.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(source)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


def between(text, start, end):
    begin = text.index(start)
    return text[begin:text.index(end, begin)]


def lean():
    """Definitions and vectors only: the proofs between them would fail first."""
    text, scalars, typing, constructs, printing, programs, vectors = (
        (ROOT / "proof/QCore" / name).read_text() for name in (
            "FloatText.lean", "ScalarCallsFloats.lean", "ScalarCallsTyping.lean",
            "ScalarCallsConstructs.lean", "ScalarCallsPrinting.lean",
            "ScalarCallsFloatPrograms.lean", "Vectors/ScalarCallsFloatProgramsVectors.lean"))
    imports = {line for part in (text, scalars, typing)
               for line in re.findall(r"^import .*$", part, re.M)}
    imports -= {"import QCore.FloatText", "import QCore.ScalarCallsFloats"}
    source = ["\n".join(sorted(imports)) + "\n",
              between(text, "namespace", "theorem takeDigits_spelled"),
              between(text, "/-! ## A literal's value -/", "theorem Literal.den_pos"),
              between(text, "/-! ## The `hex` text -/", "theorem trimmed_spec"),
              "end QCore.FloatText\n",
              between(scalars, "namespace", "/-! ## What the operations return -/"),
              "end QCore.ScalarCallsFloats\n",
              # `render_total` is opened for the proofs, which are left out here.
              between(typing, "namespace", "/-! ## Soundness of the operations")
              .replace(" render_total)", ")"),
              between(typing, "/-- The checker's decision, then the outcome",
                      "/-- **No program is decided"),
              "end QCore.ScalarCallsTyping\n",
              between(constructs, "namespace", "theorem decideModule_never_stuck"),
              "end QCore.ScalarCallsConstructs\n",
              between(printing, "namespace", "theorem observe_never_stuck"),
              "end QCore.ScalarCallsPrinting\n",
              between(programs, "namespace", "theorem observeFloats_never_stuck"),
              "end QCore.ScalarCallsFloatPrograms\n",
              # `QCore.ScalarCallsAdmission` is not rebuilt here.
              between(vectors, "namespace", "def admissions"),
              "end QCore.Vectors.ScalarCallsFloatProgramsVectors\n"]
    code, out = lake("".join(source))
    # A table decided by the kernel reports a false proposition as a mismatch of `true`.
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition"
                            r"|error: \(kernel\) application type mismatch\n"
                            r"  id \(Eq\.refl true\)\nargument has type\n  true = true\n", out))
    others = len(re.findall(r"error", out)) - failed
    detail = f"{failed} vector theorems false"
    return code, others == 0 and (code == 0 or failed > 0), detail if failed else out[:300]


def proof():
    """The modules, each against the built version of what it imports: the errors must
    lie in the proofs."""
    failures, valid, codes = [], True, 0
    for path, heading in ((TEXT, "theorem takeDigits_spelled"),
                          (SCALARS, "/-! ## What the operations return -/"),
                          (TYPING, "/-! ## Soundness of the operations")):
        source = (ROOT / path).read_text()
        code, text = lake(source)
        starts = [(source[:m.start()].count("\n") + 1, m[1])
                  for m in re.finditer(r"^\s*(?:theorem|def|inductive|structure) (\S+)", source,
                                       re.M)]
        first = source[:source.index(heading)].count("\n") + 1
        lines = [int(n) for n in re.findall(r"\.lean:(\d+):\d+: error", text)]
        failures += sorted({[n for at, n in starts if at <= line][-1] for line in lines})
        valid, codes = valid and all(line >= first for line in lines), codes or code
    return codes, valid, "fails in " + ", ".join(failures) if failures else ""


SIDES = {"lean": lean, "proof": proof, "rust": rust}


def main():
    chosen = sys.argv[1:]
    for name, _, path, old, _ in MUTATIONS:
        assert old in (ROOT / path).read_text(), name
    missed = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen and side not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        try:
            file.write_bytes(text.replace(old, new, 1).encode())
            code, valid, detail = SIDES[side]()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        missed += verdict != "caught"
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side, run in SIDES.items():
        if chosen and side not in chosen and side not in {m[1] for m in MUTATIONS if m[0] in chosen}:
            continue
        code, _, detail = run()
        print(f"baseline {side}: exit {code} {detail if code else ''}".rstrip(), flush=True)
        missed += code != 0
    return 1 if missed else 0


if __name__ == "__main__":
    sys.exit(main())
