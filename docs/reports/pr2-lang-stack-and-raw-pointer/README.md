# PR2-LANG — Stack-Capturable Locals (CT44) and Raw Pointers (CT47)

Card `PR2-LANG`, branch `card/pr2-lang`, base `55ed2ccf3`, measured tip `1ad0c2eec`.

## Increment paragraph

**PR2-LANG** (stack-capturable locals for CT44 and raw pointers for CT47). Implements both missing language features on the scoped-task route (`source.tasks.copy.v1` / `ScopedOwnedTasksV1` / `ScopedReadLoansV1`), allocates zero new `Q` diagnostic codes (documented condition widenings on `Q020` and `Q600` in §L21), and binds **CT44** and **CT47** directly to them. For **CT44**, adds frame-local stack cells (`stack<T>`, `borrow<stack<T>>`, `qcore_stack_local`, `qcore_stack_read`) classified as `TransferKind::StackLocal` / `StackBorrow` with automatic frame-exit reclamation once all borrows are joined, refusing frame exit (`Q600 ScopeBusy` / `cleanup preempted`), environment move (`Q600 LoanOutstanding`), and explicit drop (`Q600 LoanOutstanding`) before join, proved sound in `QCore.StackCapture` (`AuditStackCapture.lean`, 16 audited theorems) and bound to widened `CT44/case.qr` (re-pinned `CT44_LEAN_REFUSAL_DIGEST = 10223856989970973659`, prior heap-buffer controls preserved). For **CT47**, adds first-class raw pointers (`ptr<const, T>`, `ptr<mut, T>`, `qcore_raw_ptr`) that are locally `Copy` within one thread (`let q = p;`) and classified as `TransferKind::RawPointer` (`Never(NoTransferOrShareContract)`), refusing every cross-thread capture mode at `Q600` (proved in `QCore.Transferability` with conservativity over all prior 17 kinds and 15 tags, and bound to widened `CT47/case.qr`, re-pinned `CT47_LEAN_REFUSAL_DIGEST = 223272952942867573`, prior `own<Buffer>` controls preserved plus `write_capture.qr`). Retires `CTP2-CT44-STACK-CAPTURE-BOUNDARY`, `CTP2-CT47-RAW-POINTER-BOUNDARY`, and `CT47-WRITE-CAPTURE-UNEXERCISED`, and moves CT44 and CT47 from partial to full on the CT case-bound proof row.

---

## Part A — Normative Language Design

User decision (2026-12-12): implement both missing language features on the scoped-task route (`source.tasks.copy.v1` / `ScopedOwnedTasksV1` / `ScopedReadLoansV1`) and bind **CT44** and **CT47** to them, keeping each feature minimal (only what CT44 and CT47 require), strictly conservative (every existing program keeps its exact meaning, verdict, and digest), and allocating **zero new `Q` diagnostic codes** (respecting the `Q-NAMESPACE-DECISION` icebox via documented condition widenings on `Q020` and `Q600`).

### A.1. Stack-Capturable Locals (`stack<T>`, `borrow<stack<T>>`) — CT44

#### 1. Purpose and frame-outlives-child invariant

A stack-capturable local `stack<T>` is a frame-local, stack-allocated value (not a heap `own<Buffer<T>>`: it requires no `alloc` effect and cannot fail with `AllocError`) that a spawned child task may borrow (`borrow<stack<T>>`) or consume (`move`).

A stack borrow is admitted **if and only if** the owning frame provably outlives the child (the child is joined before frame exit, before any explicit `drop`, and before any `move` of the environment). Every expiring shape is refused at `Q600` (`Concurrency`), never silently admitted:

1. **Frame exit before join:** returning, raising, `?`-propagating, or exiting `thread scope` while a child holds `borrow<stack<T>>` refuses at `Q600` (`ScopeBusy`, naming `cleanup preempted` on the lent stack local).
2. **Environment moves before join:** moving `stack<T>` (`move local`) while a child holds `borrow<stack<T>>` refuses at `Q600` (`LoanOutstanding`).
3. **Explicit local expiry before join:** `drop local;` while a child holds `borrow<stack<T>>` refuses at `Q600` (`LoanOutstanding`).
4. **Returning or escaping the frame while the child is live:**
   - Returning `borrow<stack<T>>` or `stack<T>` from any function is refused at `Q020` (`OrdinaryTypes`) — neither a stack borrow nor a stack-local cell may escape its frame via return.
   - Exiting a frame early while a child holding `borrow<stack<T>>` is live refuses at `Q600` (`ScopeBusy`).

