# `CTP-2` — task-route refusal and CT49 partial-order proof legs (route b)

**Increment paragraph.** **`CTP-2` (2026-12-11).** Bound all eight assigned `task`-route cases — seven `Reject` cases (`CT02`, `CT04`, `CT05`, `CT18`, `CT19`, `CT44`, `CT47`) and the partial-order case (`CT49`, `qcore.obs-reordering.v1`) — on route (b) without editing the F02 trace alphabet (`CTP-1` owns F02). Added `proof/QCore/CtTaskRefusals.lean` (`proof/AuditCtTaskRefusals.lean`, 22 audited theorems over `QCore.ScopedTasks`, `QCore.ReadShare`, `QCore.ErrorPayload`, `QCore.TaskExecution`, and `QCore.Transferability`) and `proof/QCore/Ct49PartialOrder.lean` (`proof/AuditCt49PartialOrder.lean`, 11 audited theorems over `QCore.ObsReordering`), regenerated `proof/QCore.lean`, and added artifact-bound Rust proof legs in `compiler/tests/ct_task_refusal_proof_legs.rs` and `compiler/tests/ct49_proof_leg.rs` with every digest pin cross-checked by `compiler/tests/proof_leg_digests.rs` (13 Lean digest theorems, 14 Rust constants). Flipped the `proof` stage to `executed` for all eight cases in `docs/reevaluation/ct_manifest.json` (5 → 13 of 50 on this branch), wired `PROOF_GATED_CASES` and `RUNNER_REGISTRY` in `compiler/tests/ct_corpus.rs`, and published `docs/reports/ctp-2-task-refusals/ct_stage_evidence.json` superseding prior records without editing frozen archives (constraint 21). Zero verdict movements, zero changes under `crates/*/src` or `compiler/src`. Scoped card gate passed 9/9 steps on `56c627813` (607 Lean audits, 878 Python tests, 15 Rust test units / 87 passed / 0 failed, fmt, Clippy), and Windows-target Clippy (`x86_64-pc-windows-msvc`) exited 0. [Report](docs/reports/ctp-2-task-refusals/README.md).

---

## 1. Per-case probe table

All eight cases were probed against base `97501e6b8e9617448a4aa90efcfcc305b22af769` before design.

| Case | Route | Expected | Executed stages before CTP-2 | Real pipeline outcome on `case.qr` | Existing Lean module(s) | Binding route |
|---|---|---|---|---|---|---|
| **CT02** | `task` | `Reject` | `parse`, `elaborate`, `task_lowering`, `task_ledger_check` | Lowers to `TaskModule`; `check_task_module` refuses at `Q600` `"slot 3 is not an initialized owned buffer"` | `QCore.ScopedTasks` | **(b)** Task-IR CFG move-step replay |
| **CT04** | `task` | `Reject` | `parse`, `elaborate`, `task_lowering`, `task_ledger_check` | Lowers to `TaskModule`; `check_task_module` refuses at `Q600` `LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2, 3] }` | `QCore.ReadShare` | **(b)** Task-IR CFG share-step replay |
| **CT05** | `task` | `Reject` | `parse`, `elaborate`, `task_lowering`, `task_ledger_check` | Lowers to `TaskModule`; `check_task_module` refuses at `Q600` `ShareExceedsAuthority { resource: 1, outstanding: 1024, requested: 1024 }` | `QCore.ReadShare` | **(b)** Task-IR CFG share-step replay |
| **CT18** | `task` | `Reject` | `parse`, `elaborate`, `task_lowering` | Parses and elaborates; `lower_source_tasks` refuses at `Q500` `"an error payload requires own<Buffer>"` | `QCore.ErrorPayload` | **(b)** Parsed/elaborated worker raise payload-authority extraction |
| **CT19** | `task` | `Reject` | `parse`, `elaborate`, `task_lowering`, `task_ledger_check` | Lowers to `TaskModule`; `check_task_module` refuses at `Q600` `ScopeBusy(4)` | `QCore.TaskExecution` | **(b)** Task-IR CFG scope-exit step replay on second-spawn `?` error edge |
| **CT44** | `task` | `Reject` | `parse`, `elaborate`, `task_lowering`, `task_ledger_check` | Lowers to `TaskModule`; `check_task_module` refuses at `Q600` `LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2] }` | `QCore.ReadShare` | **(b)** Task-IR CFG share-step replay |
| **CT47** | `task` | `Reject automatic cross-thread acceptance` | `parse`, `elaborate`, `task_lowering`, `task_ledger_check` | Parses and elaborates; `compile_files` refuses at `Q600` `"the transferability judgment refuses this capture"` (`copy` of `own<Buffer>`) | `QCore.Transferability` | **(b)** Parsed/elaborated spawn boundary cell extraction |
| **CT49** | `task` | `Validate partial order, not exact total trace` | `parse`, `elaborate`, `task_lowering`, `task_ledger_check`, `task_reference_execution`, `c_emission`, `native_execution`, `native_sanitized` | Compiles on `ComposedStdIoTasksV1`; `admitted_reordering(Stream::Err)` publishes `[1, 8, 1]` windows over 3 emitters (`parent`, `worker 1`, `worker 2`) | `QCore.ObsReordering` | **(b)** Declared `AdmittedReordering` stream transcription |

