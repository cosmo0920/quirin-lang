# CTP-7 — CT15 join-failure transition in the reference executor and F02

Card `CTP-7`, branch `card/ctp-7-join-failure-transition`, base `7c20cbb64`,
measured tip `c2035260c`.

## Increment paragraph

Card **CTP-7** discharges `CT15-PROOF-REFERENCE-TRANSITION-UNMODELED` by
conservatively extending the reference executor (`crates/qcore-core/src/task_execution/reference.rs`,
`crates/qcore-core/src/scoped_tasks.rs`) and F02 trace relation
(`crates/qcore-core/src/task_trace_relation.rs`) with a non-returning backend
join-failure transition. `TaskExecutionScript` gains `join_outcomes: Vec<bool>`
(missing decisions select success; unused supplied decisions reject; default
scripts behave identically), `TaskEvent` gains `JoinFailed { task }` (rendered
`QCORE_TASK_JOIN_FAILED <task>`), and `TaskOutcome` gains fail-closed
`JoinAborted { child }` (never unpackable as a normal or catchable outcome). On
a failing join, `execute_task_module` aborts immediately with no quiescence, no
environment reclamation or buffer drop, no result published, and no further
parent steps. `QCore.TaskTraceJoinFailure` (`AuditTaskTraceJoinFailure.lean`,
21 audited theorems) conservatively extends `QCore.TaskTraceFailures` with
`ObservedEvent::JoinFailed` (`12 mod 16`, preserving every pre-existing digest
and D1 verdict digest `6242011289262393457`) and R10 (`JoinFailureNotTerminal`,
code `21`), proved non-vacuous in both directions; `CT07-PROOF-LEG-F02-PREMISE-PIN`
stays green because leases remain outside F02. `QCore.Ct15JoinFailure`
(`AuditCt15JoinFailure.lean`, 14 new audited theorems alongside all 19 existing
theorems untouched) connects `EnvState` directly to CT15's 2-event F02 trace
(`8876998356960765300`), proving agreement on both failure and control arms.
After verifying side-by-side parity (hard invariant 3), `compiler/tests/ct15_proof_leg.rs`
deletes its test-local state-machine mirror and replays CT15's own fixture
through `execute_task_module`, keeping the CFG (`9017819030837437776`) and
emitted-C `qcore_task_collect` checks plus successful-join, post-failure
reclamation, and unused-decision controls. Native `join_failure.h` execution
remains observation-only (constraint 28).

---

## 1. Side-by-side parity check (hard invariant 3)

Before deleting the test-local state-machine mirror (`JoinOutcome`, `EnvState`,
`step`, `replay`, `preserves_join_failure_invariant`) from
`compiler/tests/ct15_proof_leg.rs`, both paths were executed side by side on
`CT15/case.qr` (`cargo test -p qcore-compiler --test ct15_proof_leg --test proof_leg_digests --test ct07_proof_leg`,
exit `0`, receipt `private/gate-slot/20261212T020224Z-3312281-build.json`):

| Property | CTP-6 test-local mirror (`replay`) | CTP-7 real executor (`execute_task_module`) + F02 |
|---|---|---|
| Join-failure arm trigger | `replay(JoinOutcome::Failed, .., &[Spawn(1,0), Join(1)])` | `execute_task_module(checked, &TaskExecutionScript { join_outcomes: vec![false], .. })` |
| Terminal outcome | `aborted = true` | `root_outcome = TaskOutcome::JoinAborted { child: 1 }` |
| Quiescence | `quiescent = false` | `tasks[1].joined == false`, no `TaskEvent::Join` |
| Environment / buffer reclamation | `env_reclaimed = false`; post-join `ReclaimEnv` refused (`None`) | No `BufferDropped`/`BufferReturned`/`BufferLeaseReturned`; post-failure `Dropped` refused by F02 (`JoinFailureNotTerminal`, code `21`) |
| Result publication / further steps | `result_published = false`; post-join `Ret`/`PublishResult` refused (`None`) | No `TaskEvent::Result` for child or root; post-failure `Completed` refused by F02 (`JoinFailureNotTerminal`, code `21`) |
| Observable events & digest | CFG steps `[Spawn(1,0), Join(1), Ret(0)]` (`9017819030837437776`) | CFG steps (`9017819030837437776`) **and** F02 trace `[Spawned(1,0), JoinFailed(1)]` (`8876998356960765300`), 1 admitted linearization |
| Successful-join control | `replay(JoinOutcome::Succeeded, ..)` → `quiescent = env_reclaimed = result_published = true` | `execute_task_module` (`default` and `join_outcomes: [true]`) → `TaskOutcome::I32(42)`, `tasks[1].joined == true`, 4-event control trace refused by `discharges_ct15_join_failure_trace` |

