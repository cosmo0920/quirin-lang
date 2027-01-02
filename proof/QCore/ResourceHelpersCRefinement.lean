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

import QCore.ResourceCalls
import QCore.ResourceHelpersGeneralAbi

/-!
# C-emission refinement for checked resource helpers (card RESOURCE-HELPERS-C-REFINEMENT)

Formal simulation and refinement between the checked `qcore_core::resource_calls`
IR semantics and the C11 code emitted by `qcore_core::resource_calls_c_emit`.

Proves that:
1. Unverified or out-of-profile IR is refused fail-closed before emission
   (modeling the sealed `Checked` token).
2. Type and argument lowering preserves the C ABI (`qcore_bytes` by value with
   caller poisoning on move; `const qcore_bytes *` on read borrow;
   `qcore_bytes *` on write lend; `int32_t` on scalar; `void` on unit).
3. Every checked IR step (acquire, move-call, borrow-call, lend-call, load,
   store, extent, drop, return) is simulated by the emitted C descriptor and
   heap model, conserving live allocations and preserving descriptor refinement.
4. Checked load/store/extent operations satisfy the emitted C runtime witness
   guards without trapping, and `(int32_t) len` never overflows for
   `1 ≤ len ≤ MAX_EXTENT (4096)`.
5. On allocation failure (`calloc == NULL`), `qcore_bytes_new` exits with status
   86 with zero leaked allocations across both local and transitive caller
   frames.
-/

namespace QCore.ResourceHelpersCRefinement

open QCore.ResourceCalls
open QCore.ResourceHelpersGeneralAbi

/-- Maximum byte-buffer extent (`qcore_core::std_buffer::MAX_EXTENT`). -/
def maxExtent : Nat := 4096

/-- Maximum signed 32-bit integer (`INT32_MAX`). -/
def int32Max : Nat := 2147483647

/-- C11 parameter/result types emitted by `resource_calls_c_emit::c_type`. -/
inductive CType where
  | cVoid
  | cInt32
  | cBytesVal
  | cConstBytesPtr
  | cBytesPtr
  deriving DecidableEq, Repr

/-- Exact model of `resource_calls_c_emit::c_type`. -/
def emitCType : AbiType → CType
  | .unit => .cVoid
  | .i32 => .cInt32
  | .ownedBytes => .cBytesVal
  | .readBytes => .cConstBytesPtr
  | .writeBytes => .cBytesPtr

/-- C11 argument passing form emitted in `Statement::Call`. -/
inductive CArgPass where
  | scalarVal
  | bytesByValueAndPoison
  | constBytesAddr
  | mutBytesAddr
  deriving DecidableEq, Repr

/-- Exact model of `Statement::Call` argument emission in `resource_calls_c_emit`. -/
def emitArgPass : ArgKind → CArgPass
  | .scalar => .scalarVal
  | .moveOwned => .bytesByValueAndPoison
  | .borrowRead => .constBytesAddr
  | .lendWrite => .mutBytesAddr

/-- Compatibility between an emitted C argument passing form and the callee's
emitted C parameter type. -/
def cArgCompatibleWithParam : CArgPass → CType → Bool
  | .scalarVal, .cInt32 => true
  | .bytesByValueAndPoison, .cBytesVal => true
  | .constBytesAddr, .cConstBytesPtr => true
  | .mutBytesAddr, .cBytesPtr => true
  | _, _ => false

theorem arg_match_implies_c_abi_compatible (arg : ArgKind) (param : AbiType)
    (h : argMatchesParam arg param = true) :
    cArgCompatibleWithParam (emitArgPass arg) (emitCType param) = true := by
  simp only [argMatchesParam, beq_iff_eq] at h
  subst h
  cases arg <;> decide

theorem read_loan_emits_const_pointer_and_refuses_write :
    emitCType .readBytes = .cConstBytesPtr ∧ permits .readLoan .write = false := by
  decide

theorem write_loan_emits_mut_pointer_and_permits_write :
    emitCType .writeBytes = .cBytesPtr ∧ permits .writeLoan .write = true := by
  decide

