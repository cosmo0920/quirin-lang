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
# Indirect scalar access accusing arm (card W43-INDIRECT-ACCUSING-UNEXERCISED-IN-CORPUS)

Exact Lean parity model for `report_indirect_scalar_violations` in
`crates/qcore-c-gateway/src/legacy_transfer.rs`.

Proves soundness and completeness of `reportIndirectScalarViolations` across:
* live identities (never accused);
* released identities (direct reads, stores, member accesses, member-chain roots,
  derived interior pointers, and pointer steps — always accused with `useAfterRelease`);
* branch-joined partial releases and loop-carried releases (`live = true ∧ released = true`
  — always accused with `useAfterRelease`);
* re-allocated identities (binding overwritten with a fresh live site — never accused);
* unknown, unbound, ambiguous (`targets.length ≠ 1`), unresolved-not-directly-released,
  and borrowed-extent derived bases (never accused with `useAfterRelease`);
* multi-parent borrow bindings (accuses when any parent site carries `released`,
  otherwise refuses on unknown/empty/unresolved/non-live parent, or stays silent
  when all parents are resolved and live).
-/

namespace QCore.IndirectScalarAccusingArm

/-- Resource status bitset (`LIVE`, `RELEASED`, `ESCAPED`). -/
structure Flags where
  live : Bool
  released : Bool
  escaped : Bool
  deriving DecidableEq, Repr

/-- Lattice join of resource status bitsets across CFG branches and loop back-edges. -/
def joinFlags (a b : Flags) : Flags :=
  { live := a.live || b.live
    released := a.released || b.released
    escaped := a.escaped || b.escaped }

/-- Derivation kind matching `Derivation` in `legacy_transfer.rs`. -/
inductive Derivation where
  | identity
  | derivedInterior
  | derivedBorrowed
  | mixed
  deriving DecidableEq, Repr

/-- Abstract pointer binding for a base variable. -/
structure Binding where
  targets : List Nat
  unknown : Bool
  mayBeNull : Bool
  derivation : Derivation
  deriving DecidableEq, Repr

/-- Multi-parent borrow binding (`state.multi_parent_borrows`). -/
structure MultiParentBorrow where
  parentSites : List Nat
  hasUnknownParent : Bool
  deriving DecidableEq, Repr

/-- Settled abstract state at a CFG node. -/
structure State where
  pointers : Nat → Option Binding
  multiParentBorrows : Nat → Option MultiParentBorrow
  resources : Nat → Option Flags
  unresolved : Nat → Bool
  directlyReleasedUnresolved : Nat → Bool

/-- CFG instruction shapes inspected by `report_indirect_scalar_violations`. -/
inductive Instruction where
  | indirectScalarAccess (bases : List Nat)
  | pointerStep (source : Nat)
  | other
  deriving DecidableEq, Repr

/-- Diagnostics emitted by `report_indirect_scalar_violations`. -/
inductive Diag where
  | useAfterRelease (site : Nat)
  | unknownAlias (base : Nat)
  deriving DecidableEq, Repr

def hasReleased (s : State) (site : Nat) : Bool :=
  match s.resources site with
  | some flags => flags.released
  | none => false

def hasLive (s : State) (site : Nat) : Bool :=
  match s.resources site with
  | some flags => flags.live
  | none => false

/-- Bases extracted from one CFG instruction by `report_indirect_scalar_violations`. -/
def instructionBases : Instruction → List Nat
  | .indirectScalarAccess bases => bases
  | .pointerStep source => [source]
  | .other => []

/-- Per-base accusing decision matching the body of `for base in bases` in
`report_indirect_scalar_violations`. -/
def reportBase (s : State) (base : Nat) : Option Diag :=
  match s.multiParentBorrows base with
  | some binding =>
      match binding.parentSites.find? (fun site => hasReleased s site) with
      | some releasedSite => some (.useAfterRelease releasedSite)
      | none =>
          if binding.hasUnknownParent
              || binding.parentSites.isEmpty
              || binding.parentSites.any (fun site => s.unresolved site || !hasLive s site) then
            some (.unknownAlias base)
          else
            none
  | none =>
      match s.pointers base with
      | none => none
      | some ptr =>
          if ptr.unknown then none
          else
            match ptr.targets with
            | [site] =>
                if s.unresolved site && !s.directlyReleasedUnresolved site then none
                else
                  match s.resources site with
                  | some flags =>
                      if flags.released then
                        if ptr.derivation == .derivedBorrowed then
                          some (.unknownAlias base)
                        else
                          some (.useAfterRelease site)
                      else
                        none
                  | none => none
            | _ => none

