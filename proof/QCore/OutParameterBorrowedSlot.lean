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
# Fail-closed refusal of body-derived borrowed out-slot summaries
(card `OUT-PARAMETER-BORROWED-SLOT`)

Abstract model of the W4 out-parameter summary derivation and validation gate
implemented in `crates/qcore-c-gateway/src/legacy_transfer.rs`
(`observe_out_slot`, `Alias` derived-pointer refusal) and
`crates/qcore-c-gateway/src/legacy_summary.rs` (`out_mode`, `out_slots_match`).

## The soundness boundary

A local `static` helper may write into an out-parameter slot `*out`:

* If the body writes a **borrowed pointer** — a borrowed formal (`*out = p`),
  a local alias of a borrowed formal (`char *a = p; *out = a;`), a derived or
  interior pointer (`*out = q_borrow(p)` / `*out = entry->field`), or an
  untracked/literal value (`*out = "lit"`) — body-derived summary inference
  **refuses** to publish an owned `Out` summary. The call stays uncontracted
  (`Unknown`), so a caller attempting `q_free(*out)` never certifies `Safe`.
* If every reachable exit writes either `NULL` or a **fresh, live, non-null,
  heap, identity-derived** site disjoint from all formal parameter sites (and
  at least one exit delivers such a fresh site), body-derived summary inference
  publishes a validated `Out { nullable }` summary, and a caller freeing `*out`
  certifies `Safe`.

## Scope and trust boundary

This module proves properties of the abstract decision functions
(`proposeOutMode`, `outSlotValid`, `validateBodyOutSummary`,
`callerCallVerdict`). Correspondence between these definitions and the Rust
gateway (`legacy_transfer.rs`, `legacy_summary.rs`) is maintained by review
(trust boundary 28).
-/

namespace QCore.OutParameterBorrowedSlot

/-- Derivation provenance of a pointer stored into an out slot. -/
inductive Derivation where
  | identity
  | borrowedAlias (base : Nat)
  | interior (base : Nat)
  deriving DecidableEq, Repr

/-- Disposition of a tracked allocation site at a function exit. -/
inductive SiteDisposition where
  | live
  | released
  | escaped
  | contained
  | absent
  | mixed
  deriving DecidableEq, Repr

/-- Resource kind of a tracked allocation site. -/
inductive ResourceKind where
  | heap
  | nonHeap
  deriving DecidableEq, Repr

/-- What a sanctioned out slot holds at one reachable exit. -/
inductive SlotObservation where
  | unwritten
  | null
  | site (id : Nat) (nullable : Bool) (disposition : SiteDisposition)
      (kind : ResourceKind) (derivation : Derivation)
  | unknown
  deriving DecidableEq, Repr

/-- Caller-side verdict at a call site of a local helper. -/
inductive CallerVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Whether a single exit observation is a deliverable fresh heap site
(before checking disjointness from formal parameter sites). Mirrors
`observe_out_slot` + `out_mode`. -/
def isDeliverableSite : SlotObservation → Bool
  | .site _ false .live .heap .identity => true
  | _ => false

/-- Whether a single exit observation is either `NULL` or a deliverable site. -/
def isStoredCandidate (obs : SlotObservation) : Bool :=
  match obs with
  | .null => true
  | _ => isDeliverableSite obs

/-- Whether a single exit observation is `NULL`. -/
def isNullObs : SlotObservation → Bool
  | .null => true
  | _ => false

/-- Proposal step (`legacy_summary.rs::out_mode`): returns `some nullable` for
an `Out { nullable }` candidate iff `exits` is non-empty, every exit is either
`NULL` or a non-null live heap identity site, and at least one exit delivers a
site. -/
def proposeOutMode (exits : List SlotObservation) : Option Bool :=
  if exits.isEmpty then none
  else if exits.all isStoredCandidate && exits.any isDeliverableSite then
    some (exits.any isNullObs)
  else none

