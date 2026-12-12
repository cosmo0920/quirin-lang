# PR2-CT16 — CT16 returns loans across the worker error path

Card `PR2-CT16`, branch `card/pr2-ct16`, base `55ed2ccf3`, measured tip `def93ea36`.

## Increment paragraph

Card **PR2-CT16** widens `compiler/tests/fixtures/ct/CT16/case.qr` (route c)
with zero changes under `crates/*/src` or `compiler/src` so the parent allocates
`shared` (`parentBuffer = 1`), lends a read share (`read shared share 512`) into
the worker, and regains exclusive write authority (`qcore_buffer_write`,
`qcore_buffer_read`, `drop`) after `join` on every worker error path before
propagating the declared error (`WorkerError::Failed` or `AllocError`), and
drops `shared` on `SpawnError`. Updated `CT16/worker_allocation.h` (Windows-type
clean) and `CT16/expected.json` (preserving CT16's expected text, verdict class,
and 4 native scenarios), updated CT16's `semantic_profile` in
`docs/reevaluation/ct_manifest.json` (`artifact_identity` unchanged: 49 distinct
source digests, 9 shared groups), extended `QCore.Ct16WorkerErrorCleanup`
(`AuditCt16WorkerErrorCleanup.lean`, 18 audited theorems, +6 new) and
`QCore.Ct16AllScenarios` (`AuditCt16AllScenarios.lean`, 26 audited theorems, +9
new) with loan-return proofs, F02 admitted-rendering closure over every error
path, and refusal mutants (loan not returned, loan used after worker error,
double return, parent write before loan return), and updated
`compiler/tests/ct16_proof_leg.rs` with the re-pinned `CT16_LEAN_TRACE_DIGEST`
(`438119212658426400` → `11011875861669219910`, verified against Lean by
`proof_leg_digests.rs`) and a live `Q600` pre-join write compiler refusal
control. Retires `CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE` and
removes CT16 from the partial proof rows (owned `own<Buffer>` error payloads
remain proved on CT17).

---

## 1. Widened CT16 artifact and digest re-pin

- **Case:** `CT16` — `scenario`: *"Worker typed error after partial local
  acquisition"*; `expected`: *"Clean locals, return loans, carry declared
  payload"*; `verdict`: `native_task_scenarios` (unchanged).
- **Artifact widening (route c):**
  - `compiler/tests/fixtures/ct/CT16/case.qr` now allocates
    `let shared = qcore_buffer_new(7)?;` in `main`, spawns
    `worker(read shared share 512)`, has `worker` read `shared` (`value = 7`),
    acquire up to two local buffers, explicitly drop acquired locals on each
    error arm (`WorkerError::Failed` / `AllocError`), and has `main` `match join
    move handle` so on `Result::Err { error: failure }` the parent regains
    exclusive write authority (`qcore_buffer_write(shared, 11)`,
    `qcore_buffer_read(shared)`, `drop shared`) before `raise failure;`. On
    spawn refusal (`Result::Err { error: refused }`), `main` drops `shared` and
    raises `refused` (`SpawnError`).
  - `CT16/case.qr` is not in any `artifact_identity.shared_fixture_groups`
    entry; `distinct_source_fixture_digests` remains **49** and reviewed shared
    groups remain **9** (verified by
    `ct_corpus::ct_fixture_byte_identity_is_exactly_the_reviewed_disclosure`).
- **Digest re-pin (allowed by card brief):**
  - `QCore.Ct16WorkerErrorCleanup.ct16_trace_digest` and
    `compiler/tests/ct16_proof_leg.rs::CT16_LEAN_TRACE_DIGEST`:
    `438119212658426400` → **`11011875861669219910`**.
  - **Reason:** the partial-acquisition error trace (`worker_second_allocation_failure`,
    `{1: [true, false]}`) grew from 7 events to 14 events by adding parent
    buffer allocation, `Loaned { borrower: 1, buffer: 1 }`, worker `Read`,
    post-join `Returned { borrower: 1, buffer: 1 }`, parent `Written`/`Read`
    (exercising regained exclusive authority), and parent `Dropped`.
  - No other case's digest, fixture, observation, or stage moved.
- **Native adapter (`CT16/worker_allocation.h`) & `CT16/expected.json`:**
  - Tracks `ct16_parent_buffer` for `task == 0, attempt == 1` (`PARENT_BUFFER_ALLOC`
    / `PARENT_BUFFER_FREE`) beside the two worker buffers (`ct16_buffers[2]`),
    registering `atexit(ct16_finish)` idempotently so `RUN_CLEAN` asserts zero
    leaked parent, worker, or environment allocations.
  - All 4 scenarios in `CT16/expected.json` (`worker_typed_error`,
    `worker_first_allocation_failure`, `worker_second_allocation_failure`,
    `creation_failure`) now set `allocation_outcomes: [true]` and record
    `PARENT_BUFFER_ALLOC` / `PARENT_BUFFER_FREE` in `native_stderr`, keeping
    all 4 outcomes (`WorkerError::Failed`, `AllocError`, `AllocError`,
    `SpawnError`) and both `Q600` rejection controls unchanged.

---

