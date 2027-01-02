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
# Union and bit-field leaves blocked by other causes (card CG13-UNION-LEAVES-OTHER-CAUSES)

Formal Lean 4 parity model for the conformance boundary of card
**CG13-UNION-LEAVES-OTHER-CAUSES**: union-member and bit-field path leaves that
gateway rule 10w (`crates/qcore-c-gateway/src/union_bitfield.rs`) reads past,
but another gateway cause keeps refused fail-closed.

* **Fail-closed composition.** Reading a union or bit-field step under rule 10w
  is necessary but never sufficient for a `Safe` verdict. Every independent
  cause — a pointer-valued store through a union member (`Access.pointerStore`,
  refused by rule 10w), writing through a freed/dead tracked owner
  (`ownerLive = false`), a `volatile` or `_Atomic` member or base qualifier
  (`qualifierClean = false`), cross-member union type punning on a pointer read
  (`punned = true`), a union bit-field (`Storage.unionBitfield`), or any other
  blocking cause (`otherCauseBlocks = true`, such as releasing a union-read
  borrow, returning a pointer read through a union, or taking the address of a
  union pointer member) — keeps the leaf non-`Safe`.
* **Soundness.** A leaf certifies `Safe` only when qualifiers are clean, rule
  10w admits the step, the owner is live/untracked, and no other cause blocks.
* **Positive controls.** Clean scalar reads and writes of a single union scalar
  member (`u->a = 1; return u->a;`) and struct bit-field (`s->bf = 2; return
  s->bf;`) on an untracked/live formal certify `Safe`.

Pinned by `crates/qcore-c-gateway/tests/union_leaves_other_causes.rs`.
-/

namespace QCore.UnionLeavesOtherCauses

open QCore.UnionBitfieldPlace

/-- Why a union or bit-field leaf fails to certify `Safe`. -/
inductive RefusalReason where
  /-- Refused directly by rule 10w (`union_bitfield::decide`). -/
  | rule10w (outcome : Outcome)
  /-- The base owner is freed or not proved live. -/
  | deadOwner
  /-- The member or base carries a `volatile` or `_Atomic` qualifier. -/
  | volatileOrAtomic
  /-- Another independent gateway cause blocks the leaf (e.g. borrow release,
  pointer return, address-of union pointer member, uncontracted call). -/
  | otherCause
  deriving DecidableEq, Repr

/-- Composed leaf decision: either certified `Safe` with rule 10w's admitted
outcome, or refused fail-closed with a named reason. -/
inductive LeafDecision where
  | certifySafe (outcome : Outcome)
  | refuse (reason : RefusalReason)
  deriving DecidableEq, Repr

/-- Whether a leaf decision certifies `Safe`. -/
def LeafDecision.isSafe : LeafDecision → Bool
  | .certifySafe _ => true
  | .refuse _ => false

/-- Abstract context for evaluating a union or bit-field path leaf against
rule 10w and all co-occurring gateway causes. -/
structure LeafContext where
  storage : Storage
  access : Access
  punned : Bool
  custodyFree : Bool
  ownerLive : Bool
  qualifierClean : Bool
  otherCauseBlocks : Bool
  deriving DecidableEq, Repr

/-- Fail-closed composition of rule 10w (`decideStep`) with qualifier, owner
liveness, and other-cause gates. -/
def evaluateLeaf (ctx : LeafContext) : LeafDecision :=
  if !ctx.qualifierClean then
    .refuse .volatileOrAtomic
  else
    let outcome := decideStep ctx.storage ctx.access ctx.punned ctx.custodyFree
    if !outcome.admits then
      .refuse (.rule10w outcome)
    else if !ctx.ownerLive then
      .refuse .deadOwner
    else if ctx.otherCauseBlocks then
      .refuse .otherCause
    else
      .certifySafe outcome

-- ---- Negative fail-closed theorems -----------------------------------------

/-- Storing a pointer into a union pointer member (`u->p = q_alloc();`,
`u->p = q;`, `u->p = 0;`) never certifies `Safe`, regardless of flags or other
gates. -/
theorem union_pointer_store_never_safe
    (punned custodyFree ownerLive qualifierClean otherCauseBlocks : Bool) :
    (evaluateLeaf {
      storage := .union
      access := .pointerStore
      punned := punned
      custodyFree := custodyFree
      ownerLive := ownerLive
      qualifierClean := qualifierClean
      otherCauseBlocks := otherCauseBlocks
    }).isSafe = false := by
  cases qualifierClean <;>
    simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

