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

"""Mutation check for MUTEX-SOURCE-TRACE-WIDER-FRAGMENT.

One wrong rule at a time, on the forms this card adds to the fragment. A Rust
mutant must fail `source_mutex_trace_vectors`. A Lean mutant of the lowering runs
the proofs and the vector theorems separately, through the harness of
MUTEX-SOURCE-TRACE-FRAGMENT; a mutant of the checker model rebuilds the fragment
module over it. A mutant that does not compile is INVALID, not caught (for the
model, the model itself must build). Bytes are restored and compared, and a green
baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import importlib.util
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
    ("route_reuses_the_identity_of_a_fact", "rust", FRONTEND,
     "    let fact = state.mint_fact();\n    state.fact_identity.insert(fact_name, fact);",
     "    let fact = state.fact_identity[&fact_name];\n"
     "    state.fact_identity.insert(fact_name, fact);"),
    ("route_assertion_keeps_the_region_read_only", "rust", FRONTEND,
     """            state.invalidate_open_regions();
            lower_assert_fact(""", "            lower_assert_fact("),
    ("route_shares_under_any_mutex", "rust", FRONTEND,
     "    if protects != Some(resource) {", "    if protects.is_none() {"),
    ("route_declaring_child_reaches_every_payload", "rust", FRONTEND,
     "        if share.resource == resource {", "        if share.resource == resource || true {"),
    ("route_destroys_mutexes_in_declaration_order", "rust", FRONTEND,
     "for generation in state.generations.clone().into_iter().rev() {",
     "for generation in state.generations.clone() {"),
    ("checker_lets_any_guard_reach_a_payload", "rust", CHECKER,
     "if !covered || protector != Some(state.mutex) {",
     "if (!covered || protector != Some(state.mutex)) && false {"),
    ("checker_asserts_a_fact_about_any_payload", "rust", CHECKER,
     """                            id: *fact,
                        });
                        break 'event;
                    }
                    let mutex = state.mutex;
                    let covered = """,
     """                            id: *fact,
                        });
                        break 'event;
                    }
                    let mutex = state.mutex;
                    let covered = true || """),
    ("checker_uses_a_dead_fact", "rust", CHECKER,
     "                    if !live {\n", "                    if !live && false {\n"),
    ("checker_keeps_facts_at_a_written_close", "rust", CHECKER,
     ".any(|write| write.overlaps(**footprint))",
     ".any(|write| write.overlaps(**footprint) && false)"),
    ("checker_ends_facts_at_every_close", "rust", CHECKER,
     "                        .filter(|(_, footprint)| {\n                            state\n"
     "                                .writes_while_open\n",
     "                        .filter(|(_, footprint)| {\n                            true || state\n"
     "                                .writes_while_open\n"),
    # Two rules refuse a second mutex over one payload: the interval is parked, and
    # the share is spent. Without the first alone nothing is accepted wrongly.
    ("checker_parks_a_payload_twice", "rust", CHECKER,
     """                            .any(|atom| ledger.parked.contains_key(atom))
                    }) {
                        diagnostics.insert(MutexInvariantDiagnostic::FootprintAlreadyProtected {
                            event: index,
                            mutex: *mutex,
                        });
                        break 'event;
                    }
                    // Authority is moved, not copied: parking is all-or-nothing.
                    if protects.iter().any(|footprint| {
                        ledger.authority(*task, *footprint) != u32::from(FULL_ACCESS)
                    }) {""",
     """                            .any(|atom| ledger.parked.contains_key(atom) && false)
                    }) {
                        diagnostics.insert(MutexInvariantDiagnostic::FootprintAlreadyProtected {
                            event: index,
                            mutex: *mutex,
                        });
                        break 'event;
                    }
                    // Authority is moved, not copied: parking is all-or-nothing.
                    if protects.iter().any(|footprint| {
                        ledger.authority(*task, *footprint) != u32::from(FULL_ACCESS) && false
                    }) {"""),
    ("lean_rule_reads_under_any_mutex", "lean", LEAN,
     "  | .touch r .read => names.mutexes.contains (mutex, r)\n", ""),
    ("lean_rule_borrows_under_any_mutex", "lean", LEAN,
     "  | .borrow _ r => names.mutexes.contains (mutex, r)\n", ""),
    ("lean_rule_uses_an_unestablished_fact", "lean", LEAN,
     "  | .useFact f => σ.established.contains f\n", ""),
    ("lean_rule_asserts_about_any_payload", "lean", LEAN,
     "  | .assertFact f =>\n      (denotes σ.facts f).any fun entry =>"
     " names.mutexes.contains (mutex, entry.about)\n", ""),
    ("lean_rule_keeps_facts_at_a_written_close", "lean", LEAN,
     "established := if σ.wrote then [] else σ.established", "established := σ.established"),
    ("lean_rule_ends_facts_at_every_close", "lean", LEAN,
     "established := if σ.wrote then [] else σ.established", "established := []"),
    ("lean_rule_guards_a_payload_twice", "lean", LEAN,
     "(n.mutexes.length + 1)],\n          !n.guarded r)", "(n.mutexes.length + 1)],\n          true)"),
    ("lean_worker_reaches_an_unguarded_payload", "lean", LEAN,
     "task == 0 && !n.guarded r", "!n.guarded r"),
    ("lean_close_names_mutex_one", "lean", LEAN,
     "some (σ.shut, .closeInvariant task guard mutex)", "some (σ.shut, .closeInvariant task guard 1)"),
    ("lean_shares_under_any_mutex", "lean", LEAN,
     "if (m, r) ∈ n.mutexes then some (some r) else none", "if m = m then some (some r) else none"),
    ("lean_declaring_child_reaches_every_payload", "lean", LEAN,
     " ∧ names.reach.all (· == r) = true then", " then"),
    ("lean_entry_goes_on_after_a_raise", "lean", LEAN,
     "          if stmt.raises && !rest.isEmpty then none else\n", ""),
    ("model_ends_facts_at_every_close", "model", MODEL,
     "facts := if g.wroteWhileOpen then [] else g.facts", "facts := []"),
    ("model_keeps_facts_at_a_written_close", "model", MODEL,
     "facts := if g.wroteWhileOpen then [] else g.facts", "facts := g.facts"),
    ("model_ignores_the_protector", "model", MODEL,
     "        decide (s.protectorOf f = some g.mutex) &&\n"
     "        s.mutexSat g.mutex (fun m => m.protects.any (fun p => p.contains f)) &&\n", ""),
]


def harness():
    path = ROOT / "docs/reports/mutex-source-trace-fragment/scripts/mutations.py"
    spec = importlib.util.spec_from_file_location("fragment_mutations", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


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
    sides = {"rust": shared.rust, "lean": shared.lean, "model": model}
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
        code, valid, detail = sides[side]()
        print(f"baseline {side}: {'green' if valid and not code else 'RED'}; {detail}", flush=True)
        survived += bool(code) or not valid
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