## 2. What changed, file by file

- **No changes under `crates/*/src` or `compiler/src`.**
- `compiler/tests/fixtures/ct/CT16/case.qr`: widened to allocate a parent buffer,
  lend it via `read shared share 512`, read it in `worker`, clean locals on
  error, and regain exclusive write/read/drop authority after `join` before
  propagating the error.
- `compiler/tests/fixtures/ct/CT16/worker_allocation.h`: extended to track task-0
  parent buffer allocation/release (`PARENT_BUFFER_ALLOC`, `PARENT_BUFFER_FREE`)
  and idempotent `atexit` registration; Windows-type clean (`size_t`,
  `uint64_t`, `unsigned long long`).
- `compiler/tests/fixtures/ct/CT16/expected.json`: updated `allocation_outcomes`,
  `native_stderr`, and `notes` for the 4 scenarios; expected text, verdict class,
  outcomes, and rejection controls unchanged.
- `docs/reevaluation/ct_manifest.json`: updated CT16's `semantic_profile` only.
- `proof/QCore/Ct16WorkerErrorCleanup.lean` & `proof/AuditCt16WorkerErrorCleanup.lean`:
  updated to the 14-event widened `referenceRun` (`ct16_trace_digest = 11011875861669219910`),
  extended `dischargesWorkerErrorCleanup` with parent allocation/release and
  loan/return counts, added 6 new audited theorems (18 total).
- `proof/QCore/Ct16AllScenarios.lean` & `proof/AuditCt16AllScenarios.lean`:
  updated `worker_typed_error` (15 events), `worker_first_allocation_failure`
  (12 events), and `creation_failure` (4 events) to the widened artifact, added
  `parent_allocation_failure` (2 events), and added 9 new audited theorems (26
  total).
- `compiler/tests/ct16_proof_leg.rs`: updated to bind all 5 widened error paths
  from `CT16/case.qr`, re-pinned `CT16_LEAN_TRACE_DIGEST = 11011875861669219910`,
  bound all Lean refusal mutants, and added a live `compile_files` `Q600`
  refusal control for writing `shared` before `join`.
- `docs/reports/pr2-ct16-loans/README.md` (new): this report.
- `docs/reports/pr2-ct16-loans/integration-amendments.json` (new):
  `quirin-amendments/2` retiring `CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`
  and removing CT16 from the partial rows in `docs/STATUS.md`.
- `docs/reports/INDEX.md`, `docs/reports/README.md`: regenerated via
  `python3 scripts/build_docs_index.py`.

---

## 3. Theorems added and Rust binding

All 44 audited theorems across `AuditCt16WorkerErrorCleanup.lean` (18) and
`AuditCt16AllScenarios.lean` (26) carry no `sorry`, no project axioms, and zero
warnings under Lean 4.35.0.

### `QCore.Ct16WorkerErrorCleanup` (+6 new audited theorems, 18 total)
- Updated core theorems on the 14-event widened `referenceRun`:
  `ct16_reference_run_is_an_admitted_causal_order`, `ct16_trace_digest`
  (`11011875861669219910`), `ct16_reference_run_discharges_worker_error_cleanup`,
  `discharged_worker_cleans_partial_local_before_error`,
  `discharged_parent_joins_before_propagating_error`,
  `discharged_local_buffer_is_released_once_by_worker`,
  `every_admitted_rendering_discharges_worker_error_cleanup` (closure over every
  F02-admitted rendering), and all 5 prior refusal controls.
- **New theorems:**
  - `discharged_parent_loan_is_returned_and_parent_buffer_released_once`:
    proves exact loan issuance/return counts (`= 1`), parent buffer
    allocation/release counts (`= 1`), and membership of `returnLoan`,
    `parentWriteAfterReturn`, and `parentDrop`.
  - `discharged_declared_error_is_carried_across_join`: proves both worker and
    root carry the exact declared error outcome (`AllocError`).
  - `a_loan_not_returned_is_refused`: omits `returnLoan`.
  - `a_loan_used_after_worker_error_is_refused`: moves `workerReadLoan` after
    `workerError`.
  - `a_double_return_of_loan_is_refused`: duplicates `returnLoan`.
  - `a_parent_write_before_loan_return_is_refused`: moves
    `parentWriteAfterReturn` before `returnLoan`.

### `QCore.Ct16AllScenarios` (+9 new audited theorems, 26 total)
- Updated scenarios 1 (`worker_typed_error`, 15 events), 2
  (`worker_first_allocation_failure`, 12 events), and 4 (`creation_failure`, 4
  events) with loan-return/cleanup counts and F02 admitted-rendering closure.
- **New theorems:**
  - `typed_error_parent_loan_returned_and_buffer_released`
  - `typed_error_loan_not_returned_is_refused`
  - `typed_error_loan_used_after_error_is_refused`
  - `typed_error_double_return_is_refused`
  - `first_alloc_fail_loan_not_returned_is_refused`
  - `creation_fail_leaked_parent_buffer_is_refused`
  - `parent_alloc_fail_run_is_an_admitted_causal_order`,
    `parent_alloc_fail_run_discharges`,
    `every_admitted_rendering_discharges_parent_alloc_failure`