When no borrow is outstanding and the local has not been moved out, the owning frame automatically reclaims `stack<T>` at normal or error frame exit (unlike heap `own<Buffer<T>>`, which still requires explicit `drop`).

#### 2. Grammar

Zero new global language keywords are reserved for the type spelling: `stack` is parsed contextually in type position (`stack<T>`, `borrow<stack<T>>`), matching the `Buffer` and `lend` precedent (constraint 14). Two `qcore_*` intrinsics (`qcore_stack_local`, `qcore_stack_read`), both censused at **0** occurrences across all tracked files, are added to `is_reserved_source_word` beside `qcore_buffer_new`/`qcore_buffer_read`:

```ebnf
stack_type        = "stack", "<", SCALAR_TYPE, ">" ;
stack_borrow_type = "borrow", "<", "stack", "<", SCALAR_TYPE, ">", ">" ;

worker_param      = ...
                  | NAME, ":", stack_type, "use", "one"
                  | NAME, ":", stack_borrow_type ;

stack_local_stmt  = "let", NAME, [ ":", stack_type ], "=",
                    "qcore_stack_local", "(", OPERAND, ")", ";" ;
stack_read_stmt   = "let", NAME, "=", "qcore_stack_read", "(", NAME, ")", ";" ;
```

Where `SCALAR_TYPE` is any §G02t scalar type (`i32`, `bool`, `i8`..`usize`, `f32`, `f64`). Existing capture syntax (`read PLACE share FULL` / `read PLACE share S` and `move PLACE`) and `drop PLACE;` are reused unchanged.

#### 3. Typing and transferability rules

- `qcore_stack_local(val)` is infallible (no `alloc` effect, no `?`), binds a live `stack<T>` in the current frame (`T` determined from `val` or the explicit `: stack<T>` annotation; mismatches refuse at `Q020`).
- `qcore_stack_read(x)` reads `T` from a live `stack<T>` (in the owning frame, admitted during read shares) or from `borrow<stack<T>>` (in a worker). Calling it on any other kind refuses at `Q020`.
- `stack<T>` and `borrow<stack<T>>` are disallowed as function return types and entry parameters (`Q020`).
- In `qcore_core::transfer::TransferKind` / `QCore.Transferability.Kind`:
  - `TransferKind::StackLocal` (`Kind.stackLocal`):
    `TransferClass::MovedOnly { shareable_under: Some(ShareProtocol::CountedReadShares), mutably_shareable_under: None }`.
    `received_kind(StackLocal, LendShare(_)) = StackBorrow`; `received_kind(StackLocal, MoveCustody) = StackLocal`.
  - `TransferKind::StackBorrow` (`Kind.stackBorrow`):
    `TransferClass::Never(NotTransferable::NotAValue)` — product of lending `StackLocal`, never a source of a crossing.

#### 4. Interaction with every capture mode

| Place kind | `copy` | `move` | `read ... share S` | `lend ... LOW..HIGH` | `share ... under M` | `write` |
|---|---|---|---|---|---|---|
| `stack<T>` (`StackLocal`) | Refused (`Q600`, `ModeNotAdmittedForKind`) | Admitted (`MoveCustody` → `stack<T> use one`; refused at `Q600 LoanOutstanding` if borrow live) | Admitted (`LendShare(CountedReadShares)` → `borrow<stack<T>>`) | Refused (`Q600`, `ModeNotAdmittedForKind`) | Refused (`Q600`, `ProtocolUnavailable(CountedReadShares)`) | Refused (`Q600`, `WriteCaptureUnimplemented`) |
| `borrow<stack<T>>` (`StackBorrow`) | Refused (`Q600`, `KindNotTransferable(NotAValue)`) | Refused (`Q600`, `KindNotTransferable(NotAValue)`) | Refused (`Q600`, `KindNotTransferable(NotAValue)`) | Refused (`Q600`, `KindNotTransferable(NotAValue)`) | Refused (`Q600`, `KindNotTransferable(NotAValue)`) | Refused (`Q600`, `WriteCaptureUnimplemented`) |

#### 5. Diagnostics (zero new `Q` codes)

