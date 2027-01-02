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

import QCore.IndexTraversal

/-!
# Stepped pointer accusing arms (card W43-INDEX-TRAVERSAL-ACCUSING-UNEXERCISED-IN-CORPUS)

Exact Lean 4 parity model for both accusing arms of card W43-INDEX-TRAVERSAL in
`crates/qcore-c-gateway/src/legacy_transfer.rs`:

* **`InvalidRelease`** via `report_derived_pointer_violations` and
  `derived_release_is_accusable`: releasing a known, single-target,
  forward-stepped interior pointer (`Stepped.forward`) whose base is not yet
  released emits `InvalidRelease`, and every admitted concrete offset is
  strictly positive (`o ≠ 0`).
* **`UseAfterRelease`** via `report_derived_pointer_violations` (borrowed or
  custody call on a stepped pointer) and `report_indirect_scalar_violations`
  (typed read, condition read, subscript, store, or step on a stepped pointer)
  when the base carries `RELEASED` on any reaching path (including
  branch-joined partial releases and `Stepped.any` pointers).
* **Safe controls**: using a stepped pointer while its base is live emits no
  violation.
* **Fail-closed negative controls**: a pointer that may still sit at its base
  (`Stepped.any` from a conditional step, loop starting at `base`, or backward
  step), an unknown or ambiguous (`targets.length ≠ 1`) pointer, or a
  non-arena `DerivedExtent.borrowed` pointer is never falsely accused.
-/

namespace QCore.IndexTraversalAccusingArm

open QCore.IndexTraversal (Stepped ExitExtent ExitDerivation exitStep exitJoin admits)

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

/-- Parameter mode at a call or release site (`ResourceParameterMode`). -/
inductive ParamMode where
  | borrowed
  | released
  | releasedIfHeap
  | consumed
  | out
  deriving DecidableEq, Repr

def ParamMode.isRelease : ParamMode → Bool
  | .released => true
  | .releasedIfHeap => true
  | _ => false

/-- Abstract pointer binding for a local variable. -/
structure Binding where
  targets : List Nat
  unknown : Bool
  mayBeNull : Bool
  derivation : ExitDerivation
  deriving DecidableEq, Repr

/-- Settled abstract state at a CFG node. -/
structure State where
  pointers : Nat → Option Binding
  resources : Nat → Option Flags
  unresolved : Nat → Bool
  directlyReleasedUnresolved : Nat → Bool
  arenaBorrowed : Nat → Bool

/-- Diagnostics emitted by the accusing passes. -/
inductive Diag where
  | invalidRelease (site : Nat)
  | useAfterRelease (site : Nat)
  | unknownAlias (place : Nat)
  deriving DecidableEq, Repr

/-- Step a pointer binding (`LegacyInstruction::PointerStep`). -/
def stepBinding (ptr : Binding) (forward : Bool) : Binding :=
  { ptr with derivation := exitStep ptr.derivation forward }

/-- Join two single-target bindings for the same site across a CFG merge. -/
def joinBinding (a b : Binding) : Binding :=
  { targets := if a.targets == b.targets then a.targets else a.targets ++ b.targets
    unknown := a.unknown || b.unknown
    mayBeNull := a.mayBeNull || b.mayBeNull
    derivation := exitJoin a.derivation b.derivation }

/-- Exact model of `derived_release_is_accusable` in `legacy_transfer.rs`. -/
def derivedReleaseIsAccusable (mode : ParamMode) (ptr : Binding) : Bool :=
  mode.isRelease &&
    match ptr.derivation with
    | .derived .interior .no => !ptr.unknown && ptr.targets.length == 1
    | .derived .interior .forward => !ptr.unknown && ptr.targets.length == 1
    | _ => false

/-- Exact model of the derived-pointer arm of `report_derived_pointer_violations`
in `legacy_transfer.rs` (for non-`Out` parameter modes). -/
def reportDerivedUse (s : State) (mode : ParamMode) (place : Nat) : Option Diag :=
  if mode = .out then
    none
  else
    match s.pointers place with
    | none => none
    | some ptr =>
        match ptr.derivation with
        | .derived ext _ =>
            if ptr.unknown then none
            else
              match ptr.targets with
              | [site] =>
                  match s.resources site with
                  | none => none
                  | some flags =>
                      if flags.released = true ∧ ext = .borrowed then
                        if s.arenaBorrowed place then
                          some (.useAfterRelease site)
                        else
                          some (.unknownAlias place)
                      else if flags.released then
                        some (.useAfterRelease site)
                      else if derivedReleaseIsAccusable mode ptr then
                        some (.invalidRelease site)
                      else
                        none
              | _ => none
        | _ => none

