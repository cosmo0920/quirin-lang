# PR-TASK — Partial CT proof rows on the task route (CT16, CT44, CT47)

Card `PR-TASK`, branch `card/pr-task`, base `6eb6191b3`, measured tip `600aea9f9`.

## Increment paragraph

Card **PR-TASK** probes and advances the three partial `task`-route CT proof
rows (**CT16**, **CT44**, **CT47**) with zero changes under `crates/*/src` or
`compiler/src`, zero verdict moves, and zero existing digest, trace, or
expected-outcome changes. Added `proof/QCore/Ct16AllScenarios.lean`
(`proof/AuditCt16AllScenarios.lean`, 17 audited theorems) and
`proof/QCore/Ct44Ct47Boundaries.lean` (`proof/AuditCt44Ct47Boundaries.lean`,
11 audited theorems), regenerated `proof/QCore.lean` and `proof/AuditAll.lean`,
and extended `compiler/tests/ct16_proof_leg.rs` and
`compiler/tests/ct_task_refusal_proof_legs.rs`. For **CT16**, all four executed
scenarios on `CT16/case.qr` (`worker_typed_error`,
`worker_first_allocation_failure`, `worker_second_allocation_failure`, and
`creation_failure`) are now Lean-proved and artifact-bound with closure over
every F02-admitted rendering; loans across the worker error path remain outside
CT16's profile because CT16's `scenario` text does not name loans and adding a
parent-allocated loan to `CT16/case.qr` would break `CT16/worker_allocation.h`,
`CT16/expected.json`, and `CT16_LEAN_TRACE_DIGEST`
(`CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE` amended). For
**CT44**, the second disjunct (`move_before_join.qr`) and lexical frame exit
(`frame_exit_before_join.qr`) are now Lean-proved and bound beside `case.qr`,
and `QCore.Ct44Ct47Boundaries` proves over `QCore.Transferability` that no
`duplicated` (scalar) kind is shareable and only `ownedBuffer` (heap) and
`protectedResource` (mutex route) carry sharing protocols; `"stack"` capture
remains a measured permanent language boundary requiring stack-allocated
borrowable locals (`CTP2-CT44-STACK-CAPTURE-BOUNDARY` amended). For **CT47**,
`QCore.Ct44Ct47Boundaries` proves that `DeclaredTag.pointer` maps to
`Kind.unmodeled`, is refused for every mode and parameter kind, that no kind is
both `duplicated` and resource-bearing, and instantiates
`aWriteCaptureIsRefusedByName` on `own<Buffer>` (exercised in
`ct_task_refusal_proof_legs.rs`); `"raw pointer"` remains a measured permanent
language boundary requiring a first-class raw pointer value type
(`CTP2-CT47-RAW-POINTER-BOUNDARY` amended).

---

## 1. Per-target probe and outcome table

| Case | Manifest `scenario` & `expected` (verbatim) | What the prior leg proved | Missing part | What it needs | PR-TASK outcome |
|---|---|---|---|---|---|
| **CT16** | `scenario`: *"Worker typed error after partial local acquisition"* / `expected`: *"Clean locals, return loans, carry declared payload"* | `QCore.Ct16WorkerErrorCleanup` proved only 1 of 4 scenarios on `CT16/case.qr`: `worker_second_allocation_failure` (`{1: [true, false]}` → `AllocError`, digest `438119212658426400`). | (a) The other 3 executed scenarios of `CT16/case.qr` (`worker_typed_error` raising `WorkerError::Failed`, `worker_first_allocation_failure`, `creation_failure`); (b) loans across the worker error path; (c) owned error payloads (proved separately on CT17). | (a) Lean theorems + Rust bindings on `CT16/case.qr`; (b) a deliberate fixture/header/`expected.json`/digest revision (cannot be done without changing `CT16/worker_allocation.h`, `CT16/expected.json`, and `CT16_LEAN_TRACE_DIGEST`). | **Partial progress implemented** (all **4/4** scenarios of `CT16/case.qr` now Lean-proved & bound in `QCore.Ct16AllScenarios`); row stays **partial**; `CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE` amended. |
| **CT44** | `scenario`: *"Stack capture expires or environment moves before join"* / `expected`: *"Reject"* | `QCore.CtTaskRefusals.ct44_drop_before_join_is_refused` proved only the first disjunct (`CT44/case.qr`: `drop buffer;` before join → `Q600 LoanOutstanding`, digest `9020470589489090381`). | (a) Second disjunct (`CT44/move_before_join.qr`: `move buffer` while share is out) and lexical frame exit (`CT44/frame_exit_before_join.qr`: `ScopeBusy` cleanup preempted); (b) `"stack"` capture (a non-heap frame local captured by reference/borrow). | (a) Lean theorems + Rust bindings on CT44's existing controls; (b) **new language feature** — QCore has no stack-allocated borrowable local at task boundaries (scalars and records only `copy`/`move`; only heap `own<Buffer>` supports `read ... share` / `lend`). | **Partial progress implemented** (second disjunct, frame exit, and exhaustive `Transferability` boundary proved in `QCore.Ct44Ct47Boundaries`); row stays **partial**; `CTP2-CT44-STACK-CAPTURE-BOUNDARY` amended as a measured permanent language boundary. |
| **CT47** | `scenario`: *"Raw pointer is Copy but no transfer/share contract exists"* / `expected`: *"Reject automatic cross-thread acceptance"* | `QCore.CtTaskRefusals.ct47_copy_capture_is_refused_for_its_mode` proved `copy` refusal of `own<Buffer>` at spawn (`Q600`, digest `223256952846867414`) and admission of all three named contracts (`move`, `read ... share`, `lend`). | (a) Formal proof of the `DeclaredTag.pointer` boundary and non-existence of any `duplicated` resource-bearing kind, plus exercising the `write` capture arm (`CT47-WRITE-CAPTURE-UNEXERCISED`); (b) a raw/unowned pointer type crossing a spawn. | (a) Lean boundary theorems + Rust binding; (b) **new language feature** — `DeclaredTypeTag::Pointer` (`ptr`) is `Unmodeled` and refuses before capture; `FfiType::ConstRecordPointer` is FFI-only. | **Partial progress implemented** (pointer-tag unmodeledness, no duplicated resource-bearing kind, and `write` capture arm proved in `QCore.Ct44Ct47Boundaries`); row stays **partial**; `CTP2-CT47-RAW-POINTER-BOUNDARY` amended as a measured permanent language boundary. |