---

## 2. Bound proof legs (8 of 8 bound; 0 left `unassessed`)

Every leg takes **route (b)** (a new binding pattern directly to the owning Lean model, following `CT07-TWO-THREAD-PROOF-LEG`, without modifying `QCore.TaskTraceRelation` or any existing digest).

### CT02 — Parent uses buffer after successful move capture
- **Lean module & audit:** `proof/QCore/CtTaskRefusals.lean`, `proof/AuditCtTaskRefusals.lean`
- **Theorems:** `ct02_refusal_digest` (`9018323067133542641`), `ct02_use_after_move_is_refused` (via `QCore.ScopedTasks.reserved_resource_is_unavailable_to_parent`), `ct02_rollback_restores_parent_use` (via `QCore.ScopedTasks.rollback_restores_original_custody`).
- **Rust leg:** `compiler/tests/ct_task_refusal_proof_legs.rs::ct02_artifact_is_the_lean_proved_use_after_move_refusal`. Lowers `CT02/case.qr`, extracts the `Ok`-branch `[Alloc, MoveOut, UseBy]` sequence from `TaskModule`, confirms `Q600` refusal, digest match, and Lean replay refusal.
- **Controls:** CT02's own `Err`-branch rollback path replays to `Some`; `CT01/case.qr` (without the post-move read) compiles cleanly.
- **Covered part:** Full post-move custody refusal and failed-creation rollback on `ScopedOwnedTasksV1`; refused fixtures emit no C so native runtime refinement is not claimed.

### CT04 — Parent writes while child retains a read share
- **Lean module & audit:** `proof/QCore/CtTaskRefusals.lean`, `proof/AuditCtTaskRefusals.lean`
- **Theorems:** `ct04_refusal_digest` (`18325425717855086559`), `ct04_write_while_shared_is_refused` (via `QCore.ReadShare.an_outstanding_share_suspends_exclusive_authority`), `ct04_control_write_after_joins_is_admitted`.
- **Rust leg:** `compiler/tests/ct_task_refusal_proof_legs.rs::ct04_artifact_is_the_lean_proved_write_while_shared_refusal`. Extracts `[Alloc, Write, Lend(2, 512), Lend(3, 512), Write]` from `CT04/case.qr`'s `TaskModule`, confirms `Q600 LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2, 3] }`, digest match, and Lean replay refusal.
- **Controls:** `CT04/write_after_joins.qr` compiles cleanly and its extracted steps replay to `Some`.
- **Covered part:** Full write-while-shared refusal under `ScopedReadSharesV1`.

### CT05 — Two children each request FULL for the same memory
- **Lean module & audit:** `proof/QCore/CtTaskRefusals.lean`, `proof/AuditCtTaskRefusals.lean`
- **Theorems:** `ct05_refusal_digest` (`13615006610560772852`), `ct05_second_full_share_is_refused` (via `QCore.ReadShare.excess_allocation_of_authority_is_refused`), `ct05_control_remainder_fits_is_admitted`.
- **Rust leg:** `compiler/tests/ct_task_refusal_proof_legs.rs::ct05_artifact_is_the_lean_proved_excess_share_refusal`. Extracts `[Alloc, Write, Lend(2, 1024), Lend(3, 1024)]` from `CT05/case.qr`'s `TaskModule`, confirms `Q600 ShareExceedsAuthority { resource: 1, outstanding: 1024, requested: 1024 }`, digest match, and Lean replay refusal.
- **Controls:** `CT05/remainder_fits.qr` (511 + 513 = 1024) compiles cleanly and replays to `Some`.
- **Covered part:** Full read-share budget exhaustion refusal under `ScopedReadSharesV1`.

