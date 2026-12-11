# CTP-1 — Task-route failure-alphabet extension and CT12/CT13/CT16/CT17/CT20 proof legs (route a)

Card `CTP-1`, branch `card/ctp-1-task-failure-alphabet`, base `97501e6b8`,
measured tip `9fc0d81ec`.

## Increment paragraph

Card **CTP-1** takes route (a) (`CT-PROOF-F02-CANDIDATES-EXHAUSTED`,
`CT-PROOF-CREATION-FAILURE-ALPHABET`) to conservatively extend the F02
observable alphabet on `CT03-PROOF-ALPHABET`'s method and bind five task-route
failure-arm proof legs (**CT12, CT13, CT16, CT17, CT20**), leaving **CT14** and
**CT15** `unassessed` with measured reasons. In
`crates/qcore-core/src/task_trace_relation.rs`, `ObservedEvent::CreationFailed`
is attributed to `ROOT_TASK` (`0`) under P3 (flat scopes, matching `Spawned`,
`Joined`, `Loaned`, and `Returned`), and `ObservedOutcome::ErrorWithBuffer` is
added and tracked in `ObservedEvent::buffer()` so R4 and R5 constrain the
carried generation's lifetime. `proof/QCore/TaskTraceFailures.lean`
(`AuditTaskTraceFailures.lean`) transcribes the extended alphabet (`FOutcome`
with `error` and `errorWithBuffer`, `FEvent` with attributed `creationFailed`),
proves conservativity over `QCore.TaskTraceWrites` for arbitrary
extension-free traces (`extension_free_traces_relate_exactly_as_before`,
`mixTrace_agrees_on_the_embedded_alphabet`,
`the_pinned_domain_one_verdicts_are_carried`), and proves each new rule
non-vacuous in both directions. Zero pre-existing digests moved; CT07's F02
lease premise pin stays green because leases remain outside F02. Five new Lean
modules and five host-unconditional Rust legs bind CT12, CT13, CT16, CT17, and
CT20 on their defining failure scripts (all digests cross-checked by
`compiler/tests/proof_leg_digests.rs`: 10 Lean theorems ↔ 11 Rust constants;
611 Lean audits pass; scoped gate at `9fc0d81ec` passes all 8 steps including
10,992 Rust tests and 878 Python tests; Windows-target Clippy passes).

---

## 1. Per-case probe table (CT12, CT13, CT14, CT15, CT16, CT17, CT20)

