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

import QCore.CallArgumentAccess
import QCore.IndirectScalarAccusingArm

/-!
# Call-argument `use_after_release` accusing arm
(card W44-CALL-ARGUMENT-ACCUSING-UNEXERCISED-IN-CORPUS)

Exact Lean parity model connecting the call-argument lowering of
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs` with the settled-state
accusing pass `report_indirect_scalar_violations` in
`crates/qcore-c-gateway/src/legacy_transfer.rs`.

Covers every call-argument accusing form:
* direct deref actual (`note(*buf)`);
* member read actual (`note(p->count)`);
* member chain read actual (`note(p->next->count)`);
* member address actual (`note_ptr(&p->lock)`);
* variadic data-tail actual (`log_fmt("%d", p->count)` and `log_fmt("%p", &p->lock)`);
* branch-joined partial release before a call-argument access;

together with safe controls (live and re-allocated identities) and fail-closed
non-accusing controls (unchecked nullable live bases, ambiguous multi-target bases,
and custody-taking parameter positions).
-/

namespace QCore.CallArgumentAccusingArm

open QCore.CallArgumentAccess (Position)
open QCore.IndirectScalarAccusingArm
  (Flags Binding State Instruction Diag joinFlags reportBase reportIndirectScalarViolations
   rebindFresh)

/-- Call-argument indirect-access shapes admitted by `legacy_call_argument_access.rs`
that dereference a base pointer before the call. -/
inductive ActualForm where
  /-- Direct deref actual: `note(*buf)`. -/
  | directDeref (base : Nat)
  /-- Member read actual: `note(p->count)`. -/
  | memberRead (base : Nat)
  /-- Member chain read actual: `note(p->next->count)` with dereferenced root `root`. -/
  | chainRead (root : Nat) (links : List Nat)
  /-- Member address actual: `note_ptr(&p->lock)`. -/
  | memberAddress (base : Nat)
  /-- Variadic tail scalar/pointer read actual: `log_fmt("%d", p->count)`. -/
  | variadicTailRead (base : Nat)
  /-- Variadic tail member address actual: `log_fmt("%p", &p->lock)`. -/
  | variadicTailAddress (base : Nat)
  deriving DecidableEq, Repr

/-- The dereferenced base pointer lowered into `IndirectScalarAccess.bases`. -/
def ActualForm.dereferencedBase : ActualForm → Nat
  | .directDeref base => base
  | .memberRead base => base
  | .chainRead root _ => root
  | .memberAddress base => base
  | .variadicTailRead base => base
  | .variadicTailAddress base => base

/-- One call-argument actual together with its declared parameter position. -/
structure CallArgActual where
  position : Position
  form : ActualForm
  deriving DecidableEq, Repr

/-- Whether the actual sits at an admitting position (`Borrowed` or variadic `Tail`). -/
def CallArgActual.admitted (a : CallArgActual) : Bool :=
  a.position.admits

/-- Lower the admitted actuals of a contracted call to the `IndirectScalarAccess`
instruction inspected by `report_indirect_scalar_violations`. -/
def lowerCallArgReads (actuals : List CallArgActual) : Instruction :=
  .indirectScalarAccess ((actuals.filter CallArgActual.admitted).map fun a => a.form.dereferencedBase)

/-- Settled-state accusation pass over the lowered call-argument reads. -/
def accuseCallArgument (incoming : Option State) (actuals : List CallArgActual) : List Diag :=
  reportIndirectScalarViolations incoming (lowerCallArgReads actuals)

/-- Whether a single base resolves cleanly for a read in `s` (matching
`base_resolves`: unbound, non-null untracked, or single non-null resolved live identity). -/
def baseResolves (s : State) (base : Nat) : Bool :=
  match s.multiParentBorrows base with
  | some _ => false
  | none =>
      match s.pointers base with
      | none => true
      | some ptr =>
          if ptr.mayBeNull then false
          else if ptr.targets.isEmpty then !ptr.unknown
          else
            match ptr.targets with
            | [site] =>
                if ptr.unknown || s.unresolved site then false
                else
                  match s.resources site with
                  | some flags => flags.live && !flags.released && !flags.escaped
                  | none => false
            | _ => false

/-- Three-valued verdict for a call-argument access statement. -/
inductive Verdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Whether a diagnostic list contains any `useAfterRelease` accusation. -/
def hasUseAfterRelease (diags : List Diag) : Bool :=
  diags.any fun d => match d with
    | .useAfterRelease _ => true
    | .unknownAlias _ => false

/-- Verdict composition for a call-argument access statement:
* any `useAfterRelease` accusation yields `Verdict.unsafeVerdict`;
* otherwise, any non-admitted actual or unresolved base fails closed to `Verdict.unknown`;
* only when every actual is admitted, every base resolves, and no accusation fires is it `Verdict.safe`. -/
def callArgVerdict (s : State) (actuals : List CallArgActual) : Verdict :=
  let diags := accuseCallArgument (some s) actuals
  if hasUseAfterRelease diags then
    .unsafeVerdict
  else if actuals.all (fun a => a.admitted && baseResolves s a.form.dereferencedBase) then
    .safe
  else
    .unknown

/-! ## Lowering and soundness -/

theorem admitted_actual_form_dereferenced_base_mem (actuals : List CallArgActual)
    (a : CallArgActual) (hmem : a ∈ actuals) (hadm : a.admitted = true) :
    a.form.dereferencedBase ∈
      QCore.IndirectScalarAccusingArm.instructionBases (lowerCallArgReads actuals) := by
  simp only [lowerCallArgReads, QCore.IndirectScalarAccusingArm.instructionBases,
    List.mem_map, List.mem_filter]
  exact ⟨a, ⟨hmem, hadm⟩, rfl⟩

theorem callArg_useAfterRelease_sound (s : State) (actuals : List CallArgActual) (site : Nat)
    (h : .useAfterRelease site ∈ accuseCallArgument (some s) actuals) :
    ∃ flags, s.resources site = some flags ∧ flags.released = true :=
  QCore.IndirectScalarAccusingArm.useAfterRelease_sound s (lowerCallArgReads actuals) site h

theorem useAfterRelease_yields_unsafe (s : State) (actuals : List CallArgActual) (site : Nat)
    (h : .useAfterRelease site ∈ accuseCallArgument (some s) actuals) :
    callArgVerdict s actuals = .unsafeVerdict := by
  have hhas : hasUseAfterRelease (accuseCallArgument (some s) actuals) = true := by
    simp only [hasUseAfterRelease, List.any_eq_true]
    exact ⟨.useAfterRelease site, h, rfl⟩
  simp [callArgVerdict, hhas]

/-! ## Completeness across all call-argument accusing forms -/

theorem released_admitted_actual_accuses (s : State) (actuals : List CallArgActual)
    (a : CallArgActual) (site : Nat) (ptr : Binding) (flags : Flags)
    (hmem : a ∈ actuals)
    (hadm : a.admitted = true)
    (hmpb : s.multiParentBorrows a.form.dereferencedBase = none)
    (hp : s.pointers a.form.dereferencedBase = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hres : s.unresolved site = false ∨ s.directlyReleasedUnresolved site = true)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) actuals ∧
      callArgVerdict s actuals = .unsafeVerdict := by
  have hbase : reportBase s a.form.dereferencedBase = some (.useAfterRelease site) :=
    QCore.IndirectScalarAccusingArm.released_base_accuses s a.form.dereferencedBase site ptr flags
      hmpb hp hu ht hres hd hr hrel
  have hmemBase := admitted_actual_form_dereferenced_base_mem actuals a hmem hadm
  have hdiag : .useAfterRelease site ∈ accuseCallArgument (some s) actuals := by
    simp only [accuseCallArgument, reportIndirectScalarViolations, List.mem_filterMap]
    exact ⟨a.form.dereferencedBase, hmemBase, hbase⟩
  exact ⟨hdiag, useAfterRelease_yields_unsafe s actuals site hdiag⟩

theorem released_directDeref_accuses (s : State) (base site : Nat) (ptr : Binding) (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) [⟨.borrowed, .directDeref base⟩] ∧
      callArgVerdict s [⟨.borrowed, .directDeref base⟩] = .unsafeVerdict :=
  released_admitted_actual_accuses s [⟨.borrowed, .directDeref base⟩]
    ⟨.borrowed, .directDeref base⟩ site ptr flags
    (by simp) rfl hmpb hp hu ht (Or.inl hun) hd hr hrel

theorem released_memberRead_accuses (s : State) (base site : Nat) (ptr : Binding) (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) [⟨.borrowed, .memberRead base⟩] ∧
      callArgVerdict s [⟨.borrowed, .memberRead base⟩] = .unsafeVerdict :=
  released_admitted_actual_accuses s [⟨.borrowed, .memberRead base⟩]
    ⟨.borrowed, .memberRead base⟩ site ptr flags
    (by simp) rfl hmpb hp hu ht (Or.inl hun) hd hr hrel

theorem released_chainRead_accuses (s : State) (root site : Nat) (links : List Nat)
    (ptr : Binding) (flags : Flags)
    (hmpb : s.multiParentBorrows root = none)
    (hp : s.pointers root = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) [⟨.borrowed, .chainRead root links⟩] ∧
      callArgVerdict s [⟨.borrowed, .chainRead root links⟩] = .unsafeVerdict :=
  released_admitted_actual_accuses s [⟨.borrowed, .chainRead root links⟩]
    ⟨.borrowed, .chainRead root links⟩ site ptr flags
    (by simp) rfl hmpb hp hu ht (Or.inl hun) hd hr hrel

theorem released_memberAddress_accuses (s : State) (base site : Nat) (ptr : Binding) (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) [⟨.borrowed, .memberAddress base⟩] ∧
      callArgVerdict s [⟨.borrowed, .memberAddress base⟩] = .unsafeVerdict :=
  released_admitted_actual_accuses s [⟨.borrowed, .memberAddress base⟩]
    ⟨.borrowed, .memberAddress base⟩ site ptr flags
    (by simp) rfl hmpb hp hu ht (Or.inl hun) hd hr hrel

theorem released_variadicTailRead_accuses (s : State) (base site : Nat) (ptr : Binding)
    (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) [⟨.tail, .variadicTailRead base⟩] ∧
      callArgVerdict s [⟨.tail, .variadicTailRead base⟩] = .unsafeVerdict :=
  released_admitted_actual_accuses s [⟨.tail, .variadicTailRead base⟩]
    ⟨.tail, .variadicTailRead base⟩ site ptr flags
    (by simp) rfl hmpb hp hu ht (Or.inl hun) hd hr hrel

theorem released_variadicTailAddress_accuses (s : State) (base site : Nat) (ptr : Binding)
    (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) [⟨.tail, .variadicTailAddress base⟩] ∧
      callArgVerdict s [⟨.tail, .variadicTailAddress base⟩] = .unsafeVerdict :=
  released_admitted_actual_accuses s [⟨.tail, .variadicTailAddress base⟩]
    ⟨.tail, .variadicTailAddress base⟩ site ptr flags
    (by simp) rfl hmpb hp hu ht (Or.inl hun) hd hr hrel

theorem branch_joined_partial_release_callArg_accuses (s : State) (a : CallArgActual) (site : Nat)
    (ptr : Binding) (fLive fRel : Flags)
    (hadm : a.admitted = true)
    (hmpb : s.multiParentBorrows a.form.dereferencedBase = none)
    (hp : s.pointers a.form.dereferencedBase = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some (joinFlags fLive fRel))
    (hrel : fRel.released = true) :
    .useAfterRelease site ∈ accuseCallArgument (some s) [a] ∧
      callArgVerdict s [a] = .unsafeVerdict := by
  apply released_admitted_actual_accuses s [a] a site ptr (joinFlags fLive fRel)
    (by simp) hadm hmpb hp hu ht (Or.inl hun) hd hr
  simp [joinFlags, hrel]

/-! ## Safe controls and fail-closed non-accusing controls -/

theorem live_callArg_never_accuses (s : State) (a : CallArgActual) (site : Nat) (ptr : Binding)
    (hadm : a.admitted = true)
    (hmpb : s.multiParentBorrows a.form.dereferencedBase = none)
    (hp : s.pointers a.form.dereferencedBase = some ptr)
    (hu : ptr.unknown = false)
    (hnull : ptr.mayBeNull = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hr : s.resources site = some ⟨true, false, false⟩) :
    accuseCallArgument (some s) [a] = [] ∧ callArgVerdict s [a] = .safe := by
  have hrep : reportBase s a.form.dereferencedBase = none :=
    QCore.IndirectScalarAccusingArm.live_base_never_accuses s a.form.dereferencedBase site ptr
      hmpb hp ht hr
  have hacc : accuseCallArgument (some s) [a] = [] := by
    simp [accuseCallArgument, reportIndirectScalarViolations, lowerCallArgReads,
      QCore.IndirectScalarAccusingArm.instructionBases, hadm, hrep]
  have hres : baseResolves s a.form.dereferencedBase = true := by
    simp [baseResolves, hmpb, hp, hu, hnull, ht, hun, hr]
  exact ⟨hacc, by simp [callArgVerdict, hacc, hasUseAfterRelease, hadm, hres]⟩

theorem reallocated_callArg_never_accuses (s : State) (a : CallArgActual) (newSite : Nat)
    (hadm : a.admitted = true) :
    accuseCallArgument (some (rebindFresh s a.form.dereferencedBase newSite)) [a] = [] ∧
      callArgVerdict (rebindFresh s a.form.dereferencedBase newSite) [a] = .safe := by
  have hrep : reportBase (rebindFresh s a.form.dereferencedBase newSite) a.form.dereferencedBase =
      none :=
    QCore.IndirectScalarAccusingArm.reallocated_base_never_accuses s a.form.dereferencedBase newSite
  have hacc : accuseCallArgument (some (rebindFresh s a.form.dereferencedBase newSite)) [a] = [] := by
    simp [accuseCallArgument, reportIndirectScalarViolations, lowerCallArgReads,
      QCore.IndirectScalarAccusingArm.instructionBases, hadm, hrep]
  have hres : baseResolves (rebindFresh s a.form.dereferencedBase newSite) a.form.dereferencedBase =
      true := by
    simp [baseResolves, rebindFresh]
  exact ⟨hacc, by simp [callArgVerdict, hacc, hasUseAfterRelease, hadm, hres]⟩

theorem nullable_live_callArg_refuses_without_accusing (s : State) (a : CallArgActual) (site : Nat)
    (ptr : Binding)
    (hadm : a.admitted = true)
    (hmpb : s.multiParentBorrows a.form.dereferencedBase = none)
    (hp : s.pointers a.form.dereferencedBase = some ptr)
    (hnull : ptr.mayBeNull = true)
    (ht : ptr.targets = [site])
    (hr : s.resources site = some ⟨true, false, false⟩) :
    accuseCallArgument (some s) [a] = [] ∧ callArgVerdict s [a] = .unknown := by
  have hrep : reportBase s a.form.dereferencedBase = none :=
    QCore.IndirectScalarAccusingArm.live_base_never_accuses s a.form.dereferencedBase site ptr
      hmpb hp ht hr
  have hacc : accuseCallArgument (some s) [a] = [] := by
    simp [accuseCallArgument, reportIndirectScalarViolations, lowerCallArgReads,
      QCore.IndirectScalarAccusingArm.instructionBases, hadm, hrep]
  have hres : baseResolves s a.form.dereferencedBase = false := by
    simp [baseResolves, hmpb, hp, hnull]
  exact ⟨hacc, by simp [callArgVerdict, hacc, hasUseAfterRelease, hadm, hres]⟩

theorem ambiguous_callArg_refuses_without_accusing (s : State) (a : CallArgActual)
    (x y : Nat) (rest : List Nat) (ptr : Binding)
    (hadm : a.admitted = true)
    (hmpb : s.multiParentBorrows a.form.dereferencedBase = none)
    (hp : s.pointers a.form.dereferencedBase = some ptr)
    (ht : ptr.targets = x :: y :: rest) :
    accuseCallArgument (some s) [a] = [] ∧ callArgVerdict s [a] = .unknown := by
  have hrep : reportBase s a.form.dereferencedBase = none :=
    QCore.IndirectScalarAccusingArm.ambiguous_base_never_accuses s a.form.dereferencedBase
      x y rest ptr hmpb hp ht
  have hacc : accuseCallArgument (some s) [a] = [] := by
    simp [accuseCallArgument, reportIndirectScalarViolations, lowerCallArgReads,
      QCore.IndirectScalarAccusingArm.instructionBases, hadm, hrep]
  have hres : baseResolves s a.form.dereferencedBase = false := by
    simp only [baseResolves, hmpb, hp, ht]
    cases ptr.mayBeNull <;> simp
  exact ⟨hacc, by simp [callArgVerdict, hacc, hasUseAfterRelease, hadm, hres]⟩

theorem custody_position_never_admitted_for_callArg (a : CallArgActual)
    (hcust : a.position.takesCustody = true) :
    a.admitted = false :=
  QCore.CallArgumentAccess.a_custody_position_never_admits a.position hcust

/-! ## Non-vacuity witnesses -/

def nullableLiveState : State :=
  { QCore.IndirectScalarAccusingArm.baseLiveState with
    pointers := fun n => if n = 0 then some ⟨[7], false, true, .identity⟩ else none }

theorem witness_directDeref_released_accuses :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.releasedState)
        [⟨.borrowed, .directDeref 0⟩] = [.useAfterRelease 7] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.releasedState
        [⟨.borrowed, .directDeref 0⟩] = .unsafeVerdict := by
  decide

theorem witness_memberRead_released_accuses :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.releasedState)
        [⟨.borrowed, .memberRead 0⟩] = [.useAfterRelease 7] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.releasedState
        [⟨.borrowed, .memberRead 0⟩] = .unsafeVerdict := by
  decide

theorem witness_chainRead_released_accuses :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.releasedState)
        [⟨.borrowed, .chainRead 0 [1]⟩] = [.useAfterRelease 7] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.releasedState
        [⟨.borrowed, .chainRead 0 [1]⟩] = .unsafeVerdict := by
  decide

theorem witness_memberAddress_released_accuses :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.releasedState)
        [⟨.borrowed, .memberAddress 0⟩] = [.useAfterRelease 7] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.releasedState
        [⟨.borrowed, .memberAddress 0⟩] = .unsafeVerdict := by
  decide

theorem witness_variadicTail_released_accuses :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.releasedState)
        [⟨.tail, .variadicTailRead 0⟩] = [.useAfterRelease 7] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.releasedState
        [⟨.tail, .variadicTailRead 0⟩] = .unsafeVerdict := by
  decide

theorem witness_branchJoined_released_accuses :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.branchJoinedState)
        [⟨.borrowed, .memberRead 0⟩] = [.useAfterRelease 7] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.branchJoinedState
        [⟨.borrowed, .memberRead 0⟩] = .unsafeVerdict := by
  decide

theorem witness_live_safe :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.baseLiveState)
        [⟨.borrowed, .memberRead 0⟩, ⟨.borrowed, .memberAddress 0⟩,
         ⟨.tail, .variadicTailRead 0⟩] = [] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.baseLiveState
        [⟨.borrowed, .memberRead 0⟩, ⟨.borrowed, .memberAddress 0⟩,
         ⟨.tail, .variadicTailRead 0⟩] = .safe := by
  decide

theorem witness_reallocated_safe :
    accuseCallArgument (some (rebindFresh QCore.IndirectScalarAccusingArm.releasedState 0 9))
        [⟨.borrowed, .memberRead 0⟩] = [] ∧
      callArgVerdict (rebindFresh QCore.IndirectScalarAccusingArm.releasedState 0 9)
        [⟨.borrowed, .memberRead 0⟩] = .safe := by
  decide

theorem witness_nullable_unknown_not_accused :
    accuseCallArgument (some nullableLiveState) [⟨.borrowed, .memberRead 0⟩] = [] ∧
      callArgVerdict nullableLiveState [⟨.borrowed, .memberRead 0⟩] = .unknown := by
  decide

theorem witness_ambiguous_unknown_not_accused :
    accuseCallArgument (some QCore.IndirectScalarAccusingArm.ambiguousReleasedState)
        [⟨.borrowed, .memberRead 0⟩] = [] ∧
      callArgVerdict QCore.IndirectScalarAccusingArm.ambiguousReleasedState
        [⟨.borrowed, .memberRead 0⟩] = .unknown := by
  decide

end QCore.CallArgumentAccusingArm