/-- Exact model of the pointer arm of `report_indirect_scalar_violations`
in `legacy_transfer.rs` (for typed reads, conditions, subscripts, stores, and steps). -/
def reportIndirectUse (s : State) (base : Nat) : Option Diag :=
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
              | none => none
              | some flags =>
                  if flags.released then
                    match ptr.derivation with
                    | .derived .borrowed _ => some (.unknownAlias base)
                    | _ => some (.useAfterRelease site)
                  else
                    none
        | _ => none

/-! ## Exact characterizations -/

theorem derived_invalidRelease_iff (s : State) (mode : ParamMode) (place site : Nat) :
    reportDerivedUse s mode place = some (.invalidRelease site) ↔
      mode.isRelease = true ∧
      ∃ ptr flags st,
        s.pointers place = some ptr ∧
        ptr.unknown = false ∧
        ptr.targets = [site] ∧
        ptr.derivation = .derived .interior st ∧
        (st = .no ∨ st = .forward) ∧
        s.resources site = some flags ∧
        flags.released = false := by
  constructor
  · intro h
    unfold reportDerivedUse at h
    cases mode with
    | out => simp at h
    | borrowed | released | releasedIfHeap | consumed =>
      simp only [reduceCtorEq, ↓reduceIte] at h
      cases hp : s.pointers place with
      | none => simp [hp] at h
      | some ptr =>
        simp only [hp] at h
        cases hd : ptr.derivation with
        | identity => simp [hd] at h
        | mixed => simp [hd] at h
        | derived ext st =>
          simp only [hd] at h
          cases hu : ptr.unknown with
          | true => simp [hu] at h
          | false =>
            simp only [hu, Bool.false_eq_true, ↓reduceIte] at h
            cases ht : ptr.targets with
            | nil => simp [ht] at h
            | cons t rest =>
              cases rest with
              | cons _ _ => simp [ht] at h
              | nil =>
                simp only [ht] at h
                cases hr : s.resources t with
                | none => simp [hr] at h
                | some flags =>
                  simp only [hr] at h
                  cases hrel : flags.released with
                  | true =>
                    cases hext : ext with
                    | borrowed =>
                      cases ha : s.arenaBorrowed place <;> simp [hrel, hext, ha] at h
                    | exact | interior =>
                      simp [hrel, hext] at h
                  | false =>
                    simp only [hrel, Bool.false_eq_true, false_and, ↓reduceIte] at h
                    split at h
                    · rename_i hacc
                      simp only [Option.some.injEq, Diag.invalidRelease.injEq] at h
                      subst h
                      simp only [derivedReleaseIsAccusable, ParamMode.isRelease, hd, hu, ht,
                        List.length_singleton, beq_self_eq_true, Bool.not_false, Bool.and_true,
                        Bool.false_and, Bool.true_and] at hacc
                      cases ext <;> cases st <;> simp at hacc
                      all_goals
                        exact ⟨rfl, ptr, flags, _, rfl, hu, ht, hd, by simp, hr, hrel⟩
                    · simp at h
  · rintro ⟨hmode, ptr, flags, st, hp, hu, ht, hd, hst, hr, hrel⟩
    have hnotOut : mode ≠ .out := by
      cases mode <;> simp_all [ParamMode.isRelease]
    have hacc : derivedReleaseIsAccusable mode ptr = true := by
      rcases hst with rfl | rfl <;>
        simp [derivedReleaseIsAccusable, hmode, hd, hu, ht]
    simp [reportDerivedUse, hnotOut, hp, hd, hu, ht, hr, hrel, hacc]

