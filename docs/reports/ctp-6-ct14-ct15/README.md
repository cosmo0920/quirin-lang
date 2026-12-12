# CTP-6 — CT14 and CT15 case-bound proof legs

Card `CTP-6`, branch `card/ctp-6-ct14-ct15`, base `9bda386d5`, measured tip `66fb18f87`.

## Increment paragraph

Card **CTP-6** binds the two remaining unassessed CT proof stages — **CT14**
(`CT14-PROOF-UNASSESSED-NO-REF-ARM`, route c) and **CT15**
(`CT15-PROOF-UNASSESSED-NO-JOIN-FAILURE-TRANSITION`, route b) — moving the CT
case-bound proof count from **47/50** to **49/50** (with CT24 remaining
withdrawn under constraint 25) and zero changes under `crates/*/src` or
`compiler/src`. For **CT14** ("Child finishes but parent has not joined — No
restored parent authority"), `compiler/tests/fixtures/ct/CT14/case.qr` is given
its own distinct artifact (route c): the worker writes `42` into the moved
buffer (`7 -> 42`) before returning it into the completion capsule, yielding an
8-event F02 trace (`5713052221730004585`, distinct from CT01's 7-event
`roundTrip` `13023433800416048247` and CT12's 5-event creation-failure trace)
while preserving CT14's expected verdict (`native_task_scenarios`, `ok_value:
42`, exact `native_stderr`) and all other stages unchanged;
`artifact_identity.distinct_source_fixture_digests` moves from **48** to **49**
and CT14 leaves shared group G1 (`CT01`/`CT12` remain).
`QCore.Ct14CompletedUnjoinedCustody` (`AuditCt14CompletedUnjoinedCustody.lean`,
18 audited theorems) proves the trace discharge over every F02-admitted
rendering and connects to `QCore.ScopedTasks` to prove parent and child have no
authority while buffer `1` sits in `Custodian.capsule 1`, bound by
`compiler/tests/ct14_proof_leg.rs`. For **CT15** ("Backend join failure — No
quiescence, no environment reclamation"), `QCore.Ct15JoinFailure`
(`AuditCt15JoinFailure.lean`, 19 audited theorems) models the join-failure
state machine directly (route b, zero production changes), proves the general
non-quiescence / non-reclamation / non-publication invariant over all reachable
states and step lists, proves `ct15_join_failure_digest = 9017819030837437776`
over CT15's lowered `TaskModule` CFG steps `[spawn 1 0, join 1, ret 0]`, and
proves `dischargesJoinCollectOrder` for `qcore_task_collect`, bound by
`compiler/tests/ct15_proof_leg.rs` against CT15's lowered CFG and emitted C.

---

## 1. Per-case probe table (CT14 and CT15)

| Case | Route | Expected text | Executed stages at base | Existing Lean modules | Binding route & artifact | Outcome |
|---|---|---|---|---|---|---|
| **CT14** | `task` | No restored parent authority | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` (`native_sanitized`: `recorded_not_gated`) | `QCore.ScopedTasks` (`unjoined_capsule_is_unavailable_to_every_task`, `checked_join_returns_capsule_resources_to_creator`), `QCore.TaskTraceFailures` | **Route (c)**: distinct `CT14/case.qr` where worker writes `42` (`7 -> 42`) before completing into the capsule; 8-event F02 trace (`5713052221730004585`) + `QCore.ScopedTasks` capsule custody theorems + Q600 refusal controls. | **Bound** (`QCore.Ct14CompletedUnjoinedCustody`) |
| **CT15** | `task` | No quiescence, no environment reclamation | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution` | `QCore.TaskExecution` (returning transitions only; notes backend join failure as a separate premise) | **Route (b)** (zero production changes): lowered `TaskModule` CFG step extraction (`[spawn 1 0, join 1, ret 0]`, digest `9017819030837437776`) + general non-quiescence/non-reclamation state machine + emitted-C `qcore_task_collect` abort-before-read-and-free order check. | **Bound (with stated boundary)** (`QCore.Ct15JoinFailure`, `CT15-PROOF-REFERENCE-TRANSITION-UNMODELED`) |

---

## 2. Artifact identity change for CT14 (Route c)

> [!IMPORTANT]
> Card **CTP-6** changes `compiler/tests/fixtures/ct/CT14/case.qr` (route c) to
> give CT14 its own distinct source artifact. `CT14/expected.json`'s verdict
> (`native_task_scenarios`), outcome (`ok_value: 42`), `joined_children: 1`,
> `owned_child_results: [1]`, `native_stderr`, and rejection controls
> (`read_before_join.qr`, `drop_before_join.qr`) are **unchanged**; only
> `stages_executed` adds `"proof"`.

- **Before CTP-6:** `CT14/case.qr` was byte-identical to `CT01/case.qr` and
  `CT12/case.qr` (shared group G1, SHA-256
  `e086c7ab0b5e3ab39e2dc85288312ee08bed1a31d1ab1d261b857541b1a2d58a`), yielding
  **48** distinct source-fixture digests behind the 50 mapped cases.
- **After CTP-6:** `CT14/case.qr` allocates `qcore_buffer_new(7)?`, moves the
  buffer to `worker`, which executes `let written = qcore_buffer_write(buffer, 42);`
  and returns `move buffer`; the parent joins, reads `42`, drops, and returns
  `42`.
- **Consistent disclosure updates:**
  - `docs/reevaluation/ct_manifest.json` → `artifact_identity`:
    `distinct_source_fixture_digests` updated **48 → 49**; `CT14/case.qr`
    removed from shared group G1 (`CT01/case.qr` and `CT12/case.qr` remain as
    the 2-member group; total reviewed groups remains 9).
  - `compiler/tests/ct12_ct14_proof_reach.rs`: tripwire 1 flipped deliberately
    per constraint 24 from `ct12_and_ct14_are_ct01s_artifact_under_two_more_names`
    to `ct12_shares_ct01_bytes_while_ct14_has_distinct_artifact_after_ctp6`.
  - Frozen archive `docs/reports/ct-shared-fixture-disclosure/README.md` is
    **untouched** (constraint 21). `docs/STATUS.md` is updated via
    `integration-amendments.json` (`status_edits`).

---

## 3. Lean modules, theorems, and Rust bindings

### 3.1 CT14 (`QCore.Ct14CompletedUnjoinedCustody`, `AuditCt14CompletedUnjoinedCustody.lean`)

18 audited theorems (no `sorry`, no project axioms, zero warnings under Lean 4.35.0):

- `ct14_reference_run_is_an_admitted_causal_order`, `ct14_trace_digest` (`5713052221730004585`), `ct14_digest_distinct_from_ct01`
- `ct14_reference_run_discharges_completed_unjoined_custody`
- Meaning theorems: `discharged_child_completes_before_parent_joins`, `discharged_no_parent_buffer_access_while_unjoined`, `discharged_release_is_unique_by_parent`
- Closure over all F02-admitted renderings: `every_admitted_rendering_discharges_completed_unjoined_custody`
- `QCore.ScopedTasks` custody connection: `ct14_capsule_transfer_succeeds`, `ct14_completed_unjoined_parent_has_no_authority`, `ct14_completed_unjoined_child_has_no_authority`, `ct14_explicit_join_restores_parent_authority`
- Six named refusal controls: `parent_read_after_child_completion_before_join_is_refused`, `parent_drop_after_child_completion_before_join_is_refused`, `join_before_child_completion_is_refused`, `missing_join_is_refused`, `double_release_is_refused`, `stale_initial_payload_read_is_refused`

**Rust binding** (`compiler/tests/ct14_proof_leg.rs::ct14_artifact_is_the_lean_proved_completed_unjoined_custody_shape`):
compiles `CT14/case.qr` through `compile_files`, runs `execute_task_module`,
derives `AdmittedCausalOrder::derive`, verifies exact 8-event trace and
`CT14_LEAN_TRACE_DIGEST`, checks `discharges_completed_unjoined_custody` over
every admitted linearization, checks all 6 refusal mutants, and checks both
Q600 refusal controls (`read_before_join.qr`, `drop_before_join.qr`).

### 3.2 CT15 (`QCore.Ct15JoinFailure`, `AuditCt15JoinFailure.lean`)

19 audited theorems (no `sorry`, no project axioms, zero warnings under Lean 4.35.0):

- `ct15_join_failure_digest` (`9017819030837437776`)
- General state-machine & invariant theorems: `step_after_abort_is_refused`, `reclaim_without_quiescence_is_refused`, `publish_without_quiescence_is_refused`, `join_failure_establishes_no_quiescence_and_reclaims_nothing`, `step_preserves_join_failure_invariant`, `replay_preserves_join_failure_invariant`
- CT15 execution & control theorems: `ct15_join_failure_aborts_without_quiescence_or_reclamation`, `ct15_join_failure_refuses_post_join_return`, `ct15_join_failure_refuses_env_reclamation`, `ct15_join_failure_refuses_result_publication`, `ct15_join_success_control_reaches_quiescence_and_reclaims`
- Invariant non-vacuity mutants: `reclaiming_on_join_failure_violates_invariant`, `quiescence_on_join_failure_violates_invariant`, `publication_on_join_failure_violates_invariant`
- Emitted-C collect-order decision procedure & non-vacuity: `ct15_collect_order_discharges`, `free_before_abort_is_refused`, `read_before_abort_is_refused`, `missing_abort_is_refused`

**Rust binding** (`compiler/tests/ct15_proof_leg.rs::ct15_artifact_is_the_lean_proved_join_failure_non_reclamation_shape`):
compiles `CT15/case.qr` through `compile_files`, extracts `[Spawn(1, 0),
Join(1), Ret(0)]` directly from the checked `TaskModule` CFG, verifies
`CT15_LEAN_JOIN_FAILURE_DIGEST`, replays under both `JoinOutcome::Failed` and
`JoinOutcome::Succeeded` (agreeing with `execute_task_module`), verifies all
mutants are refused, and verifies `qcore_task_collect` in CT15's own emitted C
places `QCORE_TASK_JOIN(...) != thrd_success` abort strictly before both
`record->result` read and `QCORE_TASK_FREE(record)`.

---

## 4. What changed, file by file

- **No changes under `crates/*/src` or `compiler/src`.**
- `proof/QCore/Ct14CompletedUnjoinedCustody.lean` (new): CT14 Lean model and 18 theorems.
- `proof/AuditCt14CompletedUnjoinedCustody.lean` (new): `#print axioms` audit for CT14.
- `proof/QCore/Ct15JoinFailure.lean` (new): CT15 Lean model and 19 theorems.
- `proof/AuditCt15JoinFailure.lean` (new): `#print axioms` audit for CT15.
- `proof/QCore.lean`, `proof/AuditAll.lean`: regenerated via `scripts/gen_lean_roots.py`.
- `compiler/tests/fixtures/ct/CT14/case.qr`: distinct CT14 artifact (route c; worker writes `42` into initial `7` buffer).
- `compiler/tests/fixtures/ct/CT14/expected.json`, `compiler/tests/fixtures/ct/CT15/expected.json`: `stages_executed` adds `"proof"`.
- `compiler/tests/ct14_proof_leg.rs` (new): CT14 host-unconditional Rust proof leg.
- `compiler/tests/ct15_proof_leg.rs` (new): CT15 host-unconditional Rust proof leg.
- `compiler/tests/ct12_ct14_proof_reach.rs`: tripwire 1 deliberately flipped for CT14's distinct artifact.
- `compiler/tests/ct_corpus.rs`: added CT14 and CT15 to `PROOF_GATED_CASES` and `RUNNER_REGISTRY`; appended `docs/reports/ctp-6-ct14-ct15/ct_stage_evidence.json` to `EVIDENCE_FILES` (`[&str; 35]`).
- `compiler/tests/proof_leg_digests.rs`: added `"CT14"` and `"CT15"` to `CASES_WITH_A_DIGEST_PIN` (49 cases).
- `docs/reevaluation/ct_manifest.json`: updated CT14 and CT15 `proof` stages to `executed`; updated `artifact_identity` (`distinct_source_fixture_digests`: `48 -> 49`, removed CT14 from G1).
- `scripts/ct_stage_summary.py`: appended `docs/reports/ctp-6-ct14-ct15/ct_stage_evidence.json` to `EVIDENCE_FILES`.
- `docs/reviews/r0_3/acceptance.json`: regenerated via `scripts/ct_stage_summary.py --write --check` (`depth: {'proof': 49, 'task_ledger_check': 1}`).
- `docs/reports/ctp-6-ct14-ct15/ct_stage_evidence.json` (new): superseding stage-evidence record for CT14 and CT15.
- `docs/reports/ctp-6-ct14-ct15/integration-amendments.json` (new): `quirin-amendments/2` ledger and `STATUS.md` edits.
- `docs/reports/INDEX.md`, `docs/reports/README.md`: regenerated via `scripts/build_docs_index.py`.

---

## 5. Open boundaries, findings, and conflict surface

- **Open boundaries:**
  - **CT24** remains withdrawn / `unassessed` (constraint 25; out of scope).
  - **`CT15-PROOF-REFERENCE-TRANSITION-UNMODELED`** (registered): `TaskEvent`
    and `TaskExecutionScript` in `qcore-core` still model only returning runs;
    CT15's proof leg binds the non-reclamation invariant over the lowered
    `TaskModule` CFG and emitted C `qcore_task_collect` ordering, while native
    `join_failure.h` execution remains observation-only (constraint 28).
  - Native execution refinement for CT14 (`completion_before_join.h`) and
    Rust-to-Lean transcription correspondence remain premises (constraint 28).
- **Findings:** None contradicting production behavior.
- **Files likely to conflict with parallel card (`CG20-LEAN`):**
  - `proof/QCore.lean`, `proof/AuditAll.lean` (generated — resolve by rerunning `python3 scripts/gen_lean_roots.py`).
  - `docs/reports/INDEX.md`, `docs/reports/README.md` (generated — resolve by rerunning `python3 scripts/build_docs_index.py`).

---

## 6. Gate evidence (measured at tip `66fb18f87`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 9bda386d5 --out <worktree>/private/gate-1` | **1** (see `python` note below) | `mode: scoped`, 10 of 11 steps exited 0; `python` exited 1 solely on uncommitted `measured_tip: "PENDING"` in `integration-amendments.json` (fixed immediately after) | `private/gate-1/gate.json` |
| ↳ `submodules` | 0 | `submodules: 1`, clean | `private/gate-1/submodules.log` |
| ↳ `fmt` | 0 | clean | `private/gate-1/fmt.log` |
| ↳ `clippy-qcore-audit` | 0 | clean | `private/gate-1/clippy-qcore-audit.log` |
| ↳ `clippy-qcore-compiler` | 0 | clean (10 test targets) | `private/gate-1/clippy-qcore-compiler.log` |
| ↳ `clippy-qcorec` | 0 | clean | `private/gate-1/clippy-qcorec.log` |
| ↳ `clippy-quirin-audit-plugin-measure` | 0 | clean (7 test targets) | `private/gate-1/clippy-quirin-audit-plugin-measure.log` |
| ↳ `lean` (`gate_slot.py lean -- check_lean_audits.py`) | **0** | **629 Lean audits** (627 base + 2 new) | `private/gate-1/lean.log`, `private/gate-1/slots/lean.json` |
| ↳ `rust-suite` (`run_test_binaries.py`, 19 scoped targets) | **0** | **19 units, 19 summaries; 122 passed; 0 failed; 2 ignored** | `private/gate-1/rust-suite/summary.json` |
| ↳ `python` (`unittest discover -s scripts/tests`) | 1 | **914 tests**, 913 passed, 1 error (`test_apply_amendments`: `measured_tip 'PENDING'` before tip SHA was filled in) | `private/gate-1/python.log` |
| `python3 -m unittest scripts/tests/test_apply_amendments.py` (after setting `measured_tip: "66fb18f87"`) | **0** | **37 tests**, OK | stdout |
| `python3 scripts/apply_amendments.py docs/reports/ctp-6-ct14-ct15/integration-amendments.json --check` | **0** | valid (`retire` CT14/CT15, `register` `CT15-PROOF-REFERENCE-TRANSITION-UNMODELED`, 2 `status_edits`) | stdout |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct14_proof_leg --test ct15_proof_leg --test proof_leg_digests --test ct12_ct14_proof_reach --test ct_corpus -- -D warnings` | **0** | clean | `private/gate-slot/20261212T000921Z-3039421-build.json` |
| `python3 scripts/check_report_hygiene.py` | **0** | Report hygiene checks passed | stdout |
| `python3 scripts/build_docs_index.py --check` | **0** | index matches | stdout |
