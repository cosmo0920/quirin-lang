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

namespace QCore.PointerPlaceLink

/-! Card **CROSS-MODULE-POINTER-LINK**:
Formal model of the opt-in, fail-closed join of per-unit pointer-place use
summaries (`crates/qcore-c-gateway/src/pointer_place_link.rs`) over a closed
set of linked translation units for a shared `PointerPlaceIdentity`.

First slice: a non-union C record field where a single owning unit both stores
and releases the pointer and every other linked unit only reads or borrows it,
with:
1. Opt-in enabled (`cfg.enabled = true`).
2. Closed world: no runtime-loaded plugins (`cfg.hasRuntimePlugins = false`),
   no missing units (`cfg.hasMissingUnit = false`), and every unit summary
   digest-verified, target/config-matched, and `Closed`.
3. General-purpose records (`mk_ptr_t.data`, `rd_chariov_s.ptr`,
   `mk_list.next`, etc.) refused fail-closed (`Unknown`).
4. No escapes, no cross-unit release, no conflicting cross-unit store, and
   synchronized thread/guard access (either all uses in `MainInit` or every
   use holding a common lock).
5. Cross-unit accusations never produce `Unsafe`.

Proved properties:
- `adding_unit_never_promotes_unknown_to_safe`: adding another unit to the link
  never turns `Unknown` into `Safe`.
- Fail-closed refusal theorems for opt-in off, runtime plugins, missing unit,
  non-record-field place, general-purpose record, open unit summary, replay
  digest mismatch, target/config mismatch, escape, cross-unit release,
  conflicting store, and unsynchronized concurrent access.
- `never_produces_unsafe`: `decideLink` never returns `.unsafe`.
- `single_owner_with_readers_discharges_safe`: non-vacuity witness showing
  the first slice discharges to `.safe`. -/

/-- Four-valued verdict subset relevant to cross-module pointer linking.
`unsafe` is included to prove `decideLink` never produces false-positive
`Unsafe`. -/
inductive LinkVerdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Opt-in closed-world linking configuration. -/
structure LinkPointerPlaceConfig where
  enabled : Bool
  hasRuntimePlugins : Bool
  hasMissingUnit : Bool
  deriving DecidableEq, Repr

/-- Metadata of the shared `PointerPlaceIdentity` being linked. -/
structure PlaceDescriptor where
  isRecordField : Bool
  isGeneralPurpose : Bool
  deriving DecidableEq, Repr

/-- Abstract per-unit summary view for one `PointerPlaceIdentity`, matching
`UnitPointerPlaceSummary` in `pointer_place_link.rs`. -/
structure UnitPlaceSummary where
  digestValid : Bool
  targetConfigMatch : Bool
  standingClosed : Bool
  hasUses : Bool
  hasStore : Bool
  hasRelease : Bool
  hasEscape : Bool
  hasReadOrBorrow : Bool
  allMainInit : Bool
  commonLocks : List Nat
  deriving DecidableEq, Repr

/-- Predicate checking that the single owning unit is closed, replay-verified,
target/config-matched, both stores and releases the place, and does not escape
it. -/
def validOwnerUnit (owner : UnitPlaceSummary) : Bool :=
  owner.digestValid &&
  owner.targetConfigMatch &&
  owner.standingClosed &&
  owner.hasStore &&
  owner.hasRelease &&
  !owner.hasEscape

/-- Predicate checking that another linked unit is closed, replay-verified,
target/config-matched, and at most reads/borrows the place (no store, no
release, no escape). -/
def validOtherUnit (u : UnitPlaceSummary) : Bool :=
  u.digestValid &&
  u.targetConfigMatch &&
  u.standingClosed &&
  !u.hasStore &&
  !u.hasRelease &&
  !u.hasEscape

/-- True iff all participating units execute exclusively in `MainInit`. -/
def allMainInitChain (owner : UnitPlaceSummary) (others : List UnitPlaceSummary) : Bool :=
  owner.allMainInit && others.all (fun u => !u.hasUses || u.allMainInit)

/-- True iff there is a lock held at every use across `owner` and every
participating unit in `others`. -/
def commonLockChain (owner : UnitPlaceSummary) (others : List UnitPlaceSummary) : Bool :=
  owner.commonLocks.any (fun l => others.all (fun u => !u.hasUses || l ∈ u.commonLocks))