/-- Accessing a union or bit-field member through a freed/dead owner
(`q_free(u); u->a = 1;`) never certifies `Safe`, even when rule 10w admits the
step. -/
theorem freed_owner_access_never_safe
    (storage : Storage) (access : Access)
    (punned custodyFree qualifierClean otherCauseBlocks : Bool) :
    (evaluateLeaf {
      storage := storage
      access := access
      punned := punned
      custodyFree := custodyFree
      ownerLive := false
      qualifierClean := qualifierClean
      otherCauseBlocks := otherCauseBlocks
    }).isSafe = false := by
  cases qualifierClean <;> cases storage <;> cases access <;>
    cases punned <;> cases custodyFree <;>
    simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

/-- Accessing a `volatile` or `_Atomic` union or bit-field member (or through
a `volatile`/`_Atomic` base) never certifies `Safe`. -/
theorem volatile_or_atomic_access_never_safe
    (storage : Storage) (access : Access)
    (punned custodyFree ownerLive otherCauseBlocks : Bool) :
    evaluateLeaf {
      storage := storage
      access := access
      punned := punned
      custodyFree := custodyFree
      ownerLive := ownerLive
      qualifierClean := false
      otherCauseBlocks := otherCauseBlocks
    } = .refuse .volatileOrAtomic ∧
    (evaluateLeaf {
      storage := storage
      access := access
      punned := punned
      custodyFree := custodyFree
      ownerLive := ownerLive
      qualifierClean := false
      otherCauseBlocks := otherCauseBlocks
    }).isSafe = false := by
  simp [evaluateLeaf, LeafDecision.isSafe]

/-- Cross-member union type punning on a pointer read (`u->a = 1; ... u->p`)
never certifies `Safe`. -/
theorem punned_union_pointer_read_never_safe
    (custodyFree ownerLive qualifierClean otherCauseBlocks : Bool) :
    (evaluateLeaf {
      storage := .union
      access := .pointerRead
      punned := true
      custodyFree := custodyFree
      ownerLive := ownerLive
      qualifierClean := qualifierClean
      otherCauseBlocks := otherCauseBlocks
    }).isSafe = false := by
  cases qualifierClean <;>
    simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

/-- Any blocking second cause (`otherCauseBlocks = true`: e.g. releasing a
union-read borrow, pointer return, or address-of a union pointer member) keeps
the leaf non-`Safe`, even when rule 10w reads past the union/bit-field step. -/
theorem other_cause_blocks_even_when_rule10w_admits
    (storage : Storage) (access : Access)
    (punned custodyFree ownerLive qualifierClean : Bool) :
    (evaluateLeaf {
      storage := storage
      access := access
      punned := punned
      custodyFree := custodyFree
      ownerLive := ownerLive
      qualifierClean := qualifierClean
      otherCauseBlocks := true
    }).isSafe = false := by
  cases qualifierClean <;> cases ownerLive <;> cases storage <;> cases access <;>
    cases punned <;> cases custodyFree <;>
    simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

/-- A bit-field inside a union (`Storage.unionBitfield`) or an unread layout
(`Storage.unread`) never certifies `Safe`. -/
theorem union_bitfield_and_unread_never_safe
    (access : Access) (punned custodyFree ownerLive qualifierClean otherCauseBlocks : Bool) :
    (evaluateLeaf {
      storage := .unionBitfield
      access := access
      punned := punned
      custodyFree := custodyFree
      ownerLive := ownerLive
      qualifierClean := qualifierClean
      otherCauseBlocks := otherCauseBlocks
    }).isSafe = false ∧
    (evaluateLeaf {
      storage := .unread
      access := access
      punned := punned
      custodyFree := custodyFree
      ownerLive := ownerLive
      qualifierClean := qualifierClean
      otherCauseBlocks := otherCauseBlocks
    }).isSafe = false := by
  cases qualifierClean <;> cases access <;>
    simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

