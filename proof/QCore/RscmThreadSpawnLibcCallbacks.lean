-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

/-!
# Fail-closed thread-spawn entry-argument custody boundary (`RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS`)

Formalizes the fail-closed conformance boundary for card
**RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS** (`pthread_create` and `thrd_create`
entry-argument custody handoff vs. rule 10j / rule 13u synchronous libc
callbacks):

1. **Spawn primitive argument positions and rule 10j vs. rule 13u boundary**:
   * `pthread_create` passes its start routine at argument index `2`, its
     retained context pointer `arg` at argument index `3`, and its output
     thread-id slot at argument index `0`.
   * Rule 13u's `resource_callback_invoked` clause states only a callback
     invoked *during* the call; `pthread_create` and `thrd_create` run their
     start routine *after* return and retain `arg` across threads (rule 10j,
     C04.10), so a synchronous callback clause does not model thread spawn.
2. **Fail-closed custody handoff (`spawnSequenceVerdict`)**:
   * None of the available contracts (uncontracted, borrowed-argument-only, or
     synchronous `resource_callback_invoked`) silently discharge ownership of
     an allocated `p` passed as `arg` to `pthread_create(&tid, 0, worker_fn, p)`.
   * Calling uncontracted `pthread_create` stays non-`Safe` (`Unknown` when
     followed by `q_free(p)`, `Unsafe` when `p` is dropped without freeing).
   * Calling a synthetic `resource_borrowed(arg)` `pthread_create` without
     freeing `p` stays `Unsafe` (leak), never `Safe`.
   * Calling a synthetic `resource_callback_invoked(start_routine, arg)`
     `pthread_create` when `worker_fn` is unmodeled/uncontracted, effectful
     (e.g., freeing `arg`), or an open function pointer stays non-`Safe`
     (`Unknown` or `Unsafe`), never `Safe`.
3. **Positive controls (`directFlowVerdict`)**:
   * Direct single-threaded `q_alloc(n)` + `q_free(p)` (with or without a
     contracted borrowed helper) without unmodeled thread spawn certifies
     `Verdict.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_classify.rs` (uncontracted call refusal)
* `crates/qcore-c-gateway/src/callback_contracts.rs` (`UNCONTRACTED`,
  `EFFECTFUL`, `UNDECIDED` synchronous callback refusals)
* `crates/qcore-c-gateway/src/condvar_census.rs` & `thread_entry_census.rs`
  (`pthread_create` entry argument index 2)
* `providers/quirin-provider-libc/contracts/libc/threads.qv` (deliberate
  non-declaration of `pthread_create` and `thrd_create`)
* `crates/qcore-c-gateway/tests/rscm_thread_spawn_libc_callbacks.rs`
-/

namespace QCore.RscmThreadSpawnLibcCallbacks

/-! ## 1. Spawn primitives and rule 10j vs. rule 13u callback lifetimes -/

/-- Thread-spawn primitives tracked by the gateway and source-analysis
    censuses. -/
inductive SpawnPrimitive where
  /-- POSIX `pthread_create(tid, attr, start_routine, arg)`. -/
  | pthreadCreate
  /-- C11 `thrd_create(thr, func, arg)`. -/
  | thrdCreate
  /-- Monkey `mk_utils_worker_spawn(func, arg, tid)`. -/
  | mkUtilsWorkerSpawn
  /-- Fluent Bit `flb_worker_create(func, arg, tid)`. -/
  | flbWorkerCreate
  /-- Fluent Bit `flb_tp_thread_create(tp, func, arg, ctx)`. -/
  | flbTpThreadCreate
  deriving DecidableEq, Repr

/-- Zero-based argument index of the spawned thread's entry routine. -/
def entryArgIndex : SpawnPrimitive → Nat
  | .pthreadCreate => 2
  | .thrdCreate => 1
  | .mkUtilsWorkerSpawn => 0
  | .flbWorkerCreate => 0
  | .flbTpThreadCreate => 1

/-- Zero-based argument index of the retained context argument `arg`. -/
def contextArgIndex : SpawnPrimitive → Nat
  | .pthreadCreate => 3
  | .thrdCreate => 2
  | .mkUtilsWorkerSpawn => 1
  | .flbWorkerCreate => 1
  | .flbTpThreadCreate => 2

/-- Zero-based argument index of the output thread-identifier slot, if any. -/
def threadIdOutArg : SpawnPrimitive → Option Nat
  | .pthreadCreate => some 0
  | .thrdCreate => some 0
  | .mkUtilsWorkerSpawn => some 2
  | .flbWorkerCreate => some 2
  | .flbTpThreadCreate => none

theorem pthread_create_entry_arg_is_two :
    entryArgIndex .pthreadCreate = 2 := rfl

