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

"""Mutation check for MUTEX-SOURCE-TRACE-NESTED-FORMS and
MUTEX-SHARE-CHILD-FACT-REACH.

One wrong rule at a time, on lock ranks, nested sections, a raise inside one and
an assertion under a declared crossing. A Rust mutant must fail
`source_mutex_trace_vectors`. A Lean mutant of the lowering runs the proofs and the
vector rows separately; a mutant of the checker model rebuilds the fragment module
over it. A mutant that does not compile is INVALID, not caught. Bytes are restored
and compared, and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import importlib.util
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
FRONTEND = "crates/qcore-frontend/src/source_mutex.rs"
CHECKER = "crates/qcore-core/src/mutex_invariant.rs"
LEAN = "proof/QCore/SourceMutexTrace.lean"
MODEL = "proof/QCore/MutexInvariant.lean"

# name, side, file, old, new
MUTATIONS = [
    ("route_asserts_about_a_payload_not_shared", "rust", FRONTEND,
     """    frame.admits_reach(resource, span, state)?;
    let footprint = state.footprint(resource);
    // Each assertion""", """    let footprint = state.footprint(resource);
    // Each assertion"""),
    ("route_enters_an_unranked_nested_section", "rust", FRONTEND,
     "if frame.section.is_some() && !state.ranked {",
     "if frame.section.is_some() && !state.ranked && false {"),
    ("route_keeps_the_region_decidable_over_a_nested_section", "rust", FRONTEND,
     """        StatementKind::WithLock { guard, body } => {
            state.invalidate_open_regions();""",
     """        StatementKind::WithLock { guard, body } => {"""),
    ("route_goes_on_in_an_enclosing_section", "rust", FRONTEND,
     "if let Some(error) = state.raised.get(&frame.task) {",
     "if let Some(error) = state.raised.get(&frame.task).filter(|_| frame.section.is_none()) {"),
    ("route_unlocks_at_an_inner_raise", "rust", FRONTEND,
     """            MutexInvariantEvent::ErrorExit {
                task: frame.task,
                guard,
                exit,
            },""",
     """            if frame.section.is_some() {
                MutexInvariantEvent::Unlock {
                    task: frame.task,
                    guard,
                }
            } else {
                MutexInvariantEvent::ErrorExit {
                    task: frame.task,
                    guard,
                    exit,
                }
            },"""),
    ("route_skips_the_enclosing_unlock", "rust", FRONTEND,
     """        None => state.push(
            Span {
                start: body.span.end.saturating_sub(1),""",
     """        None if state.raised.contains_key(&frame.task) => {}
        None => state.push(
            Span {
                start: body.span.end.saturating_sub(1),"""),
    ("route_forgets_the_rank", "rust", FRONTEND,
     "            state.lock_ranks.insert(mutex, rank);",
     "            state.lock_ranks.insert(mutex, rank / 2);"),
    ("checker_admits_an_equal_rank", "rust", CHECKER,
     "Some(rank) => *held_rank >= rank,", "Some(rank) => *held_rank > rank,"),
    ("checker_compares_one_held_mutex", "rust", CHECKER,
     "                                .find(|(_, _, held_rank)| match acquiring {",
     "                                .take(1)\n"
     "                                .find(|(_, _, held_rank)| match acquiring {"),
    ("checker_creates_an_unranked_mutex", "rust", CHECKER,
     "if ranked && !program.lock_ranks.contains_key(mutex) {",
     "if ranked && !program.lock_ranks.contains_key(mutex) && false {"),
    ("checker_uses_the_innermost_guards_facts_only", "rust", CHECKER,
     "                        .is_some_and(|state| state.holder == *task);\n"
     "                    if !live {",
     "                        .is_some_and(|state| state.holder == *task)\n"
     "                        && guards.iter().rev().find(|(_, g)| g.holder == *task).map(|(id, _)| id)\n"
     "                            == live_facts.get(fact);\n"
     "                    if !live {"),
    ("lean_rule_nests_at_an_equal_rank", "lean", LEAN,
     "      | none => false\n      | some hr => decide (hr < r)\n\n/-- How",
     "      | none => false\n      | some hr => decide (hr ≤ r)\n\n/-- How"),
    ("lean_rule_ignores_enclosing_facts", "lean", LEAN,
     "σ.established.contains f || σ.enclosing.contains f", "σ.established.contains f"),
    ("lean_nested_section_forgets_the_outer_facts", "lean", LEAN,
     "enclosing := σ.established ++ σ.enclosing", "enclosing := σ.established"),
    ("lean_nested_section_keeps_the_region_read_only", "lean", LEAN,
     "  { σ.spoil with nextBorrow := τ.nextBorrow", "  { σ       with nextBorrow := τ.nextBorrow"),
    ("lean_nested_section_may_end_unsettled", "lean", LEAN,
     "ordered names.ranks (mutex :: held) m && (ok && τ.settled)",
     "ordered names.ranks (mutex :: held) m && ok"),
    ("lean_nested_section_needs_no_order", "lean", LEAN,
     "ordered names.ranks (mutex :: held) m && (ok && τ.settled)", "ok && τ.settled"),
    ("lean_unranked_nested_section_is_accepted", "lean", LEAN,
     "[.unsupportedConstruct task], false)", "[.unsupportedConstruct task], true)"),
    ("lean_unranked_mutex_in_a_ranked_program", "lean", LEAN,
     "(ranks.isEmpty || (rankOf ranks (n.mutexes.length + 1)).isSome) && !n.guarded r)",
     "!n.guarded r)"),
    ("lean_enclosing_section_goes_on_after_a_raise", "lean", LEAN,
     "          if line.ends (!names.ranks.isEmpty) && !rest.isEmpty then none else\n", ""),
    ("lean_enclosing_section_raises_after_a_raise", "lean", LEAN,
     "            if raises && ends (!names.ranks.isEmpty) body then none else\n", ""),
    ("lean_inner_raise_does_not_end_the_task", "lean", LEAN,
     "ranked && (raises || ends ranked body)", "ranked && raises"),
    ("lean_asserts_about_a_payload_not_shared", "lean", LEAN,
     "        if names.reach.all (· == entry.about) then\n", "        if entry = entry then\n"),
    ("model_nests_at_an_equal_rank", "model", MODEL,
     "        | none => false\n        | some hr => decide (hr < r))\n\n/-- The `(held",
     "        | none => false\n        | some hr => decide (hr ≤ r))\n\n/-- The `(held"),
]


