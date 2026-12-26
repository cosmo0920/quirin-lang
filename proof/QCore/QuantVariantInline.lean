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

import QCore.QuantVariantDelayed

namespace QCore.QuantVariantInline

open QCore.QuantVariant (Identity Slot)
open QCore.QuantVariantDelayed

/-! Soundness model for `static inline` wrapper forwarding of `quant variant`
sealed packages across disjoint intervening statements in both the wrapper and
its caller. -/

private def write [DecidableEq α] (f : α → β) (atKey : α) (v : β) (key : α) : β :=
  if key = atKey then v else f key

/-- Model returning a sealed package from an inlined wrapper's local
`innerSlot` into the caller's `callerSlot`. Permitted only when `innerSlot`
holds a sealed package for `id` and `callerSlot` is not currently sealed. -/
def forwardSlot (s : ExtState) (id : Identity) (innerSlot callerSlot : Slot) :
    Option ExtState := do
  let pkg ← s.sealed innerSlot
  if pkg.subject = id ∧ (s.sealed callerSlot).isNone then
    some
      { owned := s.owned
        initialized := write s.initialized callerSlot false
        sealed := write (write s.sealed innerSlot none) callerSlot (some pkg) }
  else none

/-- Forwarding a sealed package from `innerSlot` to `callerSlot` preserves the
`ExtExclusive` invariant. -/
theorem forwardSlot_preserves_exclusive
    (s s' : ExtState) (id : Identity) (innerSlot callerSlot : Slot)
    (hs : Verification.ExtExclusive s)
    (hFwd : forwardSlot s id innerSlot callerSlot = some s') :
    Verification.ExtExclusive s' := by
  cases hp : s.sealed innerSlot with
  | none => simp [forwardSlot, hp] at hFwd
  | some pkg =>
    simp [forwardSlot, hp] at hFwd
    obtain ⟨⟨_, hCallerNone⟩, rfl⟩ := hFwd
    unfold Verification.ExtExclusive at *
    simp only [write]
    grind

/-- After `forwardSlot`, `innerSlot` is distinct from `callerSlot`, `innerSlot`
is invalidated (`none`), and `callerSlot` holds the forwarded package. -/
theorem forwardSlot_invalidates_inner
    (s s' : ExtState) (id : Identity) (innerSlot callerSlot : Slot)
    (pkg : ExtPackage)
    (hSealed : s.sealed innerSlot = some pkg)
    (hFwd : forwardSlot s id innerSlot callerSlot = some s') :
    innerSlot ≠ callerSlot ∧
    s'.sealed innerSlot = none ∧
    s'.sealed callerSlot = some pkg := by
  simp [forwardSlot, hSealed] at hFwd
  obtain ⟨⟨_, hCallerNone⟩, rfl⟩ := hFwd
  have hNe : innerSlot ≠ callerSlot := by
    intro hEq
    subst hEq
    simp [hSealed] at hCallerNone
  refine ⟨hNe, ?_, ?_⟩
  · simp [write, hNe]
  · simp [write]

private theorem pack_sealed_and_not_owned
    (s sPacked : ExtState) (subject : Identity) (pkgSlot : Slot)
    (mapping : ExtMapping) (code : Int32)
    (hPack : pack s subject pkgSlot mapping code = some sPacked) :
    sPacked.sealed pkgSlot = some ⟨subject, selectExtArm mapping code⟩ ∧
    sPacked.owned subject = false := by
  unfold pack at hPack
  split at hPack
  · injection hPack with hEq
    subst hEq
    constructor
    · change (if pkgSlot = pkgSlot then some ⟨subject, selectExtArm mapping code⟩ else s.sealed pkgSlot) = _
      simp
    · change (if subject = subject then false else s.owned subject) = false
      simp
  · contradiction

private theorem unpack_of_sealed
    (s : ExtState) (subject : Identity) (pkgSlot : Slot) (pkg : ExtPackage)
    (hSealed : s.sealed pkgSlot = some pkg)
    (hSubj : pkg.subject = subject)
    (hNotOwned : s.owned subject = false) :
    ∃ s',
      unpack s subject pkgSlot = some (pkg.arm, s') ∧
      s'.owned subject = grantsCustody pkg.arm.fragment ∧
      s'.initialized pkgSlot = grantsInit pkg.arm.fragment := by
  have hUnpack : unpack s subject pkgSlot = some (pkg.arm,
      { owned := fun key => if key = subject then grantsCustody pkg.arm.fragment else s.owned key
        initialized := fun key => if key = pkgSlot then grantsInit pkg.arm.fragment else s.initialized key
        sealed := fun key => if key = pkgSlot then none else s.sealed key }) := by
    simp [unpack, hSealed, hSubj, hNotOwned]
    exact ⟨rfl, rfl, rfl⟩
  refine ⟨_, hUnpack, ?_, ?_⟩ <;> simp

/-- Executing `pack` (in wrapper) → `n` disjoint `frameStep`s (in wrapper) →
`forwardSlot` (wrapper return) → `m` disjoint `frameStep`s (in caller) →
`unpack` (in caller) produces the exact same `ExtArm`, `owned subject`, and
`initialized callerSlot` as immediate `pack` → `unpack`. -/
theorem inline_forward_caller_unpack_sound
    (s sPacked sAfterWrapper sForwarded sAfterCaller : ExtState)
    (subject : Identity) (innerSlot callerSlot : Slot)
    (mapping : ExtMapping) (code : Int32)
    (wrapperSteps callerSteps : List (Identity × Slot))
    (hPack : pack s subject innerSlot mapping code = some sPacked)
    (hWrapperFrames : frameSteps sPacked wrapperSteps = some sAfterWrapper)
    (hForward : forwardSlot sAfterWrapper subject innerSlot callerSlot = some sForwarded)
    (hCallerFrames : frameSteps sForwarded callerSteps = some sAfterCaller) :
    ∃ arm sImm sCaller,
      unpack sPacked subject innerSlot = some (arm, sImm) ∧
      unpack sAfterCaller subject callerSlot = some (arm, sCaller) ∧
      sCaller.owned subject = sImm.owned subject ∧
      sCaller.initialized callerSlot = sImm.initialized innerSlot := by
  let pkg : ExtPackage := ⟨subject, selectExtArm mapping code⟩
  have ⟨hPackedSealed, hPackedNotOwned⟩ :=
    pack_sealed_and_not_owned s sPacked subject innerSlot mapping code hPack
  have ⟨sImm, hUnpackImm, hImmOwned, hImmInit⟩ :=
    unpack_of_sealed sPacked subject innerSlot pkg hPackedSealed rfl hPackedNotOwned
  have ⟨hWrapSealed, hWrapNotOwned⟩ :=
    frameSteps_preserves_sealed wrapperSteps sPacked sAfterWrapper innerSlot pkg
      hPackedSealed hPackedNotOwned hWrapperFrames
  have ⟨_, _, hFwdSealed⟩ :=
    forwardSlot_invalidates_inner sAfterWrapper sForwarded subject innerSlot callerSlot pkg
      hWrapSealed hForward
  have hFwdNotOwned : sForwarded.owned pkg.subject = false := by
    simp [forwardSlot, hWrapSealed] at hForward
    obtain ⟨_, rfl⟩ := hForward
    exact hWrapNotOwned
  have ⟨hCallerSealed, hCallerNotOwned⟩ :=
    frameSteps_preserves_sealed callerSteps sForwarded sAfterCaller callerSlot pkg
      hFwdSealed hFwdNotOwned hCallerFrames
  have ⟨sCaller, hUnpackCaller, hCallerOwned, hCallerInit⟩ :=
    unpack_of_sealed sAfterCaller subject callerSlot pkg hCallerSealed rfl hCallerNotOwned
  exact ⟨pkg.arm, sImm, sCaller, hUnpackImm, hUnpackCaller,
    by rw [hCallerOwned, hImmOwned], by rw [hCallerInit, hImmInit]⟩

/-- Touching `subject` (or an alias of `subject`) inside the wrapper before
`forwardSlot` is refused (returns `none`). -/
theorem inline_forward_alias_refuses
    (s : ExtState) (subject aliasId : Identity)
    (innerSlot callerSlot touchedSlot : Slot)
    (mapping : ExtMapping) (code : Int32)
    (wrapperSteps : List (Identity × Slot))
    (hSame : aliasId = subject) :
    (pack s subject innerSlot mapping code >>= fun sPacked =>
      frameSteps sPacked wrapperSteps >>= fun sMid =>
        frameStep sMid aliasId touchedSlot >>= fun sTouched =>
          forwardSlot sTouched subject innerSlot callerSlot) = none := by
  subst aliasId
  cases hPack : pack s subject innerSlot mapping code with
  | none => rfl
  | some sPacked =>
    dsimp only [Bind.bind, Option.bind]
    cases hWrap : frameSteps sPacked wrapperSteps with
    | none => rfl
    | some sMid =>
      dsimp only [Bind.bind, Option.bind]
      have ⟨hPackedSealed, hPackedNotOwned⟩ :=
        pack_sealed_and_not_owned s sPacked subject innerSlot mapping code hPack
      have ⟨_, hMidNotOwned⟩ :=
        frameSteps_preserves_sealed wrapperSteps sPacked sMid innerSlot
          ⟨subject, selectExtArm mapping code⟩ hPackedSealed hPackedNotOwned hWrap
      have hTouchNone : frameStep sMid subject touchedSlot = none := by
        simp [frameStep, hMidNotOwned]
      rw [hTouchNone]

end QCore.QuantVariantInline