theorem pthread_create_context_arg_is_three :
    contextArgIndex .pthreadCreate = 3 := rfl

theorem pthread_create_tid_out_is_zero :
    threadIdOutArg .pthreadCreate = some 0 := rfl

theorem thrd_create_entry_arg_is_one :
    entryArgIndex .thrdCreate = 1 := rfl

/-- Distinct callback invocation lifetimes (rule 13u vs. rule 10j). -/
inductive CallbackLifetime where
  /-- Callback runs synchronously during the call and is not retained past
      return (modeled by rule 13u `resource_callback_invoked`). -/
  | synchronousDuringCall
  /-- Entry routine runs asynchronously on a spawned thread after return and
      retains `arg` past the call (rule 10j / C04.10). -/
  | retainedPostReturnSpawn
  deriving DecidableEq, Repr

/-- Lifetime of every thread-spawn primitive. -/
def spawnLifetime (_ : SpawnPrimitive) : CallbackLifetime :=
  .retainedPostReturnSpawn

/-- Whether rule 13u's synchronous `resource_callback_invoked` clause models
    a given callback lifetime. -/
def synchronousClauseModels : CallbackLifetime → Bool
  | .synchronousDuringCall => true
  | .retainedPostReturnSpawn => false

theorem sync_callback_clause_does_not_model_thread_spawn (p : SpawnPrimitive) :
    synchronousClauseModels (spawnLifetime p) = false := rfl

/-! ## 2. Verdict lattice and fail-closed custody handoff model -/