### CT18 — Worker error payload contains scoped capture borrow
- **Lean module & audit:** `proof/QCore/CtTaskRefusals.lean`, `proof/AuditCtTaskRefusals.lean`
- **Theorems:** `ct18_refusal_digest` (`2214846155721839451`), `ct18_borrowed_payload_is_refused` (via `QCore.ErrorPayload.a_foreign_payload_refuses_the_completion`), `ct18_check_refuses`, `ct18_control_owned_payload_is_admitted`.
- **Rust leg:** `compiler/tests/ct_task_refusal_proof_legs.rs::ct18_artifact_is_the_lean_proved_borrowed_error_payload_refusal`. Parses and elaborates `CT18/case.qr`, extracts the worker's `raise Recovery::Failed(payload)` argument authority (`payloadOwner = 0 ≠ child = 1`), confirms `Q500` `"an error payload requires own<Buffer>"`, digest match, and Lean completion refusal.
- **Controls:** `CT18/owned_payload.qr` (worker raises its own allocated `own<Buffer>`) compiles cleanly and extracts `payloadOwner = 1 = child`, admitted by Lean.
- **Covered part:** Single-payload borrowed-capture refusal under `ScopedErrorPayloadV1`.

### CT19 — Parent `?` bypasses a live sibling task
- **Lean module & audit:** `proof/QCore/CtTaskRefusals.lean`, `proof/AuditCtTaskRefusals.lean`
- **Theorems:** `ct19_refusal_digest` (`9017819031349439321`), `ct19_exit_with_live_sibling_is_scope_busy` (via `QCore.TaskExecution.an_unlent_frame_keeps_the_plain_refusal`), `ct19_control_joined_sibling_is_admitted`.
- **Rust leg:** `compiler/tests/ct_task_refusal_proof_legs.rs::ct19_artifact_is_the_lean_proved_scope_busy_refusal`. Extracts `[EnterScope(1), SpawnChild(1, 1), ExitScope(1)]` along the second spawn's `?` error edge from `CT19/case.qr`'s `TaskModule`, confirms `Q600 ScopeBusy`, digest match, and Lean scope-exit refusal.
- **Controls:** `CT19/joined_sibling.qr` (joins child 1 before second spawn's `?`) compiles cleanly and replays to `Some([])`.
- **Covered part:** Scope-busy early-exit refusal on the `?` edge in `ScopedCopyTasksV1`.

### CT44 — Stack capture expires or environment moves before join
- **Lean module & audit:** `proof/QCore/CtTaskRefusals.lean`, `proof/AuditCtTaskRefusals.lean`
- **Theorems:** `ct44_refusal_digest` (`9020470589489090381`), `ct44_drop_before_join_is_refused` (via `QCore.ReadShare.an_outstanding_share_suspends_exclusive_authority`), `ct44_control_drop_after_join_is_admitted`.
- **Rust leg:** `compiler/tests/ct_task_refusal_proof_legs.rs::ct44_artifact_is_the_lean_proved_drop_before_join_refusal`. Extracts `[Alloc, Lend(2, 1024), Release]` from `CT44/case.qr`'s `TaskModule`, confirms `Q600 LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2] }`, digest match, and Lean release refusal.
- **Controls:** `CT44/drop_after_join.qr` compiles cleanly and replays to `Some`.
- **Covered part (partial-coverage disclosure):** Covers the frame-owned heap-buffer expiry-before-join shape (`drop buffer;` while a read share is outstanding). As CT44's semantic profile already records, QCore has no stack-allocated capturable resource (`stack` has no referent). Registered as `CTP2-CT44-STACK-CAPTURE-BOUNDARY`.

### CT47 — Raw pointer is Copy but no transfer/share contract exists
- **Lean module & audit:** `proof/QCore/CtTaskRefusals.lean`, `proof/AuditCtTaskRefusals.lean`
- **Theorems:** `ct47_refusal_digest` (`223256952846867414`), `ct47_copy_capture_is_refused_for_its_mode` (via `QCore.Transferability.copyOfTheOwnedBufferIsRefusedForItsMode`), `ct47_all_three_named_contracts_are_admitted`.
- **Rust leg:** `compiler/tests/ct_task_refusal_proof_legs.rs::ct47_artifact_is_the_lean_proved_copy_capture_refusal`. Parses and elaborates `CT47/case.qr`, extracts the spawn boundary cell `(OwnedBuffer, Copy, ReadLoan)`, confirms `Q600` transferability refusal, digest match, `admits` refusal (`ModeNotAdmittedForKind`), and `admits_capture` refusal.
- **Controls:** `CT47/move_transfer.qr`, `CT47/read_share.qr`, and `CT47/write_lease.qr` all compile cleanly and their extracted boundary cells are admitted by both `qcore_core::transfer::admits_capture` and Lean.
- **Covered part (partial-coverage disclosure):** Covers the bit-copy (`copy`) refusal of `own<Buffer>` at the spawn boundary. As CT47's semantic profile already records, QCore has no raw pointer type (`DeclaredTypeTag::Pointer` is `Unmodeled`). Registered as `CTP2-CT47-RAW-POINTER-BOUNDARY`.

### CT49 — Independent event order differs between C and interpreter
- **Lean module & audit:** `proof/QCore/Ct49PartialOrder.lean`, `proof/AuditCt49PartialOrder.lean`
- **Theorems:** `ct49_stream_digest` (`10286653782994154234`), `ct49_window_sizes`, `ct49_interleaved_is_admitted`, `ct49_interleaved_differs_from_reference`, `ct49_is_not_strict` (genuine partial order, not byte equality), `ct49_reversed_worker_is_refused`, `ct49_barrier_crossing_is_refused`, `ct49_preserves_every_emitter_order`, `ct49_preserves_both_barriers`, `ct49_parent_only_control_is_strict`, `ct49_parent_only_control_is_byte_equality`.
- **Rust leg:** `compiler/tests/ct49_proof_leg.rs::ct49_artifact_is_the_lean_proved_partial_order_shape`. Host-unconditionally compiles `CT49/case.qr`, runs `execute_with_source_lines`, transcribes `admitted_reordering(Stream::Err)` into Lean's `Stream`, confirms digest match and exact agreement between `AdmittedReordering::compare` and transcribed `decideEquiv` on the reference, interleaved, reversed-worker, and barrier-crossed streams.
- **Controls:** `CT49/parent_only.qr` (`is_strict() == true`, byte equality) and `CT49/ambiguous_alphabet.qr` (refused as `ReorderingRefusal::AmbiguousAlphabet`).
- **Covered part (partial-coverage disclosure):** Covers the declared `qcore.obs-reordering.v1` partial-order relation on CT49's artifact; native scheduler execution and data-race freedom remain observation-only (`run_reordering_partial_order`'s 16 sanitized runs, no TSan).