/-- Validation predicate for one exit's out-slot observation against a proposed
`Out { nullable }` mode (`legacy_summary.rs::out_slots_match`).
Rejects parameter sites (`id ∈ parameterSites`), already-claimed sites
(`id ∈ claimed`), derived/interior pointers (`deriv ≠ .identity`), non-live or
non-heap sites, unresolved nullable sites, unwritten slots, and unknown
pointers. -/
def outSlotValid (parameterSites claimed : List Nat) (nullable : Bool) :
    SlotObservation → Bool
  | .site id siteNullable disp kind deriv =>
      (deriv == .identity) &&
      (kind == .heap) &&
      (disp == .live) &&
      (!siteNullable || nullable) &&
      !(id ∈ parameterSites) &&
      !(id ∈ claimed)
  | .null => nullable
  | .unwritten => false
  | .unknown => false

/-- Full body-derived owned out-slot summary decision: propose via
`proposeOutMode`, then validate every exit against `outSlotValid`. -/
def validateBodyOutSummary (parameterSites : List Nat)
    (exits : List SlotObservation) : Option Bool :=
  match proposeOutMode exits with
  | none => none
  | some nullable =>
      if exits.all (outSlotValid parameterSites [] nullable) then
        some nullable
      else
        none

/-- Caller verdict when invoking a local helper with out-slot summary
`publishedOut` (`none` = uncontracted, `some nullable` = validated `Out`). -/
def callerCallVerdict (publishedOut : Option Bool) (callerFrees : Bool) :
    CallerVerdict :=
  match publishedOut with
  | none => .unknown
  | some _ => if callerFrees then .safe else .unsafe_

/-! ## Helper lemmas -/

private theorem all_mem {α : Type} {p : α → Bool} {xs : List α}
    (h : xs.all p = true) {x : α} (hx : x ∈ xs) : p x = true := by
  rw [List.all_eq_true] at h
  exact h x hx

private theorem any_mem {α : Type} {p : α → Bool} {xs : List α} {x : α}
    (hx : x ∈ xs) (h : p x = true) : xs.any p = true := by
  rw [List.any_eq_true]
  exact ⟨x, hx, h⟩

/-! ## Fail-closed refusal theorems -/

