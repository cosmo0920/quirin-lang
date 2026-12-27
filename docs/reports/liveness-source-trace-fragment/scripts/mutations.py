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
"""Mutation check for LIVENESS-SOURCE-TRACE-FRAGMENT.

Each mutation is one wrong lowering or one wrong check. The Rust ones must fail
`source_liveness_trace_vectors`. The Lean ones change a definition; the proofs
and the generated vector theorems are run separately and both results are
printed, so a mutant only one of them rejects is visible. A Rust mutant that
does not compile is INVALID, not caught. Files are restored by rewriting their
bytes, and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
ROUTE = "crates/qcore-core/src/generation_liveness.rs"
CHECKER = "crates/qcore-core/src/concurrency.rs"
LEDGER = "crates/qcore-core/src/scoped_tasks.rs"
SOURCE = "proof/QCore/SourceLivenessTrace.lean"
PHASES = "proof/QCore/LivenessPhases.lean"
MONITOR = "proof/QCore/LivenessMonitor.lean"

# name, side, file, old, new
MUTATIONS = [
    ("lowering_a_loan_states_no_event", "rust", ROUTE,
     ".extend(lent.iter().map(|&generation| LivenessFact::Lend {",
     ".extend(lent.iter().take(0).map(|&generation| LivenessFact::Lend {"),
    ("lowering_a_join_returns_no_loan", "rust", ROUTE,
     ".extend(lent.into_iter().map(|generation| LivenessFact::Return {",
     ".extend(lent.into_iter().take(0).map(|generation| LivenessFact::Return {"),
    ("lowering_a_child_reads_as_the_root", "rust", ROUTE,
     """LivenessFact::Access {
                        task: child,""",
     """LivenessFact::Access {
                        task: child * 0,"""),
    ("lowering_a_failed_allocation_takes_a_number", "rust", ROUTE,
     "failed.path.choices.push(PathChoice::Allocation(false));",
     "failed.path.choices.push(PathChoice::Allocation(false)); failed.next_generation += 1;"),
    ("phases_a_write_after_a_loan_keeps_the_phase", "rust", ROUTE,
     "                if phase.lent {", "                if phase.lent && false {"),
    ("phases_a_loan_after_a_write_keeps_the_phase", "rust", ROUTE,
     "                if phase.written {", "                if phase.written && false {"),
    ("checker_destroys_under_a_loan", "rust", CHECKER,
     "if outstanding_authority || unordered_access {",
     "if unordered_access && !outstanding_authority {"),
    ("checker_takes_a_leaked_generation", "rust", ROUTE,
     ".find(|(resource, _)| !certificate.destroyed_resources.contains(resource))",
     ".find(|(resource, _)| false && !certificate.destroyed_resources.contains(resource))"),
    ("ledger_takes_any_number_of_readers", "rust", LEDGER,
     "if shares.len() >= MAX_READERS {", "if shares.len() >= MAX_READERS + 1 {"),
    ("lean_reads_a_destroyed_generation", "lean", SOURCE,
     "[.access 0 g], sound := w.sound && decide (g ∈ w.live) }",
     "[.access 0 g], sound := w.sound }"),
    ("lean_writes_under_a_loan", "lean", SOURCE,
     "[.write g], sound := w.sound && w.whole g }",
     "[.write g], sound := w.sound && decide (g ∈ w.live) }"),
    ("lean_drops_under_a_loan", "lean", SOURCE,
     "[.destroy 0 g], sound := w.sound && w.whole g",
     "[.destroy 0 g], sound := w.sound && decide (g ∈ w.live)"),
    ("lean_leaves_a_live_buffer", "lean", SOURCE,
     "sound := w.sound && w.live.isEmpty && w.open_.isEmpty",
     "sound := w.sound && w.open_.isEmpty"),
    ("lean_leaves_an_unjoined_child", "lean", SOURCE,
     "sound := w.sound && w.live.isEmpty && w.open_.isEmpty",
     "sound := w.sound && w.live.isEmpty"),
    ("lean_takes_any_number_of_readers", "lean", SOURCE,
     "decide (w.loans.length < 2)", "decide (w.loans.length < 3)"),
    ("lean_forgets_a_held_result", "lean", SOURCE,
     "within := w.within && w.held.isEmpty", "within := w.within"),
    ("lean_write_after_a_loan_keeps_the_phase", "lean", PHASES,
     "      if (p.current g).lent then", "      if (p.current g).lent && false then"),
    ("lean_monitor_destroys_under_a_loan", "lean", MONITOR,
     "| .destroy t g => decide (t = 0 ∧ g ∉ d.dead) && d.back g",
     "| .destroy t g => decide (t = 0 ∧ g ∉ d.dead)"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test",
                          "source_liveness_trace_vectors", "--no-fail-fast"],
                         cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))
    rows = re.search(r"(\d+ of \d+ rows differ)[^;]*; first:\n([^\n]*)", text)
    detail = ", ".join(failed) + (f"; {rows[1]}, first {rows[2]}"[:260] if rows else "")
    return run.returncode, "running 2 tests" in text, detail


def compile_lean(text):
    scratch = ROOT / "private/mutation-vectors.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(text)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


def split(path):
    """A module's body, without its imports, header and closing line."""
    text = (ROOT / path).read_text()
    return text[text.index("/-!"):]


def lean():
    """The three modules as one text with their proofs, then the definitions
    with the generated vector theorems only."""
    parts = [split(path) for path in (MONITOR, PHASES, SOURCE)]
    proofs, text = compile_lean("import QCore.GenerationLiveness\n" + "\n".join(parts))
    broken = len(re.findall(r"error", text))
    cuts = [parts[0][:parts[0].index("theorem run_append")] + "end QCore.LivenessMonitor\n",
            parts[1][:parts[1].index("/-! ## What the checker is given -/")]
            + "end QCore.LivenessPhases\n",
            parts[2][:parts[2].index("/-! ## The ledger and the monitor -/")]
            + "end QCore.SourceLivenessTrace\n"]
    vectors = (ROOT / "proof/QCore/Vectors/SourceLivenessTraceVectors.lean").read_text()
    vectors = vectors[vectors.index("namespace "):]
    code, text = compile_lean("import QCore.GenerationLiveness\n" + "\n".join(cuts) + vectors)
    false = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    others = len(re.findall(r"error", text)) - false
    detail = f"proofs exit {proofs} ({broken} errors); {false} vector theorems false"
    return proofs or code, others == 0, detail


def main():
    chosen = sys.argv[1:]
    survived = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen:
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
    sides = {side for name, side, *_ in MUTATIONS if not chosen or name in chosen}
    for side, run in (("rust", rust), ("lean", lean)):
        if side not in sides:
            continue
        code, _, detail = run()
        print(f"baseline {side}: exit {code}; {detail}", flush=True)
        survived += code != 0
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
