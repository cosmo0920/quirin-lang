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

import QCore.QuantVariant

namespace QCore.QuantVariantDelayed

open QCore.QuantVariant

/-! Soundness model for delayed return-code testing across disjoint intervening
C statements. Extends `QCore.QuantVariant` with initialized-slot tracking and
disjoint `frameStep` transitions between `pack` and `unpack`. -/

/-- Extended fragment dispositions for quantified variant arms. -/
inductive ExtFragment where
  | empty
  | custody
  | outSlot
  | writtenSlot
  deriving DecidableEq

/-- Checked contract mapping for an extended quantified variant arm. -/
structure ExtMapping where
  tag : Nat
  fragment : ExtFragment
  carriesCode : Bool
  deriving DecidableEq

/-- Selected extended arm carrying its tag, fragment, and optional scalar code. -/
structure ExtArm where
  tag : Nat
  fragment : ExtFragment
  payload : Option Int32
  deriving DecidableEq

def selectExtArm (mapping : ExtMapping) (code : Int32) : ExtArm :=
  ⟨mapping.tag, mapping.fragment, if mapping.carriesCode then some code else none⟩

def grantsCustody : ExtFragment → Bool
  | .custody => true
  | _ => false

def grantsInit : ExtFragment → Bool
  | .outSlot => true
  | .writtenSlot => true
  | _ => false

/-- Sealed package binding a subject identity to its selected extended arm. -/
structure ExtPackage where
  subject : Identity
  arm : ExtArm
  deriving DecidableEq

/-- Extended state tracking owned identities, initialized slots, and sealed
variant slots. -/
structure ExtState where
  owned : Identity → Bool
  initialized : Slot → Bool
  sealed : Slot → Option ExtPackage

private def write [DecidableEq α] (f : α → β) (atKey : α) (v : β) (key : α) : β :=
  if key = atKey then v else f key

/-- Seal `subject` into `pkgSlot` under a validated contract mapping. -/
def pack (s : ExtState) (subject : Identity) (pkgSlot : Slot)
    (mapping : ExtMapping) (code : Int32) : Option ExtState :=
  if s.owned subject && (s.sealed pkgSlot).isNone then
    some
      { owned := write s.owned subject false
        initialized := write s.initialized pkgSlot false
        sealed := write s.sealed pkgSlot (some ⟨subject, selectExtArm mapping code⟩) }
  else none

/-- Open a sealed package in `pkgSlot`, discharging ownership and slot
initialization according to the selected `ExtFragment`. -/
def unpack (s : ExtState) (subject : Identity) (pkgSlot : Slot) :
    Option (ExtArm × ExtState) := do
  let pkg ← s.sealed pkgSlot
  if pkg.subject = subject ∧ s.owned subject = false then
    let owed := grantsCustody pkg.arm.fragment
    let inited := grantsInit pkg.arm.fragment
    return (pkg.arm,
      { owned := write s.owned subject owed
        initialized := write s.initialized pkgSlot inited
        sealed := write s.sealed pkgSlot none })
  else none