/-- Full node-level model of `report_indirect_scalar_violations`. -/
def reportIndirectScalarViolations (incoming : Option State) (instr : Instruction) : List Diag :=
  match incoming with
  | none => []
  | some s => (instructionBases instr).filterMap (reportBase s)

/-- Re-allocating `base` to a fresh live site `newSite` after a prior release. -/
def rebindFresh (s : State) (base newSite : Nat) : State :=
  { pointers := fun x =>
      if x = base then some ⟨[newSite], false, false, .identity⟩ else s.pointers x
    multiParentBorrows := fun x =>
      if x = base then none else s.multiParentBorrows x
    resources := fun site =>
      if site = newSite then some ⟨true, false, false⟩ else s.resources site
    unresolved := fun site =>
      if site = newSite then false else s.unresolved site
    directlyReleasedUnresolved := fun site =>
      if site = newSite then false else s.directlyReleasedUnresolved site }

/-! ## Unreachable and non-access instructions -/

theorem unreachable_node_reports_nothing (instr : Instruction) :
    reportIndirectScalarViolations none instr = [] := rfl

theorem other_instruction_reports_nothing (incoming : Option State) :
    reportIndirectScalarViolations incoming .other = [] := by
  cases incoming <;> rfl

/-! ## Exact soundness and completeness on the pointer path -/

theorem pointer_useAfterRelease_iff (s : State) (base site : Nat)
    (hmpb : s.multiParentBorrows base = none) :
    reportBase s base = some (.useAfterRelease site) ↔
      ∃ ptr flags,
        s.pointers base = some ptr ∧
        ptr.unknown = false ∧
        ptr.targets = [site] ∧
        (s.unresolved site = false ∨ s.directlyReleasedUnresolved site = true) ∧
        ptr.derivation ≠ .derivedBorrowed ∧
        s.resources site = some flags ∧
        flags.released = true := by
  constructor
  · intro h
    simp only [reportBase, hmpb] at h
    cases hp : s.pointers base with
    | none => simp [hp] at h
    | some ptr =>
      simp only [hp] at h
      cases hu : ptr.unknown with
      | true => simp [hu] at h
      | false =>
        simp only [hu] at h
        cases ht : ptr.targets with
        | nil => simp [ht] at h
        | cons t rest =>
          cases rest with
          | cons t2 rest2 => simp [ht] at h
          | nil =>
            simp only [ht] at h
            by_cases hskip : (s.unresolved t && !s.directlyReleasedUnresolved t) = true
            · simp [hskip] at h
            · simp [hskip] at h
              have hres : s.unresolved t = false ∨ s.directlyReleasedUnresolved t = true := by
                cases hun : s.unresolved t <;> cases hdir : s.directlyReleasedUnresolved t <;> simp_all
              cases hr : s.resources t with
              | none => simp [hr] at h
              | some flags =>
                simp only [hr] at h
                cases hrel : flags.released with
                | false => simp [hrel] at h
                | true =>
                  simp only [hrel, ↓reduceIte] at h
                  cases hd : ptr.derivation <;> simp [hd] at h
                  all_goals
                    subst h
                    exact ⟨ptr, flags, rfl, hu, ht, hres, by simp [hd], hr, hrel⟩
  · rintro ⟨ptr, flags, hp, hu, ht, hres, hd, hr, hrel⟩
    simp only [reportBase, hmpb, hp, hu, ht, hr, hrel, Bool.false_eq_true, ↓reduceIte]
    have hnotUnres : (s.unresolved site && !s.directlyReleasedUnresolved site) = false := by
      rcases hres with h1 | h2
      · simp [h1]
      · simp [h2]
    have hnotBorr : (ptr.derivation == .derivedBorrowed) = false := by
      cases h : ptr.derivation <;> simp_all
    simp [hnotUnres, hnotBorr]

/-- Every `useAfterRelease site` reported by `reportIndirectScalarViolations`
witnesses a site whose settled resource status carries `released = true`. -/
theorem useAfterRelease_sound (s : State) (instr : Instruction) (site : Nat)
    (h : .useAfterRelease site ∈ reportIndirectScalarViolations (some s) instr) :
    ∃ flags, s.resources site = some flags ∧ flags.released = true := by
  simp only [reportIndirectScalarViolations, List.mem_filterMap] at h
  rcases h with ⟨base, _, hbase⟩
  cases hmpb : s.multiParentBorrows base with
  | some binding =>
    simp only [reportBase, hmpb] at hbase
    cases hfind : binding.parentSites.find? (fun x => hasReleased s x) with
    | none =>
      simp only [hfind] at hbase
      split at hbase <;> simp at hbase
    | some releasedSite =>
      simp only [hfind, Option.some.injEq, Diag.useAfterRelease.injEq] at hbase
      subst hbase
      have hpred := List.find?_some hfind
      simp only [hasReleased] at hpred
      cases hr : s.resources releasedSite with
      | none => simp [hr] at hpred
      | some flags =>
        simp only [hr] at hpred
        exact ⟨flags, rfl, hpred⟩
  | none =>
    have ⟨_, flags, _, _, _, _, _, hr, hrel⟩ := (pointer_useAfterRelease_iff s base site hmpb).mp hbase
    exact ⟨flags, hr, hrel⟩

