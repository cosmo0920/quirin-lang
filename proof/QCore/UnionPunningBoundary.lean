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

import QCore.UnionBitfieldPlace

/-!
# Flow-insensitive union punning boundary (card CG13-UNION-PUNNING-FLOW-INSENSITIVE)

Formal Lean 4 parity model for gateway rule 10w's flow- and tag-insensitive
union punning check (`crates/qcore-c-gateway/src/union_bitfield.rs`: `punned`,
`writes_other_member`, and `decide_path`).

* **Flow- and tag-insensitive refusal.** A pointer value read through a union
  member (or a pointer loaded through one to read through, `hopAfter = true`)
  is refused fail-closed (`Outcome.refusedPunned`) whenever the enclosing
  function stores through (`=`, compound assignment), increments/decrements
  (`++`, `--`), or takes the address of (`&`) another member of a union of the
  same record anywhere in the function (before the read, after the read, or in
  another branch), or writes/addresses a whole object of its unqualified union
  type.
* **Missing-function fail-closed.** When the enclosing function AST is absent
  (`none`), `decide_path` treats any union pointer read as punned and refuses
  fail-closed.
* **Soundness.** Any union pointer read admitted by rule 10w is a target-free
  borrow (`Outcome.borrow`) in a function with zero conflicting member writes,
  increments, address-of sites, or whole-union writes/addresses anywhere in the
  function body.
* **Positive controls.** Unpunned union scalar reads remain `Outcome.neutral`
  (custody-neutral regardless of sibling writes), and union pointer reads in
  functions with no conflicting sibling or whole-union sites remain
  `Outcome.borrow`.

Pinned by `crates/qcore-c-gateway/tests/union_punning_boundary.rs`.
-/

namespace QCore.UnionPunningBoundary

open QCore.UnionBitfieldPlace

/-- Syntactic mutation or address-taking operation visited by `union_bitfield::punned`. -/
inductive SiteOp where
  | assign
  | compoundAssign
  | increment
  | decrement
  | addressOf
  deriving DecidableEq, Repr

/-- Where a mutation or address-taking site appears relative to the union read.
Rule 10w is flow-insensitive, so `Position` never affects `punsRead`. -/
inductive Position where
  | beforeRead
  | afterRead
  | otherBranch
  | sameBranch
  deriving DecidableEq, Repr

/-- Abstract target of a visited write or address-taking site after stripping
outer casts/parens and walking member, subscript, pointer-offset (`+`/`-`),
and dereference steps. -/
inductive SiteTarget where
  /-- Access through member `member` of union record `record`. -/
  | unionMember (record member : Nat)
  /-- Whole-object write or address-of an object whose unqualified type is union `record`. -/
  | wholeUnion (record : Nat)
  /-- Any unrelated place (ordinary struct field, plain local, etc.). -/
  | other
  deriving DecidableEq, Repr

/-- One write or address-taking site in the enclosing function body. -/
structure Site where
  op : SiteOp
  target : SiteTarget
  position : Position
  deriving DecidableEq, Repr

/-- Whether one site conflicts with a pointer read through `(record, member)`
(`writes_other_member` in `union_bitfield.rs`). Flow- and tag-insensitive:
ignores `site.position` and applies to any object of union `record`. -/
def punsRead (record member : Nat) (site : Site) : Bool :=
  match site.target with
  | .unionMember r m => r == record && m != member
  | .wholeUnion r => r == record
  | .other => false

/-- Flow-insensitive punning predicate over all write/address sites in the
enclosing function (`punned` in `union_bitfield.rs`). -/
def isPunned (record member : Nat) (sites : List Site) : Bool :=
  sites.any (punsRead record member)

/-- Option-lifted punning predicate matching `function.is_none_or(|f| punned(...))`
in `decide_path`: absent function AST fails closed to `true`. -/
def isPunnedOpt (record member : Nat) : Option (List Site) → Bool
  | none => true
  | some sites => isPunned record member sites

/-- Effective access of a union member step in `decide_path`: a pointer hop
after the union step forces `.pointerRead` regardless of `finalAccess`. -/
def stepAccess (hopAfter : Bool) (finalAccess : Access) : Access :=
  if hopAfter then .pointerRead else finalAccess

/-- Rule 10w decision on a union member step given the enclosing function's sites. -/
def decideUnionStep (record member : Nat) (hopAfter : Bool) (finalAccess : Access)
    (custodyFree : Bool) (sites : Option (List Site)) : Outcome :=
  let access := stepAccess hopAfter finalAccess
  let pun := access == .pointerRead && isPunnedOpt record member sites
  decideStep .union access pun custodyFree

/-- Soundness invariant: no site anywhere in `sites` writes, increments,
decrements, or takes the address of another member of `record` or of a whole
object of `record`'s type. -/
def NoConflictingSite (record member : Nat) (sites : List Site) : Prop :=
  ∀ s ∈ sites, punsRead record member s = false

