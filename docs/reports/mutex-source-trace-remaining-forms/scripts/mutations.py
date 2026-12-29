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

One wrong rule at a time, on announced acquisitions. The runner is the one of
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
     """      if m ∈ n.mutexes.map Prod.fst then
        some ({ n with waiting""", """      if m = m then
        some ({ n with waiting"""),
    ("lean_nested_section_forgets_a_wait", "lean", LEAN,
     "nextGuard := τ.nextGuard, waiting := τ.waiting }", "nextGuard := τ.nextGuard }"),
    ("lean_condition_wait_is_accepted", "lean", LEAN,
     "  | .waitWith _ => false\n", ""),
    ("model_ends_one_of_two_equal_waits", "model", MODEL,
     "r.waiters.filter (· != task)", "r.waiters.erase task"),
    ("model_destroys_a_waited_mutex", "model", MODEL,
     "      r.holder == none && r.waiters.isEmpty && r.creator == task) &&",
     "      r.holder == none && r.creator == task) &&"),
]


def main():
    path = ROOT / "docs/reports/mutex-source-trace-nested-forms/scripts/mutations.py"
    spec = importlib.util.spec_from_file_location("nested_mutations", path)
    runner = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(runner)
    runner.MUTATIONS = MUTATIONS
    return runner.main()


if __name__ == "__main__":
    sys.exit(main())
