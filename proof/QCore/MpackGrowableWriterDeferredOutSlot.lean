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
# Growable writer deferred out-slot delivery (card `MPACK-GROWABLE-WRITER-DEFERRED-OUT-SLOT`)

Formalizes the fail-closed custody boundary for `mpack_writer_init_growable` /
`mpack_writer_destroy` deferred out-slot delivery versus immediate single-call
out-slot contracts under `resource_contract_v1`:

1. **Contract vocabulary boundary (`C04.14` depth-one retention & immediate out-slots)**:
   - `mpack_writer_init_growable(writer, target_data, target_size)` retains the
     caller's depth-two slot (`char **` / `ptr<mut, ptr<mut, u8>>`) inside
     `writer` and allocates an internal growable buffer.
   - `mpack_writer_destroy(writer)` later delivers the owned buffer through the
     stored slot only when the writer has no error (`mpack_ok`), freeing it
     internally otherwise.
   - `resource_contract_v1` admits only depth-one pointer retentions (`C04.14`)
     and immediate single-call out-slot delivery (`resource_out` /
     `resource_on_return(..., resource_out(...))`). Both `mpack_writer_init_growable`
     and `mpack_writer_destroy` therefore stay undeclared under v1.
2. **Fail-closed enforcement for deferred two-call out-slots**:
   - Calling undeclared `mpack_writer_init_growable` + `mpack_writer_destroy`
     always yields `AnalysisStatus.unknown` under v1 — never falsely certifying
     `AnalysisStatus.safe`, whether the caller calls `free(*target_data)` or
     omits it, and blocking `AnalysisStatus.safe` in any enclosing caller.
3. **Positive control: immediate single-call status-conditioned out-slot**:
   - A single-call `resource_on_return(eq, 0, resource_out(out_buf, nonnull))`
     paired with `resource_on_return(ne, 0, resource_borrowed(out_buf))`
     delivers an owned buffer immediately on the success branch (`rc == 0`)
     and leaves the slot unowned on the error branch (`rc != 0`).
   - Releasing the delivered buffer on success certifies `AnalysisStatus.safe`;
     omitting the release on success is detected as `AnalysisStatus.unsafe_`;
     skipping release on the error branch certifies `AnalysisStatus.safe`;
     unconditionally releasing on the error branch is detected as
     `AnalysisStatus.unsafe_`.