/-- Abstract IR slot state for a byte-buffer binding. -/
inductive IrBufSlot where
  | owned (extent : Nat)
  | readLoan (extent : Nat)
  | writeLoan (extent : Nat)
  | moved
  | dropped
  deriving DecidableEq, Repr

/-- Concrete C descriptor state for a `qcore_bytes` local/parameter or pointer. -/
structure CDesc where
  live : Bool
  nonNull : Bool
  len : Nat
  deriving DecidableEq, Repr

/-- Poisoned C descriptor: `{ .data = NULL, .len = 0u }`. -/
def CDesc.poisoned : CDesc := ⟨false, false, 0⟩

/-- Live C descriptor allocated with `len` bytes. -/
def CDesc.allocated (len : Nat) : CDesc := ⟨true, true, len⟩

/-- Simulation relation between an IR byte-buffer slot and its emitted C
descriptor representation. -/
def RefinesSlot : IrBufSlot → CDesc → Prop
  | .owned ext, c => c.live = true ∧ c.nonNull = true ∧ c.len = ext
  | .readLoan ext, c => c.live = true ∧ c.nonNull = true ∧ c.len = ext
  | .writeLoan ext, c => c.live = true ∧ c.nonNull = true ∧ c.len = ext
  | .moved, c => c = CDesc.poisoned
  | .dropped, c => c = CDesc.poisoned

/-- Live ownership contribution of a single IR slot (only `.owned` carries
heap custody; loans do not own, and moved/dropped slots hold nothing). -/
def irSlotCustody : IrBufSlot → Nat
  | .owned _ => 1
  | .readLoan _ | .writeLoan _ | .moved | .dropped => 0

/-- Concrete C heap custody contribution of an owned `qcore_bytes` variable. -/
def cOwnedCustody (c : CDesc) : Nat :=
  if c.live then 1 else 0

theorem owned_refinement_conserves_custody (ir : IrBufSlot) (c : CDesc)
    (hNotLoan : ∀ e, ir ≠ .readLoan e ∧ ir ≠ .writeLoan e)
    (hRef : RefinesSlot ir c) :
    cOwnedCustody c = irSlotCustody ir := by
  cases ir with
  | owned ext =>
    rcases hRef with ⟨hLive, _, _⟩
    simp [cOwnedCustody, irSlotCustody, hLive]
  | readLoan ext => exact False.elim ((hNotLoan ext).1 rfl)
  | writeLoan ext => exact False.elim ((hNotLoan ext).2 rfl)
  | moved =>
    subst hRef
    rfl
  | dropped =>
    subst hRef
    rfl

/-- Emitted C exit discipline: running normally, process exit 86 on allocation
failure, or normal return from `main`. -/
inductive COutcome where
  | ok (liveAllocs : Nat)
  | exit86 (leakedAllocs : Nat)
  | returned (leakedAllocs : Nat)
  deriving DecidableEq, Repr

/-- C runtime `qcore_bytes_new(extent)` step:
* if `callocOk = true`, allocates one live descriptor of length `extent`;
* if `callocOk = false`, calls `exit(86)` stranding `liveAllocs` live buffers. -/
def cBytesNew (liveAllocs extent : Nat) (callocOk : Bool) :
    COutcome × Option CDesc :=
  if callocOk then
    (.ok (liveAllocs + 1), some (CDesc.allocated extent))
  else
    (.exit86 liveAllocs, none)

/-- Acquisition extent admission (`1..=MAX_EXTENT`). -/
def acquireExtentAdmitted (extent : Nat) : Bool :=
  decide (1 ≤ extent ∧ extent ≤ maxExtent)

theorem acquire_success_simulates
    (liveOwners extent : Nat)
    (hZero : allocationFailureAdmitted liveOwners = true)
    (hExt : acquireExtentAdmitted extent = true) :
    let (out, desc) := cBytesNew liveOwners extent true
    out = .ok 1 ∧
    ∃ d, desc = some d ∧ RefinesSlot (.owned extent) d ∧ 1 ≤ d.len ∧ d.len ≤ maxExtent := by
  have hL : liveOwners = 0 := by simpa [allocationFailureAdmitted] using hZero
  have hE : 1 ≤ extent ∧ extent ≤ maxExtent := by simpa [acquireExtentAdmitted] using hExt
  subst hL
  refine ⟨rfl, CDesc.allocated extent, rfl, ?_, hE.1, hE.2⟩
  exact ⟨rfl, rfl, rfl⟩

