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

"""Mutation harness of card TASK-TRACE-LOANS-WRITES.

Each mutation is one wrong check, wrong ledger rule or wrong reference run of a
write or a read loan. The Rust ones must fail
`compiled_writes_and_read_loans_match_the_lean_lowering`; the Lean ones must fail the
generated vector theorems. A mutant that does not compile is reported as
invalid, not as caught. Files are restored by rewriting their bytes, and a green
baseline runs last.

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
LEAN = "proof/QCore/SourceTaskFailures.lean"

# name, side, file, old, new, which occurrence (0-based)
MUTATIONS = [
    ("reference_write_changes_nothing", "rust", REFERENCE,
     "                            cell.1 = written;\n", "", 0),
    ("reference_reports_another_written_value", "rust", REFERENCE,
     """TaskEvent::BufferWritten {
                                        task,
                                        buffer: resource,
                                        value,""",
     """TaskEvent::BufferWritten {
                                        task,
                                        buffer: resource,
                                        value: value.wrapping_add(1),""", 0),
    ("reference_opens_no_loan", "rust", REFERENCE,
     "for &(buffer, _) in &lent_resources {\n                                if self",
     "for &(buffer, _) in &lent_resources {\n                                if true || self", 0),
    ("reference_returns_no_loan", "rust", REFERENCE,
     "for buffer in returned_loans {",
     "for buffer in returned_loans.into_iter().skip(1) {", 0),
    ("ledger_owner_alters_a_lent_buffer", "rust", LEDGER,
     "        self.outstanding(resource)?;\n        if self.resource_state(resource) !=",
     """        if matches!(self.resources.get(&resource),
            Some(ResourceState::Loaned { owner, .. }) if *owner == task)
        {
            return Ok(());
        }
        self.outstanding(resource)?;
        if self.resource_state(resource) !=""", 0),
    ("ledger_admits_a_third_reader", "rust", LEDGER,
     "pub const MAX_READERS: usize = 2;", "pub const MAX_READERS: usize = 3;", 0),
    ("ledger_shares_exceed_the_whole", "rust", LEDGER,
     "if outstanding + share > FULL_READ_AUTHORITY {",
     "if outstanding.max(share) > FULL_READ_AUTHORITY {", 0),
    ("checker_lends_two_buffers", "rust", CHECKER,
     ".any(|outstanding| outstanding != resource)",
     ".any(|outstanding| outstanding != resource && false)", 0),
    ("lean_write_changes_nothing", "lean", LEAN,
     "bind (bind st.env x (.buffer generation value)) y .unit", "bind st.env y .unit", 0),
    ("lean_owner_alters_a_lent_buffer", "lean", LEAN,
     "(st.shares generation).isEmpty", "((st.shares generation).isEmpty || true)", 0),
    ("lean_admits_a_third_reader", "lean", LEAN,
     "(st.shares generation).length < 2", "(st.shares generation).length < 3", 0),
    ("lean_shares_exceed_the_whole", "lean", LEAN,
     "(st.shares generation).sum + share ≤ 1024", "share ≤ 1024", 0),
    ("lean_lends_two_buffers", "lean", LEAN,
     "(st.env x).lent).all (· == generation)", "(st.env x).lent).all (fun _ => true)", 0),
    ("lean_borrower_releases_the_buffer", "lean", LEAN,
     "if borrowed then [] else [.dropped child generation]", "[.dropped child generation]", 0),
    ("lean_opens_no_loan", "lean", LEAN,
     "[.spawned st.nextChild worker, .loaned st.nextChild generation]",
     "[.spawned st.nextChild worker]", 0),
    ("lean_returns_no_loan", "lean", LEAN,
     "if worker.borrows then [.returned child generation] else []", "[]", 0),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test",
                          "source_task_failure_vectors", "compiled_writes_and_read_loans"],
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
    vectors = (ROOT / "proof/QCore/Vectors/SourceTaskSharingVectors.lean").read_text()
    cut = source.index("/-! ## The invariant: what the source state says")
    body = vectors.split("open QCore.SourceTaskSharing\n", 1)[1]
    scratch = ROOT / "private/mutation-vectors.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(source[:cut] + "end QCore.SourceTaskFailures\n"
                       "namespace QCore.Vectors.SourceTaskSharingVectors\n"
                       "open QCore QCore.SourceTaskFailures\n" + body)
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
