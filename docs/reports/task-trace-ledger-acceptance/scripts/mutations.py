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

"""Mutation harness of card TASK-TRACE-LEDGER-ACCEPTANCE.

Each mutation is one wrong rule of the ledger, or one wrong step of the checker's
paths. The Rust ones must fail `task_ledger_vectors` or
`checked_ledger_steps_match_the_lean_paths`; the Lean ones must fail a generated
vector theorem. A mutant that does not compile is reported as invalid, not as
caught. Files are restored by rewriting their bytes, and a green baseline runs
last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CHECKER = "crates/qcore-core/src/task_execution.rs"
LEDGER = "crates/qcore-core/src/scoped_tasks.rs"
LEAN = "proof/QCore/TaskLedger.lean"
PATHS = "proof/QCore/TaskLedgerPaths.lean"

# name, side, file, old, new, which occurrence (0-based)
MUTATIONS = [
    ("rust_owner_reads_beside_a_pending_share", "rust", LEDGER,
     ".any(|(holder, _)| matches!(holder, ShareHolder::Pending(_)))", ".any(|_| false)", 0),
    ("rust_scope_closes_over_a_reservation", "rust", LEDGER,
     ".any(|r| r.scope == scope && r.state == ReservationState::Pending)", ".any(|_| false)", 0),
    ("rust_scope_closes_over_a_handle", "rust", LEDGER,
     ".any(|h| h.scope == scope && !h.consumed)", ".any(|_| false)", 0),
    ("rust_one_resource_in_two_lists", "rust", LEDGER,
     "            unique(&parked)?;\n", "            let _ = &parked;\n", 0),
    ("rust_third_reader", "rust", LEDGER,
     "pub const MAX_READERS: usize = 2;", "pub const MAX_READERS: usize = 3;", 0),
    ("rust_shares_beyond_the_whole", "rust", LEDGER,
     "if outstanding + share > FULL_READ_AUTHORITY {",
     "if outstanding.max(share) > FULL_READ_AUTHORITY {", 0),
    ("rust_shares_unsorted", "rust", LEDGER, "        shares.sort();\n", "", 0),
    ("rust_leases_unsorted", "rust", LEDGER, "        leases.sort();\n", "", 0),
    ("rust_leases_overlap", "rust", LEDGER,
     ".find(|(_, held)| held.overlaps(range))", ".find(|(_, held)| *held == range)", 0),
    ("rust_empty_lease", "rust", LEDGER,
     "if range.low >= range.high {", "if range.low > range.high {", 0),
    ("rust_completion_ignores_what_is_held", "rust", LEDGER,
     "if returned != owned {", "if !returned.is_subset(&owned) {", 0),
    ("rust_completion_ignores_open_scopes", "rust", LEDGER,
     "open_scopes == 0 && pending", "(open_scopes == 0 || true) && pending", 0),
    ("rust_empty_label", "rust", LEDGER,
     "TaskOutcome::ErrorWithBuffer { tag, .. } if tag.is_empty()",
     "TaskOutcome::ErrorWithBuffer { tag, .. } if tag == \"?\"", 0),
    ("rust_join_before_completion", "rust", LEDGER,
     "if ledger.task_state(record.child) != Some(TaskState::Completed) {",
     "if ledger.task_state(record.child) == Some(TaskState::Joined) {", 0),
    ("rust_join_retries_a_failed_one", "rust", LEDGER,
     "if record.failed {", "if false {", 0),
    ("rust_join_consumes_nothing", "rust", LEDGER,
     "            ledger.handles.get_mut(&handle).unwrap().consumed = true;\n", "", 0),
    ("rust_another_task_resolves", "rust", LEDGER,
     "if record.creator != task {", "if false {", 0),
    ("checker_forgets_the_refused_creation", "rust", CHECKER,
     "                    queue.push((*spawn_error, failed));\n",
     "                    let _ = (spawn_error, failed);\n", 0),
    ("checker_forgets_the_refused_allocation", "rust", CHECKER,
     "                    queue.push((*allocation_error, state.clone()));\n",
     "                    let _ = allocation_error;\n", 0),
    ("checker_follows_one_exit_of_a_worker", "rust", CHECKER,
     "for exit in &worker_summary.exits {", "for exit in worker_summary.exits.iter().take(1) {", 0),
    ("checker_takes_the_exits_in_another_order", "rust", CHECKER,
     "for exit in &worker_summary.exits {", "for exit in worker_summary.exits.iter().rev() {", 0),
    ("checker_skips_the_use_query", "rust", CHECKER,
     """                    self.ledger
                        .use_resource(0, *resource)
                        .map_err(|e| format!("{e:?}"))?;
""", "                    let _ = resource;\n", 0),
    ("checker_skips_the_read_query", "rust", CHECKER,
     """            self.ledger
                .read_resource(0, resource)
                .map_err(|e| format!("{e:?}"))?;