| Case | Route | Expected text | Executed stages at base | Existing Lean modules | Defining arm & binding route | Outcome |
|---|---|---|---|---|---|---|
| **CT12** | `task` | Capture state restored; no task obligation | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` | `QCore.TaskTraceWrites` (refused `creationFailed` as unattributable) | Script `spawn_outcomes: [false]` → 5-event single-actor trace distinct from CT01's 7-event `roundTrip`. **Route (a)**. | **Bound** (`QCore.Ct12CreationFailure`) |
| **CT13** | `task` | First task must still be joined | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` | `QCore.TaskTraceWrites` (refused `creationFailed`) | Script `spawn_outcomes: [true, false]` → 5-event two-actor trace (2 admitted linearizations). **Route (a)**. | **Bound** (`QCore.Ct13SecondCreateFailure`) |
| **CT14** | `task` | No restored parent authority | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` (`native_sanitized`: `recorded_not_gated`) | `QCore.Ct01OwnedTransfer` (covers CT01's default roundtrip only) | `CT14/case.qr` is byte-identical to `CT01/case.qr`; default script = CT01's `roundTrip`, `spawn_outcomes: [false]` = CT12's trace. Distinguishing arm ("child finishes before parent joins") is native adapter `completion_before_join.h` + Q600 refusal controls (`read_before_join.qr`, `drop_before_join.qr`). | **Unassessed** (`CT14-PROOF-UNASSESSED-NO-REF-ARM`) |
| **CT15** | `task` | No quiescence, no environment reclamation | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` | None for backend join failure | `TaskEvent` / `TaskExecutionScript` / `execute_task_module` have no join-failure transition; default run is the successful-join control; native join failure exists only in `join_failure.h` (aborts before returning). | **Unassessed** (`CT15-PROOF-UNASSESSED-NO-JOIN-FAILURE-TRANSITION`) |
| **CT16** | `task` | Clean locals, return loans, carry declared payload | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` | `QCore.TaskTraceWrites` (omitted `error` outcomes) | Script `spawn_outcomes: [true]`, `worker_allocation_outcomes: {1: [true, false]}` → 7-event trace exhibiting partial local acquisition cleanup + `AllocError` propagation across join. **Route (a)**. | **Bound (partial, disclosed)** (`QCore.Ct16WorkerErrorCleanup`, `CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`) |
| **CT17** | `task` | Join transfers it exactly once | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution`, `native_sanitized` | `QCore.ErrorPayload` (model-only); `reference_trace` refused `ErrorWithBuffer` | Script `spawn_outcomes: [true]`, `allocation_outcomes: [true]`, `worker_allocation_outcomes: {1: [true, false]}` → 10-event trace carrying buffer `1` in `ErrorWithBuffer("Recovery::Failed", 1)` across join. **Route (a)**. | **Bound** (`QCore.Ct17ErrorPayloadTransfer`) |
| **CT20** | `task` | Accept with all result obligations accounted | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` (`native_sanitized`: `recorded_not_gated`) | `QCore.TaskTraceWrites` (refused `creationFailed`, omitted `error`) | Script `spawn_outcomes: [true, false]` → 7-event trace (2 admitted linearizations): sibling joined, returned buffer `1` dropped, `SpawnError` rethrown. **Route (a)**. | **Bound** (`QCore.Ct20HandlerSiblingJoin`) |

---

## 2. Alphabet extension (`QCore.TaskTraceFailures`, route a)

### 2.1 Rust production change (`crates/qcore-core/src/task_trace_relation.rs`)

- **`ObservedEvent::CreationFailed { worker }`**: `actor()` now returns
  `Some(ROOT_TASK)` (`0`) under P3 (flat scopes: every creation attempt in this
  profile is performed by the root task, matching `Spawned`, `Joined`,
  `Loaned`, and `Returned`). `buffer()` and `subject()` remain `None`.
- **`ObservedOutcome::ErrorWithBuffer { tag: String, buffer: ResourceId }`**:
  added to `ObservedOutcome`, parsed from
  `QCORE_TASK_RESULT <task> ERROR_BUFFER <tag> <buffer>` in
  `parse_observed_trace`, encoded from `TaskOutcome::ErrorWithBuffer` in
  `reference_trace`, and reported by `ObservedEvent::buffer()` as
  `Some(*buffer)` so R4 (`AllocationOrder`, `UnallocatedUse`) and R5
  (`ReleaseOrder`, `UnreleasedBuffer`) constrain the carried generation's
  lifetime. `TaskOutcome::Record(_)` still refuses with `UnsupportedOutcome`.

### 2.2 Lean conservativity & non-vacuity (`proof/QCore/TaskTraceFailures.lean`, `proof/AuditTaskTraceFailures.lean`)

`QCore.TaskTraceRelation` and `QCore.TaskTraceWrites` are untouched.
`QCore.TaskTraceFailures` defines `FOutcome` (`unit`, `i32`, `buffer`, `error`,
`errorWithBuffer`) and `FEvent`, and proves:

- **Conservativity:**
  `declare_agrees_on_creation_failure_free_embedded`,
  `relate_agrees_on_creation_failure_free_embedded`,
  `extension_free_traces_are_embedded`,
  `extension_free_traces_relate_exactly_as_before`,
  `mixTrace_agrees_on_the_embedded_alphabet`, and
  `the_pinned_domain_one_verdicts_are_carried` (re-deriving D1 verdict digest
  `6242011289262393457` from `TaskTraceWrites`).
- **Non-vacuity in both directions for every new rule:**
  - `CreationFailed` attribution: `a_creation_failure_run_is_admitted` (= `0`) vs
    `reordering_a_creation_failure_against_parent_order_is_refused` (= `4`, `ActorOrder`).
  - `FOutcome.error`: `a_typed_error_run_is_admitted` (= `0`) vs
    `a_mismatched_error_tag_is_refused` (= `3`, `EventMultisetMismatch`).
  - `FOutcome.errorWithBuffer`: `an_error_payload_run_is_admitted` (= `0`) vs
    `an_unreleased_error_payload_is_refused` (= `11`, `UnreleasedBuffer`) and
    `an_error_payload_after_release_is_refused` (= `10`, `ReleaseOrder`).

### 2.3 Digest stability and CT07 premise pin

- **Zero pre-existing digests re-pinned.** `encodeOutcome` gives `error` and
  `errorWithBuffer` the previously unused residue `3 mod 4` (`3 + 4 * (2 * tag)`
  and `3 + 4 * (1 + 2 * (tag + 64 * buffer))`), leaving `unit`, `i32`, and
  `buffer` at their exact pinned codes (`0`, `1 + 4 * v`, `2 + 4 * b`). All D1,
  D2, D3, 5040, CT01, CT03, CT07, CT37, and CT50 digests are unchanged.
- **`CT07-PROOF-LEG-F02-PREMISE-PIN`**: CT07's premise pin
  (`compiler/tests/ct07_proof_leg.rs:606`) asserts that
  `AdmittedCausalOrder::derive` refuses CT07's observation because of
  `BufferLeased` (constraint 15n). CTP-1 does **not** add leases to the F02
  alphabet, so CT07's refusal premise holds untouched (`ct07_proof_leg`: 5/5
  passed) and CT07 remains on its ledger binding.
- **`compiler/tests/ct12_ct14_proof_reach.rs`**: tripwire 2
  (`the_creation_failure_arm_is_outside_the_relation`) was flipped deliberately
  per constraint 24 to
  `the_creation_failure_arm_derives_distinct_from_ct01_after_ctp1`, confirming
  CT12's creation-failure trace derives to 5 events with a digest distinct from
  CT01's `13023433800416048247`. Tripwire 1 (byte identity of CT01/CT12/CT14
  fixtures on default script) remains intact.

---

## 3. Bound cases (5 of 7)

| Case | Route | Lean module & audit | Primary theorems | Digest pin | Rust leg & controls | Covered part / disclosure |
|---|---|---|---|---|---|---|
| **CT12** | a | `QCore.Ct12CreationFailure` (`AuditCt12CreationFailure.lean`) | `ct12_reference_run_discharges_creation_failure`, `an_admitted_rendering_is_the_reference_run`, `every_admitted_rendering_discharges_creation_failure`, `discharged_no_child_is_created_or_joined`, `discharged_parent_restores_and_releases_buffer`, `discharged_release_is_unique` | `5748388844315545111` (≠ CT01 `13023433800416048247`) | `compiler/tests/ct12_proof_leg.rs::ct12_artifact_is_the_lean_proved_creation_failure_shape`; default-script control + 5 Lean-proved refusals | Full creation-failure recovery scenario on checked artifact's reference run & admitted renderings; native execution remains observation-only. |
| **CT13** | a | `QCore.Ct13SecondCreateFailure` (`AuditCt13SecondCreateFailure.lean`) | `ct13_reference_run_discharges_second_create_failure`, `every_admitted_rendering_discharges_second_create_failure`, `discharged_parent_order_is_spawn_fail_join_complete`, `discharged_only_first_child_is_created`, `discharged_first_child_completes_and_is_joined` | `2143685617637265337` | `compiler/tests/ct13_proof_leg.rs::ct13_artifact_is_the_lean_proved_second_create_failure_shape` (checks both admitted linearizations); default-script control + 5 refusals | Full second-create-failure scenario (first child still joined) on checked artifact's reference run & admitted renderings; native execution remains observation-only. |
| **CT16** | a | `QCore.Ct16WorkerErrorCleanup` (`AuditCt16WorkerErrorCleanup.lean`) | `ct16_reference_run_discharges_worker_error_cleanup`, `every_admitted_rendering_discharges_worker_error_cleanup`, `discharged_worker_cleans_partial_local_before_error`, `discharged_parent_joins_before_propagating_error`, `discharged_local_buffer_is_released_once_by_worker` | `438119212658426400` | `compiler/tests/ct16_proof_leg.rs::ct16_artifact_is_the_lean_proved_worker_error_cleanup_shape`; full-allocation control + 5 refusals | **Partial coverage disclosed:** covers worker-local buffer cleanup on partial acquisition failure (`worker_allocation_outcomes: {1: [true, false]}`) and `AllocError` propagation across join. Loans and owned error payloads stay outside CT16's semantic profile (`CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`). |
| **CT17** | a | `QCore.Ct17ErrorPayloadTransfer` (`AuditCt17ErrorPayloadTransfer.lean`) | `ct17_reference_run_discharges_error_payload_transfer`, `every_admitted_rendering_discharges_error_payload_transfer`, `discharged_worker_cleans_local_and_carries_payload`, `discharged_parent_receives_reads_and_releases_payload_after_join`, `discharged_payload_buffer_is_released_once_by_parent`, `discharged_worker_local_buffer_is_released_once_by_worker` | `4568957135432331187` | `compiler/tests/ct17_proof_leg.rs::ct17_artifact_is_the_lean_proved_error_payload_transfer_shape`; success-arm control + 5 refusals | Full owned-error-payload transfer scenario on partial worker allocation failure (`Recovery::Failed(1)` transferred across join, read and released once by parent, worker local cleaned); native sanitized execution remains observation-only. |
| **CT20** | a | `QCore.Ct20HandlerSiblingJoin` (`AuditCt20HandlerSiblingJoin.lean`) | `ct20_reference_run_discharges_handler_sibling_join`, `every_admitted_rendering_discharges_handler_sibling_join`, `discharged_handler_joins_sibling_and_drops_result_before_rethrow`, `discharged_sibling_returns_the_allocated_buffer`, `discharged_buffer_is_released_once_by_parent` | `8210211219386417604` | `compiler/tests/ct20_proof_leg.rs::ct20_artifact_is_the_lean_proved_handler_sibling_join_shape` (checks both admitted linearizations); default-script control + 5 refusals | Full in-scope handler sibling-join, returned-buffer cleanup, and `SpawnError` rethrow scenario on checked artifact's reference run & admitted renderings; native execution remains observation-only. |

---

## 4. Unassessed cases (2 of 7)

- **CT14 (`CT14-PROOF-UNASSESSED-NO-REF-ARM`)**: `CT14/case.qr` is
  byte-identical to `CT01/case.qr` and `CT12/case.qr`. Its default run is
  CT01's `roundTrip` and its `spawn_outcomes: [false]` run is CT12's
  creation-failure trace. Its distinguishing scenario ("Child finishes but
  parent has not joined — No restored parent authority") has no reference
  script on `CT14/case.qr`; it is realized by the native adapter
  `completion_before_join.h` plus Q600 refusal controls (`read_before_join.qr`,
  `drop_before_join.qr`), which are controls rather than the case artifact.
- **CT15 (`CT15-PROOF-UNASSESSED-NO-JOIN-FAILURE-TRANSITION`)**:
  `TaskEvent`, `TaskExecutionScript`, and `execute_task_module` have no
  join-failure transition or event. CT15's default run is the successful-join
  control; backend join failure exists only in the native C test adapter
  `join_failure.h`, which aborts before returning.

---

## 5. Findings and files likely to conflict

- **Findings:**
  1. `TaskExecutionScript.allocation_outcomes` drives root-task allocations
     only; worker-local allocation failures for CT16 and CT17 are driven via
     `execute_task_module_with_worker_allocations`.
  2. Flipping a case's `proof` stage in `docs/reevaluation/ct_manifest.json`
     requires lockstep updates to `ct_stage_evidence.json`, `EVIDENCE_FILES`
     (`ct_corpus.rs` and `scripts/ct_stage_summary.py`),
     `docs/reviews/r0_3/acceptance.json`, and each case's `expected.json`
     `stages_executed`.
- **Files likely to conflict with parallel CTP / TA cards:**
  - `docs/reevaluation/ct_manifest.json` (only CT12, CT13, CT16, CT17, CT20 `proof` entries touched)
  - `compiler/tests/ct_corpus.rs` (`PROOF_GATED_CASES`, `RUNNER_REGISTRY`, `EVIDENCE_FILES`)
  - `compiler/tests/proof_leg_digests.rs` (`CASES_WITH_A_DIGEST_PIN`, inventory count)
  - `scripts/ct_stage_summary.py` (`EVIDENCE_FILES`)
  - `docs/reviews/r0_3/acceptance.json` (regenerated derived counts + `derived_from`)
  - `proof/QCore.lean` and `proof/AuditAll.lean` (regenerated by `scripts/gen_lean_roots.py`)
  - `docs/reports/INDEX.md` (regenerated by `scripts/build_docs_index.py`)

---

## 6. Gate evidence (measured at tip `9fc0d81ec`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 97501e6b8 --out <worktree>/private/gate-4` | **0** | 8 steps passed (auto-selected `mode: full` because `qcore-core` changed; no `--full`/`--landing` passed) | `private/gate-4/gate.json` |
| ↳ `submodules` | 0 | `submodules: 1`, clean | `private/gate-4/submodules.log` |
| ↳ `fmt` | 0 | clean | `private/gate-4/fmt.log` |
| ↳ `clippy` (Linux `--all-targets -D warnings`) | 0 | clean | `private/gate-4/clippy.log` |
| ↳ `lean` (`scripts/check_lean_audits.py`) | 0 | **611 Lean audits** (605 base + 6 new) | `private/gate-4/lean.log` |
| ↳ `python` (`unittest discover -s scripts/tests`) | 0 | **878 tests**, 0 skipped, OK | `private/gate-4/python.log` |
| ↳ `rust-suite` (`scripts/run_test_binaries.py`) | 0 | **748 units, 794 summaries; 10,992 passed; 0 failed; 25 ignored** | `private/gate-4/rust-suite/summary.json` |
| ↳ `probe-reevaluation_probe` | 0 | exit 0 | `private/gate-4/probe-reevaluation_probe.log` |
| ↳ `probe-reevaluation_followup` | 0 | exit 0 | `private/gate-4/probe-reevaluation_followup.log` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-core -p qcore-compiler --all-targets -- -D warnings` | **0** | clean on `d0c7bae4b` (no Rust changed between `d0c7bae4b` and `9fc0d81ec`) | `private/gate-slot/20261211T034436Z-2574441-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/check_lean_audits.py` | **0** | **611 Lean audits** | `private/gate-slot/20261211T031602Z-2115834-lean.json` |