- `Q020` (`OrdinaryTypes`, widened in §L21): malformed `stack<T>` / `borrow<stack<T>>` spelling, `stack<T>`/`borrow<stack<T>>` in return or entry-parameter position, missing `use one` on `stack<T>` worker parameter, `use` grade on `borrow<stack<T>>`, `qcore_stack_local` type/annotation mismatch, or `qcore_stack_read` on a non-stack binding.
- `Q600` (`Concurrency`, widened in §L21): transferability refusals for `StackLocal`/`StackBorrow`; `ScopedTaskLedger` refusals (`ScopeBusy` / `cleanup preempted` on frame exit before join, `LoanOutstanding` on `move` or `drop` before join, use after `move` or `drop`).

#### 6. Lowering and C emission

- `TaskModule` adds `ScalarType::StackLocal(st::ScalarType)` and `ScalarType::StackBorrow(st::ScalarType)`, and instructions `InitStackLocal { value_slot, payload, value }`, `ReadStackLocal { local, value_slot }`, and `DropStackLocal { local }`.
- `check_task_module` tracks `StackLocal` in `ScopedTaskLedger` with automatic frame-exit destruction (calling `destroy_resource` on remaining live `StackLocal` slots at `Return`/`Raise` after `exit_scope`), while heap `OwnedBuffer` continues to require explicit `drop`.
- `task_c_emit` lowers `StackLocal(T)` to a C11 stack-allocated local variable (zero `malloc`/`free`), `StackBorrow(T)` to `const T *` passing `&stack_var` to the spawned worker, and `Move` to by-value transfer into the worker's argument struct.

#### 7. Lean model

- `proof/QCore/Transferability.lean`: adds `.stackLocal` and `.stackBorrow` to `Kind`, proving `stackLocalOnlyMovesOrLendsReadShare`, `stackBorrowIsNeverTransferable`, and exact conservativity over all prior 17 kinds.
- `proof/QCore/StackCapture.lean` (`proof/AuditStackCapture.lean`): formalizes stack-frame lifetime state and transitions (`initStack`, `lendStack`, `readStack`, `reclaimStack`, `moveStack`, `dropStack`, `exitFrame`), proving:
  - **Soundness:** no admitted trace ever executes `readStack` after `exitFrame`, `dropStack`, or `moveStack`;
  - **Refusal of every expiring shape:** `frame_exit_before_join_is_refused`, `environment_move_before_join_is_refused`, `explicit_drop_before_join_is_refused`, and `escape_while_child_live_is_refused`;
  - **Admitted controls:** `join_before_frame_exit_is_admitted` and `move_after_join_is_admitted`;
  - **Artifact-bound CT44 theorem & digest.**

---

### A.2. Raw Pointers (`ptr<const, T>`, `ptr<mut, T>`) — CT47

#### 1. Purpose and cross-thread boundary rule

A raw pointer (`ptr<const, T>` or `ptr<mut, T>`) is an unowned pointer value type on the scoped-task route:
- It is **`Copy` as a local bit pattern** within a single thread (`let q = p;` duplicates the pointer bits without consuming `p`).
- It carries **no declared cross-thread transfer or share contract**. Because no transfer/share contract vocabulary exists for raw pointers, **every** attempt to capture a raw pointer across a `spawn` boundary is refused by name at `Q600` (`Concurrency`), making automatic cross-thread acceptance structurally impossible.

#### 2. Grammar

Zero new global keywords for the type spelling: `ptr` remains contextual (not in `is_reserved_source_word`, preserving existing `.qv` parameter names such as `ptr: ptr<const, u8>`), and `const`/`mut` are already reserved. One `qcore_*` intrinsic (`qcore_raw_ptr`), censused at **0** occurrences across all tracked files, is added to `is_reserved_source_word`:

```ebnf
raw_ptr_type = "ptr", "<", ( "const" | "mut" ), ",", SCALAR_TYPE, ">" ;

worker_param = ...
             | NAME, ":", raw_ptr_type ;

raw_ptr_stmt = "let", NAME, [ ":", raw_ptr_type ], "=",
               "qcore_raw_ptr", "(", PLACE, ")", ";" ;
raw_ptr_copy = "let", NAME, [ ":", raw_ptr_type ], "=", NAME, ";" ;
```

Where `SCALAR_TYPE` is any §G02t scalar type. Malformed spellings such as `ptr<i32>` (omitting `const`/`mut`) continue to refuse at `Q020`.

