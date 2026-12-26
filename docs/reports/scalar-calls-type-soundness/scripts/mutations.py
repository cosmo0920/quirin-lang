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

"""Mutation check for the typing vectors of SCALAR-CALLS-TYPE-SOUNDNESS.

Each mutation is one wrong rule of the checker or the evaluator. The Rust ones
must fail `scalar_calls_typing_vectors.rs`; the Lean ones must fail the generated
vector theorems, or, for `soundness_*`, the soundness proof itself. A mutant that
does not compile is INVALID, not caught. Files are restored by rewriting their
bytes, and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CORE = "crates/qcore-core/src/scalar_calls.rs"
LEAN = "proof/QCore/ScalarCallsTyping.lean"

# name, side, file, old, new (the first occurrence; lists change several places)
MUTATIONS = [
    ("checker_converts_from_bool", "rust", CORE,
     "let (Some(from_ty), true) = (from.numeric(), to.is_integer() || to.is_float())",
     "let (Some(from_ty), true) = (from.scalar(), to.is_integer() || to.is_float())"),
    # Either guard alone suffices, so each of these two drops both.
    ("checker_ignores_the_type_of_a_returned_local", "rust", CORE,
     ["                if ty != want {\n", "Some(ty) => ty == result,"],
     ["                if ty != want && ty == Type::Unit {\n", "Some(_) => true,"]),
    ("checker_admits_bool_arithmetic", "rust", CORE,
     ["Type::Scalar(ScalarType::Bool) => return Err(self.bad(BOOL_ARITHMETIC)),",
      "            Type::Scalar(ScalarType::Bool) => Err(self.bad(BOOL_ARITHMETIC)),\n"], ["", ""]),
    ("checker_skips_the_argument_count", "rust", CORE,
     "        if args.len() != f.parameters.len() {\n            return Err(self.bad(",
     "        if args.len() > f.parameters.len() {\n            return Err(self.bad("),
    ("checker_admits_a_wide_literal", "rust", CORE,
     "if !ty.contains(*n, target) {", "if !ty.contains(*n, target) && *n < 0 {"),
    ("checker_admits_a_bool_ordering", "rust", CORE,
     "if scalar == ScalarType::Bool && cmp.is_ordering() {",
     "if scalar == ScalarType::F32 && cmp.is_ordering() {"),
    ("checker_admits_a_unit_local", "rust", CORE,
     "if found == Some(Type::Unit) {", "if found == Some(Type::Unit) && annotation.is_some() {"),
    ("checker_misses_a_constant_fault", "rust", CORE,
     "                        st::checked(*op, ty, x, y, target)\n"
     "                            .ok_or_else(|| self.bad(&op_fault(ty)))?,",
     "                        st::checked(*op, ty, x, y, target).unwrap_or(1),"),
    ("evaluator_swaps_the_operands", "rust", CORE,
     "                let a = scalar(a)?;\n                let b = scalar(b)?;\n",
     "                let (a, b) = (scalar(b)?, scalar(a)?);\n"),
    ("evaluator_converts_without_a_check", "rust", CORE,
     "Some(st::convert_error(from, to, v, target).map_err(|error| {",
     "Some(st::convert_error(from, to, v, target).or(Ok(v)).map_err(|error| {"),
    ("lean_bool_is_an_integer", "lean", LEAN,
     "if s ≠ .bool ∧ (s.range t).isSome = true then some s else none",
     "if (s.range t).isSome = true then some s else none"),
    ("lean_literal_let_defaults_to_i64", "lean", LEAN,
     "match annotation.getD (found.getD (.scalar .i32)) with",
     "match annotation.getD (found.getD (.scalar .i64)) with"),
    ("lean_right_operand_first", "lean", LEAN,
     "if isInteger t s then raised s (checkedE t op s x y) fuel else .error .stuck",
     "if isInteger t s then raised s (checkedE t op s y x) fuel else .error .stuck"),
    ("lean_constants_are_not_folded", "lean", LEAN,
     "  | some (x, y) => (op x y).map some", "  | some (x, y) => some (op x y)"),
    ("soundness_without_the_literal_range", "proof", LEAN,
     "if fits t s n = true then some (.int s n, some n) else none", "some (.int s n, some n)"),
    ("soundness_without_the_local_type", "proof", LEAN,
     "if locals[i]? = some want then some (.slot i, none) else none", "some (.slot i, none)"),
    ("soundness_without_the_result_type", "proof", LEAN,
     "if sig.result = want then", "if want = want then"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test",
                          "scalar_calls_typing_vectors", "--", "--test-threads", "2"],
                         cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    found = sorted(set(re.findall(r"(\d+ of \d+ rows differ)[^\n]*\n(\w+)", text)))
    other = re.search(r"panicked at ([^\n]*\n[^\n]*)", text)
    detail = "; ".join(f"{a}, first {b}" for a, b in found) or (other[1] if other else "")
    return run.returncode, "running 5 tests" in text, detail.replace("\n", " ")[:300]


def lake(source):
    scratch = ROOT / "private/mutation-typing.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(source)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


def lean():
    """Definitions and vectors only: the proofs between them would fail first."""
    source = (ROOT / LEAN).read_text()
    vectors = (ROOT / "proof/QCore/Vectors/ScalarCallsTypingVectors.lean").read_text()
    definitions = source[:source.index("/-! ## Soundness of the operations")]
    start = source.index("/-- The checker's decision, then the outcome")
    decision = source[start:source.index("/-- **No case is decided")]
    body = vectors.split("open QCore.ScalarCallsTyping\n", 1)[1]
    code, text = lake(definitions + decision + "end QCore.ScalarCallsTyping\n"
                      "namespace QCore.Vectors.ScalarCallsTypingVectors\n"
                      "open QCore QCore.ScalarCallsTyping\n" + body)
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    others = len(re.findall(r"error", text)) - failed
    return code, others == 0, f"{failed} vector theorems false" if failed else text[:300]


def proof():
    """The whole module: the errors must lie in the soundness proofs."""
    source = (ROOT / LEAN).read_text()
    code, text = lake(source)
    starts = [(source[:m.start()].count("\n") + 1, m[1])
              for m in re.finditer(r"^\s*(?:theorem|def|inductive|structure) (\S+)", source, re.M)]
    first = source[:source.index("/-! ## Soundness of the operations")].count("\n") + 1
    lines = [int(n) for n in re.findall(r"\.lean:(\d+):\d+: error", text)]
    names = sorted({[n for at, n in starts if at <= line][-1] for line in lines})
    return code, all(line >= first for line in lines), "fails in " + ", ".join(names) if names else ""


SIDES = {"rust": rust, "lean": lean, "proof": proof}


def main():
    chosen = sys.argv[1:]
    survived = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        if isinstance(old, str):
            old, new = [old], [new]
        for before, after in zip(old, new):
            assert before in text, name
            text = text.replace(before, after, 1)
        try:
            file.write_bytes(text.encode())
            code, valid, detail = SIDES[side]()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        survived += verdict != "caught"
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side, run in SIDES.items():
        code, _, detail = run()
        print(f"baseline {side}: exit {code} {detail if code else ''}".rstrip(), flush=True)
        survived += code != 0
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