Once parity passed, the test-local mirror was removed from
`compiler/tests/ct15_proof_leg.rs`.

---

## 2. Production changes and conservativity

Additive, conservative changes under `crates/qcore-core/src/`:

- `crates/qcore-core/src/scoped_tasks.rs`: added `TaskOutcome::JoinAborted { child: TaskId }`
  with `owned_identities()` returning `vec![]`. It can never be unpacked as a
  normal scalar, buffer, record, or catchable error.
- `crates/qcore-core/src/task_execution/reference.rs`:
  - `TaskExecutionScript.join_outcomes: Vec<bool>` (missing → `true`, unused → `Err`).
  - `TaskEvent::JoinFailed { task: u64 }`, rendered `QCORE_TASK_JOIN_FAILED <task>\n`.
  - On `join_outcomes[join_decision] == false` in `TaskInstructionKind::Join`,
    emits `TaskEvent::JoinFailed { task: child }` and returns immediately via
    internal `ExecutionExit::JoinFailed { child }` without calling `ledger.join`,
    without flushing child buffer events or child `Result`, without returning
    loans/leases, without marking `joined = true`, without pushing a root
    `TaskEvent::Result`, and without requiring live buffers/unjoined child
    events to be reclaimed at abort.
  - `TryOutcome` and `ScalarValue::of_outcome` refuse `TaskOutcome::JoinAborted`.
- `crates/qcore-core/src/task_trace_relation.rs`:
  - `ObservedEvent::JoinFailed { child: TaskId }`, parsed from
    `QCORE_TASK_JOIN_FAILED <child>`, encoded from `TaskEvent::JoinFailed`,
    with `actor() = Some(ROOT_TASK)`, `buffer() = None`, `subject() = Some(child)`.
  - `TaskOutcome::JoinAborted` refused by `outcome()` (`UnsupportedOutcome`).
  - `TraceRelationViolation::JoinFailureNotTerminal` (code `21`): when
    `JoinFailed` is present, it must be unique and final (`len == 1`, index
    `events.len() - 1`), with no root `Completed` and neither `Joined` nor
    `Completed` for the failed child. On `JoinFailed`-free traces, every check
    R1–R9 is byte-for-byte identical.

**`CT07-PROOF-LEG-F02-PREMISE-PIN`:** Write-lease events (`BufferLeased`,
`BufferLeaseReturned`, `BufferByteWritten`, `BufferByteRead`) remain refused by
`reference_trace`. `compiler/tests/ct07_proof_leg.rs` passes 5/5 untouched.
**Zero pre-existing digests moved:** `JoinFailed` occupies residue `12 mod 16`
in `encodeEvent`; all 49 cases in `compiler/tests/proof_leg_digests.rs` pass
with zero re-pinning.

---

## 3. Lean modules and audited theorems

### 3.1 `QCore.TaskTraceJoinFailure` (`proof/AuditTaskTraceJoinFailure.lean`, 21 audited theorems)

- **Conservativity (6 theorems):**
  `declare_agrees_on_embedded`, `relate_agrees_on_embedded`,
  `mixTrace_agrees_on_the_embedded_alphabet`,
  `the_pinned_domain_one_verdicts_are_carried` (`6242011289262393457`),
  `join_failure_free_traces_are_embedded`,
  `join_failure_free_traces_relate_exactly_as_before`.
- **Non-vacuity in both directions (9 theorems):**
  - Admitting: `a_join_failure_run_is_admitted` (`= 0`),
    `a_join_failure_with_unreclaimed_buffer_is_admitted` (`= 0`).
  - Refusing: `a_root_result_after_join_failure_is_refused` (`= 21`),
    `a_reclamation_after_join_failure_is_refused` (`= 21`),
    `a_root_result_before_join_failure_is_refused` (`= 21`),
    `a_child_completion_before_join_failure_is_refused` (`= 21`),
    `a_join_failure_for_unknown_child_is_refused` (`= 13`),
    `a_join_failure_after_successful_join_is_refused` (`= 18`),
    `reordering_join_failure_before_spawn_is_refused` (`= 4`).