---

## 2. Detailed probe notes

### 2.1 CT16 (`CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`)

- **Manifest wording:** `scenario` is `"Worker typed error after partial local acquisition"` (does **not** name loans); `expected` is `"Clean locals, return loans, carry declared payload"` (names `"return loans"` and `"carry declared payload"`).
- **Why `CT16/case.qr` is not widened in place:** Creating a `borrow<Buffer>` read loan in `main` requires `main` (task 0) to allocate an `own<Buffer>` (`qcore_buffer_new`, the only source constructor; `main` takes no parameters). On `CT16/case.qr`, `CT16/worker_allocation.h` enforces `if (task != 1 || attempt < 1 || attempt > 2) abort();`, `CT16/expected.json` pins `allocation_outcomes: []` and exact `native_stderr` for all four scenarios, `docs/reports/w6-worker-allocation/README.md` is a frozen `recorded_not_gated` sanitizer archive of those exact bytes, and `CT16_LEAN_TRACE_DIGEST` (`438119212658426400`) is pinned in `proof_leg_digests.rs`. Widening `CT16/case.qr` would violate this card's invariants (*"Keep CT16's expected outcome and existing observations unchanged"* and *"No existing digest, trace, script result, expected outcome or other stage may change"*).
- **What is now closed on `CT16/case.qr`:** `QCore.Ct16AllScenarios` (`AuditCt16AllScenarios.lean`, 17 audited theorems) proves the other three executed scenarios of `CT16/case.qr` — `worker_typed_error` (`{1: [true, true]}` → 8-event trace, LIFO cleanup of both local buffers `4294967298` and `4294967297` before `WorkerError::Failed`, join before parent propagation, closure over all F02-admitted renderings, 3 refusal mutants), `worker_first_allocation_failure` (`{1: [false]}` → 5-event trace, zero buffers allocated/released, `AllocError` after join, closure, 1 refusal mutant), and `creation_failure` (`spawn_outcomes: [false]` → 2-event trace, no child created or joined, `SpawnError`, closure, 1 refusal mutant) — bound to `CT16/case.qr` in `compiler/tests/ct16_proof_leg.rs::ct16_artifact_remaining_three_scenarios_are_lean_proved`.

### 2.2 CT44 (`CTP2-CT44-STACK-CAPTURE-BOUNDARY`)