-- ---- Characterization & flow-insensitivity theorems ------------------------

theorem isPunned_eq_true_iff (record member : Nat) (sites : List Site) :
    isPunned record member sites = true ↔
      ∃ s ∈ sites, punsRead record member s = true := by
  simp [isPunned, List.any_eq_true]

theorem isPunned_eq_false_iff (record member : Nat) (sites : List Site) :
    isPunned record member sites = false ↔ NoConflictingSite record member sites := by
  simp [isPunned, NoConflictingSite, List.any_eq_false]

/-- `punsRead` depends only on the target, never on `position` or `op`. -/
theorem punsRead_position_irrelevant (record member : Nat)
    (op₁ op₂ : SiteOp) (t : SiteTarget) (p₁ p₂ : Position) :
    punsRead record member ⟨op₁, t, p₁⟩ = punsRead record member ⟨op₂, t, p₂⟩ := by
  cases t <;> rfl

/-- Adding more sites to a function body is monotone fail-closed: once a union
pointer read is punned, it remains punned in any superset of sites. -/
theorem isPunned_monotone (record member : Nat) (sites₁ sites₂ : List Site)
    (hsub : ∀ s, s ∈ sites₁ → s ∈ sites₂)
    (hpun : isPunned record member sites₁ = true) :
    isPunned record member sites₂ = true := by
  rw [isPunned_eq_true_iff] at hpun ⊢
  rcases hpun with ⟨s, hs, hconf⟩
  exact ⟨s, hsub s hs, hconf⟩

-- ---- Negative fail-closed refusal theorems ---------------------------------

/-- Any conflicting member store, compound assignment, increment, decrement, or
address-of (`m ≠ member` in `record`), at any position (before, after, or in
another branch), refuses a union pointer read fail-closed. -/
theorem conflicting_member_site_refuses_pointer_read
    (record member otherMember : Nat) (op : SiteOp) (pos : Position)
    (custodyFree : Bool) (sites : List Site)
    (hne : otherMember ≠ member)
    (hmem : ⟨op, .unionMember record otherMember, pos⟩ ∈ sites) :
    decideUnionStep record member false .pointerRead custodyFree (some sites) = .refusedPunned ∧
      (decideUnionStep record member false .pointerRead custodyFree (some sites)).admits = false := by
  have hpun : isPunned record member sites = true := by
    rw [isPunned_eq_true_iff]
    refine ⟨⟨op, .unionMember record otherMember, pos⟩, hmem, ?_⟩
    simp [punsRead, hne]
  simp [decideUnionStep, stepAccess, isPunnedOpt, hpun, decideStep, Outcome.admits]

/-- Any whole-union write or address-of (`wholeUnion record`), at any position,
refuses a union pointer read fail-closed. -/
theorem whole_union_site_refuses_pointer_read
    (record member : Nat) (op : SiteOp) (pos : Position)
    (custodyFree : Bool) (sites : List Site)
    (hmem : ⟨op, .wholeUnion record, pos⟩ ∈ sites) :
    decideUnionStep record member false .pointerRead custodyFree (some sites) = .refusedPunned ∧
      (decideUnionStep record member false .pointerRead custodyFree (some sites)).admits = false := by
  have hpun : isPunned record member sites = true := by
    rw [isPunned_eq_true_iff]
    refine ⟨⟨op, .wholeUnion record, pos⟩, hmem, ?_⟩
    simp [punsRead]
  simp [decideUnionStep, stepAccess, isPunnedOpt, hpun, decideStep, Outcome.admits]

/-- A pointer loaded through a union member to read or write through
(`hopAfter = true`) is refused fail-closed whenever any conflicting site exists,
regardless of `finalAccess`. -/
theorem conflicting_site_refuses_pointer_hop
    (record member : Nat) (finalAccess : Access) (custodyFree : Bool)
    (sites : List Site) (s : Site)
    (hmem : s ∈ sites) (hconf : punsRead record member s = true) :
    decideUnionStep record member true finalAccess custodyFree (some sites) = .refusedPunned ∧
      (decideUnionStep record member true finalAccess custodyFree (some sites)).admits = false := by
  have hpun : isPunned record member sites = true := by
    rw [isPunned_eq_true_iff]
    exact ⟨s, hmem, hconf⟩
  simp [decideUnionStep, stepAccess, isPunnedOpt, hpun, decideStep, Outcome.admits]