theorem derived_useAfterRelease_iff (s : State) (mode : ParamMode) (place site : Nat) :
    reportDerivedUse s mode place = some (.useAfterRelease site) ↔
      mode ≠ .out ∧
      ∃ ptr flags ext st,
        s.pointers place = some ptr ∧
        ptr.unknown = false ∧
        ptr.targets = [site] ∧
        ptr.derivation = .derived ext st ∧
        s.resources site = some flags ∧
        flags.released = true ∧
        (ext ≠ .borrowed ∨ s.arenaBorrowed place = true) := by
  constructor
  · intro h
    unfold reportDerivedUse at h
    cases mode with
    | out => simp at h
    | borrowed | released | releasedIfHeap | consumed =>
      simp only [reduceCtorEq, ↓reduceIte] at h
      cases hp : s.pointers place with
      | none => simp [hp] at h
      | some ptr =>
        simp only [hp] at h
        cases hd : ptr.derivation with
        | identity => simp [hd] at h
        | mixed => simp [hd] at h
        | derived ext st =>
          simp only [hd] at h
          cases hu : ptr.unknown with
          | true => simp [hu] at h
          | false =>
            simp only [hu, Bool.false_eq_true, ↓reduceIte] at h
            cases ht : ptr.targets with
            | nil => simp [ht] at h
            | cons t rest =>
              cases rest with
              | cons _ _ => simp [ht] at h
              | nil =>
                simp only [ht] at h
                cases hr : s.resources t with
                | none => simp [hr] at h
                | some flags =>
                  simp only [hr] at h
                  cases hrel : flags.released with
                  | false =>
                    simp only [hrel, Bool.false_eq_true, false_and, ↓reduceIte] at h
                    split at h <;> simp at h
                  | true =>
                    cases hext : ext with
                    | borrowed =>
                      cases ha : s.arenaBorrowed place with
                      | false => simp [hrel, hext, ha] at h
                      | true =>
                        simp only [hrel, hext, ha, and_self, ↓reduceIte, Option.some.injEq,
                          Diag.useAfterRelease.injEq] at h
                        subst h
                        exact ⟨by simp, ptr, flags, ext, st, rfl, hu, ht, hd, hr, hrel,
                          Or.inr rfl⟩
                    | exact | interior =>
                      simp only [hrel, hext, reduceCtorEq, and_false, ↓reduceIte,
                        Option.some.injEq, Diag.useAfterRelease.injEq] at h
                      subst h
                      exact ⟨by simp, ptr, flags, ext, st, rfl, hu, ht, hd, hr, hrel,
                        Or.inl (by simp [hext])⟩
  · rintro ⟨hnotOut, ptr, flags, ext, st, hp, hu, ht, hd, hr, hrel, hborr⟩
    simp only [reportDerivedUse, hnotOut, hp, hd, hu, ht, hr, hrel, Bool.false_eq_true, ↓reduceIte]
    cases ext with
    | borrowed =>
      rcases hborr with hne | ha
      · exact absurd rfl hne
      · simp [ha]
    | exact | interior => simp