/-- Any exit storing a formal parameter site (`*out = borrowed_formal` or a
local copy of a formal) causes `validateBodyOutSummary` to refuse (`none`). -/
theorem borrowed_formal_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id : Nat) (siteNull : Bool) (disp : SiteDisposition)
    (kind : ResourceKind) (deriv : Derivation)
    (hparam : id ∈ parameterSites)
    (hmem : SlotObservation.site id siteNull disp kind deriv ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  cases hprop : proposeOutMode exits with
  | none => rfl
  | some nullable =>
    have hfail : outSlotValid parameterSites [] nullable
        (SlotObservation.site id siteNull disp kind deriv) = false := by
      simp [outSlotValid, hparam]
    have hnotall : exits.all (outSlotValid parameterSites [] nullable) = false := by
      cases hall : exits.all (outSlotValid parameterSites [] nullable) with
      | false => rfl
      | true =>
        have ht := all_mem hall hmem
        rw [hfail] at ht
        contradiction
    simp [hnotall]

/-- Any exit storing a borrowed alias (`Derivation.borrowedAlias`) causes
`validateBodyOutSummary` to refuse (`none`). -/
theorem borrowed_alias_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id base : Nat) (siteNull : Bool) (disp : SiteDisposition)
    (kind : ResourceKind)
    (hmem : SlotObservation.site id siteNull disp kind (.borrowedAlias base) ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  cases hprop : proposeOutMode exits with
  | none => rfl
  | some nullable =>
    have hfail : outSlotValid parameterSites [] nullable
        (SlotObservation.site id siteNull disp kind (.borrowedAlias base)) = false := by
      simp [outSlotValid]
    have hnotall : exits.all (outSlotValid parameterSites [] nullable) = false := by
      cases hall : exits.all (outSlotValid parameterSites [] nullable) with
      | false => rfl
      | true =>
        have ht := all_mem hall hmem
        rw [hfail] at ht
        contradiction
    simp [hnotall]

/-- Any exit storing a borrowed interior pointer (`Derivation.interior`) causes
`validateBodyOutSummary` to refuse (`none`). -/
theorem borrowed_interior_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id base : Nat) (siteNull : Bool) (disp : SiteDisposition)
    (kind : ResourceKind)
    (hmem : SlotObservation.site id siteNull disp kind (.interior base) ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  cases hprop : proposeOutMode exits with
  | none => rfl
  | some nullable =>
    have hfail : outSlotValid parameterSites [] nullable
        (SlotObservation.site id siteNull disp kind (.interior base)) = false := by
      simp [outSlotValid]
    have hnotall : exits.all (outSlotValid parameterSites [] nullable) = false := by
      cases hall : exits.all (outSlotValid parameterSites [] nullable) with
      | false => rfl
      | true =>
        have ht := all_mem hall hmem
        rw [hfail] at ht
        contradiction
    simp [hnotall]

/-- Any exit observing an unknown/untracked pointer (e.g. string literal,
untracked member, or unbound borrowed pointer) refuses (`none`). -/
theorem unknown_or_literal_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (hmem : SlotObservation.unknown ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  cases hprop : proposeOutMode exits with
  | none => rfl
  | some nullable =>
    have hnotall : exits.all (outSlotValid parameterSites [] nullable) = false := by
      cases hall : exits.all (outSlotValid parameterSites [] nullable) with
      | false => rfl
      | true =>
        have ht := all_mem hall hmem
        simp [outSlotValid] at ht
    simp [hnotall]

/-- Any exit leaving the out slot unwritten refuses an ordinary owned `Out`
summary (`none`). -/
theorem unwritten_exit_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (hmem : SlotObservation.unwritten ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  cases hprop : proposeOutMode exits with
  | none => rfl
  | some nullable =>
    have hnotall : exits.all (outSlotValid parameterSites [] nullable) = false := by
      cases hall : exits.all (outSlotValid parameterSites [] nullable) with
      | false => rfl
      | true =>
        have ht := all_mem hall hmem
        simp [outSlotValid] at ht
    simp [hnotall]

/-- Any exit storing an unresolved possibly-null site refuses (`none`). -/
theorem nullable_unresolved_site_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id : Nat) (disp : SiteDisposition) (kind : ResourceKind) (deriv : Derivation)
    (hmem : SlotObservation.site id true disp kind deriv ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  have hprop : proposeOutMode exits = none := by
    unfold proposeOutMode
    by_cases he : exits.isEmpty = true
    · simp [he]
    · simp only [he, Bool.false_eq_true, ↓reduceIte]
      have hnot : exits.all isStoredCandidate = false := by
        cases hall : exits.all isStoredCandidate with
        | false => rfl
        | true =>
          have ht := all_mem hall hmem
          simp [isStoredCandidate, isDeliverableSite] at ht
      simp [hnot]
  simp [hprop]

/-- Any exit storing a non-live site (e.g. released or escaped) refuses (`none`). -/
theorem non_live_site_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id : Nat) (siteNull : Bool) (disp : SiteDisposition)
    (kind : ResourceKind) (deriv : Derivation)
    (hdisp : disp ≠ .live)
    (hmem : SlotObservation.site id siteNull disp kind deriv ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  cases hprop : proposeOutMode exits with
  | none => rfl
  | some nullable =>
    have hfail : outSlotValid parameterSites [] nullable
        (SlotObservation.site id siteNull disp kind deriv) = false := by
      cases disp <;> simp_all [outSlotValid]
    have hnotall : exits.all (outSlotValid parameterSites [] nullable) = false := by
      cases hall : exits.all (outSlotValid parameterSites [] nullable) with
      | false => rfl
      | true =>
        have ht := all_mem hall hmem
        rw [hfail] at ht
        contradiction
    simp [hnotall]

/-- Any exit storing a non-heap resource refuses (`none`). -/
theorem non_heap_site_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id : Nat) (siteNull : Bool) (disp : SiteDisposition) (deriv : Derivation)
    (hmem : SlotObservation.site id siteNull disp .nonHeap deriv ∈ exits) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  cases hprop : proposeOutMode exits with
  | none => rfl
  | some nullable =>
    have hfail : outSlotValid parameterSites [] nullable
        (SlotObservation.site id siteNull disp .nonHeap deriv) = false := by
      simp [outSlotValid]
    have hnotall : exits.all (outSlotValid parameterSites [] nullable) = false := by
      cases hall : exits.all (outSlotValid parameterSites [] nullable) with
      | false => rfl
      | true =>
        have ht := all_mem hall hmem
        rw [hfail] at ht
        contradiction
    simp [hnotall]

/-- A body whose exits only store `NULL` (no fresh allocation) refuses (`none`). -/
theorem null_only_exits_refused (parameterSites : List Nat)
    (exits : List SlotObservation)
    (hnull : ∀ s ∈ exits, s = .null) :
    validateBodyOutSummary parameterSites exits = none := by
  unfold validateBodyOutSummary
  have hprop : proposeOutMode exits = none := by
    unfold proposeOutMode
    by_cases he : exits.isEmpty = true
    · simp [he]
    · simp only [he, Bool.false_eq_true, ↓reduceIte]
      have hno : exits.any isDeliverableSite = false := by
        cases hany : exits.any isDeliverableSite with
        | false => rfl
        | true =>
          rw [List.any_eq_true] at hany
          obtain ⟨s, hs, hdel⟩ := hany
          rw [hnull s hs] at hdel
          simp [isDeliverableSite] at hdel
      simp [hno]
  simp [hprop]

/-- A body with no reachable exits refuses (`none`). -/
theorem empty_exits_refused (parameterSites : List Nat) :
    validateBodyOutSummary parameterSites [] = none := by
  simp [validateBodyOutSummary, proposeOutMode]

/-- Two out slots claiming the same site fail validation on the second slot. -/
theorem dual_slot_alias_refused (parameterSites claimed : List Nat)
    (nullable : Bool) (id : Nat) (siteNull : Bool) (disp : SiteDisposition)
    (kind : ResourceKind) (deriv : Derivation)
    (hclaimed : id ∈ claimed) :
    outSlotValid parameterSites claimed nullable
      (.site id siteNull disp kind deriv) = false := by
  simp [outSlotValid, hclaimed]

/-! ## Soundness invariant and caller verdict boundary -/

/-- Whenever `validateBodyOutSummary` publishes `some nullable`, every exit
either stores `NULL` (with `nullable = true`) or delivers a strictly fresh,
non-null, live, heap, identity-derived site disjoint from `parameterSites`. -/
theorem validated_out_guarantees_fresh_identity (parameterSites : List Nat)
    (exits : List SlotObservation) (nullable : Bool)
    (hval : validateBodyOutSummary parameterSites exits = some nullable) :
    ∀ s ∈ exits,
      (s = .null ∧ nullable = true) ∨
      ∃ id, s = .site id false .live .heap .identity ∧ id ∉ parameterSites := by
  intro s hs
  unfold validateBodyOutSummary at hval
  cases hprop : proposeOutMode exits with
  | none => simp [hprop] at hval
  | some propNull =>
    simp only [hprop] at hval
    split at hval
    · rename_i hall
      cases hval
      have hvalid := all_mem hall hs
      unfold proposeOutMode at hprop
      split at hprop
      · contradiction
      · split at hprop
        · rename_i hand
          simp only [Bool.and_eq_true] at hand
          have hcand := all_mem hand.1 hs
          cases s with
          | unwritten => simp [outSlotValid] at hvalid
          | unknown => simp [outSlotValid] at hvalid
          | null =>
            left
            exact ⟨rfl, by simpa [outSlotValid] using hvalid⟩
          | site id siteNull disp kind deriv =>
            right
            cases siteNull with
            | true => simp [isStoredCandidate, isDeliverableSite] at hcand
            | false =>
              cases disp <;> try (simp [outSlotValid] at hvalid)
              cases kind <;> try (simp at hvalid)
              cases deriv <;> try (simp at hvalid)
              have hnotmem : id ∉ parameterSites := by
                intro hmem
                simp [hmem] at hvalid
              exact ⟨id, rfl, hnotmem⟩
        · contradiction
    · contradiction

/-- When no body-derived summary is published, the caller's call site stays
`Unknown` (never `Safe`), regardless of whether the caller frees `*out`. -/
theorem no_summary_caller_never_safe (parameterSites : List Nat)
    (exits : List SlotObservation) (callerFrees : Bool)
    (href : validateBodyOutSummary parameterSites exits = none) :
    callerCallVerdict (validateBodyOutSummary parameterSites exits) callerFrees = .unknown ∧
    callerCallVerdict (validateBodyOutSummary parameterSites exits) callerFrees ≠ .safe := by
  simp [href, callerCallVerdict]

/-- Corollary: a caller attempting `q_free(*out)` after a helper that writes a
borrowed formal into `*out` stays `Unknown` (never `Safe`). -/
theorem borrowed_formal_caller_free_never_safe (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id : Nat) (siteNull : Bool) (disp : SiteDisposition)
    (kind : ResourceKind) (deriv : Derivation)
    (hparam : id ∈ parameterSites)
    (hmem : SlotObservation.site id siteNull disp kind deriv ∈ exits) :
    callerCallVerdict (validateBodyOutSummary parameterSites exits) true = .unknown := by
  have href := borrowed_formal_refused parameterSites exits id siteNull disp kind deriv hparam hmem
  exact (no_summary_caller_never_safe parameterSites exits true href).1

/-- Corollary: a caller attempting `q_free(*out)` after a helper that writes a
borrowed alias into `*out` stays `Unknown` (never `Safe`). -/
theorem borrowed_alias_caller_free_never_safe (parameterSites : List Nat)
    (exits : List SlotObservation)
    (id base : Nat) (siteNull : Bool) (disp : SiteDisposition)
    (kind : ResourceKind)
    (hmem : SlotObservation.site id siteNull disp kind (.borrowedAlias base) ∈ exits) :
    callerCallVerdict (validateBodyOutSummary parameterSites exits) true = .unknown := by
  have href := borrowed_alias_refused parameterSites exits id base siteNull disp kind hmem
  exact (no_summary_caller_never_safe parameterSites exits true href).1

/-! ## Positive controls: fresh owned allocation out-slot summaries -/

/-- A helper whose exit delivers a fresh, live, non-null, heap, identity site
disjoint from `parameterSites` validates as non-null `Out` (`some false`), and
a caller freeing `*out` certifies `Safe`. -/
theorem fresh_nonnull_allocation_validates (parameterSites : List Nat) (id : Nat)
    (hfresh : id ∉ parameterSites) :
    validateBodyOutSummary parameterSites
      [.site id false .live .heap .identity] = some false ∧
    callerCallVerdict
      (validateBodyOutSummary parameterSites [.site id false .live .heap .identity])
      true = .safe := by
  have hval : validateBodyOutSummary parameterSites
      [.site id false .live .heap .identity] = some false := by
    simp [validateBodyOutSummary, proposeOutMode, isStoredCandidate,
      isDeliverableSite, isNullObs, outSlotValid, hfresh]
  exact ⟨hval, by simp [hval, callerCallVerdict]⟩

/-- A helper whose exits deliver either a fresh live non-null heap identity site
(`id ∉ parameterSites`) or `NULL` validates as nullable `Out` (`some true`),
and a caller freeing `*out` certifies `Safe`. -/
theorem fresh_or_null_allocation_validates (parameterSites : List Nat) (id : Nat)
    (hfresh : id ∉ parameterSites) :
    validateBodyOutSummary parameterSites
      [.null, .site id false .live .heap .identity] = some true ∧
    callerCallVerdict
      (validateBodyOutSummary parameterSites [.null, .site id false .live .heap .identity])
      true = .safe := by
  have hval : validateBodyOutSummary parameterSites
      [.null, .site id false .live .heap .identity] = some true := by
    simp [validateBodyOutSummary, proposeOutMode, isStoredCandidate,
      isDeliverableSite, isNullObs, outSlotValid, hfresh]
  exact ⟨hval, by simp [hval, callerCallVerdict]⟩

end QCore.OutParameterBorrowedSlot