/-- Model an intervening C statement touching `touchedId` and `touchedSlot`.
Permitted only when `touchedId` is currently owned (hence disjoint from every
sealed package's subject) and `touchedSlot` is not a sealed variant slot. -/
def frameStep (s : ExtState) (touchedId : Identity) (touchedSlot : Slot) :
    Option ExtState :=
  if s.owned touchedId && (s.sealed touchedSlot).isNone then
    some
      { s with
        owned := write s.owned touchedId false
        initialized := write s.initialized touchedSlot true }
  else none

/-- Execute a finite sequence of intervening `frameStep` transitions. -/
def frameSteps (s : ExtState) : List (Identity × Slot) → Option ExtState
  | [] => some s
  | (touchedId, touchedSlot) :: rest => do
    let next ← frameStep s touchedId touchedSlot
    frameSteps next rest

theorem frameStep_disjoint (s next : ExtState) (pkgSlot touchedSlot : Slot)
    (pkg : ExtPackage) (touchedId : Identity)
    (hSealed : s.sealed pkgSlot = some pkg)
    (hNotOwned : s.owned pkg.subject = false)
    (hStep : frameStep s touchedId touchedSlot = some next) :
    touchedId ≠ pkg.subject ∧ touchedSlot ≠ pkgSlot := by
  unfold frameStep at hStep
  split at hStep
  · rename_i hCond
    simp only [Bool.and_eq_true, Option.isNone_iff_eq_none] at hCond
    constructor
    · intro hEq
      subst hEq
      simp [hNotOwned] at hCond
    · intro hEq
      subst hEq
      simp [hSealed] at hCond
  · contradiction

/-- A disjoint `frameStep` leaves the sealed package in `pkgSlot` unchanged and
keeps `owned pkg.subject = false`. -/
theorem frameStep_preserves_sealed (s next : ExtState) (pkgSlot touchedSlot : Slot)
    (pkg : ExtPackage) (touchedId : Identity)
    (hSealed : s.sealed pkgSlot = some pkg)
    (hNotOwned : s.owned pkg.subject = false)
    (hStep : frameStep s touchedId touchedSlot = some next) :
    next.sealed pkgSlot = some pkg ∧ next.owned pkg.subject = false := by
  have ⟨hIdNe, _⟩ := frameStep_disjoint s next pkgSlot touchedSlot pkg touchedId hSealed hNotOwned hStep
  unfold frameStep at hStep
  split at hStep
  · injection hStep with hEq
    subst hEq
    exact ⟨hSealed, by simp [write, Ne.symm hIdNe, hNotOwned]⟩
  · contradiction

/-- Any finite sequence of disjoint `frameStep`s preserves a sealed package and
its sealed ownership status. -/
theorem frameSteps_preserves_sealed (steps : List (Identity × Slot))
    (s next : ExtState) (pkgSlot : Slot) (pkg : ExtPackage)
    (hSealed : s.sealed pkgSlot = some pkg)
    (hNotOwned : s.owned pkg.subject = false)
    (hSteps : frameSteps s steps = some next) :
    next.sealed pkgSlot = some pkg ∧ next.owned pkg.subject = false := by
  induction steps generalizing s with
  | nil =>
    simp [frameSteps] at hSteps
    subst hSteps
    exact ⟨hSealed, hNotOwned⟩
  | cons hd tl ih =>
    rcases hd with ⟨touchedId, touchedSlot⟩
    simp only [frameSteps, Option.bind_eq_bind, Option.bind_eq_some_iff] at hSteps
    rcases hSteps with ⟨mid, hStep, hRest⟩
    have ⟨hMidSealed, hMidNotOwned⟩ :=
      frameStep_preserves_sealed s mid pkgSlot touchedSlot pkg touchedId hSealed hNotOwned hStep
    exact ih mid hMidSealed hMidNotOwned hRest

/-- Executing `pack` → `n` disjoint `frameStep`s → `unpack` produces the exact
same arm, ownership, and initialization outcome on `subject` / `pkgSlot` as
immediate `pack` → `unpack`. -/
theorem delayed_unpack_matches_immediate
    (s sPacked sAfterFrames : ExtState)
    (subject : Identity) (pkgSlot : Slot) (mapping : ExtMapping) (code : Int32)
    (steps : List (Identity × Slot))
    (hPack : pack s subject pkgSlot mapping code = some sPacked)
    (hFrames : frameSteps sPacked steps = some sAfterFrames) :
    ∃ arm sImm sDel,
      unpack sPacked subject pkgSlot = some (arm, sImm) ∧
      unpack sAfterFrames subject pkgSlot = some (arm, sDel) ∧
      sDel.owned subject = sImm.owned subject ∧
      sDel.initialized pkgSlot = sImm.initialized pkgSlot := by
  unfold pack at hPack
  split at hPack
  · injection hPack with hPackedEq
    subst hPackedEq
    let pkg : ExtPackage := ⟨subject, selectExtArm mapping code⟩
    have hPackedSealed :
        ({ owned := write s.owned subject false
           initialized := write s.initialized pkgSlot false
           sealed := write s.sealed pkgSlot (some pkg) } : ExtState).sealed pkgSlot = some pkg := by
      simp [write]
    have hPackedNotOwned :
        ({ owned := write s.owned subject false
           initialized := write s.initialized pkgSlot false
           sealed := write s.sealed pkgSlot (some pkg) } : ExtState).owned pkg.subject = false := by
      simp [pkg, write]
    have ⟨hAfterSealed, hAfterNotOwned⟩ :=
      frameSteps_preserves_sealed steps _ sAfterFrames pkgSlot pkg
        hPackedSealed hPackedNotOwned hFrames
    refine ⟨pkg.arm,
      { owned := write (write s.owned subject false) subject (grantsCustody pkg.arm.fragment)
        initialized := write (write s.initialized pkgSlot false) pkgSlot (grantsInit pkg.arm.fragment)
        sealed := write (write s.sealed pkgSlot (some pkg)) pkgSlot none },
      { owned := write sAfterFrames.owned subject (grantsCustody pkg.arm.fragment)
        initialized := write sAfterFrames.initialized pkgSlot (grantsInit pkg.arm.fragment)
        sealed := write sAfterFrames.sealed pkgSlot none },
      ?_, ?_, ?_, ?_⟩
    · simp [unpack, pkg, write]
    · simp [unpack, hAfterSealed, pkg, hAfterNotOwned]
    · simp [write]
    · simp [write]
  · contradiction

/-- Touching an alias of `subject` while `pkgSlot` is sealed is refused. -/
theorem intervening_alias_touch_refuses
    (s : ExtState) (subject aliasId : Identity) (pkgSlot touchedSlot : Slot)
    (mapping : ExtMapping) (code : Int32) (same : aliasId = subject) :
    (pack s subject pkgSlot mapping code >>= fun next =>
      frameStep next aliasId touchedSlot) = none := by
  subst aliasId
  unfold pack
  split <;> simp [frameStep, write]

/-- Overwriting a sealed `pkgSlot` during an intervening statement is refused. -/
theorem intervening_slot_overwrite_refuses
    (s : ExtState) (pkgSlot : Slot) (pkg : ExtPackage) (touchedId : Identity)
    (hSealed : s.sealed pkgSlot = some pkg) :
    frameStep s touchedId pkgSlot = none := by
  simp [frameStep, hSealed]

namespace Verification

/-- Exclusivity invariant for `ExtState`: each sealed package's subject has no
accessible ownership right, and each subject occupies at most one sealed slot. -/
def ExtExclusive (s : ExtState) : Prop :=
  ∀ k p, s.sealed k = some p →
    s.owned p.subject = false ∧
    ∀ j q, s.sealed j = some q → q.subject = p.subject → j = k

theorem pack_exclusive (hs : ExtExclusive s)
    (h : pack s subject pkgSlot mapping code = some t) :
    ExtExclusive t := by
  unfold pack at h
  split at h
  · rename_i hCond
    simp only [Bool.and_eq_true, Option.isNone_iff_eq_none] at hCond
    injection h with hEq
    subst hEq
    unfold ExtExclusive at *
    simp only [write]
    grind
  · contradiction

theorem frameStep_exclusive (hs : ExtExclusive s)
    (h : frameStep s touchedId touchedSlot = some t) :
    ExtExclusive t := by
  unfold frameStep at h
  split at h
  · injection h with hEq
    subst hEq
    unfold ExtExclusive at *
    simp only [write]
    grind
  · contradiction

theorem unpack_exclusive (hs : ExtExclusive s)
    (h : unpack s subject pkgSlot = some (arm, t)) :
    ExtExclusive t := by
  cases hp : s.sealed pkgSlot with
  | none => simp [unpack, hp] at h
  | some p =>
    by_cases ok : p.subject = subject ∧ s.owned subject = false
    · simp [unpack, hp, ok] at h
      obtain ⟨_, rfl⟩ := h
      unfold ExtExclusive at *
      simp only [write]
      grind
    · simp [unpack, hp, ok] at h

end Verification

end QCore.QuantVariantDelayed