theorem indirect_useAfterRelease_iff (s : State) (base site : Nat) :
    reportIndirectUse s base = some (.useAfterRelease site) ↔
      ∃ ptr flags,
        s.pointers base = some ptr ∧
        ptr.unknown = false ∧
        ptr.targets = [site] ∧
        (s.unresolved site = false ∨ s.directlyReleasedUnresolved site = true) ∧
        (∀ st, ptr.derivation ≠ .derived .borrowed st) ∧
        s.resources site = some flags ∧
        flags.released = true := by
  constructor
  · intro h
    unfold reportIndirectUse at h
    cases hp : s.pointers base with
    | none => simp [hp] at h
    | some ptr =>
      simp only [hp] at h
      cases hu : ptr.unknown with
      | true => simp [hu] at h
      | false =>
        simp only [hu, Bool.false_eq_true, ↓reduceIte] at h
        cases ht : ptr.targets with
        | nil => simp [ht] at h
        | cons t rest =>
          cases rest with
          | cons _ _ => simp [ht] at h
          | nil =>
            simp only [ht] at h
            cases hskip : (s.unresolved t && !s.directlyReleasedUnresolved t) with
            | true => simp [hskip] at h
            | false =>
              simp only [hskip, Bool.false_eq_true, ↓reduceIte] at h
              have hres : s.unresolved t = false ∨ s.directlyReleasedUnresolved t = true := by
                cases hun : s.unresolved t <;> cases hdir : s.directlyReleasedUnresolved t <;>
                  simp_all
              cases hr : s.resources t with
              | none => simp [hr] at h
              | some flags =>
                simp only [hr] at h
                cases hrel : flags.released with
                | false => simp [hrel] at h
                | true =>
                  simp only [hrel, ↓reduceIte] at h
                  cases hd : ptr.derivation with
                  | derived ext st =>
                    cases ext with
                    | borrowed => simp [hd] at h
                    | exact | interior =>
                      simp only [hd, Option.some.injEq, Diag.useAfterRelease.injEq] at h
                      subst h
                      exact ⟨ptr, flags, rfl, hu, ht, hres, by intro s'; simp [hd], hr, hrel⟩
                  | identity | mixed =>
                    simp only [hd, Option.some.injEq, Diag.useAfterRelease.injEq] at h
                    subst h
                    exact ⟨ptr, flags, rfl, hu, ht, hres, by intro s'; simp [hd], hr, hrel⟩
  · rintro ⟨ptr, flags, hp, hu, ht, hres, hnb, hr, hrel⟩
    have hnotSkip : (s.unresolved site && !s.directlyReleasedUnresolved site) = false := by
      rcases hres with h1 | h2
      · simp [h1]
      · simp [h2]
    cases hd : ptr.derivation with
    | derived ext st =>
      cases ext with
      | borrowed => exact absurd hd (hnb st)
      | exact | interior =>
        simp [reportIndirectUse, hp, hu, ht, hnotSkip, hr, hrel, hd]
    | identity | mixed =>
      simp [reportIndirectUse, hp, hu, ht, hnotSkip, hr, hrel, hd]

/-! ## Soundness theorems -/

theorem invalidRelease_sound (s : State) (mode : ParamMode) (place site : Nat)
    (h : reportDerivedUse s mode place = some (.invalidRelease site)) :
    mode.isRelease = true ∧
    ∃ ptr flags st,
      s.pointers place = some ptr ∧
      ptr.derivation = .derived .interior st ∧
      (st = .no ∨ st = .forward) ∧
      s.resources site = some flags ∧
      flags.released = false := by
  rcases (derived_invalidRelease_iff s mode place site).mp h with
    ⟨hm, ptr, flags, st, hp, _, _, hd, hst, hr, hrel⟩
  exact ⟨hm, ptr, flags, st, hp, hd, hst, hr, hrel⟩

/-- Every forward-stepped `InvalidRelease` lies strictly after its base's start
in `QCore.IndexTraversal.admits`. -/
theorem forward_stepped_invalidRelease_offset_nonzero (c : Bool) (o : Nat)
    (hadm : admits (.derived .interior c .forward) o) :
    o ≠ 0 :=
  (QCore.IndexTraversal.a_forward_stepped_release_is_accusable_and_never_at_the_start c o hadm).2

theorem derived_useAfterRelease_sound (s : State) (mode : ParamMode) (place site : Nat)
    (h : reportDerivedUse s mode place = some (.useAfterRelease site)) :
    ∃ flags, s.resources site = some flags ∧ flags.released = true := by
  rcases (derived_useAfterRelease_iff s mode place site).mp h with
    ⟨_, _, flags, _, _, _, _, _, _, hr, hrel, _⟩
  exact ⟨flags, hr, hrel⟩

theorem indirect_useAfterRelease_sound (s : State) (base site : Nat)
    (h : reportIndirectUse s base = some (.useAfterRelease site)) :
    ∃ flags, s.resources site = some flags ∧ flags.released = true := by
  rcases (indirect_useAfterRelease_iff s base site).mp h with
    ⟨_, flags, _, _, _, _, _, hr, hrel⟩
  exact ⟨flags, hr, hrel⟩

/-- Releasing a forward-stepped pointer after its base was already released
reports `UseAfterRelease` rather than `InvalidRelease`. -/
theorem useAfterRelease_takes_precedence_over_invalidRelease
    (s : State) (mode : ParamMode) (place site : Nat) (mb : Bool) (flags : Flags)
    (hmode : mode.isRelease = true)
    (hp : s.pointers place = some ⟨[site], false, mb, .derived .interior .forward⟩)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportDerivedUse s mode place = some (.useAfterRelease site) := by
  have hnotOut : mode ≠ .out := by
    cases mode <;> simp_all [ParamMode.isRelease]
  exact (derived_useAfterRelease_iff s mode place site).mpr
    ⟨hnotOut, _, flags, .interior, .forward, hp, rfl, rfl, rfl, hr, hrel, Or.inl (by decide)⟩