- **Language probe:** Checked `crates/qcore-frontend/src/frontend_tasks.rs` (`SourceCaptureMode` and closure lifting), `crates/qcore-frontend/src/source_tasks.rs` (`closure_parameter` and capture enumeration), `crates/qcore-frontend/src/source_tasks/records.rs` (`admits_aggregate_capture`), `crates/qcore-core/src/transfer.rs`, and `proof/QCore/Transferability.lean`:
  - Scalar locals (`i32`, `bool`, `i8`..`usize`) are `TransferClass::Duplicated` and cross only by value (`copy`); `read ... share` and `lend` are refused.
  - Record locals (`type R { ... }`) cross only by `copy` (scalar records) or `move` (records owning a `Buffer`); no borrow/share/lend of a record local exists.
  - Closures (`spawn s |captures| -> T { ... }`) desugar to hidden named workers and go through the exact same `Transferability` judgment.
  - Only heap-allocated `own<Buffer>` (`qcore_buffer_new`) supports `read PLACE share S` and `lend PLACE LOW..HIGH` on the task route.
  - Therefore, `"stack"` capture has **no referent** in QCore; closing it requires a language feature (stack-allocated borrowable locals at task boundaries).
- **What is now closed on CT44:** `QCore.Ct44Ct47Boundaries` (`AuditCt44Ct47Boundaries.lean`) proves:
  - CT44's second disjunct (`CT44/move_before_join.qr`): `outstanding_share_refuses_exclusive_move`, `ct44_move_before_join_is_refused`, `ct44_move_after_join_is_admitted`;
  - CT44's lexical frame exit (`CT44/frame_exit_before_join.qr`): `ct44_frame_exit_with_lent_buffer_is_cleanup_preempted`, `ct44_frame_exit_after_join_is_admitted`;
  - The measured stack-capture boundary in Lean: `no_duplicated_kind_is_shareable`, `only_owned_buffer_and_protected_resource_are_shareable`.
  - All bound in `compiler/tests/ct_task_refusal_proof_legs.rs::ct44_second_disjunct_frame_exit_and_stack_boundary_are_lean_proved`.

### 2.3 CT47 (`CTP2-CT47-RAW-POINTER-BOUNDARY` and `CT47-WRITE-CAPTURE-UNEXERCISED`)

- **Language probe:** Checked `crates/qcore-frontend/src/frontend.rs` (`SourceTypeKind::Pointer`), `crates/qcore-frontend/src/source_ffi.rs` (`FfiType::ConstRecordPointer`), `crates/qcore-core/src/transfer.rs` (`DeclaredTypeTag::Pointer => TransferKind::Unmodeled`), and `proof/QCore/Transferability.lean`:
  - `ptr` parses to `SourceTypeKind::Pointer`, maps to `DeclaredTypeTag::Pointer` → `TransferKind::Unmodeled` → `TransferClass::Never(UnmodeledType)`, and refuses before any capture is considered.
  - `FfiType::ConstRecordPointer` exists only in `extern fn` signatures (`source.ffi.v1`), never as a task-route local or capture.
  - No `Kind` is both `Duplicated` and resource-bearing.
  - Closing `CTP2-CT47-RAW-POINTER-BOUNDARY` requires a language feature: a first-class raw pointer value type in QCore's type system classified in `TransferKind` as duplicable without an automatic transfer/share contract.
- **`CT47-WRITE-CAPTURE-UNEXERCISED`:** `write` capture on `own<Buffer>` is proved in `QCore.Ct44Ct47Boundaries.ct47_write_capture_of_owned_buffer_is_refused_by_name` and driven through `compile_files` in `ct_task_refusal_proof_legs.rs::ct47_raw_pointer_boundary_and_write_capture_arm_are_lean_proved` (`Q600`, `WriteCaptureUnimplemented`). Because `CT47/expected.json` is not edited in this card (no expected-outcome changes), `CT47-WRITE-CAPTURE-UNEXERCISED` stays registered for the corpus-fixture or grammar-withdrawal decision.

---

## 3. What changed, file by file

- **No changes under `crates/*/src` or `compiler/src`.**
- **No changes to `docs/reevaluation/ct_manifest.json`, `docs/STATUS.md`, `compiler/tests/proof_leg_digests.rs`, `compiler/tests/ct_corpus.rs`, `scripts/ct_stage_summary.py`, or any `CT*/case.qr` / `CT*/expected.json`.**
- `proof/QCore/Ct16AllScenarios.lean` (new): 17 audited theorems covering the remaining 3 executed scenarios of `CT16/case.qr`.
- `proof/AuditCt16AllScenarios.lean` (new): `#print axioms` audit for `QCore.Ct16AllScenarios`.
- `proof/QCore/Ct44Ct47Boundaries.lean` (new): 11 audited theorems covering CT44's second disjunct (`move_before_join`), frame-exit refusal (`frame_exit_before_join`), CT44's stack-capture boundary, CT47's raw-pointer boundary, and CT47's `write` capture arm.
- `proof/AuditCt44Ct47Boundaries.lean` (new): `#print axioms` audit for `QCore.Ct44Ct47Boundaries`.
- `proof/QCore.lean`, `proof/AuditAll.lean`: regenerated via `python3 scripts/gen_lean_roots.py`.
- `compiler/tests/ct16_proof_leg.rs`: added `ct16_artifact_remaining_three_scenarios_are_lean_proved` binding `QCore.Ct16AllScenarios` to `CT16/case.qr`.
- `compiler/tests/ct_task_refusal_proof_legs.rs`: added `ct44_second_disjunct_frame_exit_and_stack_boundary_are_lean_proved` and `ct47_raw_pointer_boundary_and_write_capture_arm_are_lean_proved` binding `QCore.Ct44Ct47Boundaries`.
- `docs/reports/pr-task-partial-rows/README.md` (new): this report.
- `docs/reports/pr-task-partial-rows/integration-amendments.json` (new): `quirin-amendments/2` amendments for `CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`, `CTP2-CT44-STACK-CAPTURE-BOUNDARY`, `CTP2-CT47-RAW-POINTER-BOUNDARY`, and `status_edits` for `docs/STATUS.md`.
- `docs/reports/INDEX.md`, `docs/reports/README.md`: regenerated via `python3 scripts/build_docs_index.py`.