""", "", 0),
    ("recorder_omits_the_drop", "rust", LEDGER,
     "            ledger.record(|| LedgerStep::Drop { task, resource });\n", "", 0),
    ("lean_owner_reads_beside_a_pending_share", "lean", LEAN,
     "shares.all (fun entry => entry.1 matches .borrower _)", "shares.all (fun _ => true)", 0),
    ("lean_scope_closes_over_a_reservation", "lean", LEAN,
     "r.scope == scope && r.progress == .pending", "false && r.scope == scope", 0),
    ("lean_scope_closes_over_a_handle", "lean", LEAN,
     "h.scope == scope && !h.consumed", "false && h.scope == scope", 0),
    ("lean_one_resource_in_two_lists", "lean", LEAN,
     "unique (moves ++ loans.map (·.1) ++ leases.map (·.1))", "unique moves", 0),
    ("lean_third_reader", "lean", LEAN, "def maxReaders : Nat := 2", "def maxReaders : Nat := 3", 0),
    ("lean_shares_beyond_the_whole", "lean", LEAN,
     "fullAuthority < total shares + share", "fullAuthority < share", 0),
    ("lean_shares_unsorted", "lean", LEAN,
     "if entry.1.before first.1 then", "if true then", 0),
    ("lean_leases_overlap", "lean", LEAN,
     "entry.2.overlaps range", "entry.2 == range", 0),
    ("lean_empty_lease", "lean", LEAN,
     "if range.high ≤ range.low then", "if range.high < range.low then", 0),
    ("lean_completion_ignores_what_is_held", "lean", LEAN,
     "state == .live (.task task) && !resources.contains resource",
     "false && !resources.contains resource && state == .dropped", 0),
    ("lean_completion_ignores_open_scopes", "lean", LEAN,
     "NestedTaskWorkers.canComplete (l.openScopes child).length", "NestedTaskWorkers.canComplete 0", 0),
    ("lean_empty_label", "lean", LEAN,
     "| .errorWithBuffer label _ => label == 0", "| .errorWithBuffer _ _ => false", 0),
    ("lean_join_retries_a_failed_one", "lean", LEAN,
     "else if record.failed then .error (.joinFailed handle)\n", "\n", 0),
    ("lean_join_consumes_nothing", "lean", LEAN,
     "{ record with consumed := true }", "record", 0),
    ("lean_rollback_drops_the_moves", "lean", LEAN,
     "leased.give record.moves (.task creator)", "leased", 0),
    ("lean_commit_keeps_the_pending_share", "lean", LEAN,
     "      back.lend creator (.borrower child) loan) moved",
     "      back.lend creator (.pending reservation) loan) moved", 0),
    ("lean_paths_forget_the_refused_creation", "lean", PATHS,
     "(prefixed [.rollback 0 next] []\n                (paths workers scope (assign env e .quiet) (next + 1) failed))",
     "(some [])", 0),
    ("lean_paths_write_asks_nothing", "lean", PATHS,
     "| .owned r => prefixed [.use 0 r] []", "| .owned _ => prefixed [] []", 0),
    ("lean_paths_child_keeps_the_buffer", "lean", PATHS,
     "else [.drop id resource, .complete", "else [.complete", 0),
    ("lean_paths_exits_in_another_order", "lean", PATHS, "(exits code).reverse.map", "(exits code).map", 0),
    ("lean_paths_one_arm_beside_a_normal_exit", "lean", PATHS,
     "!exit.fails && !returns exit && !worker.has .surrender", "false && worker.has exit", 0),
    ("lean_paths_result_stays_with_the_child", "lean", PATHS,
     "if returns finish then [resource] else []", "[]", 0),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    found, code, ran = [], 0, 0
    for target, name in (("task_ledger_vectors", "the_ledger_replies_like_the_lean_ledger"),
                         ("source_task_failure_vectors", "checked_ledger_steps_match_the_lean_paths")):
        run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test", target, name],
                             cwd=ROOT, capture_output=True, text=True)
        text = run.stdout + run.stderr
        ran += "running 1 test" in text
        code = code or run.returncode
        detail = re.search(r"panicked at [^\n]*\n([^\n]*)", text)
        if detail:
            found.append(f"{target}: {detail[1][:130]}")
    return code, ran == 2, " | ".join(found)


def lean():
    """Definitions and vectors only: the proofs would fail first."""
    ledger = (ROOT / LEAN).read_text()
    ledger = ledger[:ledger.index("/-! ## Facts about the tables and the replay -/")]
    paths = (ROOT / PATHS).read_text()
    parts = [ledger + "end QCore.TaskLedger\n", paths]
    for name in ("TaskLedger", "TaskLedgerPaths"):
        parts.append((ROOT / f"proof/QCore/Vectors/{name}Vectors.lean").read_text())
    text = "\n".join(parts)
    own = ("import QCore.TaskLedger\n", "import QCore.TaskLedgerPaths\n")
    imports = [line for line in re.findall(r"^import .*\n", text, re.M) if line not in own]
    scratch = ROOT / "private/mutation-vectors.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text("".join(dict.fromkeys(imports)) + re.sub(r"^import .*\n", "", text, flags=re.M))
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    text = run.stdout + run.stderr
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    others = len(re.findall(r"error", text)) - failed
    return run.returncode, others == 0, f"{failed} vector theorems false" if failed else text[:300]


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