/-! ## Completeness across accusing scenarios -/

/-- `p = base; p++; x_free(p);` or `p = base + 1; x_free(p);` accuses `InvalidRelease`. -/
theorem forward_stepped_release_accuses_invalidRelease
    (s : State) (mode : ParamMode) (place site : Nat) (mb : Bool) (flags : Flags)
    (hmode : mode.isRelease = true)
    (hp : s.pointers place = some (stepBinding ⟨[site], false, mb, .identity⟩ true))
    (hr : s.resources site = some flags)
    (hrel : flags.released = false) :
    reportDerivedUse s mode place = some (.invalidRelease site) :=
  (derived_invalidRelease_iff s mode place site).mpr
    ⟨hmode, _, flags, .forward, hp, rfl, rfl, rfl, Or.inr rfl, hr, hrel⟩

/-- `p = base + 1; while (*p) { p += 1; } x_free(p);`: the loop header joins
`Forward` with `step Forward true = Forward`, keeping `Forward` and accusing `InvalidRelease`. -/
theorem loop_forward_stepped_release_accuses_invalidRelease
    (s : State) (mode : ParamMode) (place site : Nat) (mb : Bool) (flags : Flags)
    (hmode : mode.isRelease = true)
    (hp : s.pointers place =
      some (joinBinding
        (stepBinding ⟨[site], false, mb, .identity⟩ true)
        (stepBinding (stepBinding ⟨[site], false, mb, .identity⟩ true) true)))
    (hr : s.resources site = some flags)
    (hrel : flags.released = false) :
    reportDerivedUse s mode place = some (.invalidRelease site) :=
  (derived_invalidRelease_iff s mode place site).mpr
    ⟨hmode, _, flags, .forward, hp, by simp [joinBinding, stepBinding],
      by simp [joinBinding, stepBinding], rfl, Or.inr rfl, hr, hrel⟩

/-- Passing a stepped pointer (`Forward` or `Any`) to a borrowed callee after
base release accuses `UseAfterRelease`. -/
theorem stepped_borrowed_call_after_release_accuses_useAfterRelease
    (s : State) (place site : Nat) (mb : Bool) (st : Stepped) (flags : Flags)
    (hp : s.pointers place = some ⟨[site], false, mb, .derived .interior st⟩)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportDerivedUse s .borrowed place = some (.useAfterRelease site) :=
  (derived_useAfterRelease_iff s .borrowed place site).mpr
    ⟨by decide, _, flags, .interior, st, hp, rfl, rfl, rfl, hr, hrel, Or.inl (by decide)⟩

/-- Reading, subscripting, or branching on a stepped pointer (`Forward` or `Any`)
after base release accuses `UseAfterRelease`. -/
theorem stepped_read_after_release_accuses_useAfterRelease
    (s : State) (base site : Nat) (mb : Bool) (st : Stepped) (flags : Flags)
    (hp : s.pointers base = some ⟨[site], false, mb, .derived .interior st⟩)
    (hun : s.unresolved site = false)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportIndirectUse s base = some (.useAfterRelease site) :=
  (indirect_useAfterRelease_iff s base site).mpr
    ⟨_, flags, hp, rfl, rfl, Or.inl hun, by intro s'; simp, hr, hrel⟩

/-- Branch-joined partial release of the base followed by a stepped read accuses
`UseAfterRelease`. -/
theorem branch_joined_partial_release_stepped_read_accuses
    (s : State) (base site : Nat) (mb : Bool) (st : Stepped) (fLive fRel : Flags)
    (hp : s.pointers base = some ⟨[site], false, mb, .derived .interior st⟩)
    (hun : s.unresolved site = false)
    (hr : s.resources site = some (joinFlags fLive fRel))
    (hrel : fRel.released = true) :
    reportIndirectUse s base = some (.useAfterRelease site) := by
  apply stepped_read_after_release_accuses_useAfterRelease s base site mb st
    (joinFlags fLive fRel) hp hun hr
  simp [joinFlags, hrel]

/-! ## Safe controls and fail-closed negative controls -/