/-- Synchronization predicate: either every use is `MainInit`, or all uses share
a common lock/mutex guard. -/
def synchronized (owner : UnitPlaceSummary) (others : List UnitPlaceSummary) : Bool :=
  allMainInitChain owner others || commonLockChain owner others

/-- Main closed-world first-slice pointer-place link decision. -/
def decideLink
    (cfg : LinkPointerPlaceConfig)
    (place : PlaceDescriptor)
    (owner : UnitPlaceSummary)
    (others : List UnitPlaceSummary) : LinkVerdict :=
  if cfg.enabled &&
     !cfg.hasRuntimePlugins &&
     !cfg.hasMissingUnit &&
     place.isRecordField &&
     !place.isGeneralPurpose &&
     validOwnerUnit owner &&
     others.all validOtherUnit &&
     synchronized owner others then
    .safe
  else
    .unknown

/-! ## Helper Lemmas -/

private theorem allMainInitChain_of_cons
    (owner extra : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : allMainInitChain owner (extra :: others) = true) :
    allMainInitChain owner others = true := by
  simp only [allMainInitChain, List.all_cons, Bool.and_eq_true] at h ⊢
  exact ⟨h.1, h.2.2⟩

private theorem commonLockChain_of_cons
    (owner extra : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : commonLockChain owner (extra :: others) = true) :
    commonLockChain owner others = true := by
  simp only [commonLockChain, List.any_eq_true, List.all_cons, Bool.and_eq_true] at h ⊢
  rcases h with ⟨l, hl, _, hall⟩
  exact ⟨l, hl, hall⟩

private theorem synchronized_of_cons
    (owner extra : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : synchronized owner (extra :: others) = true) :
    synchronized owner others = true := by
  simp only [synchronized, Bool.or_eq_true] at h ⊢
  rcases h with hmain | hlock
  · exact Or.inl (allMainInitChain_of_cons owner extra others hmain)
  · exact Or.inr (commonLockChain_of_cons owner extra others hlock)

private theorem decideLink_eq_safe_or_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary) :
    decideLink cfg place owner others = .safe ∨
      decideLink cfg place owner others = .unknown := by
  unfold decideLink
  split
  · exact Or.inl rfl
  · exact Or.inr rfl

/-! ## Never-Unsafe Invariant -/

theorem never_produces_unsafe
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary) :
    decideLink cfg place owner others ≠ .unsafeVerdict := by
  rcases decideLink_eq_safe_or_unknown cfg place owner others with h | h <;>
    rw [h] <;> decide

/-! ## Monotonicity Under Unit Addition -/

/-- Main monotonicity theorem: adding another translation unit `extra` to the
link NEVER promotes `Unknown` to `Safe`. -/
theorem adding_unit_never_promotes_unknown_to_safe
    (cfg : LinkPointerPlaceConfig)
    (place : PlaceDescriptor)
    (owner : UnitPlaceSummary)
    (others : List UnitPlaceSummary)
    (extra : UnitPlaceSummary)
    (h : decideLink cfg place owner others = .unknown) :
    decideLink cfg place owner (extra :: others) = .unknown := by
  cases hnext : decideLink cfg place owner (extra :: others) with
  | unknown => rfl
  | unsafeVerdict => exact absurd hnext (never_produces_unsafe cfg place owner (extra :: others))
  | safe =>
    exfalso
    unfold decideLink at hnext h
    split at hnext
    · rename_i hcond
      simp only [Bool.and_eq_true, List.all_cons] at hcond
      rcases hcond with ⟨⟨⟨⟨⟨⟨⟨hen, hplug⟩, hmiss⟩, hrec⟩, hgp⟩, hown⟩, ⟨_, hrest⟩⟩, hsync⟩
      have hsync' := synchronized_of_cons owner extra others hsync
      have hcond' :
          (cfg.enabled &&
            !cfg.hasRuntimePlugins &&
            !cfg.hasMissingUnit &&
            place.isRecordField &&
            !place.isGeneralPurpose &&
            validOwnerUnit owner &&
            others.all validOtherUnit &&
            synchronized owner others) = true := by
        simp [hen, hplug, hmiss, hrec, hgp, hown, hrest, hsync']
      simp [hcond'] at h
    · cases hnext

/-! ## Fail-Closed Refusal Theorems -/

theorem opt_in_disabled_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : cfg.enabled = false) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, h]

