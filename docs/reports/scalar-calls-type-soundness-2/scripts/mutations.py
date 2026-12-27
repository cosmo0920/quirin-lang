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

"""Mutation check for the second slice of SCALAR-CALLS-TYPE-SOUNDNESS.

Each mutation is one wrong rule of the checker, the evaluator or the admission of
recursion. A `rust` one must fail `scalar_calls_typing_vectors.rs`. A `lean` one must
make generated vector theorems false. A `proof` one must break a soundness proof. A
mutant that does not compile is INVALID, not caught. Files are restored by rewriting
their bytes, and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CORE = "crates/qcore-core/src/scalar_calls.rs"
MEASURE = "crates/qcore-core/src/scalar_call_measure.rs"
TYPING = "proof/QCore/ScalarCallsTyping.lean"
ADMIT = "proof/QCore/ScalarCallsAdmission.lean"

# name, side, file, old, new (the first occurrence; lists change several places)
MUTATIONS = [
    # Typed errors
    ("checker_raises_without_a_row", "rust", CORE,
     "                if !self.function.throws {\n", "                if false {\n"),
    ("checker_propagates_without_a_row", "rust", CORE,
     "                if !self.throws {\n", "                if false {\n"),
    ("checker_admits_an_unhandled_error", "rust", CORE,
     "                if self.raises(*c) {\n", "                if false {\n"),
    ("checker_matches_a_plain_call", "rust", CORE,
     "                if !f.throws {\n                    return Err(bad(",
     "                if false {\n                    return Err(bad("),
    ("evaluator_catches_an_arguments_error", "rust", CORE,
     "                    Err(Stop::Raised(error)) => return Ok(Outcome::Raised(error)),\n"
     "                    Err(Stop::Refused(refusal)) => return Err(refusal),\n"
     "                };\n                let outcome = self.call(",
     "                    Err(Stop::Raised(_)) => vec![Arg::Scalar(1); args.len()],\n"
     "                    Err(Stop::Refused(refusal)) => return Err(refusal),\n"
     "                };\n                let outcome = self.call("),
    ("evaluator_binds_the_first_error_slot", "rust", CORE,
     "                                .get_mut(slot)\n"
     "                                .ok_or_else(|| bad(id, \"unbound error\"))? = Some(*error);",
     "                                .get_mut(slot * 0)\n"
     "                                .ok_or_else(|| bad(id, \"unbound error\"))? = Some(*error);"),
    ("lean_raise_needs_no_row", "lean", TYPING,
     "      if S.throws = true then\n        match r with", "      if true then\n        match r with"),
    ("lean_faults_never_raise", "lean", TYPING,
     "if throws then .error (.raised e fuel) else .error (.fault e)", ".error (.fault e)"),
    ("soundness_with_an_undeclared_raise", "proof", TYPING,
     "      if S.throws = true then\n        match r with", "      if true then\n        match r with"),
    ("soundness_with_a_plain_call_that_raises", "proof", TYPING,
     "if sig.result = want ∧ sig.throws = false then", "if sig.result = want ∧ true then"),
    # Records
    ("checker_takes_a_field_twice", "rust", CORE,
     "                        .any(|(earlier, _)| earlier == name)\n                    {\n"
     "                        return Err(self.bad(&format!(",
     "                        .any(|(earlier, _)| earlier == name && earlier.is_empty())\n"
     "                    {\n                        return Err(self.bad(&format!("),
    # Either guard alone suffices, so each of these two drops both.
    ("checker_ignores_the_type_of_a_returned_field", "rust", CORE,
     ["                if found != want {\n", "Some(ty) => ty == result,"],
     ["                if found != want && found == Type::Unit {\n", "Some(_) => true,"]),
    ("checker_writes_a_value_of_its_own_type", "rust", CORE,
     "                    && found != ty\n                {\n"
     "                    return Err(self.elab().mismatch(ty, found));\n                }\n"
     "                let e = self.elab().elab(e, ty, 0)?;\n                *self.widened = true;\n"
     "                self.writes = true;",
     "                    && found == Type::Unit\n                {\n"
     "                    return Err(self.elab().mismatch(ty, found));\n                }\n"
     "                let own = self.elab().synth(e, 0)?.unwrap_or(ty);\n"
     "                let e = self.elab().elab(e, own, 0)?;\n                *self.widened = true;\n"
     "                self.writes = true;"),
    ("checker_ignores_the_mut_row", "rust", CORE,
     "    !row_present || declares_mut || !required", "    !row_present || declares_mut || !required || true"),
    ("checker_loses_a_callees_mut", "rust", CORE,
     "            mut_functions.extend(component.iter().copied());", "            {}"),
    ("evaluator_writes_the_next_leaf", "rust", CORE,
     ".and_then(|leaves| leaves.get_mut(start))",
     ".and_then(|leaves| { let n = leaves.len(); leaves.get_mut((start + 1) % n) })"),
    ("evaluator_reads_the_first_leaf", "rust", CORE,
     "                        .get(start)\n", "                        .get(start * 0)\n"),
    ("lean_field_order_is_the_written_one", "lean", TYPING,
     "              (inOrder values fs).map fun xs => (.construct r xs, none)",
     "              (inOrder values fs).map fun _ => (.construct r (values.foldr "
     "(fun x xs => .cons x.2.2 xs) .nil), none)"),
    ("lean_whole_record_writes", "lean", TYPING,
     "      | some (_, .scalar s) =>\n        (synth S locals e).bind fun found =>",
     "      | some (_, .record _) => some (.write i path (.slot i), locals)\n"
     "      | some (_, .scalar s) =>\n        (synth S locals e).bind fun found =>"),
    ("lean_mut_is_not_checked", "lean", TYPING, "          mutOk tp = true then", "          true then"),
    ("soundness_without_the_mut_row", "proof", TYPING, "          mutOk tp = true then",
     "          true then"),
    ("soundness_without_a_fields_type", "proof", TYPING, "          if x.2 = want then",
     "          if true then"),
    # Recursion
    ("measure_skips_the_guards", "rust", MEASURE,
     "    if step < 1 || high < low || low - step < min {", "    if step < 1 || high < low {"),
    ("measure_guards_the_error_arm", "rust", MEASURE,
     "                        Pattern::Err(_) => interval,",
     "                        Pattern::Err(_) => self.completed(&m.call, interval),"),
    ("measure_reads_any_slot", "rust", MEASURE,
     "    (n.kind == TKind::Local(slot))\n", "    matches!(n.kind, TKind::Local(_))\n"),
    ("measure_forgets_the_callees", "rust", MEASURE,
     "        let depth = own + below;", "        let depth = own.max(below);"),
    ("run_skips_the_callers_of_a_cycle", "rust", CORE,
     "!invoked.contains(id) && self.reaches_any(*id, &unreached)", "false && invoked.contains(id)"),
    ("library_admits_recursion", "rust", CORE,
     "recursion_decision(!self.recursive.is_empty(), false, false, false)",
     "recursion_decision(false, false, false, false)"),
    ("lean_every_statement_guards", "lean", ADMIT,
     "  | .propagate g args => guardCall t tp slot g args\n",
     "  | .propagate g args => guardCall t tp slot g args\n"
     "  | .binary _ _ (.propagate g args) _ => guardCall t tp slot g args\n"),
    ("lean_a_copy_measures", "lean", ADMIT, "if i = slot ∧ 1 ≤ c then", "if 1 ≤ c then"),
    ("lean_isize_has_a_width", "lean", ADMIT, "match s.range none with", "match s.range t with"),
    ("soundness_with_any_guard_arm", "proof", ADMIT,
     "          (bodyOf t tp f slot err)))",
     "          (guarded (guardCall t tp slot g args) (bodyOf t tp f slot err))))"),
    ("soundness_with_a_copy", "proof", ADMIT, "if i = slot ∧ 1 ≤ c then", "if 1 ≤ c then"),
    ("soundness_without_the_callees_depth", "proof", ADMIT,
     "if own + below ≤ maxDepth then some (own + below) else none",
     "if max own below ≤ maxDepth then some (max own below) else none"),
]

RUST_TESTS = "running 12 tests"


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
    scratch = ROOT / "private/mutation-typing.lean"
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
    typing = (ROOT / TYPING).read_text()
    constructs = (ROOT / "proof/QCore/ScalarCallsConstructs.lean").read_text()
    admit = (ROOT / ADMIT).read_text()
    source = [typing[:typing.index("/-! ## Soundness of the operations")],
              between(typing, "/-- The checker's decision, then the outcome",
                      "/-- **No program is decided"),
              between(typing, "/-- A program without records. -/", "theorem decideCase_never_stuck"),
              "end QCore.ScalarCallsTyping\n",
              between(constructs, "namespace", "theorem decideModule_never_stuck"),
              "end QCore.ScalarCallsConstructs\n",
              between(admit, "namespace", "/-! ## What a successful evaluation says"),
              between(admit, "/-- A module, and the entry of its closed run",
                      "/-! ## The rules are needed"),
              "end QCore.ScalarCallsAdmission\n"]
    for name in ("Typing", "Constructs", "Admission"):
        vectors = (ROOT / f"proof/QCore/Vectors/ScalarCalls{name}Vectors.lean").read_text()
        source.append(vectors[vectors.index("namespace"):])
    code, text = lake("".join(source))
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    others = len(re.findall(r"error", text)) - failed
    return code, others == 0, f"{failed} vector theorems false" if failed else text[:300]


def proof():
    """The whole module: the errors must lie in the soundness proofs."""
    typing = (ROOT / TYPING).read_text()
    admit = (ROOT / ADMIT).read_text()
    failures, valid, codes = [], True, 0
    for source, heading in ((typing, "/-! ## Soundness of the operations"),
                            (admit, "/-! ## What a successful evaluation says")):
        code, text = lake(source)
        starts = [(source[:m.start()].count("\n") + 1, m[1])
                  for m in re.finditer(r"^\s*(?:theorem|def|inductive|structure) (\S+)", source,
                                       re.M)]
        first = source[:source.index(heading)].count("\n") + 1
        lines = [int(n) for n in re.findall(r"\.lean:(\d+):\d+: error", text)]
        failures += sorted({[n for at, n in starts if at <= line][-1] for line in lines})
        valid, codes = valid and all(line >= first for line in lines), codes or code
    return codes, valid, "fails in " + ", ".join(failures) if failures else ""


SIDES = {"rust": rust, "lean": lean, "proof": proof}


def main():
    chosen = sys.argv[1:]
    survived = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen and side not in chosen:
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
        if chosen and side not in chosen and side not in {m[1] for m in MUTATIONS if m[0] in chosen}:
            continue
        code, _, detail = run()
        print(f"baseline {side}: exit {code} {detail if code else ''}".rstrip(), flush=True)
        survived += code != 0
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