/-- Borrowed call on a stepped pointer while its base is live emits no violation. -/
theorem live_stepped_borrowed_use_never_accuses
    (s : State) (place site : Nat) (mb : Bool) (st : Stepped)
    (hp : s.pointers place = some ⟨[site], false, mb, .derived .interior st⟩)
    (hr : s.resources site = some ⟨true, false, false⟩) :
    reportDerivedUse s .borrowed place = none := by
  simp [reportDerivedUse, derivedReleaseIsAccusable, ParamMode.isRelease, hp, hr]

/-- Indirect read or condition on a stepped pointer while its base is live emits no violation. -/
theorem live_stepped_indirect_read_never_accuses
    (s : State) (base site : Nat) (mb : Bool) (st : Stepped)
    (hp : s.pointers base = some ⟨[site], false, mb, .derived .interior st⟩)
    (hr : s.resources site = some ⟨true, false, false⟩) :
    reportIndirectUse s base = none := by
  simp only [reportIndirectUse, hp, hr, Bool.false_eq_true, ↓reduceIte]
  split <;> rfl

/-- Conditional step (`if (c) p++;`) or loop starting at `base` (`for (p = base; *p; p++)`)
joins `Identity` with `Forward` to `Any`, which is NEVER accused on release. -/
theorem conditional_step_release_never_accuses
    (s : State) (mode : ParamMode) (place site : Nat) (mb : Bool) (flags : Flags)
    (hp : s.pointers place =
      some (joinBinding ⟨[site], false, mb, .identity⟩
        (stepBinding ⟨[site], false, mb, .identity⟩ true)))
    (hr : s.resources site = some flags)
    (hrel : flags.released = false) :
    derivedReleaseIsAccusable mode
      (joinBinding ⟨[site], false, mb, .identity⟩
        (stepBinding ⟨[site], false, mb, .identity⟩ true)) = false ∧
    reportDerivedUse s mode place = none := by
  have hjoin :
      joinBinding ⟨[site], false, mb, .identity⟩
        (stepBinding ⟨[site], false, mb, .identity⟩ true) =
      ⟨[site], false, mb, .derived .interior .any⟩ := by
    simp [joinBinding, stepBinding, exitStep, exitJoin, QCore.IndexTraversal.isStepped]
  rw [hjoin] at hp ⊢
  constructor
  · simp [derivedReleaseIsAccusable]
  · cases mode <;> simp [reportDerivedUse, derivedReleaseIsAccusable, hp, hr, hrel]

/-- Backward or unknown-offset step (`p--`, `p += k`) produces `Any`, which is
NEVER accused on release. -/
theorem backward_step_release_never_accuses
    (s : State) (mode : ParamMode) (place site : Nat) (mb : Bool) (flags : Flags)
    (hp : s.pointers place = some (stepBinding ⟨[site], false, mb, .identity⟩ false))
    (hr : s.resources site = some flags)
    (hrel : flags.released = false) :
    derivedReleaseIsAccusable mode (stepBinding ⟨[site], false, mb, .identity⟩ false) = false ∧
    reportDerivedUse s mode place = none := by
  have hstep :
      stepBinding ⟨[site], false, mb, .identity⟩ false =
      ⟨[site], false, mb, .derived .interior .any⟩ := rfl
  rw [hstep] at hp ⊢
  constructor
  · simp [derivedReleaseIsAccusable]
  · cases mode <;> simp [reportDerivedUse, derivedReleaseIsAccusable, hp, hr, hrel]

/-- An unknown stepped pointer never accuses on release or indirect read. -/
theorem unknown_stepped_never_accuses
    (s : State) (mode : ParamMode) (place : Nat) (ptr : Binding)
    (hp : s.pointers place = some ptr)
    (hu : ptr.unknown = true) :
    reportDerivedUse s mode place = none ∧ reportIndirectUse s place = none := by
  constructor
  · cases mode <;> cases hd : ptr.derivation <;> simp [reportDerivedUse, hp, hd, hu]
  · simp [reportIndirectUse, hp, hu]