theorem acquire_failure_exits_86_with_zero_leaks
    (liveOwners extent : Nat)
    (hZero : allocationFailureAdmitted liveOwners = true) :
    (cBytesNew liveOwners extent false).1 = .exit86 0 := by
  have hL : liveOwners = 0 := by simpa [allocationFailureAdmitted] using hZero
  subst hL
  rfl

/-- Transitive allocation-call admission: when a callee has `alloc = true`,
the caller may retain zero owned bindings across the call. -/
def callAllocCustodyAdmitted (calleeAlloc : Bool) (callerRetainedOwners : Nat) : Bool :=
  !calleeAlloc || decide (callerRetainedOwners = 0)

theorem transitive_alloc_failure_exits_86_with_zero_leaks
    (callerRetained calleeLive extent : Nat)
    (hCaller : callAllocCustodyAdmitted true callerRetained = true)
    (hCallee : allocationFailureAdmitted calleeLive = true) :
    (cBytesNew (callerRetained + calleeLive) extent false).1 = .exit86 0 := by
  have hR : callerRetained = 0 := by simpa [callAllocCustodyAdmitted] using hCaller
  have hC : calleeLive = 0 := by simpa [allocationFailureAdmitted] using hCallee
  subst hR
  subst hC
  rfl

theorem retained_caller_owner_refuses_allocating_callee
    (callerRetained : Nat) (hPos : 0 < callerRetained) :
    callAllocCustodyAdmitted true callerRetained = false := by
  simp [callAllocCustodyAdmitted, Nat.ne_of_gt hPos]

/-- C move-argument transfer: pass `qcore_bytes` by value to callee, then poison
caller's descriptor (`{moved}.data = NULL; {moved}.len = 0u;`). -/
def cMoveTransfer (callerDesc : CDesc) : CDesc × CDesc :=
  (CDesc.poisoned, callerDesc)

theorem move_transfer_simulates_and_conserves_custody
    (ext : Nat) (cCaller : CDesc)
    (hRef : RefinesSlot (.owned ext) cCaller) :
    let (cCallerAfter, cCallee) := cMoveTransfer cCaller
    RefinesSlot .moved cCallerAfter ∧
    RefinesSlot (.owned ext) cCallee ∧
    cOwnedCustody cCallerAfter + cOwnedCustody cCallee = cOwnedCustody cCaller := by
  rcases hRef with ⟨hLive, hNonNull, hLen⟩
  refine ⟨rfl, ⟨hLive, hNonNull, hLen⟩, ?_⟩
  simp [cOwnedCustody, CDesc.poisoned, hLive]

/-- C borrow/lend transfer: pass `&x` as `const qcore_bytes *` or `qcore_bytes *`;
the caller retains ownership and the descriptor remains live with the same extent. -/
def cBorrowTransfer (callerDesc : CDesc) : CDesc × CDesc :=
  (callerDesc, callerDesc)

theorem borrow_transfer_simulates
    (ext : Nat) (cCaller : CDesc)
    (hRef : RefinesSlot (.owned ext) cCaller) :
    let (cCallerAfter, cCalleeLoan) := cBorrowTransfer cCaller
    RefinesSlot (.owned ext) cCallerAfter ∧
    RefinesSlot (.readLoan ext) cCalleeLoan := by
  exact ⟨hRef, hRef⟩

theorem lend_transfer_simulates
    (ext : Nat) (cCaller : CDesc)
    (hRef : RefinesSlot (.owned ext) cCaller) :
    let (cCallerAfter, cCalleeLoan) := cBorrowTransfer cCaller
    RefinesSlot (.owned ext) cCallerAfter ∧
    RefinesSlot (.writeLoan ext) cCalleeLoan := by
  exact ⟨hRef, hRef⟩

/-- C `qcore_bytes_drop(&x)`: frees heap storage, decrements live allocations,
and poisons `x` to `{ data = NULL, len = 0u }`. -/
def cBytesDrop (liveAllocs : Nat) (_desc : CDesc) : Nat × CDesc :=
  (liveAllocs - 1, CDesc.poisoned)