#### 3. Typing and transferability rules

- `qcore_raw_ptr(x)` derives `ptr<const, T>` from a live `own<Buffer<T>>`, `borrow<Buffer<T>>`, `stack<T>`, `borrow<stack<T>>`, or scalar local `T`; with explicit `: ptr<mut, T>` annotation it derives `ptr<mut, T>` from a live `own<Buffer<T>>` or `stack<T>` (attempting `ptr<mut, T>` from a read-only borrow or immutable scalar refuses at `Q020`).
- Local copy bind `let q = p;` (or `let q: ptr<const, T> = p;`) duplicates `p` into `q` while keeping `p` live (`Copy` within one thread).
- No dereference intrinsic is added (minimal feature scope for CT47).
- Worker parameters may declare `p: ptr<const, T>` / `p: ptr<mut, T>` so that `spawn s worker(copy p)` (or any other mode) reaches the transferability judgment at the spawn boundary rather than failing earlier at parameter parsing.
- In `qcore_core::transfer` / `QCore.Transferability`:
  - Adds `TransferKind::RawPointer` (`Kind.rawPointer`) and `NotTransferable::NoTransferOrShareContract` (`NotTransferable.noTransferOrShareContract`).
  - `transferable(TransferKind::RawPointer) = TransferClass::Never(NotTransferable::NoTransferOrShareContract)`.
  - `of_declared_type(DeclaredTypeTag::Pointer)` remains `TransferKind::Unmodeled` (exact conservativity: the bare one-token tag never decides an elaborated spelling, matching `Owned`, `Borrow`, and `Atomic`).

#### 4. Interaction with every capture mode

| Place kind | `copy` | `move` | `read ... share S` | `lend ... LOW..HIGH` | `share ... under M` | `write` |
|---|---|---|---|---|---|---|
| `ptr<const, T>` / `ptr<mut, T>` (`RawPointer`) | Refused (`Q600`, `KindNotTransferable(NoTransferOrShareContract)`) | Refused (`Q600`, `KindNotTransferable(NoTransferOrShareContract)`) | Refused (`Q600`, `KindNotTransferable(NoTransferOrShareContract)`) | Refused (`Q600`, `KindNotTransferable(NoTransferOrShareContract)`) | Refused (`Q600`, `KindNotTransferable(NoTransferOrShareContract)`) | Refused (`Q600`, `WriteCaptureUnimplemented`) |

Modeless capture (`spawn s reader(p)`) remains refused at `Q000` (grammar).

#### 5. Diagnostics (zero new `Q` codes)

- `Q020` (`OrdinaryTypes`, widened in §L21): malformed `ptr<...>` spelling (e.g., `ptr<i32>`), `ptr<mut, T>` derived from a read-only borrow or immutable scalar, `ptr<const|mut, T>` in `main` return/parameter position or mismatching annotation.
- `Q600` (`Concurrency`, widened in §L21): `TransferKind::RawPointer` at any spawn capture refuses naming `NoTransferOrShareContract` (raw pointer is `Copy` locally as a bit pattern, but carries no declared cross-thread transfer or share contract).

#### 6. Lowering

- `TaskModule` adds `ScalarType::RawPointer { mutable: bool, pointee: st::ScalarType }` and `TaskInstructionKind::TakeRawPtr { source, value_slot, mutable, pointee }`.
- `check_task_module` validates local raw-pointer bindings and local copies (`BindScalar`), and independently refuses any `RawPointer` crossing `TrySpawn` or escaping via `Return` (defense in depth beside the frontend transferability judgment).
- Because no raw pointer is ever admitted across a task boundary and no dereference exists, local-only raw-pointer bindings either emit `const T *` / `T *` without dereference or refuse before emission if unused; emitting `const T *` / `T *` for local-only bindings lets positive local-`Copy` tests compile cleanly through `compile_files`.

#### 7. Lean model

- `proof/QCore/Transferability.lean`: adds `.rawPointer` to `Kind` and `.noTransferOrShareContract` to `NotTransferable`, proving:
  - `rawPointerIsNeverTransferable`: `∀ m ∈ allModes, admits .rawPointer m = none`;
  - `rawPointerNeverAdmitsAnyCapture`: `∀ m ∈ allModes, ∀ p ∈ allKinds, admitsCapture .rawPointer m p = none`;
  - `rawPointerRefusalNamesMissingContract`: `∀ m ∈ allModes, m ≠ .write → refuse .rawPointer m = some (.kindNotTransferable .noTransferOrShareContract)`;
  - **Conservativity (`conservativity_over_prior_seventeen_kinds`)**: every existing `transferable`, `ofDeclaredTag`, `admits`, and `admitsCapture` cell over the prior 17 kinds and 15 tags is identically preserved.