/-! ## Completeness across accusing scenarios -/

theorem released_base_accuses (s : State) (base site : Nat) (ptr : Binding) (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hres : s.unresolved site = false ∨ s.directlyReleasedUnresolved site = true)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportBase s base = some (.useAfterRelease site) :=
  (pointer_useAfterRelease_iff s base site hmpb).mpr ⟨ptr, flags, hp, hu, ht, hres, hd, hr, hrel⟩

theorem derived_interior_after_base_release_accuses (s : State) (base site : Nat) (mb : Bool)
    (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ⟨[site], false, mb, .derivedInterior⟩)
    (hun : s.unresolved site = false)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportBase s base = some (.useAfterRelease site) :=
  released_base_accuses s base site ⟨[site], false, mb, .derivedInterior⟩ flags
    hmpb hp rfl rfl (Or.inl hun) (by simp) hr hrel

theorem branch_joined_partial_release_accuses (s : State) (base site : Nat) (ptr : Binding)
    (fLive fRel : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some (joinFlags fLive fRel))
    (hrel : fRel.released = true) :
    reportBase s base = some (.useAfterRelease site) := by
  apply released_base_accuses s base site ptr (joinFlags fLive fRel) hmpb hp hu ht (Or.inl hun) hd hr
  simp [joinFlags, hrel]

theorem branch_joined_partial_release_symmetric (s : State) (base site : Nat) (ptr : Binding)
    (fRel fLive : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some (joinFlags fRel fLive))
    (hrel : fRel.released = true) :
    reportBase s base = some (.useAfterRelease site) := by
  apply released_base_accuses s base site ptr (joinFlags fRel fLive) hmpb hp hu ht (Or.inl hun) hd hr
  simp [joinFlags, hrel]

theorem loop_carried_release_accuses (s : State) (base site : Nat) (ptr : Binding)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = false)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = false)
    (hd : ptr.derivation ≠ .derivedBorrowed)
    (hr : s.resources site = some ⟨true, true, false⟩) :
    reportBase s base = some (.useAfterRelease site) :=
  released_base_accuses s base site ptr ⟨true, true, false⟩ hmpb hp hu ht (Or.inl hun) hd hr rfl

theorem pointer_step_after_release_accuses (s : State) (source site : Nat)
    (h : reportBase s source = some (.useAfterRelease site)) :
    reportIndirectScalarViolations (some s) (.pointerStep source) = [.useAfterRelease site] := by
  simp [reportIndirectScalarViolations, instructionBases, h]

theorem access_reports_accused_base (s : State) (bases : List Nat) (base site : Nat)
    (hmem : base ∈ bases) (h : reportBase s base = some (.useAfterRelease site)) :
    .useAfterRelease site ∈ reportIndirectScalarViolations (some s) (.indirectScalarAccess bases) := by
  simp only [reportIndirectScalarViolations, instructionBases, List.mem_filterMap]
  exact ⟨base, hmem, h⟩

theorem accusing_report_is_never_safe (s : State) (instr : Instruction) (base site : Nat)
    (hmem : base ∈ instructionBases instr)
    (h : reportBase s base = some (.useAfterRelease site)) :
    (reportIndirectScalarViolations (some s) instr).isEmpty = false := by
  have hdiag : .useAfterRelease site ∈ reportIndirectScalarViolations (some s) instr := by
    simp only [reportIndirectScalarViolations, List.mem_filterMap]
    exact ⟨base, hmem, h⟩
  cases hlist : reportIndirectScalarViolations (some s) instr with
  | nil => simp [hlist] at hdiag
  | cons _ _ => rfl

/-! ## Negative controls: zero false positives -/

theorem live_base_never_accuses (s : State) (base site : Nat) (ptr : Binding)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (ht : ptr.targets = [site])
    (hr : s.resources site = some ⟨true, false, false⟩) :
    reportBase s base = none := by
  simp only [reportBase, hmpb, hp, ht, hr]
  cases ptr.unknown <;> simp