/-- IR drop transition: admitted only on `.owned`, refused on loans/moved/dropped. -/
def stepIrDrop : IrBufSlot → Option IrBufSlot
  | .owned _ => some .dropped
  | .readLoan _ | .writeLoan _ | .moved | .dropped => none

theorem drop_simulates_and_poisons
    (ext liveAllocs : Nat) (cDesc : CDesc)
    (hLivePos : 1 ≤ liveAllocs)
    (_hRef : RefinesSlot (.owned ext) cDesc) :
    stepIrDrop (.owned ext) = some .dropped ∧
    let (liveAfter, cAfter) := cBytesDrop liveAllocs cDesc
    liveAfter + 1 = liveAllocs ∧
    RefinesSlot .dropped cAfter ∧
    cOwnedCustody cAfter = 0 := by
  refine ⟨rfl, ?_, rfl, rfl⟩
  omega

theorem drop_refuses_loans_and_stale_slots (ext : Nat) :
    stepIrDrop (.readLoan ext) = none ∧
    stepIrDrop (.writeLoan ext) = none ∧
    stepIrDrop .moved = none ∧
    stepIrDrop .dropped = none := by
  exact ⟨rfl, rfl, rfl, rfl⟩

/-- C runtime guard inside `qcore_bytes_load`: `!(at >= len)`. -/
def cLoadGuard (len atIdx : Nat) : Bool :=
  decide (atIdx < len)

/-- C runtime guard inside `qcore_bytes_store`:
`!(at >= len || value < 0 || value > 255)`. -/
def cStoreGuard (len atIdx : Nat) (value : Int) : Bool :=
  decide (atIdx < len ∧ 0 ≤ value ∧ value ≤ 255)

theorem checked_load_never_traps
    (ext atIdx : Nat) (cDesc : CDesc)
    (hRef : RefinesSlot (.owned ext) cDesc ∨
            RefinesSlot (.readLoan ext) cDesc ∨
            RefinesSlot (.writeLoan ext) cDesc)
    (hExt : extentAdmitted (atIdx + 1) ext = true) :
    cLoadGuard cDesc.len atIdx = true := by
  have hMin : atIdx + 1 ≤ ext := admitted_extent_discharges_the_minimum _ _ hExt
  have hLen : cDesc.len = ext := by
    rcases hRef with ⟨_, _, h⟩ | ⟨_, _, h⟩ | ⟨_, _, h⟩ <;> exact h
  simp only [cLoadGuard, decide_eq_true_eq]
  omega

theorem checked_store_never_traps
    (ext atIdx : Nat) (val : Int) (cDesc : CDesc)
    (hRef : RefinesSlot (.owned ext) cDesc ∨ RefinesSlot (.writeLoan ext) cDesc)
    (hExt : extentAdmitted (atIdx + 1) ext = true)
    (hByte : 0 ≤ val ∧ val ≤ 255) :
    cStoreGuard cDesc.len atIdx val = true := by
  have hMin : atIdx + 1 ≤ ext := admitted_extent_discharges_the_minimum _ _ hExt
  have hLen : cDesc.len = ext := by
    rcases hRef with ⟨_, _, h⟩ | ⟨_, _, h⟩ <;> exact h
  simp only [cStoreGuard, decide_eq_true_eq]
  exact ⟨by omega, hByte.1, hByte.2⟩

theorem checked_extent_fits_int32 (ext : Nat)
    (hExt : acquireExtentAdmitted ext = true) :
    ext ≤ int32Max := by
  have hBounds : 1 ≤ ext ∧ ext ≤ maxExtent := by simpa [acquireExtentAdmitted] using hExt
  have hMax : maxExtent ≤ int32Max := by decide
  omega

/-- Normal return from a checked function or `main`: emits `return ...` with
the remaining live allocation count. -/
def cNormalReturn (liveAllocs : Nat) : COutcome :=
  .returned liveAllocs

theorem checked_normal_return_zero_leaks
    (liveOwnersAfterReturn : Nat)
    (hClean : exitClean liveOwnersAfterReturn = true) :
    cNormalReturn liveOwnersAfterReturn = .returned 0 := by
  have hZero : liveOwnersAfterReturn = 0 := by simpa [exitClean] using hClean
  subst hZero
  rfl