- Artifact-bound CT47 theorem and digest in `proof/QCore/StackCapture.lean` / `proof/QCore/CtTaskRefusals.lean`.

---

## Part B — Implementation

### B.1. File-by-file changes

#### Runtime, core IR, frontend, and verification (`crates/*/src`)

Every change under `crates/*/src` is strictly additive for the two new language features (`stack<T>`/`borrow<stack<T>>` and `ptr<const|mut, T>`); existing programs without these constructs follow the exact prior code paths and produce identical verdicts and digests:

- `crates/qcore-core/src/transfer.rs`: added `TransferKind::{StackLocal, StackBorrow, RawPointer}` (20 kinds total) and `NotTransferable::NoTransferOrShareContract`; set `received_kind(StackLocal, LendShare(_)) = StackBorrow`; kept `of_declared_type(DeclaredTypeTag::Pointer) = TransferKind::Unmodeled` for exact conservativity.
- `crates/qcore-core/src/task_execution.rs`: added `ScalarType::{StackLocal, StackBorrow, RawPointer}`, `TaskInstructionKind::{InitStackLocal, ReadStackLocal, DropStackLocal, TakeRawPtr}`, automatic frame-exit reclamation for unborrowed `StackLocal` slots in `State::exit`, and defense-in-depth refusal of `RawPointer` across `TrySpawn` and `Return`.
- `crates/qcore-core/src/task_execution/reference.rs`: added reference-interpreter semantics for `InitStackLocal`, `ReadStackLocal`, `DropStackLocal`, and `TakeRawPtr`.
- `crates/qcore-core/src/composed_tasks.rs`: handled the new `TaskInstructionKind` variants in composed-task IR projection.
- `crates/qcore-core/src/task_c_emit.rs`: lowered `StackLocal(T)` to C11 stack-local storage (no `malloc`/`free`), `StackBorrow(T)` to `const T *`, and local-only `RawPointer` to `const T *`/`T *`; skipped `buffer->generation` logging on stack-local loans so C emission never dereferences a stack pointer as `struct qcore_buffer *`.
- `crates/qcore-frontend/src/frontend.rs`: added `qcore_stack_local`, `qcore_stack_read`, and `qcore_raw_ptr` to `is_reserved_source_word` (each censused at 0 occurrences across tracked files; `stack` and `ptr` remain contextual).
- `crates/qcore-frontend/src/source_tasks.rs`: added contextual parsing for `stack<T>`, `borrow<stack<T>>`, and `ptr<const|mut, T>` with angle-bracket-depth-aware parameter splitting; lowering for `qcore_stack_local`, `qcore_stack_read`, `qcore_raw_ptr`, `drop` on `StackLocal`, and local `Copy` bind (`let q = p;`) for `RawPointer`; formatted `TransferRefusal::KindNotTransferable(NoTransferOrShareContract)` at `Q600`.
- `crates/qcore-verification/src/driver.rs`: handled `ScalarType::{StackLocal, StackBorrow, RawPointer}` in `result_profile` and `read_loan_profile`.

No files under `compiler/src` were modified.

#### Specifications and documentation

- `docs/QCORE_SPEC_r0_3.md`: added normative §L16.4 items 5 (`stack<T>` / `borrow<stack<T>>`) and 6 (`ptr<const|mut, T>`), and documented §L21 condition widenings on `Q020` and `Q600`.
- `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md`: updated §G02a EBNF and semantic side conditions for `stack<T>`, `borrow<stack<T>>`, `ptr<const|mut, T>`, `qcore_stack_local`, `qcore_stack_read`, and `qcore_raw_ptr`.

#### Tests and unit coverage