---

## 3. Findings

- **No model-pipeline disagreement found.** Every existing Lean model (`ScopedTasks`, `ReadShare`, `ErrorPayload`, `TaskExecution`, `Transferability`, `ObsReordering`) agreed with the production pipeline on all eight cases and all ten controls.
- **Shared-file coupling in `ct_corpus.rs` and `ct_stage_summary.py`.** Adding a new `proof` stage entry requires updating `EVIDENCE_FILES` (array length and list) in `compiler/tests/ct_corpus.rs`, `EVIDENCE_FILES` in `scripts/ct_stage_summary.py`, `derived_from` and generated fields in `docs/reviews/r0_3/acceptance.json`, and `stages_executed` in each case's `expected.json`.

---

## 4. Files likely to conflict with parallel cards

- `docs/reevaluation/ct_manifest.json` (only our 8 cases' `proof` stage objects touched)
- `compiler/tests/ct_corpus.rs` (`PROOF_GATED_CASES`, `RUNNER_REGISTRY`, `EVIDENCE_FILES`)
- `compiler/tests/proof_leg_digests.rs` (`CASES_WITH_A_DIGEST_PIN`, inventory counts `13`/`14`)
- `scripts/ct_stage_summary.py` (`EVIDENCE_FILES`)
- `docs/reviews/r0_3/acceptance.json` (regenerated by `scripts/ct_stage_summary.py --write` plus `derived_from`)
- `proof/QCore.lean` (regenerated by `scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` (regenerated by `scripts/build_docs_index.py`)

---

## 5. Gate table

Measured on implementation tip `56c627813a44e256926f4d798480dc79f90a676c` (base `97501e6b8e9617448a4aa90efcfcc305b22af769`):

| Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `gate_scope.py --base 97501e6b8 --out private/gate` (attempt 1, on `19a890af3`) | `1` | 8/9 passed; `clippy-qcore-compiler` flagged `useless_conversion` in `ct49_proof_leg.rs:56` (fixed in `56c627813`) | `private/gate/gate.json` |
| `gate_scope.py --base 97501e6b8 --out private/gate-2` (confirmation, on `56c627813`) | `0` | **9/9 steps passed**: `submodules` (1), `fmt`, 4× `clippy`, `lean` (**607 audits**), `python` (**878 tests, 0 skipped**), `rust-suite` (**15 units, 87 passed, 0 failed**) | `private/gate-2/gate.json` |
| `cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct49_proof_leg --test ct_corpus --test ct_task_refusal_proof_legs --test proof_leg_digests -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261211T034102Z-2528372-build.json` |
| `python3 scripts/ct_stage_summary.py --check` | `0` | `mapped 50 / unmapped 0; proof: 13` | stdout |
| `python3 scripts/apply_amendments.py docs/reports/ctp-2-task-refusals/integration-amendments.json --check` | `0` | valid `quirin-amendments/2` | stdout |
| `python3 scripts/check_report_hygiene.py` | `0` | clean | stdout |
