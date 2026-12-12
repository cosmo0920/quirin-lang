# PR2-LANG — Stack-Capturable Locals (CT44) and Raw Pointers (CT47)

Card `PR2-LANG`, branch `card/pr2-lang`, base `55ed2ccf3`.

*(Part A design committed first; Parts B and C and gate evidence follow in subsequent commits on this branch.)*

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