- `crates/qcore-core/tests/unit/transfer.rs`: added unit tests for `StackLocal`, `StackBorrow`, and `RawPointer` transferability and conservativity over all prior 17 kinds and 15 tags; updated `short_leaf_lists()` length assertion (`1 + 20 + 20*20 = 421`).
- `crates/qcore-frontend/tests/stack_and_raw_pointer.rs`: added 9 frontend tests covering positive and negative controls for every new diagnostic and capture mode (stack join before exit, frame exit before join, move before join, drop before join, return-escape refusal, local raw-pointer `Copy`, raw-pointer refusal across every capture mode, malformed `ptr<i32>` refusal, and `ptr<mut, T>` from read-only borrow refusal).
- `compiler/tests/qr_lexical_selector_census.rs`: updated pinned function-header `effects { spawn, join }` file counts from 154 to 161 to account for the 7 newly tracked `.qr` control fixtures under `compiler/tests/fixtures/ct/CT44/` and `CT47/`.

### B.2. Lean theorems added and audit count

All Lean modules compile cleanly under Lean 4.35.0 with `-DwarningAsError=true`, zero `sorry`/`admit`, and zero project axioms. Total audited theorems across the repository: **639** (`check_lean_audits.py` exit 0).

1. **`proof/QCore/Transferability.lean` (`proof/AuditTransferability.lean`)** — 6 new audited theorems:
   - `rawPointerIsNeverTransferable`: `∀ m ∈ allModes, admits .rawPointer m = none`.
   - `rawPointerNeverAdmitsAnyCapture`: `∀ m ∈ allModes, ∀ p ∈ allKinds, admitsCapture .rawPointer m p = none`.
   - `rawPointerRefusalNamesMissingContract`: every non-`write` mode on `.rawPointer` refuses with `.kindNotTransferable .noTransferOrShareContract`.
   - `stackLocalOnlyMovesOrLendsReadShare`: `.stackLocal` admits only `.move` and `.readShare`.
   - `stackBorrowIsNeverTransferable`: `∀ m ∈ allModes, admits .stackBorrow m = none`.
   - `conservativity_over_prior_seventeen_kinds`: every `transferable`, `ofDeclaredTag`, `admits`, and `admitsCapture` cell over all prior 17 kinds and 15 `DeclaredTag`s is identically preserved.
2. **`proof/QCore/StackCapture.lean` (`proof/AuditStackCapture.lean`)** — 16 new audited theorems:
   - Safety invariant & soundness: `initialState_safe`, `stepStack_preserves_safe`, `replayStack_preserves_safe`, `admitted_stack_capture_never_accesses_after_frame_exit`.
   - Expiring shapes refused: `frame_exit_before_join_is_refused`, `environment_move_before_join_is_refused`, `explicit_drop_before_join_is_refused`, `ct44_stack_capture_frame_exit_is_refused`, `ct44_stack_capture_move_before_join_is_refused`, `ct44_stack_capture_drop_before_join_is_refused`.
   - Admitting controls: `join_before_frame_exit_is_admitted`, `move_after_join_is_admitted`.
   - CT47 raw-pointer refusal theorems: `ct47_raw_pointer_copy_capture_is_refused_by_name`, `ct47_raw_pointer_every_mode_refused`.
   - Artifact-bound refusal digests: `ct44_refusal_digest` (`= 10223856989970973659`) and `ct47_refusal_digest` (`= 223272952942867573`).
3. **Supporting updates to existing Lean modules** (regenerated `proof/QCore.lean` via `scripts/gen_lean_roots.py`):
   - `proof/QCore/CtTaskRefusals.lean` (`proof/AuditCtTaskRefusals.lean`): added `.stackLocal`, `.stackBorrow`, `.rawPointer` to `encodeKind`; renamed prior control digest theorems to `heap_buffer_drop_control_digest_ct44` and `owned_buffer_copy_control_digest_ct47` so `proof_leg_digests.rs` sees one authoritative digest per case while preserving all prior control proofs.
   - `proof/QCore/Ct44Ct47Boundaries.lean` (`proof/AuditCt44Ct47Boundaries.lean`): updated the shareable-kinds theorem to include `.stackLocal`.
   - `proof/QCore/Closures.lean`: updated `closureKind` so `.stackLocal` under `.lend` yields `.stackBorrow` (preserving closure-transferability soundness).

---

## Part C — CT44 and CT47 Bindings

### C.1. Widened artifacts and preserved controls

Neither CT44 nor CT47 belongs to any `artifact_identity.shared_fixture_groups` entry in `docs/reevaluation/ct_manifest.json`. Both artifacts were widened via route c while preserving all prior controls:

- **CT44 (`compiler/tests/fixtures/ct/CT44/`)**:
  - `case.qr`: widened to a `stack<i32>` local borrowed (`read local share FULL` → `borrow<stack<i32>>`) by a spawned worker whose owning frame exits before join (`Q600 ScopeBusy` / `cleanup preempted`).
  - New stack-capture controls in `CT44/expected.json`: `stack_join_before_exit.qr` (admitted positive control), `stack_move_before_join.qr` (refused `Q600 LoanOutstanding`), `stack_drop_before_join.qr` (refused `Q600 LoanOutstanding`).
  - Preserved heap-buffer controls: `heap_drop_before_join.qr` (the prior `CT44/case.qr`), plus all prior heap-buffer drop, move, and frame-exit refusal checks in `compiler/tests/ct_task_refusal_proof_legs.rs`.
- **CT47 (`compiler/tests/fixtures/ct/CT47/`)**:
  - `case.qr`: widened to a `ptr<const, i32>` raw pointer (`qcore_raw_ptr`) captured with `copy` across a spawn boundary with no transfer/share contract (`Q600 KindNotTransferable(NoTransferOrShareContract)`).
  - New controls in `CT47/expected.json`: `raw_ptr_local_copy.qr` (admitted positive control demonstrating local `Copy` `let q = p;` within one thread alongside a scalar worker) and `write_capture.qr` (refused `Q600 WriteCaptureUnimplemented`, exercising the `write` capture arm).
  - Preserved `own<Buffer>` controls: `owned_buffer_copy.qr` (the prior `CT47/case.qr`), plus all prior `own<Buffer>` copy and write refusal checks in `compiler/tests/ct_task_refusal_proof_legs.rs`.

### C.2. Digest re-pins (allowed by card brief) and Rust proof legs

- `compiler/tests/ct_task_refusal_proof_legs.rs`:
  - Re-pinned `CT44_LEAN_REFUSAL_DIGEST = 10223856989970973659` (reason: `CT44/case.qr` widened from heap `own<Buffer>` drop-before-join to `stack<i32>` frame-exit-before-join, bound to `QCore.StackCapture.ct44_refusal_digest`).
  - Re-pinned `CT47_LEAN_REFUSAL_DIGEST = 223272952942867573` (reason: `CT47/case.qr` widened from `own<Buffer>` copy capture to `ptr<const, i32>` raw-pointer copy capture, bound to `QCore.StackCapture.ct47_refusal_digest`).
  - Retained all prior heap-buffer and `own<Buffer>` control assertions (`heap_buffer_drop_control_digest_ct44` and `owned_buffer_copy_control_digest_ct47` remain checked).
  - No other case's digest, fixture, expected outcome, or stage moved (`compiler/tests/proof_leg_digests.rs` 3/3 passed; `compiler/tests/ct_corpus.rs` 8/8 passed).
- `docs/reevaluation/ct_manifest.json`: updated `semantic_profile` on CT44 and CT47 only.

### C.3. Discharged follow-ups and open items

- **Retired** (via `integration-amendments.json`):
  - `CTP2-CT44-STACK-CAPTURE-BOUNDARY` — discharged by `stack<T>` / `borrow<stack<T>>`, `QCore.StackCapture`, and widened `CT44/case.qr`.
  - `CTP2-CT47-RAW-POINTER-BOUNDARY` — discharged by `ptr<const|mut, T>`, `TransferKind::RawPointer` / `QCore.Transferability`, and widened `CT47/case.qr`.
  - `CT47-WRITE-CAPTURE-UNEXERCISED` — discharged by `CT47/write_capture.qr` driving `WriteCaptureUnimplemented` through `ct_corpus` and `ct_task_refusal_proof_legs`.
- **Status update** (via `status_edits` in `integration-amendments.json`, without editing `docs/STATUS.md` directly): moves CT44 and CT47 from partial to full on the CT case-bound proof row.
- **Open items:** none remaining for CT44 or CT47.

---

## Findings