/-- Entry `main` wrapper emission matches `static void qcore_f{entry}(void)`
whenever the entry signature is admitted (`() -> unit`). -/
theorem entry_main_wrapper_matches
    (entryParams : List AbiType) (entryResult : AbiType)
    (hEntry : entrySignatureAdmitted entryParams entryResult = true) :
    entryParams.map emitCType = [] ∧ emitCType entryResult = .cVoid := by
  have ⟨hP, hR⟩ := entry_must_be_nullary_unit entryParams entryResult hEntry
  subst hP
  subst hR
  exact ⟨rfl, rfl⟩

/-- Sealed emission gate modeling `resource_calls_c_emit::emit(&Checked)`:
only checked, in-profile IR programs can be emitted; unverified or
out-of-profile programs fail closed with `none`. -/
def emitGate (checkedAdmitted : Bool) (cArtifact : α) : Option α :=
  if checkedAdmitted then some cArtifact else none

theorem unverified_ir_refuses_emission {α : Type} (cArtifact : α) :
    emitGate false cArtifact = none := rfl

theorem out_of_profile_ir_refuses_emission {α : Type}
    (status : ProfileStatus)
    (hOut : status ≠ .closedReachable)
    (entryParams : List AbiType)
    (entryResult : AbiType)
    (helperParams : List AbiType)
    (helperResult : AbiType)
    (callOccurrences : List ArgKind)
    (liveOwnersAfterReturn : Nat)
    (cArtifact : α) :
    emitGate
      (abiCheckAdmitted status entryParams entryResult helperParams helperResult
        callOccurrences liveOwnersAfterReturn)
      cArtifact = none := by
  have hFalse := out_of_profile_abi_fails_closed status hOut entryParams entryResult
    helperParams helperResult callOccurrences liveOwnersAfterReturn
  simp [emitGate, hFalse]

/-- End-to-end refinement summary for an admitted resource-helper program:
emission is gated on ABI admission, `main` wraps a `void (void)` entry,
any allocation failure exits 86 with zero leaks, and normal termination leaks
zero allocations. -/
theorem checked_ir_c_refinement_sound
    (status : ProfileStatus)
    (entryParams : List AbiType)
    (entryResult : AbiType)
    (helperParams : List AbiType)
    (helperResult : AbiType)
    (callOccurrences : List ArgKind)
    (liveOwnersAfterReturn callerRetained calleeLive extent : Nat)
    (hAbi : abiCheckAdmitted status entryParams entryResult helperParams helperResult
      callOccurrences liveOwnersAfterReturn = true)
    (hCallerAlloc : callAllocCustodyAdmitted true callerRetained = true)
    (hCalleeAlloc : allocationFailureAdmitted calleeLive = true)
    (hExt : acquireExtentAdmitted extent = true) :
    entryParams.map emitCType = [] ∧
    emitCType entryResult = .cVoid ∧
    (cBytesNew (callerRetained + calleeLive) extent false).1 = .exit86 0 ∧
    cNormalReturn liveOwnersAfterReturn = .returned 0 ∧
    extent ≤ int32Max := by
  have hInv := admitted_abi_preserves_invariants status entryParams entryResult
    helperParams helperResult callOccurrences liveOwnersAfterReturn hAbi
  rcases hInv with ⟨_, hEP, hER, _, _, _, hZero⟩
  have hEntry : entrySignatureAdmitted entryParams entryResult = true := by
    subst hEP; subst hER; rfl
  have hWrap := entry_main_wrapper_matches entryParams entryResult hEntry
  have hAlloc := transitive_alloc_failure_exits_86_with_zero_leaks
    callerRetained calleeLive extent hCallerAlloc hCalleeAlloc
  have hRet : cNormalReturn liveOwnersAfterReturn = .returned 0 := by
    subst hZero; rfl
  have hI32 := checked_extent_fits_int32 extent hExt
  exact ⟨hWrap.1, hWrap.2, hAlloc, hRet, hI32⟩

end QCore.ResourceHelpersCRefinement