- **Closure toolkit (6 theorems):**
  `unattributable_always_false`, `admitted_traces_have_distinct_occurrences`,
  `admitted_traces_have_same_length`, `admitted_traces_subset`,
  `admitted_traces_preserve_projection`, `single_actor_admitted_rendering_eq`.

### 3.2 `QCore.Ct15JoinFailure` (`proof/AuditCt15JoinFailure.lean`, 33 audited theorems = 19 existing + 14 new)

All 19 CTP-6 theorems are preserved untouched. Added 14 theorems connecting
`EnvState` (`stepEvent`, `replayTrace`) to `QCore.TaskTraceJoinFailure`:

- `ct15_reference_run_is_an_admitted_causal_order`,
  `ct15_control_run_is_an_admitted_causal_order`,
  `ct15_reference_trace_digest_pin` (`8876998356960765300`),
  `ct15_reference_run_discharges_join_failure_trace`
- `stepEvent_preserves_join_failure_invariant`,
  `replayTrace_preserves_join_failure_invariant`
- `ct15_reference_trace_agrees_with_state_machine`,
  `ct15_control_trace_agrees_with_state_machine`
- `an_admitted_ct15_rendering_is_the_reference_run`,
  `every_admitted_ct15_rendering_discharges_and_agrees`
- Refusal controls: `ct15_control_trace_is_refused_as_join_failure`,
  `ct15_reclamation_after_join_failure_trace_is_refused`,
  `ct15_post_join_return_trace_is_refused`,
  `ct15_reclamation_after_join_failure_refused_by_state_machine`.

---

## 4. What changed, file by file

- **Production (`crates/qcore-core/src/`):**
  - `crates/qcore-core/src/scoped_tasks.rs`: `TaskOutcome::JoinAborted`.
  - `crates/qcore-core/src/task_execution/reference.rs`: `TaskExecutionScript.join_outcomes`, `TaskEvent::JoinFailed`, `ExecutionExit::JoinFailed`, fail-closed abort transition & rendering.
  - `crates/qcore-core/src/task_trace_relation.rs`: `ObservedEvent::JoinFailed`, `TraceRelationViolation::JoinFailureNotTerminal`, R10 check & edges.
- **Unit & integration tests:**
  - `crates/qcore-core/src/task_execution/tests.rs`: added `join_failure_aborts_without_quiescence_reclamation_or_result` + updated 3 `TaskExecutionScript` literals.
  - `crates/qcore-core/tests/task_trace_relation.rs`: added `join_failure_abort_is_terminal_and_refuses_reclamation_or_publication` + `encode_event` arm.
  - `compiler/tests/ct15_proof_leg.rs`: replaced test-local mirror with real `execute_task_module` + F02 binding + controls; kept CFG and emitted-C checks.
  - 5 files under `crates/qcore-frontend/tests/` and 20 files under `compiler/tests/`: mechanical `join_outcomes: vec![]` on existing `TaskExecutionScript` struct literals; 11 proof-leg files under `compiler/tests/`: mechanical `ObservedEvent::JoinFailed { child } => 12 + 16 * child` arm in `encode_event`.
- **Lean (`proof/`):**
  - `proof/QCore/TaskTraceJoinFailure.lean` (new), `proof/AuditTaskTraceJoinFailure.lean` (new).
  - `proof/QCore/Ct15JoinFailure.lean`, `proof/AuditCt15JoinFailure.lean`.
  - `proof/QCore.lean`, `proof/AuditAll.lean` (regenerated via `scripts/gen_lean_roots.py`).
- **Records:**
  - `docs/reevaluation/ct_manifest.json`: updated CT15 `semantic_profile` only.
  - `docs/reports/ctp-7-join-failure-transition/README.md` (new), `docs/reports/ctp-7-join-failure-transition/integration-amendments.json` (new).
  - `docs/reports/INDEX.md`, `docs/reports/README.md` (regenerated via `scripts/build_docs_index.py`).

---

## 5. Open boundaries, findings, and conflict surface