---

## 4. Findings and files likely to conflict

- **Findings:**
  1. No Lean-model vs. pipeline disagreement found on CT16, CT44, or CT47.
  2. CT16's `scenario` text (*"Worker typed error after partial local acquisition"*) does not name loans, while its `expected` text (*"Clean locals, return loans, carry declared payload"*) names both `"return loans"` and `"carry declared payload"`. Widening `CT16/case.qr` to lend a parent buffer across the worker error path cannot be done without changing `CT16/worker_allocation.h`, `CT16/expected.json`, and `CT16_LEAN_TRACE_DIGEST`.
  3. Both `"stack"` capture (CT44) and `"raw pointer"` (CT47) are measured permanent language boundaries on the current QCore grammar and `Transferability` vocabulary; neither has a fixture-reachable construct at task boundaries.
- **Files likely to conflict with parallel cards (`PR-NATIVE`, `PR-BOUNDARY`):**
  - `proof/QCore.lean` and `proof/AuditAll.lean` (generated — resolve by rerunning `python3 scripts/gen_lean_roots.py`).
  - `docs/reports/INDEX.md` and `docs/reports/README.md` (generated — resolve by rerunning `python3 scripts/build_docs_index.py`).
  - `docs/STATUS.md` (via `status_edits` in `integration-amendments.json` — changes only CT16, CT44, CT47 wording on the `CT case-bound proof` row so the integrator can rebase all three cards onto one row).

---

## 5. Gate evidence (measured at tip `600aea9f9`)

| Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 6eb6191b3 --out <worktree>/private/gate` | **0** | `mode: scoped`, **7/7 steps passed** (no `--full`/`--landing` passed) | `private/gate/gate.json` |
| ↳ `submodules` | 0 | `submodules: 1`, clean | `private/gate/submodules.log` |
| ↳ `fmt` | 0 | clean | `private/gate/fmt.log`, `private/gate/slots/fmt.json` |
| ↳ `clippy-qcore-audit` | 0 | clean (`rule_switch_entry_points`) | `private/gate/clippy-qcore-audit.log`, `private/gate/slots/clippy-qcore-audit.json` |
| ↳ `clippy-qcore-compiler` | 0 | clean (5 test targets) | `private/gate/clippy-qcore-compiler.log`, `private/gate/slots/clippy-qcore-compiler.json` |
| ↳ `lean` (`gate_slot.py lean -- check_lean_audits.py`) | **0** | **634 Lean audits** (632 base + 2 new; 28 new theorems) | `private/gate/lean.log`, `private/gate/slots/lean.json` |
| ↳ `python` (`unittest discover -s scripts/tests`) | **0** | **918 tests**, 0 skipped, OK | `private/gate/python.log` |
| ↳ `rust-suite` (`run_test_binaries.py`, 6 scoped targets) | **0** | **6 units, 6 summaries; 30 passed; 0 failed; 0 ignored** | `private/gate/rust-suite/summary.json`, `private/gate/slots/rust-suite.json` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct16_proof_leg --test ct_task_refusal_proof_legs -- -D warnings` | **0** | clean (0 warnings) | `private/gate-slot/20261212T072234Z-1078613-build.json` |
| `python3 scripts/apply_amendments.py docs/reports/pr-task-partial-rows/integration-amendments.json --check` | **0** | valid `quirin-amendments/2` (3 `amend` entries, 1 `status_edits` entry) | stdout |
| `python3 scripts/check_report_hygiene.py` | **0** | Report hygiene checks passed | stdout |
| `python3 scripts/build_docs_index.py --check` | **0** | index matches | stdout |