/-- Rule 10w admitting a union/bit-field step does not alone imply `Safe`:
a freed owner, a `volatile`/`_Atomic` qualifier, or another blocking cause
keeps the leaf refused. -/
theorem rule10w_admission_not_sufficient_for_safe :
    ∃ ctx : LeafContext,
      (decideStep ctx.storage ctx.access ctx.punned ctx.custodyFree).admits = true ∧
      (evaluateLeaf ctx).isSafe = false := by
  refine ⟨{
    storage := .union
    access := .scalarStore
    punned := false
    custodyFree := true
    ownerLive := false
    qualifierClean := true
    otherCauseBlocks := false
  }, ?_, ?_⟩
  · rfl
  · rfl

-- ---- Soundness theorem -----------------------------------------------------

/-- Soundness of `evaluateLeaf`: a `Safe` certification requires clean
qualifiers, rule 10w admission, a live/untracked owner, and no other blocking
cause. -/
theorem safe_leaf_requires_all_gates (ctx : LeafContext)
    (hsafe : (evaluateLeaf ctx).isSafe = true) :
    ctx.qualifierClean = true ∧
      (decideStep ctx.storage ctx.access ctx.punned ctx.custodyFree).admits = true ∧
      ctx.ownerLive = true ∧
      ctx.otherCauseBlocks = false := by
  cases hq : ctx.qualifierClean
  · simp [evaluateLeaf, hq, LeafDecision.isSafe] at hsafe
  · cases ha : (decideStep ctx.storage ctx.access ctx.punned ctx.custodyFree).admits
    · simp [evaluateLeaf, hq, ha, LeafDecision.isSafe] at hsafe
    · cases hl : ctx.ownerLive
      · simp [evaluateLeaf, hq, ha, hl, LeafDecision.isSafe] at hsafe
      · cases ho : ctx.otherCauseBlocks
        · exact ⟨rfl, rfl, rfl, rfl⟩
        · simp [evaluateLeaf, hq, ha, hl, ho, LeafDecision.isSafe] at hsafe

-- ---- Positive controls -----------------------------------------------------

/-- Clean scalar write to a single union scalar member on a live/untracked
formal (`u->a = 1;`) certifies `Safe` (`.neutral` for a custody-free union,
`.framed` for a union with a pointer sibling). -/
theorem clean_union_scalar_write_certifies_safe (punned custodyFree : Bool) :
    evaluateLeaf {
      storage := .union
      access := .scalarStore
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    } = .certifySafe (if custodyFree then .neutral else .framed) ∧
    (evaluateLeaf {
      storage := .union
      access := .scalarStore
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    }).isSafe = true := by
  cases custodyFree <;>
    simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

/-- Clean scalar read from a single union scalar member on a live/untracked
formal (`return u->a;`) certifies `Safe` with `.neutral`. -/
theorem clean_union_scalar_read_certifies_safe (punned custodyFree : Bool) :
    evaluateLeaf {
      storage := .union
      access := .scalarRead
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    } = .certifySafe .neutral ∧
    (evaluateLeaf {
      storage := .union
      access := .scalarRead
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    }).isSafe = true := by
  simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

/-- Clean scalar read (`return s->bf;`) and write (`s->bf = 2;`) of a struct
bit-field on a live/untracked formal certify `Safe` with `.unitRead` and
`.unitWrite`. -/
theorem clean_bitfield_scalar_read_and_write_certify_safe (punned custodyFree : Bool) :
    evaluateLeaf {
      storage := .bitfield
      access := .scalarRead
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    } = .certifySafe .unitRead ∧
    evaluateLeaf {
      storage := .bitfield
      access := .scalarStore
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    } = .certifySafe .unitWrite ∧
    (evaluateLeaf {
      storage := .bitfield
      access := .scalarRead
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    }).isSafe = true ∧
    (evaluateLeaf {
      storage := .bitfield
      access := .scalarStore
      punned := punned
      custodyFree := custodyFree
      ownerLive := true
      qualifierClean := true
      otherCauseBlocks := false
    }).isSafe = true := by
  simp [evaluateLeaf, decideStep, Outcome.admits, LeafDecision.isSafe]

end QCore.UnionLeavesOtherCauses