/-- When the enclosing function AST is unavailable (`none`), every union
pointer read fails closed as `.refusedPunned`. -/
theorem missing_function_refuses_pointer_read
    (record member : Nat) (hopAfter : Bool) (finalAccess : Access) (custodyFree : Bool)
    (hptr : hopAfter = true ∨ finalAccess = .pointerRead) :
    decideUnionStep record member hopAfter finalAccess custodyFree none = .refusedPunned ∧
      (decideUnionStep record member hopAfter finalAccess custodyFree none).admits = false := by
  rcases hptr with rfl | rfl
  · simp [decideUnionStep, stepAccess, isPunnedOpt, decideStep, Outcome.admits]
  · cases hopAfter <;> simp [decideUnionStep, stepAccess, isPunnedOpt, decideStep, Outcome.admits]

-- ---- Soundness theorem -----------------------------------------------------

/-- Soundness of admitted union pointer reads: if rule 10w admits a union
pointer read (direct or via a pointer hop), the outcome is necessarily a
target-free `.borrow`, the enclosing function AST was present, and no
conflicting sibling or whole-union write/address exists anywhere in the
function. -/
theorem admitted_pointer_read_is_sound
    (record member : Nat) (hopAfter : Bool) (finalAccess : Access)
    (custodyFree : Bool) (sitesOpt : Option (List Site))
    (hptr : hopAfter = true ∨ finalAccess = .pointerRead)
    (hadmit : (decideUnionStep record member hopAfter finalAccess custodyFree sitesOpt).admits = true) :
    decideUnionStep record member hopAfter finalAccess custodyFree sitesOpt = .borrow ∧
      ∃ sites, sitesOpt = some sites ∧ NoConflictingSite record member sites := by
  have hacc : stepAccess hopAfter finalAccess = .pointerRead := by
    rcases hptr with rfl | rfl
    · rfl
    · cases hopAfter <;> rfl
  cases sitesOpt with
  | none =>
    simp [decideUnionStep, hacc, isPunnedOpt, decideStep, Outcome.admits] at hadmit
  | some sites =>
    cases hpun : isPunned record member sites with
    | true =>
      simp [decideUnionStep, hacc, isPunnedOpt, hpun, decideStep, Outcome.admits] at hadmit
    | false =>
      refine ⟨?_, sites, rfl, (isPunned_eq_false_iff record member sites).mp hpun⟩
      simp [decideUnionStep, hacc, isPunnedOpt, hpun, decideStep]

-- ---- Positive controls -----------------------------------------------------

/-- An unpunned (or even sibling-written) union scalar read with no pointer hop
is always `Outcome.neutral` and admitted, because scalar values carry no custody. -/
theorem union_scalar_read_is_neutral
    (record member : Nat) (custodyFree : Bool) (sitesOpt : Option (List Site)) :
    decideUnionStep record member false .scalarRead custodyFree sitesOpt = .neutral ∧
      (decideUnionStep record member false .scalarRead custodyFree sitesOpt).admits = true := by
  simp [decideUnionStep, stepAccess, decideStep, Outcome.admits]

/-- A union pointer read in a function with no write/address sites at all is
admitted as a target-free `.borrow`. -/
theorem empty_sites_pointer_read_is_borrow
    (record member : Nat) (custodyFree : Bool) :
    decideUnionStep record member false .pointerRead custodyFree (some []) = .borrow ∧
      (decideUnionStep record member false .pointerRead custodyFree (some [])).admits = true := by
  simp [decideUnionStep, stepAccess, isPunnedOpt, isPunned, decideStep, Outcome.admits]

/-- A union pointer read in a function whose only sites touch the same member
`member`, an unrelated union record, or `.other` is admitted as `.borrow`. -/
theorem same_member_or_unrelated_sites_keep_pointer_read_borrow
    (record member : Nat) (custodyFree : Bool) (sites : List Site)
    (hsame : ∀ s ∈ sites,
      (∃ op pos, s = ⟨op, .unionMember record member, pos⟩) ∨
      (∃ op r m pos, r ≠ record ∧ s = ⟨op, .unionMember r m, pos⟩) ∨
      (∃ op r pos, r ≠ record ∧ s = ⟨op, .wholeUnion r, pos⟩) ∨
      (∃ op pos, s = ⟨op, .other, pos⟩)) :
    decideUnionStep record member false .pointerRead custodyFree (some sites) = .borrow ∧
      (decideUnionStep record member false .pointerRead custodyFree (some sites)).admits = true := by
  have hno : NoConflictingSite record member sites := by
    intro s hs
    rcases hsame s hs with
      ⟨op, pos, rfl⟩ | ⟨op, r, m, pos, hne, rfl⟩ | ⟨op, r, pos, hne, rfl⟩ | ⟨op, pos, rfl⟩
    · simp [punsRead]
    · simp [punsRead, hne]
    · simp [punsRead, hne]
    · simp [punsRead]
  have hpun : isPunned record member sites = false :=
    (isPunned_eq_false_iff record member sites).mpr hno
  simp [decideUnionStep, stepAccess, isPunnedOpt, hpun, decideStep, Outcome.admits]

end QCore.UnionPunningBoundary
