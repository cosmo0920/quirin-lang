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

"""Mutation harness of card TASK-TRACE-LOANS-WRITES, range write leases.

Each mutation is one wrong check, wrong ledger rule, wrong reference run or wrong
crossing of a lease. The Rust ones must fail
`compiled_lease_runs_match_the_lean_lowering`; the Lean ones must fail the
generated vector theorems. A mutant that does not compile is reported as invalid,
not as caught. Files are restored by rewriting their bytes, and a green baseline
runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CHECKER = "crates/qcore-core/src/task_execution.rs"
LEDGER = "crates/qcore-core/src/scoped_tasks.rs"
REFERENCE = "crates/qcore-core/src/task_execution/reference.rs"
RELATION = "crates/qcore-core/src/task_trace_relation.rs"
LEAN = "proof/QCore/SourceTaskLeases.lean"
RULE = "proof/QCore/TaskLeaseDiscipline.lean"
CROSSING = "proof/QCore/TaskTraceLeaseBoundary.lean"

# name, side, file, old, new
MUTATIONS = [
    ("ledger_admits_overlapping_leases", "rust", LEDGER,
     "leases.iter().find(|(_, held)| held.overlaps(range))",
     "leases.iter().find(|(_, held)| false && held.overlaps(range))"),
    ("ledger_admits_a_third_writer", "rust", LEDGER,
     "pub const MAX_WRITERS: usize = 2;", "pub const MAX_WRITERS: usize = 3;"),
    ("ledger_owner_reads_a_leased_buffer", "rust", LEDGER,
     """            Some(ResourceState::WriteLeased { .. }) => Err(TaskLedgerError::LeaseOutstanding {
                resource,
                ranges""",
     """            Some(ResourceState::WriteLeased { owner, .. }) if *owner == task => Ok(()),
            Some(ResourceState::WriteLeased { .. }) => Err(TaskLedgerError::LeaseOutstanding {
                resource,
                ranges"""),
    ("ledger_owner_alters_a_leased_buffer", "rust", LEDGER,
     "        self.outstanding(resource)?;\n        if self.resource_state(resource) !=",
     """        if matches!(self.resources.get(&resource),
            Some(ResourceState::WriteLeased { owner, .. }) if *owner == task)
        {
            return Ok(());
        }
        self.outstanding(resource)?;
        if self.resource_state(resource) !="""),
    ("checker_footprint_may_pass_the_lease", "rust", CHECKER,
     "if bound > extent {", "if bound > extent + 1 {"),
    ("checker_mixes_loans_and_leases", "rust", CHECKER,
     "if (!leases.is_empty() && !state.ledger.outstanding_loans().is_empty())",
     "if (false && !leases.is_empty() && !state.ledger.outstanding_loans().is_empty())"),
    ("reference_opens_no_lease", "rust", REFERENCE,
     "for &(buffer, range) in &leased_resources {",
     "for &(buffer, range) in leased_resources.iter().skip(1) {"),
    ("reference_returns_no_lease", "rust", REFERENCE,
     "for buffer in returned_leases {",
     "for buffer in returned_leases.into_iter().skip(1) {"),
    ("reference_forgets_the_base", "rust", REFERENCE,
     "let offset = base + *value as u64;", "let offset = base.min(0) + *value as u64;"),
    ("reference_byte_write_changes_nothing", "rust", REFERENCE,
     "bytes[offset as usize] = byte;", "let _ = &mut bytes;"),
    ("crossing_encodes_a_lease", "rust", RELATION,
     "                TaskEvent::BufferLeased { .. } | TaskEvent::BufferLeaseReturned { .. } => {",
     """                TaskEvent::BufferLeased { borrower, buffer, .. } => ObservedEvent::Loaned {
                    borrower: *borrower,
                    buffer: *buffer,
                },
                TaskEvent::BufferLeaseReturned { .. } => {"""),
    ("crossing_names_the_next_position", "rust", RELATION,
     """TaskEvent::BufferLeaseReturned { .. } => {
                    return Err(ReferenceTraceError::UnsupportedObservedEvent { index });""",
     """TaskEvent::BufferLeaseReturned { .. } => {
                    return Err(ReferenceTraceError::UnsupportedObservedEvent { index: index + 1 });"""),
    ("crossing_encodes_an_owner_byte", "rust", RELATION,
     "                TaskEvent::BufferByteWritten { .. } | TaskEvent::BufferByteRead { .. } => {",
     """                TaskEvent::BufferByteRead { task, buffer, byte, .. } => ObservedEvent::Read {
                    task: *task,
                    buffer: *buffer,
                    value: i32::from(*byte),
                },
                TaskEvent::BufferByteWritten { .. } => {"""),
    ("lean_admits_overlapping_leases", "lean", RULE,
     "decide (out.length < maxWriters) && out.all fun held => !held.overlaps range",
     "decide (out.length < maxWriters) && out.all fun held => !held.overlaps range || true"),
    ("lean_admits_a_third_writer", "lean", RULE,
     "decide (out.length < maxWriters)", "decide (out.length < maxWriters + 1)"),
    ("lean_admits_a_lease_past_the_payload", "lean", RULE,
     "decide (range.high ≤ payloadBytes)", "decide (range.high ≤ payloadBytes + 1)"),
    ("lean_owner_uses_a_leased_buffer", "lean", LEAN,
     "  st.leases.all (·.buffer != generation)", "  st.leases.all fun _ => true || generation == 0"),
    ("lean_footprint_may_pass_the_lease", "lean", LEAN,
     "ops.all fun op => decide (op.index < extent)", "ops.all fun op => decide (op.index ≤ extent)"),
    ("lean_mixes_loans_and_leases", "lean", LEAN,
     "  st.lent.isEmpty &&\n", "  (st.lent.isEmpty || true) &&\n"),
    ("lean_opens_no_lease", "lean", LEAN,
     "emit [.spawn st.nextChild worker, .bufferLeased st.nextChild generation low high]",
     "emit [.spawn st.nextChild worker]"),
    ("lean_returns_no_lease", "lean", LEAN,
     "[.join child, .bufferLeaseReturned child generation]", "[.join child]"),
    ("lean_forgets_the_base", "lean", LEAN,
     ".bufferByteWritten child generation (low + index) (value % 256)",
     ".bufferByteWritten child generation index (value % 256)"),
    ("lean_byte_write_changes_nothing", "lean", LEAN,
     "  | .write index value => setByte payload (low + index) (value % 256)",
     "  | .write _ _ => payload"),
    ("lean_crossing_names_the_next_position", "lean", CROSSING,
     "  | .bufferLeased .. => .error (.unsupportedObservedEvent index)",
     "  | .bufferLeased .. => .error (.unsupportedObservedEvent (index + 1))"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test",
                          "source_task_failure_vectors", "compiled_lease_runs"],
                         cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    found = re.search(r"(\d+ of \d+ rows differ[^;]*; first:\n[^:]*)", text)
    panic = re.search(r"panicked at ([^\n]*\n[^\n]*)", text)
    detail = found or panic
    return run.returncode, "running 1 test" in text, \
        detail[1].replace("\n", " ")[:300] if detail else ""


def section(name, stop):
    """The definitions of one module: its text after the imports, up to `stop`."""
    text = (ROOT / f"proof/QCore/{name}.lean").read_text()
    return text[text.index(f"namespace QCore.{name}"):text.index(stop)] + f"end QCore.{name}\n"


def lean():
    """Definitions and vectors only: the proofs below them would fail first."""
    vectors = (ROOT / "proof/QCore/Vectors/SourceTaskLeasesVectors.lean").read_text()
    body = vectors.split("open QCore.SourceTaskLeases\n", 1)[1]
    leases = section("SourceTaskLeases", "/-! ## The invariant: the leases out")
    # The two byte theorems stand among the definitions.
    cut, end = leases.index("private theorem small_byte"), leases.index("/-! ## Names -/")
    scratch = ROOT / "private/mutation-vectors.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(
        "import QCore.SourceTaskFailures\nimport QCore.TaskLedger\n"
        + section("TaskTraceLeaseBoundary", "/-! ## The event-level boundary")
        + section("TaskLeaseDiscipline", "def Watch.admits")
        + leases[:cut] + leases[end:]
        + "namespace QCore.Vectors.SourceTaskLeasesVectors\n"
          "open QCore QCore.SourceTaskLeases\n" + body)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    text = run.stdout + run.stderr
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    others = len(re.findall(r"error", text)) - failed
    return run.returncode, others == 0, \
        f"{failed} vector theorems false" if failed else text[:300].replace("\n", " ")


def main():
    chosen = sys.argv[1:]
    survived = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen and side not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, (name, text.count(old))
        try:
            file.write_bytes(text.replace(old, new).encode())
            code, valid, detail = (rust if side == "rust" else lean)()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        survived += verdict != "caught"
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side, run in (("rust", rust), ("lean", lean)):
        if chosen and side not in chosen and not any(m[0] in chosen and m[1] == side for m in MUTATIONS):
            continue
        code, _, detail = run()
        print(f"baseline {side}: exit {code}; {detail if code else ''}", flush=True)
        survived += code != 0
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
