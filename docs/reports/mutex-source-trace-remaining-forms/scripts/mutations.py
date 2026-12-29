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

"""Mutation check for MUTEX-SOURCE-TRACE-REMAINING-FORMS.

One wrong rule at a time, on announced acquisitions, protection growth and workers
inside workers. The runner is the one of
MUTEX-SOURCE-TRACE-NESTED-FORMS: a Rust mutant must fail
`source_mutex_trace_vectors`; a Lean mutant runs the proofs and the vector rows
separately; a mutant of the checker model rebuilds the fragment module over it.
A mutant that does not compile is INVALID, not caught. Bytes are restored and
compared, and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import importlib.util
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
FRONTEND = "crates/qcore-frontend/src/source_mutex.rs"
CHECKER = "crates/qcore-core/src/mutex_invariant.rs"
LEAN = "proof/QCore/SourceMutexTrace.lean"
MODEL = "proof/QCore/MutexInvariant.lean"

# name, side, file, old, new
MUTATIONS = [
    ("route_admits_a_condition_wait", "rust", FRONTEND,
     """            MutexInvariantEvent::UnsupportedConstruct {
                task: frame.task,
                construct: SourceRefusalForm::WaitWithGuard.kind(),
            },""",
     """            MutexInvariantEvent::RegisterWaiter {
                task: frame.task,
                mutex: state.mutex_of[name(tokens.get(1)).unwrap()],
            },"""),
    ("checker_records_no_waiter", "rust", CHECKER,
     "                    state.waiters.insert(*task);\n", ""),
    ("checker_waits_after_the_acquisition", "rust", CHECKER,
     "                    state.waiters.remove(task);\n", ""),
    ("checker_lets_one_acquisition_end_every_wait", "rust", CHECKER,
     "state.waiters.remove(task);", "state.waiters.clear();"),
    ("checker_destroys_a_waited_mutex", "rust", CHECKER,
     "                        || !state.waiters.is_empty()\n", ""),
    ("lean_wait_may_stay_open", "lean", LEAN,
     "some ⟨ok && n.waiting.isEmpty, events", "some ⟨ok, events"),
    ("lean_acquisition_ends_every_tasks_wait", "lean", LEAN,
     "waiting.filter (· != (task, m))", "waiting.filter (·.2 != m)"),
    ("lean_acquisition_ends_every_wait_of_the_task", "lean", LEAN,
     "waiting.filter (· != (task, m))", "waiting.filter (·.1 != task)"),
    ("lean_wait_keeps_the_region_read_only", "lean", LEAN,
     "some ({ σ.spoil with waiting", "some ({ σ with waiting"),
    ("lean_wait_names_an_undeclared_mutex", "lean", LEAN,
     """      if m ∈ ids n.shape.mutexes then
        some ({ n with waiting""", """      if m = m then
        some ({ n with waiting"""),
    ("lean_nested_section_forgets_a_wait", "lean", LEAN,
     "waiting := τ.waiting, shape := τ.shape }", "shape := τ.shape }"),
    ("lean_condition_wait_is_accepted", "lean", LEAN,
     "  | .waitWith _ => false\n", ""),
    ("model_ends_one_of_two_equal_waits", "model", MODEL,
     "r.waiters.filter (· != task)", "r.waiters.erase task"),
    ("model_destroys_a_waited_mutex", "model", MODEL,
     "      r.holder == none && r.waiters.isEmpty && r.creator == task) &&",
     "      r.holder == none && r.creator == task) &&"),
    ("route_lifts_the_declared_crossing_in_a_child", "rust", FRONTEND,
     "shared: declared_share.or(frame.shared),", "shared: declared_share,"),
    ("route_nests_a_declared_crossing", "rust", FRONTEND,
     """    if frame.shared.is_some() {
        return Err(failure(
            span,
            "a declared crossing does not nest""",
     """    if frame.shared.is_some() && false {
        return Err(failure(
            span,
            "a declared crossing does not nest"""),
    ("route_grows_over_a_payload_not_shared", "rust", FRONTEND,
     """    frame.admits_reach(resource, span, state)?;
    let footprint = state.footprint(resource);
    // A wider""", """    let footprint = state.footprint(resource);
    // A wider"""),
    ("route_closes_a_grown_mutex_with_its_old_invariant", "rust", FRONTEND,
     "    state.invariant_of.insert(section.mutex, invariant);\n    state.push(\n        span,\n"
     "        MutexInvariantEvent::GrowProtection {",
     "    state.push(\n        span,\n        MutexInvariantEvent::GrowProtection {"),
    ("checker_grows_a_closed_region", "rust", CHECKER,
     """                    if phase != InvariantPhase::Open {
                        diagnostics.insert(
                            MutexInvariantDiagnostic::ProtectionGrowthOutsideOpenInvariant {""",
     """                    if phase != InvariantPhase::Open && false {
                        diagnostics.insert(
                            MutexInvariantDiagnostic::ProtectionGrowthOutsideOpenInvariant {"""),
    ("checker_growth_is_no_write", "rust", CHECKER,
     """                    guards
                        .get_mut(guard)
                        .expect("guard was checked")
                        .write_while_open(*footprint, &mut live_facts);
                    protection_growths""", """                    protection_growths"""),
    ("checker_ends_every_fact_at_a_write", "rust", CHECKER,
     "!writes.iter().any(|write| write.overlaps(*footprint))",
     "{ let _ = &footprint; writes.is_empty() }"),
    ("checker_keeps_a_fact_over_the_close", "rust", CHECKER,
     "        self.end_facts(live, &writes);\n        self.phase", "        self.end_facts(live, &writes[..0]);\n        self.phase"),
    ("lean_growth_by_a_worker", "lean", LEAN,
     "task == 0 && σ.region.isSome && !σ.shape.guarded r", "σ.region.isSome && !σ.shape.guarded r"),
    ("lean_growth_in_a_closed_region", "lean", LEAN,
     "task == 0 && σ.region.isSome && !σ.shape.guarded r", "task == 0 && !σ.shape.guarded r"),
    ("lean_growth_over_a_guarded_payload", "lean", LEAN,
     "task == 0 && σ.region.isSome && !σ.shape.guarded r", "task == 0 && σ.region.isSome"),
    ("lean_growth_is_no_write", "lean", LEAN,
     "wrote := r :: σ.wrote, established := σ.apart [r]\n                        shape",
     "shape"),
    ("lean_growth_ends_every_fact", "lean", LEAN,
     "established := σ.apart [r]\n                        shape",
     "established := []\n                        shape"),
    ("lean_growth_reads_as_read_only", "lean", LEAN,
     "({ σ.spoil with wrote := r :: σ.wrote, established := σ.apart [r]\n                        shape",
     "({ σ       with wrote := r :: σ.wrote, established := σ.apart [r]\n                        shape"),
    ("lean_growth_keeps_the_invariant", "lean", LEAN,
     "⟨S.mutexes, (m, r) :: S.pairs, (m, S.next) :: S.predicates⟩",
     "⟨S.mutexes, (m, r) :: S.pairs, S.predicates⟩"),
    ("lean_worker_lifts_the_declared_crossing", "lean", LEAN,
     "  | .plain => some outer", "  | .plain => some (outer.bind fun _ => none)"),
    ("lean_declared_crossing_nests", "lean", LEAN,
     "if outer = none ∧ n.shape.declared m = some r then", "if n.shape.declared m = some r then"),
    ("lean_crossing_names_a_grown_payload", "lean", LEAN,
     "if outer = none ∧ n.shape.declared m = some r then",
     "if outer = none ∧ n.shape.pairs.contains (m, r) then"),
    ("lean_entry_creates_every_worker", "lean", LEAN,
     ".spawn task n.task :: events ++ [.join task n.task], ok)",
     ".spawn 0 n.task :: events ++ [.join 0 n.task], ok)"),
    ("model_growth_ends_every_fact", "model", MODEL,
     "        { r with written := f :: r.written, facts := untouched [f] r.facts } else r)\n    ",
     "        { r with written := f :: r.written, facts := [] } else r)\n    "),
    ("model_grows_a_closed_region", "model", MODEL,
     "g.holder == task && g.phase == .opened &&\n        s.mutexSat g.mutex (fun m =>\n          -- W5",
     "g.holder == task &&\n        s.mutexSat g.mutex (fun m =>\n          -- W5"),
    ("model_write_ends_every_fact", "model", MODEL,
     "| .write => { g with written := f :: g.written, facts := untouched [f] g.facts }",
     "| .write => { g with written := f :: g.written, facts := [] }"),
]
# A model mutant leaves its own build of `QCore.MutexInvariant` behind, over which no
# Lean mutant compiles, so the model side runs last; its baseline then rebuilds it.
MUTATIONS.sort(key=lambda mutation: ("rust", "lean", "model").index(mutation[1]))


def main():
    path = ROOT / "docs/reports/mutex-source-trace-nested-forms/scripts/mutations.py"
    spec = importlib.util.spec_from_file_location("nested_mutations", path)
    runner = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(runner)
    runner.MUTATIONS = MUTATIONS
    return runner.main()


if __name__ == "__main__":
    sys.exit(main())