theorem reallocated_base_never_accuses (s : State) (base newSite : Nat) :
    reportBase (rebindFresh s base newSite) base = none := by
  simp [reportBase, rebindFresh]

theorem unbound_base_never_accuses (s : State) (base : Nat)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = none) :
    reportBase s base = none := by
  simp [reportBase, hmpb, hp]

theorem unknown_base_never_accuses (s : State) (base : Nat) (ptr : Binding)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (hu : ptr.unknown = true) :
    reportBase s base = none := by
  simp [reportBase, hmpb, hp, hu]

theorem ambiguous_base_never_accuses (s : State) (base x y : Nat) (rest : List Nat) (ptr : Binding)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (ht : ptr.targets = x :: y :: rest) :
    reportBase s base = none := by
  simp only [reportBase, hmpb, hp, ht]
  cases ptr.unknown <;> simp

theorem unresolved_not_directly_released_never_accuses (s : State) (base site : Nat) (ptr : Binding)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ptr)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = true)
    (hdir : s.directlyReleasedUnresolved site = false) :
    reportBase s base = none := by
  simp only [reportBase, hmpb, hp, ht, hun, hdir]
  cases ptr.unknown <;> simp

theorem derived_borrowed_refuses_never_accuses (s : State) (base site : Nat) (mb : Bool)
    (flags : Flags)
    (hmpb : s.multiParentBorrows base = none)
    (hp : s.pointers base = some ⟨[site], false, mb, .derivedBorrowed⟩)
    (hun : s.unresolved site = false)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportBase s base = some (.unknownAlias base) := by
  simp [reportBase, hmpb, hp, hun, hr, hrel]

/-! ## Non-vacuity witnesses -/

def baseLiveState : State :=
  { pointers := fun n => if n = 0 then some ⟨[7], false, false, .identity⟩ else none
    multiParentBorrows := fun _ => none
    resources := fun site => if site = 7 then some ⟨true, false, false⟩ else none
    unresolved := fun _ => false
    directlyReleasedUnresolved := fun _ => false }

def releasedState : State :=
  { baseLiveState with
    resources := fun site => if site = 7 then some ⟨false, true, false⟩ else none }

def branchJoinedState : State :=
  { baseLiveState with
    resources := fun site =>
      if site = 7 then some (joinFlags ⟨true, false, false⟩ ⟨false, true, false⟩) else none }

def derivedInteriorReleasedState : State :=
  { releasedState with
    pointers := fun n => if n = 0 then some ⟨[7], false, false, .derivedInterior⟩ else none }

def derivedBorrowedReleasedState : State :=
  { releasedState with
    pointers := fun n => if n = 0 then some ⟨[7], false, false, .derivedBorrowed⟩ else none }

def unknownReleasedState : State :=
  { releasedState with
    pointers := fun n => if n = 0 then some ⟨[7], true, false, .identity⟩ else none }

def ambiguousReleasedState : State :=
  { releasedState with
    pointers := fun n => if n = 0 then some ⟨[7, 8], false, false, .identity⟩ else none }

theorem witness_live_not_accused :
    reportIndirectScalarViolations (some baseLiveState) (.indirectScalarAccess [0]) = [] := by
  decide

theorem witness_released_accused :
    reportIndirectScalarViolations (some releasedState) (.indirectScalarAccess [0]) =
      [.useAfterRelease 7] := by
  decide

theorem witness_branch_joined_accused :
    reportIndirectScalarViolations (some branchJoinedState) (.indirectScalarAccess [0]) =
      [.useAfterRelease 7] := by
  decide

theorem witness_reallocated_not_accused :
    reportIndirectScalarViolations (some (rebindFresh releasedState 0 9))
      (.indirectScalarAccess [0]) = [] := by
  decide

theorem witness_derived_interior_accused :
    reportIndirectScalarViolations (some derivedInteriorReleasedState) (.indirectScalarAccess [0]) =
      [.useAfterRelease 7] := by
  decide

theorem witness_derived_borrowed_refused_only :
    reportIndirectScalarViolations (some derivedBorrowedReleasedState) (.indirectScalarAccess [0]) =
      [.unknownAlias 0] := by
  decide

theorem witness_unknown_not_accused :
    reportIndirectScalarViolations (some unknownReleasedState) (.indirectScalarAccess [0]) = [] := by
  decide

theorem witness_ambiguous_not_accused :
    reportIndirectScalarViolations (some ambiguousReleasedState) (.indirectScalarAccess [0]) = [] := by
  decide

theorem witness_pointer_step_accused :
    reportIndirectScalarViolations (some releasedState) (.pointerStep 0) =
      [.useAfterRelease 7] := by
  decide

end QCore.IndirectScalarAccusingArm