1. **`ptr` must remain contextual:** `ptr` is used as a parameter identifier in existing `.qv` files, so it was not added to `is_reserved_source_word`; malformed `ptr<i32>` (missing `const`/`mut`) continues to refuse at `Q020`.
2. **Exact conservativity of `of_declared_type(DeclaredTypeTag::Pointer)`:** keeping `of_declared_type(DeclaredTypeTag::Pointer) = TransferKind::Unmodeled` preserves all 15 existing `DeclaredTypeTag` mappings (including `Ct44Ct47Boundaries.declared_pointer_tag_is_unmodeled`) while elaborated `ptr<const|mut, T>` maps to `TransferKind::RawPointer`.
3. **C11 emission guard on stack-local loans:** `task_c_emit.rs` logs `s_{slot}.value.buffer->generation` on `Loan` at `TrySpawn`/`Join`; stack-local slots must be excluded from buffer-generation logging so emitted C never dereferences a stack pointer as `struct qcore_buffer *`.
4. **Closure-transferability parity (`proof/QCore/Closures.lean`):** extending `Kind` with `.stackLocal` and `.stackBorrow` required updating `closureKind .stackLocal .lend = .stackBorrow` so closure-capture soundness stays aligned with `Transferability.receivedKind`.

## Files likely to conflict with `PR2-CT16`

- `proof/QCore.lean` (regenerated by `scripts/gen_lean_roots.py`)
- `compiler/tests/qr_lexical_selector_census.rs` (function-header `spawn`/`join` file count updated +7 for the new CT44/CT47 control fixtures)
- `docs/reevaluation/ct_manifest.json` (this card touched CT44 and CT47 entries only)
- `docs/reports/INDEX.md`, `docs/reports/README.md`, and category index files (regenerated by `scripts/build_docs_index.py`)
- `docs/STATUS.md` (via `status_edits` in `integration-amendments.json`)

## Gate evidence

All gate runs were executed on measured tip `1ad0c2eec` (plus Windows-target Clippy on `9d2747054`, with only the two integer literal updates in `compiler/tests/qr_lexical_selector_census.rs` between `9d2747054` and `1ad0c2eec`):

| Command | Exit | Counts / Result | Log / Receipt |
|---|---|---|---|
| `sh .../env.sh python3 scripts/gate_scope.py --base 55ed2ccf3 --out <wt>/private/gate-3` | `0` | 8/8 steps passed (auto-selected `full` because diff reaches `qcore-core`) | `private/gate-3/gate.json` |
| ↳ `submodules` | `0` | 1 submodule, 0 drifted (0.0s) | `private/gate-3/submodules.log` |
| ↳ `fmt` (`cargo fmt --all -- --check`) | `0` | clean (5.7s) | `private/gate-3/fmt.log` |
| ↳ `clippy` (`cargo clippy --all-targets -- -D warnings`) | `0` | clean (3.7s) | `private/gate-3/clippy.log` |
| ↳ `lean` (`scripts/check_lean_audits.py`) | `0` | **639 audits** (16.2s) | `private/gate-3/lean.log` |
| ↳ `python` (`unittest discover -s scripts/tests`) | `0` | **918 tests**, 0 skipped (132.0s) | `private/gate-3/python.log` |
| ↳ `rust-suite` (`scripts/run_test_binaries.py`) | `0` | **760 units, 11,032 passed, 0 failed**, 25 ignored, 152 filtered, 806 summaries (905.8s) | `private/gate-3/rust-suite/summary.json` |
| ↳ `probe-reevaluation_probe` | `0` | pass (0.2s) | `private/gate-3/probe-reevaluation_probe.log` |
| ↳ `probe-reevaluation_followup` | `0` | pass (0.5s) | `private/gate-3/probe-reevaluation_followup.log` |
| `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-core -p qcore-frontend -p qcore-verification -p qcore-compiler --all-targets -- -D warnings` | `0` | clean (36.08s, on `9d2747054`) | `private/gate-slot/20261212T081756Z-1450195-build.json` |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py compiler/tests/qr_lexical_selector_census.rs compiler/tests/ct_task_refusal_proof_legs.rs crates/qcore-frontend/tests/stack_and_raw_pointer.rs crates/qcore-core/tests/unit/transfer.rs` | `0` | `0 counted, 0 found` | stdout |
| `python3 scripts/apply_amendments.py docs/reports/pr2-lang-stack-and-raw-pointer/integration-amendments.json --check` | `0` | valid; retires 3 follow-ups; `status_edits` matches base `55ed2ccf3` | stdout |
| `python3 scripts/check_report_hygiene.py` | `0` | pass | stdout |
| `python3 scripts/build_docs_index.py --check` | `0` | pass | stdout |