/-- An ambiguous multi-site stepped pointer (`targets.length ≥ 2`) never accuses. -/
theorem ambiguous_stepped_never_accuses
    (s : State) (mode : ParamMode) (place x y : Nat) (rest : List Nat) (ptr : Binding)
    (hp : s.pointers place = some ptr)
    (ht : ptr.targets = x :: y :: rest) :
    reportDerivedUse s mode place = none ∧ reportIndirectUse s place = none := by
  constructor
  · cases mode <;> cases hd : ptr.derivation <;> cases hu : ptr.unknown <;>
      simp [reportDerivedUse, hp, hd, hu, ht]
  · cases hu : ptr.unknown <;> simp [reportIndirectUse, hp, hu, ht]

/-- A non-arena `DerivedExtent.borrowed` stepped pointer after release refuses
(`unknownAlias`), never accuses `useAfterRelease`. -/
theorem borrowed_extent_stepped_after_release_refuses_not_accuses
    (s : State) (place site : Nat) (mb : Bool) (st : Stepped) (flags : Flags)
    (hp : s.pointers place = some ⟨[site], false, mb, .derived .borrowed st⟩)
    (hun : s.unresolved site = false)
    (harena : s.arenaBorrowed place = false)
    (hr : s.resources site = some flags)
    (hrel : flags.released = true) :
    reportDerivedUse s .borrowed place = some (.unknownAlias place) ∧
    reportIndirectUse s place = some (.unknownAlias place) := by
  constructor
  · simp [reportDerivedUse, hp, hr, hrel, harena]
  · simp [reportIndirectUse, hp, hun, hr, hrel]

/-- An unresolved (not directly released) site never accuses on indirect read. -/
theorem unresolved_site_indirect_read_never_accuses
    (s : State) (base site : Nat) (ptr : Binding)
    (hp : s.pointers base = some ptr)
    (ht : ptr.targets = [site])
    (hun : s.unresolved site = true)
    (hdir : s.directlyReleasedUnresolved site = false) :
    reportIndirectUse s base = none := by
  cases hu : ptr.unknown <;> simp [reportIndirectUse, hp, hu, ht, hun, hdir]

/-! ## Non-vacuity witnesses -/

def liveForwardState : State :=
  { pointers := fun n =>
      if n = 0 then some ⟨[7], false, false, .identity⟩
      else if n = 1 then some (stepBinding ⟨[7], false, false, .identity⟩ true)
      else none
    resources := fun site => if site = 7 then some ⟨true, false, false⟩ else none
    unresolved := fun _ => false
    directlyReleasedUnresolved := fun _ => false
    arenaBorrowed := fun _ => false }

def releasedForwardState : State :=
  { liveForwardState with
    resources := fun site => if site = 7 then some ⟨false, true, false⟩ else none }

def conditionalStepLiveState : State :=
  { liveForwardState with
    pointers := fun n =>
      if n = 1 then
        some (joinBinding ⟨[7], false, false, .identity⟩
          (stepBinding ⟨[7], false, false, .identity⟩ true))
      else liveForwardState.pointers n }

def conditionalStepReleasedState : State :=
  { conditionalStepLiveState with
    resources := fun site => if site = 7 then some ⟨false, true, false⟩ else none }

theorem witness_forward_release_invalidRelease :
    reportDerivedUse liveForwardState .released 1 = some (.invalidRelease 7) := by
  decide

theorem witness_forward_release_after_base_free_useAfterRelease :
    reportDerivedUse releasedForwardState .released 1 = some (.useAfterRelease 7) := by
  decide

theorem witness_forward_borrowed_after_base_free_useAfterRelease :
    reportDerivedUse releasedForwardState .borrowed 1 = some (.useAfterRelease 7) := by
  decide

theorem witness_forward_read_after_base_free_useAfterRelease :
    reportIndirectUse releasedForwardState 1 = some (.useAfterRelease 7) := by
  decide

theorem witness_any_read_after_base_free_useAfterRelease :
    reportIndirectUse conditionalStepReleasedState 1 = some (.useAfterRelease 7) := by
  decide

theorem witness_conditional_step_release_not_accused :
    reportDerivedUse conditionalStepLiveState .released 1 = none := by
  decide

theorem witness_live_forward_borrowed_safe :
    reportDerivedUse liveForwardState .borrowed 1 = none := by
  decide

theorem witness_live_forward_read_safe :
    reportIndirectUse liveForwardState 1 = none := by
  decide

end QCore.IndexTraversalAccusingArm
