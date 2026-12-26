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

"""Mutation check for the source/trace vectors of CONF-SOURCE-TRACE-REFINEMENT.

Each mutation is one wrong lowering, wrong check or wrong reference run. The
Rust ones must fail `compiled_scoped_task_route_matches_the_lean_lowering`; the
Lean ones must fail the generated vector theorems. A mutant that does not
compile is reported as invalid, not as caught. Files are restored by rewriting
their bytes, and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
FRONTEND = "crates/qcore-frontend/src/source_tasks.rs"
CHECKER = "crates/qcore-core/src/task_execution.rs"
REFERENCE = "crates/qcore-core/src/task_execution/reference.rs"
LEAN = "proof/QCore/SourceTaskTrace.lean"

# name, side, file, old, new, which occurrence (0-based)
MUTATIONS = [
    ("lowering_drop_is_forgotten", "rust", FRONTEND,
     """                            self.instruction(
                                statement.span,
                                TaskInstructionKind::DropBuffer {
                                    buffer: id.0 as usize,
                                },
                            );
""", "", 0),
    ("lowering_payload_is_zero", "rust", FRONTEND,
     """                    TaskTerminatorKind::TryAllocateBuffer {
                        initial,
                        value_slot: ok_binder.0 as usize,""",
     """                    TaskTerminatorKind::TryAllocateBuffer {
                        initial: { let _ = initial; ScalarOperand::I32(0) },
                        value_slot: ok_binder.0 as usize,""", 0),
    ("lowering_spawns_the_first_worker", "rust", FRONTEND,
     """                            TaskTerminatorKind::TrySpawn {
                                scope,
                                worker: worker.0 as usize,""",
     """                            TaskTerminatorKind::TrySpawn {
                                scope,
                                worker: { let _ = worker; 0 },""", 0),
    ("checker_accepts_an_unsettled_exit", "rust", CHECKER,
     """    fn exit(&mut self, returned: &[ResourceId]) -> Result<(), String> {
""",
     """    fn exit(&mut self, returned: &[ResourceId]) -> Result<(), String> {
        if !returned.contains(&u64::MAX) {
            return Ok(());
        }
""", 0),
    ("reference_joins_before_the_result", "rust", REFERENCE,
     """                            self.buffer_event(
                                task,
                                TaskEvent::Result {
                                    task: child,
                                    outcome: completion.outcome.clone(),
                                },
                            );
                            self.buffer_event(task, TaskEvent::Join { task: child });
""",
     """                            self.buffer_event(task, TaskEvent::Join { task: child });
                            self.buffer_event(
                                task,
                                TaskEvent::Result {
                                    task: child,
                                    outcome: completion.outcome.clone(),
                                },
                            );
""", 0),
    ("lean_spawn_keeps_the_moved_name", "lean", LEAN,
     "bind (bind st.env x .spent) h (.handle st.nextChild code generation value)",
     "bind st.env h (.handle st.nextChild code generation value)", 0),
    ("lean_join_before_the_child_events", "lean", LEAN,
     "workerEvents code child generation value ++ [.joined child])",
     "[.joined child] ++ workerEvents code child generation value)", 0),
    ("lean_return_ignores_live_names", "lean", LEAN,
     "if st.names.all (fun x => !(st.env x).live) then",
     "if true then", 0),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test",
                          "source_task_trace_vectors", "compiled_scoped_task_route"],
                         cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    ran = "running 1 test" in text
    found = re.search(r"(\d+ of \d+ rows differ[^;]*; first:\n[^:]*)", text)
    panic = re.search(r"panicked at ([^\n]*\n[^\n]*)", text)
    detail = found or panic
    return run.returncode, ran, detail[1].replace("\n", " ")[:300] if detail else ""


def lean():
    """Definitions and vectors only: the proofs below them would fail first."""
    source = (ROOT / LEAN).read_text()
    vectors = (ROOT / "proof/QCore/Vectors/SourceTaskTraceVectors.lean").read_text()
    cut = source.index("/-! ## The invariant: what the source state says")
    body = vectors.split("open QCore.SourceTaskTrace\n", 1)[1]
    scratch = ROOT / "private/mutation-vectors.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(source[:cut] + "end QCore.SourceTaskTrace\n"
                       "namespace QCore.Vectors.SourceTaskTraceVectors\n"
                       "open QCore QCore.SourceTaskTrace\n" + body)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    text = run.stdout + run.stderr
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    others = len(re.findall(r"error", text)) - failed
    return run.returncode, others == 0, f"{failed} vector theorems false" if failed else ""


def main():
    chosen = sys.argv[1:]
    survived = 0
    for name, side, path, old, new, nth in MUTATIONS:
        if chosen and name not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        at = -1
        for _ in range(nth + 1):
            at = text.index(old, at + 1)
        try:
            file.write_bytes((text[:at] + new + text[at + len(old):]).encode())
            code, valid, detail = (rust if side == "rust" else lean)()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        survived += verdict != "caught"
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side, run in (("rust", rust), ("lean", lean)):
        code, _, _ = run()
        print(f"baseline {side}: exit {code}", flush=True)
        survived += code != 0
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