/-- Three-point slice of the QCore verdict lattice (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Monotone join on `Safe < Unknown < Unsafe` (spec §L21.2). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

theorem joinVerdict_safe_right (v : Verdict) :
    joinVerdict v .safe = v := by
  cases v <;> rfl

theorem joinVerdict_safe_left (v : Verdict) :
    joinVerdict .safe v = v := by
  cases v <;> rfl

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

/-- Contract status of a `pthread_create` call site in the resource checker. -/
inductive SpawnContractKind where
  /-- Real libc status: deliberately undeclared in `quirin-provider-libc`
      (`libc/threads.qv`). -/
  | uncontracted
  /-- Synthetic contract declaring `arg` as `resource_borrowed` only (no
      custody transfer). -/
  | borrowedArgOnly
  /-- Synthetic contract declaring rule 13u
      `resource_callback_invoked(start_routine, arg)`. -/
  | syncCallbackInvoked
  deriving DecidableEq, Repr

/-- Analysis status of the `worker_fn` passed as `start_routine`. -/
inductive WorkerModel where
  /-- External or uncontracted worker with no validated summary. -/
  | unmodeledOrUncontracted
  /-- Worker whose body alters custody (e.g., calls `q_free(arg)`). -/
  | effectfulWorker
  /-- Dynamic/formal function pointer with an open candidate set. -/
  | openFunctionPointer
  deriving DecidableEq, Repr

/-- What the caller does with its owned allocation `p` after the spawn call. -/
inductive CallerDisposition where
  /-- Caller explicitly frees `p` with `q_free(p)` before returning. -/
  | callerFreesAfter
  /-- Caller returns without freeing `p`, attempting custody handoff. -/
  | callerDropsWithoutFree
  deriving DecidableEq, Repr

/-- None of the available contracts silently discharges ownership of `p` at
    `pthread_create(&tid, 0, worker_fn, p)`. -/
def argDischargedBySpawn : SpawnContractKind → Bool
  | .uncontracted => false
  | .borrowedArgOnly => false
  | .syncCallbackInvoked => false

theorem spawn_never_discharges_owned_arg (c : SpawnContractKind) :
    argDischargedBySpawn c = false := by
  cases c <;> rfl

/-- Fail-closed verdict for the `pthread_create` call step itself. -/
def spawnCallVerdict : SpawnContractKind → WorkerModel → Verdict
  | .uncontracted, _ => .unknown
  | .borrowedArgOnly, _ => .safe
  | .syncCallbackInvoked, .unmodeledOrUncontracted => .unknown
  | .syncCallbackInvoked, .effectfulWorker => .unknown
  | .syncCallbackInvoked, .openFunctionPointer => .unknown

/-- Fail-closed verdict for caller-exit custody of `p`. -/
def callerExitVerdict (discharged : Bool) (disp : CallerDisposition) : Verdict :=
  if discharged then
    .safe
  else
    match disp with
    | .callerFreesAfter => .safe
    | .callerDropsWithoutFree => .unsafe_

/-- Whole-function fail-closed verdict for `p = q_alloc(8); pthread_create(...); <disp>`. -/
def spawnSequenceVerdict
    (c : SpawnContractKind)
    (w : WorkerModel)
    (disp : CallerDisposition) : Verdict :=
  joinVerdict (spawnCallVerdict c w) (callerExitVerdict (argDischargedBySpawn c) disp)

/-! ## 3. Negative fail-closed boundary theorems -/

theorem uncontracted_pthread_create_never_safe
    (w : WorkerModel) (disp : CallerDisposition) :
    spawnSequenceVerdict .uncontracted w disp ≠ .safe := by
  cases disp <;> simp [spawnSequenceVerdict, spawnCallVerdict, argDischargedBySpawn,
    callerExitVerdict, joinVerdict]

theorem uncontracted_pthread_create_with_free_is_unknown (w : WorkerModel) :
    spawnSequenceVerdict .uncontracted w .callerFreesAfter = .unknown := rfl

theorem uncontracted_pthread_create_without_free_is_unsafe (w : WorkerModel) :
    spawnSequenceVerdict .uncontracted w .callerDropsWithoutFree = .unsafe_ := rfl

theorem borrowed_pthread_create_without_free_is_unsafe (w : WorkerModel) :
    spawnSequenceVerdict .borrowedArgOnly w .callerDropsWithoutFree = .unsafe_ := rfl

theorem borrowed_pthread_create_without_free_never_safe (w : WorkerModel) :
    spawnSequenceVerdict .borrowedArgOnly w .callerDropsWithoutFree ≠ .safe := by
  simp [spawnSequenceVerdict, spawnCallVerdict, argDischargedBySpawn,
    callerExitVerdict, joinVerdict]

theorem sync_callback_unmodeled_worker_never_safe (disp : CallerDisposition) :
    spawnSequenceVerdict .syncCallbackInvoked .unmodeledOrUncontracted disp ≠ .safe := by
  cases disp <;> simp [spawnSequenceVerdict, spawnCallVerdict, argDischargedBySpawn,
    callerExitVerdict, joinVerdict]

theorem sync_callback_effectful_worker_never_safe (disp : CallerDisposition) :
    spawnSequenceVerdict .syncCallbackInvoked .effectfulWorker disp ≠ .safe := by
  cases disp <;> simp [spawnSequenceVerdict, spawnCallVerdict, argDischargedBySpawn,
    callerExitVerdict, joinVerdict]

theorem sync_callback_open_fnptr_never_safe (disp : CallerDisposition) :
    spawnSequenceVerdict .syncCallbackInvoked .openFunctionPointer disp ≠ .safe := by
  cases disp <;> simp [spawnSequenceVerdict, spawnCallVerdict, argDischargedBySpawn,
    callerExitVerdict, joinVerdict]

theorem any_drop_without_free_never_safe
    (c : SpawnContractKind) (w : WorkerModel) :
    spawnSequenceVerdict c w .callerDropsWithoutFree ≠ .safe := by
  cases c <;> cases w <;> simp [spawnSequenceVerdict, spawnCallVerdict, argDischargedBySpawn,
    callerExitVerdict, joinVerdict]

/-! ## 4. Direct single-threaded positive controls and sequence monotonicity -/

/-- Direct single-threaded acquire/release flows without unmodeled thread spawn. -/
inductive DirectSingleThreadedFlow where
  /-- `p = q_alloc(8); q_free(p);` (no unmodeled thread spawn). -/
  | allocThenFree
  /-- `p = q_alloc(8); inspect_buf(p); q_free(p);` (contracted borrowed helper). -/
  | allocBorrowedHelperThenFree
  /-- `p = q_alloc(8);` without freeing `p`. -/
  | allocThenLeak
  deriving DecidableEq, Repr

/-- Verdict for direct single-threaded acquire/release flows. -/
def directFlowVerdict : DirectSingleThreadedFlow → Verdict
  | .allocThenFree => .safe
  | .allocBorrowedHelperThenFree => .safe
  | .allocThenLeak => .unsafe_

theorem direct_alloc_then_free_certifies_safe :
    directFlowVerdict .allocThenFree = .safe := rfl

theorem direct_alloc_borrowed_helper_then_free_certifies_safe :
    directFlowVerdict .allocBorrowedHelperThenFree = .safe := rfl

theorem direct_alloc_then_leak_is_unsafe :
    directFlowVerdict .allocThenLeak = .unsafe_ := rfl

theorem direct_flow_safe_iff_freed (flow : DirectSingleThreadedFlow) :
    directFlowVerdict flow = .safe ↔
      flow = .allocThenFree ∨ flow = .allocBorrowedHelperThenFree := by
  cases flow <;> simp [directFlowVerdict]

theorem non_safe_call_with_trailing_free_never_safe
    (callV : Verdict) (hNonSafe : callV ≠ .safe) :
    joinVerdict callV .safe ≠ .safe := by
  rw [joinVerdict_safe_right]
  exact hNonSafe

end QCore.RscmThreadSpawnLibcCallbacks