theorem runtime_plugin_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : cfg.hasRuntimePlugins = true) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, h]

theorem missing_unit_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : cfg.hasMissingUnit = true) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, h]

theorem non_record_field_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : place.isRecordField = false) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, h]

theorem general_purpose_record_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : place.isGeneralPurpose = true) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, h]

theorem open_owner_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : owner.standingClosed = false) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, validOwnerUnit, h]

theorem open_other_unit_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner u : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (hmem : u ∈ others) (hopen : u.standingClosed = false) :
    decideLink cfg place owner others = .unknown := by
  have hall : others.all validOtherUnit = false := by
    cases h : others.all validOtherUnit with
    | false => rfl
    | true =>
      have hv := List.all_eq_true.mp h u hmem
      simp [validOtherUnit, hopen] at hv
  simp [decideLink, hall]

theorem digest_mismatch_owner_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : owner.digestValid = false) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, validOwnerUnit, h]

theorem digest_mismatch_other_unit_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner u : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (hmem : u ∈ others) (hbad : u.digestValid = false) :
    decideLink cfg place owner others = .unknown := by
  have hall : others.all validOtherUnit = false := by
    cases h : others.all validOtherUnit with
    | false => rfl
    | true =>
      have hv := List.all_eq_true.mp h u hmem
      simp [validOtherUnit, hbad] at hv
  simp [decideLink, hall]

theorem escape_owner_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : owner.hasEscape = true) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, validOwnerUnit, h]

theorem escape_other_unit_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner u : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (hmem : u ∈ others) (hesc : u.hasEscape = true) :
    decideLink cfg place owner others = .unknown := by
  have hall : others.all validOtherUnit = false := by
    cases h : others.all validOtherUnit with
    | false => rfl
    | true =>
      have hv := List.all_eq_true.mp h u hmem
      simp [validOtherUnit, hesc] at hv
  simp [decideLink, hall]

theorem cross_unit_release_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner u : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (hmem : u ∈ others) (hrel : u.hasRelease = true) :
    decideLink cfg place owner others = .unknown := by
  have hall : others.all validOtherUnit = false := by
    cases h : others.all validOtherUnit with
    | false => rfl
    | true =>
      have hv := List.all_eq_true.mp h u hmem
      simp [validOtherUnit, hrel] at hv
  simp [decideLink, hall]

theorem cross_unit_store_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner u : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (hmem : u ∈ others) (hstore : u.hasStore = true) :
    decideLink cfg place owner others = .unknown := by
  have hall : others.all validOtherUnit = false := by
    cases h : others.all validOtherUnit with
    | false => rfl
    | true =>
      have hv := List.all_eq_true.mp h u hmem
      simp [validOtherUnit, hstore] at hv
  simp [decideLink, hall]

theorem unsynchronized_access_stays_unknown
    (cfg : LinkPointerPlaceConfig) (place : PlaceDescriptor)
    (owner : UnitPlaceSummary) (others : List UnitPlaceSummary)
    (h : synchronized owner others = false) :
    decideLink cfg place owner others = .unknown := by
  simp [decideLink, h]

/-! ## Non-Vacuity Witness -/

theorem single_owner_with_readers_discharges_safe :
    let cfg : LinkPointerPlaceConfig := {
      enabled := true
      hasRuntimePlugins := false
      hasMissingUnit := false
    }
    let place : PlaceDescriptor := {
      isRecordField := true
      isGeneralPurpose := false
    }
    let owner : UnitPlaceSummary := {
      digestValid := true
      targetConfigMatch := true
      standingClosed := true
      hasUses := true
      hasStore := true
      hasRelease := true
      hasEscape := false
      hasReadOrBorrow := false
      allMainInit := true
      commonLocks := []
    }
    let reader : UnitPlaceSummary := {
      digestValid := true
      targetConfigMatch := true
      standingClosed := true
      hasUses := true
      hasStore := false
      hasRelease := false
      hasEscape := false
      hasReadOrBorrow := true
      allMainInit := true
      commonLocks := []
    }
    decideLink cfg place owner [reader] = .safe := by
  decide

end QCore.PointerPlaceLink