- **Discharged:** `CT15-PROOF-REFERENCE-TRANSITION-UNMODELED` is fully discharged and retired in `integration-amendments.json`, and CT15's partial-row qualifier is dropped from `docs/STATUS.md` via `status_edits`.
- **Permanent premises (constraint 28):** Native `join_failure.h` execution remains observation-only, and Rust-to-Lean transcription correspondence remains maintained by review.
- **Findings:**
  1. `compiler/tests/proof_leg_digests.rs::lean_by_case` asserts that all `theorem ct<N>...digest` symbols for a single case decide the same numeral. Because `ct15_join_failure_digest` (`9017819030837437776`) pins CT15's lowered CFG steps and must remain untouched, the new F02 reference-run trace digest theorem is named `ct15_reference_trace_digest_pin` (`8876998356960765300`), keeping both digests kernel-proved and audited without conflict.
  2. `docs/reevaluation/ct_manifest.json` `stages.proof.observations` is a schema-checked integer (`1`, verified by `ct_stage_summary.py` and `ct_corpus.rs`); prose describing CT15's updated coverage therefore lives in CT15's `semantic_profile`.
- **Files likely to conflict:**
  - `proof/QCore.lean`, `proof/AuditAll.lean` (generated — rerun `python3 scripts/gen_lean_roots.py`).
  - `docs/reports/INDEX.md`, `docs/reports/README.md` (generated — rerun `python3 scripts/build_docs_index.py`).
  - `crates/qcore-core/src/task_execution/reference.rs`, `crates/qcore-core/src/task_trace_relation.rs`, `docs/reevaluation/ct_manifest.json` (CT15 only).

---

## 6. Gate evidence (measured at tip `c2035260c`)

| Step / Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 7c20cbb64 --out <worktree>/private/gate-1` | **0** | 8 steps passed (`mode: full` auto-selected because `qcore-core` changed; no `--full`/`--landing` passed) | `private/gate-1/gate.json` |
| ↳ `submodules` | 0 | `submodules: 1`, clean | `private/gate-1/submodules.log` |
| ↳ `fmt` | 0 | clean (12.7s) | `private/gate-1/fmt.log` |
| ↳ `clippy` (Linux `--all-targets -- -D warnings`) | 0 | clean (53.5s) | `private/gate-1/clippy.log` |
| ↳ `lean` (`gate_slot.py lean -- check_lean_audits.py`) | **0** | **631 Lean audits** (630 base + 1 new `AuditTaskTraceJoinFailure.lean`, 97.1s) | `private/gate-1/lean.log`, `private/gate-1/slots/lean.json` |
| ↳ `python` (`unittest discover -s scripts/tests`) | **0** | **915 tests, 0 skipped, ok: true** (154.3s) | `private/gate-1/python.log` |
| ↳ `rust-suite` (`run_test_binaries.py`) | **0** | **758 units, 804 summaries; 11,010 passed; 0 failed; 25 ignored** (960.6s) | `private/gate-1/rust-suite/summary.json` |
| ↳ `probe-reevaluation_probe` | 0 | exit 0 (0.2s) | `private/gate-1/probe-reevaluation_probe.log` |
| ↳ `probe-reevaluation_followup` | 0 | exit 0 (0.5s) | `private/gate-1/probe-reevaluation_followup.log` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-core -p qcore-compiler --all-targets -- -D warnings` | **0** | clean (35.1s) | `private/gate-slot/20261212T020425Z-3315863-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-core --test task_trace_relation` | **0** | 26 passed; 0 failed | `private/gate-slot/20261212T015816Z-3307123-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-core --lib task_execution` | **0** | 18 passed; 0 failed | `private/gate-slot/20261212T020048Z-3311622-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-compiler --test ct15_proof_leg --test proof_leg_digests --test ct07_proof_leg` (side-by-side parity) | **0** | 5 + 1 + 3 passed; 0 failed | `private/gate-slot/20261212T020224Z-3312281-build.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo test -p qcore-compiler --test ct15_proof_leg --test proof_leg_digests` (post-mirror deletion) | **0** | 1 + 3 passed; 0 failed | `private/gate-slot/20261212T020356Z-3315670-build.json` |
| `python3 scripts/apply_amendments.py docs/reports/ctp-7-join-failure-transition/integration-amendments.json --check` | **0** | valid (`retire` `CT15-PROOF-REFERENCE-TRANSITION-UNMODELED`, 1 `status_edits`) | stdout |
| `python3 scripts/check_report_hygiene.py` | **0** | Report hygiene checks passed | stdout |
| `python3 scripts/build_docs_index.py --check` | **0** | index matches | stdout |