def harness():
    path = ROOT / "docs/reports/mutex-source-trace-fragment/scripts/mutations.py"
    spec = importlib.util.spec_from_file_location("fragment_mutations", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def lean():
    """The module's own proofs, then its definitions with the vectors evaluated.

    The harness's `decide` is not used: on a false row the elaborator evaluates the
    row again for its message, and that passes 16 GB over this recursion."""
    source = (ROOT / LEAN).read_text()
    proofs, _ = harness().check_lean(source[:source.index("/-! ## Named programs -/")]
                                     + "end QCore.SourceMutexTrace\n")
    vectors = (ROOT / "proof/QCore/Vectors/SourceMutexTraceVectors.lean").read_text()
    vectors = vectors.split("open QCore.SourceMutexTrace\n", 1)[1]
    vectors = re.sub(r"theorem \w+_vectors_count .*\n", "", vectors)
    vectors, tables = re.subn(r"theorem (\w+)_vectors_hold :\n(.*) = true := by\n  decide \+kernel",
                              r'#eval if \2 then "holds \1" else "FALSE \1"', vectors)
    cut = source.index("/-! ## The checker states a lowered trace passes through -/")
    code, text = harness().check_lean(source[:cut] + "end QCore.SourceMutexTrace\n"
                                      "namespace QCore.Vectors.SourceMutexTraceVectors\n"
                                      "open QCore QCore.SourceMutexTrace\n" + vectors)
    failed = re.findall(r'"FALSE (\w+)"', text)
    valid = code == 0 and len(failed) + text.count('"holds ') == tables > 0
    first = f", first {failed[0]}" if failed else ""
    detail = f"proof exit {proofs}; {len(failed)} of {tables} vector tables false{first}"
    return proofs or len(failed), valid, detail


def model():
    """The definitions must still build; the fragment's proofs must not."""
    source = (ROOT / MODEL).read_text()
    cut = source.index("/-! ## 1. Share conservation -/")
    valid, _ = harness().check_lean(source[:cut] + "end QCore.Concurrency.MutexInvariant\n")
    full = subprocess.run(["lake", "build", "QCore.MutexInvariant"], cwd=ROOT / "proof",
                          capture_output=True, text=True)
    if full.returncode:
        return 1, valid == 0, "the model's own theorems fail"
    run = subprocess.run(["lake", "build", "QCore.SourceMutexTrace"], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    return run.returncode, valid == 0, f"fragment module exit {run.returncode}"


def main():
    chosen, survived, shared = sys.argv[1:], 0, harness()
    sides = {"rust": shared.rust, "lean": lean, "model": model}
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, name
        try:
            file.write_bytes(text.replace(old, new).encode())
            code, valid, detail = sides[side]()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        survived += verdict != "caught"
        print(f"{verdict:8} {name}: {detail}", flush=True)
    for side in ("model", "rust", "lean"):
        if not any(m[1] == side for m in MUTATIONS if not chosen or m[0] in chosen):
            continue
        code, valid, detail = sides[side]()
        print(f"baseline {side}: {'green' if valid and not code else 'RED'}; {detail}", flush=True)
        survived += bool(code) or not valid
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