### Rust binding & controls (`compiler/tests/ct16_proof_leg.rs`)
- Compiles `CT16/case.qr` via `compile_files`, executes all 5 error paths via
  `execute_task_module_with_worker_allocations`, derives `AdmittedCausalOrder`,
  verifies `CT16_LEAN_TRACE_DIGEST`, checks all 5 transcribed Lean decision
  procedures and exhaustive `admitted_linearizations`, checks all 19 trace
  refusal mutants, and runs a live `compile_files` control verifying that
  inserting `qcore_buffer_write(shared, 11)` before `join` on `CT16/case.qr`
  refuses at `Q600`.
- `compiler/tests/ct_corpus.rs` executes all 4 native scenarios of
  `CT16/case.qr` with `worker_allocation.h` and both `Q600` rejection controls.
- `compiler/tests/proof_leg_digests.rs` cross-checks `CT16_LEAN_TRACE_DIGEST`
  against `QCore.Ct16WorkerErrorCleanup.ct16_trace_digest`.

---

## 4. Discharged scope, findings, and files likely to conflict

- **Discharged:** `CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`
  is **retired**; CT16 is removed from the partial proof rows via `status_edits`.
  Owned `own<Buffer>` error payloads remain proved on CT17; native execution
  refinement and Rust-to-Lean correspondence stay under constraint 28.
- **Findings:** None contradicting production behavior. `CT16/case.qr` compiled,
  checked, emitted C, and passed all 4 native scenarios with zero production
  changes under `crates/*/src` or `compiler/src`.
- **Files likely to conflict with parallel card (`PR2-LANG`):**
  - `docs/reevaluation/ct_manifest.json` (only CT16's `semantic_profile` line
    touched).
  - `docs/reports/INDEX.md` and `docs/reports/README.md` (generated — resolve by
    rerunning `python3 scripts/build_docs_index.py`).
  - `docs/STATUS.md` (via `status_edits` in `integration-amendments.json` —
    changes only CT16's text on the `CT case-bound proof` row).

---

## 5. Gate evidence (measured at tip `def93ea36`)

| Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 55ed2ccf3 --out <worktree>/private/gate` | **0** | `mode: scoped`, **9/9 steps passed** (no `--full`/`--landing` passed) | `private/gate/gate.json` |
| ↳ `submodules` | 0 | `submodules: 1`, clean | `private/gate/submodules.log` |
| ↳ `fmt` | 0 | clean | `private/gate/fmt.log`, `private/gate/slots/fmt.json` |
| ↳ `clippy-qcore-audit` | 0 | clean (`rule_switch_entry_points`) | `private/gate/clippy-qcore-audit.log`, `private/gate/slots/clippy-qcore-audit.json` |
| ↳ `clippy-qcore-compiler` | 0 | clean (8 test targets) | `private/gate/clippy-qcore-compiler.log`, `private/gate/slots/clippy-qcore-compiler.json` |
| ↳ `clippy-qcorec` | 0 | clean (`cli`) | `private/gate/clippy-qcorec.log`, `private/gate/slots/clippy-qcorec.json` |
| ↳ `clippy-quirin-audit-plugin-measure` | 0 | clean (7 test targets) | `private/gate/clippy-quirin-audit-plugin-measure.log`, `private/gate/slots/clippy-quirin-audit-plugin-measure.json` |
| ↳ `lean` (`gate_lean.py`) | **0** | **2 scoped Lean audits** (`AuditCt16AllScenarios.lean`, `AuditCt16WorkerErrorCleanup.lean`) | `private/gate/lean.log`, `private/gate/slots/lean.json` |
| ↳ `python` (`unittest discover -s scripts/tests`) | **0** | **918 tests**, 0 skipped, OK | `private/gate/python.log` |
| ↳ `rust-suite` (`run_test_binaries.py`, 17 scoped targets) | **0** | **17 units, 17 summaries; 121 passed; 0 failed; 2 ignored** | `private/gate/rust-suite/summary.json`, `private/gate/slots/rust-suite.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | **0** | **638 Lean audits** (706 jobs built, 0 warnings, 0 project axioms) | `private/gate-slot/20261212T080539Z-1382457-lean.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct16_proof_leg -- -D warnings` | **0** | clean (0 warnings) | `private/gate-slot/20261212T080449Z-1381003-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py compiler/tests/fixtures/ct/CT16/worker_allocation.h compiler/tests/ct16_proof_leg.rs` | **1** | `ct16_proof_leg.rs`: 0 hits; `worker_allocation.h`: 3 pre-existing `[host-include]` lines (`stdio.h`, `stdlib.h`, `threads.h`, native C harness adapter, unchanged from base), 0 type-spelling or new hits | stdout |
| `python3 scripts/apply_amendments.py docs/reports/pr2-ct16-loans/integration-amendments.json --check` | **0** | valid `quirin-amendments/2` (1 `retire`, 2 `status_edits`) | stdout |
| `python3 scripts/check_report_hygiene.py` | **0** | Report hygiene checks passed | stdout |
| `python3 scripts/build_docs_index.py --check` | **0** | index matches | stdout |