4. **Operational growable-writer lifecycle model**:
   - Captures the two-phase `init_growable` / `destroy` state transition so that
     v1's fail-closed `unknown` verdict is proved never to certify `safe` on
     any path where the deferred lifecycle leaks an owned buffer.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs` (`C04.14` depth-one retention
  check; `resource_out` / `resource_on_return` validation)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`ResourceParameterMode::Out`,
  undeclared callee fail-closed `Unknown`)
* `crates/qcore-c-gateway/tests/mpack_growable_writer_deferred_out_slot.rs`
-/

namespace QCore.MpackGrowableWriterDeferredOutSlot

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. Contract vocabulary boundary (`C04.14` & immediate vs deferred out-slot) -/

/-- Pointer indirection depth of a retained parameter. -/
inductive PointerDepth where
  /-- Depth-one pointer (`T *`, e.g. `ptr<mut, u8>`). -/
  | depth1
  /-- Depth-two slot pointer (`T **`, e.g. `ptr<mut, ptr<mut, u8>>`). -/
  | depth2
  deriving DecidableEq, Repr

/-- When an out-slot receives its owned pointer relative to the call that
    received the `T **` slot address. -/
inductive SlotDeliveryMode where
  /-- Delivered immediately upon return of the call that took `T **`. -/
  | immediateOnCall
  /-- Slot address retained by a writer object at `init`, and owned buffer
      delivered later at `destroy` conditioned on error status. -/
  | deferredToDestroyOnSuccess
  deriving DecidableEq, Repr

/-- `C04.14` admits pointer retention only for depth-one pointers. -/
def v1RetentionAdmitted : PointerDepth → Bool
  | .depth1 => true
  | .depth2 => false

/-- `resource_contract_v1` admits immediate single-call out-slot delivery,
    not deferred two-call writer-holder delivery. -/
def v1OutSlotAdmitted : SlotDeliveryMode → Bool
  | .immediateOnCall => true
  | .deferredToDestroyOnSuccess => false

/-- Combined admissibility of a growable-writer declaration under v1. -/
def v1GrowableWriterAdmissible (d : PointerDepth) (m : SlotDeliveryMode) : Bool :=
  v1RetentionAdmitted d && v1OutSlotAdmitted m

theorem depth2_retention_refused :
    v1RetentionAdmitted .depth2 = false := rfl

theorem deferred_out_slot_refused :
    v1OutSlotAdmitted .deferredToDestroyOnSuccess = false := rfl

theorem mpack_growable_inadmissible_in_v1 :
    v1GrowableWriterAdmissible .depth2 .deferredToDestroyOnSuccess = false := rfl

theorem immediate_single_call_out_slot_admitted :
    v1OutSlotAdmitted .immediateOnCall = true := rfl

/-! ## 3. Operational two-phase growable writer lifecycle -/

/-- Error status reported by `mpack_writer_destroy` (or return code of an
    immediate out-slot callee). -/
inductive ErrorStatus where
  /-- No error (`mpack_ok` / `rc == 0`). -/
  | ok
  /-- Writer or callee reported an error (`rc != 0`). -/
  | error
  deriving DecidableEq, Repr

/-- Ownership state of the caller's `char *` target slot. -/
inductive SlotState where
  /-- Slot holds `NULL` (unowned). -/
  | nullUnowned
  /-- Slot holds an owned heap buffer that the caller must release. -/
  | ownedBuffer
  /-- Owned buffer was released by the caller. -/
  | released
  deriving DecidableEq, Repr

/-- Internal state of a growable writer across `init` and `destroy`. -/
structure GrowableWriterState where
  /-- Whether the writer holds a live internal buffer awaiting teardown. -/
  writerHoldsBuffer : Bool
  /-- Whether the writer still retains the caller's `char **` slot address. -/
  writerRetainsSlot : Bool
  /-- Current ownership state of the caller's `char *` slot. -/
  slot : SlotState
  deriving DecidableEq, Repr

/-- `mpack_writer_init_growable(writer, &data, &size)`:
    sets `*target_data = NULL`, retains `target_data`, and allocates the
    internal growable buffer. -/
def stepInitGrowable : GrowableWriterState :=
  { writerHoldsBuffer := true
    writerRetainsSlot := true
    slot := .nullUnowned }

/-- `mpack_writer_destroy(writer)` under writer error status `err`:
    on `ok`, writes the owned buffer through the stored slot; on `error`,
    frees the internal buffer and leaves `*target_data == NULL`. -/
def stepDestroyGrowable (st : GrowableWriterState) (err : ErrorStatus) :
    GrowableWriterState :=
  match err with
  | .ok =>
      { writerHoldsBuffer := false
        writerRetainsSlot := false
        slot := if st.writerHoldsBuffer && st.writerRetainsSlot then .ownedBuffer else st.slot }
  | .error =>
      { writerHoldsBuffer := false
        writerRetainsSlot := false
        slot := st.slot }

theorem init_growable_sets_slot_null :
    stepInitGrowable.slot = .nullUnowned := rfl

theorem destroy_growable_ok_delivers_owned_buffer :
    (stepDestroyGrowable stepInitGrowable .ok).slot = .ownedBuffer := rfl

theorem destroy_growable_error_keeps_slot_null :
    (stepDestroyGrowable stepInitGrowable .error).slot = .nullUnowned := rfl

theorem destroy_growable_always_clears_writer_holder (err : ErrorStatus) :
    (stepDestroyGrowable stepInitGrowable err).writerHoldsBuffer = false ∧
    (stepDestroyGrowable stepInitGrowable err).writerRetainsSlot = false := by
  cases err <;> exact ⟨rfl, rfl⟩

/-! ## 4. Caller action and verdict comparison: deferred v1 vs immediate out-slot -/

/-- Caller's post-call cleanup action on the `char *` slot. -/
inductive CallerCleanup where
  /-- Frees `*slot` when status is `ok`, skips free on `error`. -/
  | freeOnSuccessOnly
  /-- Omits `free(*slot)` even when status is `ok` (leaks on success). -/
  | omitFreeOnSuccess
  /-- Calls `free(*slot)` unconditionally (even on `error` when slot is null/unowned). -/
  | freeUnconditionally
  deriving DecidableEq, Repr

/-- Contract standing of the encoding API under `resource_contract_v1`. -/
inductive OutSlotContractStanding where
  /-- Deferred two-call growable writer: undeclared in v1. -/
  | deferredUndeclaredV1
  /-- Immediate single-call out-slot (`resource_on_return(eq, 0, resource_out(out, nonnull))`
      paired with `resource_on_return(ne, 0, resource_borrowed(out))`). -/
  | immediateContractedV1
  deriving DecidableEq, Repr

/-- Ideal custody verdict after applying `cleanup` to a `SlotState`. -/
def slotCleanupVerdict (slot : SlotState) (err : ErrorStatus) (cleanup : CallerCleanup) :
    AnalysisStatus :=
  match slot, err, cleanup with
  | .ownedBuffer, .ok, .freeOnSuccessOnly => .safe
  | .ownedBuffer, .ok, .freeUnconditionally => .safe
  | .ownedBuffer, .ok, .omitFreeOnSuccess => .unsafe_
  | .nullUnowned, .error, .freeOnSuccessOnly => .safe
  | .nullUnowned, .error, .omitFreeOnSuccess => .safe
  | .nullUnowned, .error, .freeUnconditionally => .unsafe_
  | _, _, _ => .unknown

/-- Analyzer verdict under `resource_contract_v1` for a given contract standing,
    status outcome, and caller cleanup action. -/
def v1OutSlotVerdict (standing : OutSlotContractStanding) (err : ErrorStatus)
    (cleanup : CallerCleanup) : AnalysisStatus :=
  match standing with
  | .deferredUndeclaredV1 => .unknown
  | .immediateContractedV1 =>
      let deliveredSlot := match err with
        | .ok => SlotState.ownedBuffer
        | .error => SlotState.nullUnowned
      slotCleanupVerdict deliveredSlot err cleanup

/-- Enclosing caller verdict combining local custody status with the out-slot
    call sequence verdict. -/
def callerVerdict (localStatus : AnalysisStatus) (standing : OutSlotContractStanding)
    (err : ErrorStatus) (cleanup : CallerCleanup) : AnalysisStatus :=
  joinStatus localStatus (v1OutSlotVerdict standing err cleanup)

/-! ## 5. Fail-closed soundness and positive-control theorems -/

/-- Under v1, an undeclared deferred growable writer pair always returns `Unknown`. -/
theorem deferred_undeclared_always_unknown (err : ErrorStatus) (cleanup : CallerCleanup) :
    v1OutSlotVerdict .deferredUndeclaredV1 err cleanup = .unknown := rfl

/-- Under v1, an undeclared deferred growable writer pair never certifies `Safe`. -/
theorem deferred_undeclared_never_safe (err : ErrorStatus) (cleanup : CallerCleanup) :
    v1OutSlotVerdict .deferredUndeclaredV1 err cleanup ≠ .safe := by
  rw [deferred_undeclared_always_unknown]
  decide

/-- Under v1, omitting `free(*data)` after `mpack_writer_init_growable` +
    `mpack_writer_destroy` never certifies `Safe` (stays `Unknown`). -/
theorem deferred_undeclared_omitted_free_never_safe :
    v1OutSlotVerdict .deferredUndeclaredV1 .ok .omitFreeOnSuccess = .unknown ∧
    v1OutSlotVerdict .deferredUndeclaredV1 .ok .omitFreeOnSuccess ≠ .safe := by
  decide

/-- Any enclosing caller invoking the undeclared deferred growable writer pair
    never certifies `Safe`, even if its own local allocations are balanced. -/
theorem deferred_undeclared_caller_never_safe (localStatus : AnalysisStatus)
    (err : ErrorStatus) (cleanup : CallerCleanup) :
    callerVerdict localStatus .deferredUndeclaredV1 err cleanup ≠ .safe := by
  unfold callerVerdict
  rw [deferred_undeclared_always_unknown]
  exact joinStatus_unknown_never_safe localStatus

/-- Fail-closed soundness with respect to the true two-phase growable writer
    semantics: whenever the true lifecycle leaks an owned buffer (`.ok` with
    `.omitFreeOnSuccess`), v1 never certifies `Safe`. -/
theorem v1_fail_closed_never_misses_deferred_leak :
    slotCleanupVerdict (stepDestroyGrowable stepInitGrowable .ok).slot .ok .omitFreeOnSuccess =
      .unsafe_ ∧
    v1OutSlotVerdict .deferredUndeclaredV1 .ok .omitFreeOnSuccess ≠ .safe := by
  decide

/-- Positive control: immediate single-call out-slot with `free` on success
    certifies `Safe`. -/
theorem immediate_out_slot_balanced_free_safe :
    v1OutSlotVerdict .immediateContractedV1 .ok .freeOnSuccessOnly = .safe := rfl

/-- Positive control: immediate single-call out-slot with omitted `free` on
    success is detected as `Unsafe` (leak). -/
theorem immediate_out_slot_omitted_free_unsafe :
    v1OutSlotVerdict .immediateContractedV1 .ok .omitFreeOnSuccess = .unsafe_ := rfl

/-- Positive control: immediate single-call out-slot on the error branch
    without freeing the unwritten slot certifies `Safe`. -/
theorem immediate_out_slot_error_skip_free_safe :
    v1OutSlotVerdict .immediateContractedV1 .error .freeOnSuccessOnly = .safe := rfl

/-- Positive control: immediate single-call out-slot freeing the unwritten
    nonnull-released slot on the error branch is detected as `Unsafe`. -/
theorem immediate_out_slot_error_unconditional_free_unsafe :
    v1OutSlotVerdict .immediateContractedV1 .error .freeUnconditionally = .unsafe_ := rfl

/-! ## 6. Concrete conformance witness -/

/-- Concrete witness tying the v1 vocabulary refusal, two-phase growable
    writer semantics, deferred fail-closed `Unknown`, and immediate out-slot
    positive controls together. -/
theorem concrete_mpack_growable_writer_deferred_out_slot_witness :
    v1GrowableWriterAdmissible .depth2 .deferredToDestroyOnSuccess = false ∧
    v1OutSlotAdmitted .immediateOnCall = true ∧
    (stepDestroyGrowable stepInitGrowable .ok).slot = .ownedBuffer ∧
    (stepDestroyGrowable stepInitGrowable .error).slot = .nullUnowned ∧
    v1OutSlotVerdict .deferredUndeclaredV1 .ok .freeOnSuccessOnly = .unknown ∧
    v1OutSlotVerdict .deferredUndeclaredV1 .ok .omitFreeOnSuccess = .unknown ∧
    callerVerdict .safe .deferredUndeclaredV1 .ok .freeOnSuccessOnly = .unknown ∧
    v1OutSlotVerdict .immediateContractedV1 .ok .freeOnSuccessOnly = .safe ∧
    v1OutSlotVerdict .immediateContractedV1 .ok .omitFreeOnSuccess = .unsafe_ ∧
    v1OutSlotVerdict .immediateContractedV1 .error .freeOnSuccessOnly = .safe ∧
    v1OutSlotVerdict .immediateContractedV1 .error .freeUnconditionally = .unsafe_ := by
  decide

end QCore.MpackGrowableWriterDeferredOutSlot
