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

import QCore.ChainedAccess

/-!
# Partition between admitted member chains and non-chain indirect accesses (card W44-CHAIN-CLASS-NOT-A-CHAIN)

The abstract classification boundary implemented by
`crates/qcore-c-gateway/src/indirect_chain_access.rs` (`parse_root`,
`parse_chain`, `ChainRefusal::NotAChain`, `scalar_chains`, `with_chains`,
`chain_statement`, `chain_condition`).

Card **W44-CHAIN-CLASS-NOT-A-CHAIN** records that pre-correction W43 census
classifiers counted non-chain shapes (typed declarators such as `T *x = e`,
separate single-selection arrows such as `a->b && c->d`, bare dereferences,
bare subscripts, casts, pointer-arithmetic roots, and call-result roots) as
chains. The gateway's chain recogniser (`parse_chain` / `chain_statement` /
`chain_condition`) strictly partitions indirect accesses into:

1. **Admitted member chains** (`admittedChain`): a single contiguous selection
   path of `2 ≤ k ≤ ChainedAccess.limit` (4) selections rooted at a typed
   record pointer, record object, or record array, with every intermediate
   link typed and valid and an admitted final member.
2. **Refused chain-shaped accesses** (`refusedChain`): a contiguous selection
   path of `k ≥ 2` selections that fails a typing, structural, depth, or leaf
   gate (always fail-closed `Unknown`).
3. **Non-chain indirect accesses** (`notAChain`, mirroring
   `ChainRefusal::NotAChain`): single selections (`p->f`, `s.f`, `(*p).f`),
   separate single-selection arrows (`a->b && c->d`), typed declarators without
   an embedded chain (`T *x = e`), dereferences of non-member pointers (`*p`,
   `**p`, `*(p->f)`), bare subscripts (`a[i]`, `a[i][j]`, `a[i]->f`),
   cast-rooted accesses (`((struct T *)vp)->b->k`), pointer-arithmetic or
   address-of rooted accesses (`(p + 1)->b->k`, `(&s)->b->k`), and call-result
   rooted accesses (`f()->b->k`).

Every non-chain access classifies as `notAChain`, is disjoint from
`admittedChain`, and stays strictly fail-closed (`failClosedUnknown`) in the
chain route.
-/

namespace QCore.W44ChainClassNotAChain

/-- Syntactic shape of an indirect-access or statement/condition operand
inspected by `indirect_chain_access::parse_chain`. -/
inductive AccessShape where
  /-- A single contiguous member-selection path rooted at a declared identifier
      (or `(*R).` / `a[i].`) with `selections` total selections. -/
  | memberChain
      (selections : Nat)
      (typedRoot : Bool)
      (validLinks : Bool)
      (admittedLeaf : Bool)
  /-- A single member selection (`p->f`, `s.f`, `(*p).f`). -/
  | singleSelection
  /-- Two or more separate single-selection arrows (`a->b && c->d`). -/
  | separateArrows
  /-- A typed declarator with initializer (`T *x = e`, `size_t n = e`) whose
      initializer contains no admitted member chain. -/
  | typedDeclarator
  /-- Dereference of a non-member pointer (`*p`, `**p`, `*(p + k)`, `*(p->f)`). -/
  | pointerDeref
  /-- Bare array subscript without a following `.field` member chain (`a[i]`,
      `a[i][j]`, `a[i]->f`). -/
  | bareSubscript
  /-- Cast-rooted indirect access (`((struct T *)vp)->b->k`). -/
  | castRooted
  /-- Pointer-arithmetic or address-of rooted access (`(p + 1)->b->k`,
      `(&s)->b->k`). -/
  | arithOrAddrRooted
  /-- Call-result rooted access (`f()->b->k`). -/
  | callRooted
  deriving DecidableEq, Repr

/-- Structural/type refusal reasons for chain-shaped accesses with `k ≥ 2`
selections (mirroring the non-`NotAChain` variants of `ChainRefusal`). -/
inductive ChainRefusalKind where
  | depthLimit
  | untypedRoot
  | invalidLink
  | disallowedLeaf
  deriving DecidableEq, Repr

/-- Three-way classification partition produced by the chain reader. -/
inductive ClassPartition where
  | admittedChain
  | refusedChain (reason : ChainRefusalKind)
  | notAChain
  deriving DecidableEq, Repr

/-- Fail-closed verdict of the chain route (`chain_statement` /
`chain_condition`). -/
inductive ChainVerdict where
  | admitted
  | failClosedUnknown
  deriving DecidableEq, Repr

/-- Whether an `AccessShape` is a non-chain shape (`ChainRefusal::NotAChain`). -/
def isNonChainShape : AccessShape → Bool
  | .memberChain selections _ _ _ => decide (selections < 2)
  | .singleSelection => true
  | .separateArrows => true
  | .typedDeclarator => true
  | .pointerDeref => true
  | .bareSubscript => true
  | .castRooted => true
  | .arithOrAddrRooted => true
  | .callRooted => true

/-- Classify one `AccessShape` into the three-way partition. -/
def classify : AccessShape → ClassPartition
  | .memberChain selections typedRoot validLinks admittedLeaf =>
      if selections < 2 then
        .notAChain
      else if ChainedAccess.limit < selections then
        .refusedChain .depthLimit
      else if !typedRoot then
        .refusedChain .untypedRoot
      else if !validLinks then
        .refusedChain .invalidLink
      else if !admittedLeaf then
        .refusedChain .disallowedLeaf
      else
        .admittedChain
  | .singleSelection => .notAChain
  | .separateArrows => .notAChain
  | .typedDeclarator => .notAChain
  | .pointerDeref => .notAChain
  | .bareSubscript => .notAChain
  | .castRooted => .notAChain
  | .arithOrAddrRooted => .notAChain
  | .callRooted => .notAChain

/-- Whether `classify s` admits `s` as a member chain. -/
def isAdmittedChain (s : AccessShape) : Bool :=
  match classify s with
  | .admittedChain => true
  | .refusedChain _ => false
  | .notAChain => false

/-- Verdict of the chain route on a single shape: admitted iff `admittedChain`,
otherwise strictly fail-closed (`failClosedUnknown`). -/
def chainRouteVerdict (s : AccessShape) : ChainVerdict :=
  if isAdmittedChain s then .admitted else .failClosedUnknown

/-- Verdict of `with_chains` (`!chains.is_empty()`) over a list of operand
shapes in a statement or controlling expression. -/
def exprChainRouteVerdict (shapes : List AccessShape) : ChainVerdict :=
  if shapes.any isAdmittedChain then .admitted else .failClosedUnknown

/-! ## Partition theorems -/

/-- Every `AccessShape` lands in one of the three partition classes. -/
theorem partition_exhaustive (s : AccessShape) :
    classify s = .admittedChain ∨
    (∃ r, classify s = .refusedChain r) ∨
    classify s = .notAChain := by
  cases h : classify s with
  | admittedChain => exact Or.inl rfl
  | refusedChain r => exact Or.inr (Or.inl ⟨r, rfl⟩)
  | notAChain => exact Or.inr (Or.inr rfl)

/-- Every non-chain shape classifies strictly as `notAChain`. -/
theorem non_chain_classifies_not_a_chain (s : AccessShape)
    (h : isNonChainShape s = true) :
    classify s = .notAChain := by
  cases s with
  | memberChain selections typedRoot validLinks admittedLeaf =>
      simp only [isNonChainShape, decide_eq_true_eq] at h
      simp [classify, h]
  | singleSelection => rfl
  | separateArrows => rfl
  | typedDeclarator => rfl
  | pointerDeref => rfl
  | bareSubscript => rfl
  | castRooted => rfl
  | arithOrAddrRooted => rfl
  | callRooted => rfl

/-- Conversely, `classify s = .notAChain` iff `isNonChainShape s = true`. -/
theorem classify_not_a_chain_iff (s : AccessShape) :
    classify s = .notAChain ↔ isNonChainShape s = true := by
  constructor
  · intro h
    cases s with
    | memberChain selections typedRoot validLinks admittedLeaf =>
        simp only [classify] at h
        by_cases hlt : selections < 2
        · simp [isNonChainShape, hlt]
        · simp only [hlt, ↓reduceIte] at h
          split at h <;> try contradiction
          split at h <;> try contradiction
          split at h <;> try contradiction
          split at h <;> contradiction
    | singleSelection => rfl
    | separateArrows => rfl
    | typedDeclarator => rfl
    | pointerDeref => rfl
    | bareSubscript => rfl
    | castRooted => rfl
    | arithOrAddrRooted => rfl
    | callRooted => rfl
  · exact non_chain_classifies_not_a_chain s

/-- Admitted chains and non-chain shapes are strictly disjoint. -/
theorem partition_disjoint (s : AccessShape) :
    !(isAdmittedChain s && isNonChainShape s) = true := by
  cases h : isNonChainShape s
  · simp
  · have hnc := non_chain_classifies_not_a_chain s h
    simp [isAdmittedChain, hnc]

/-- Every non-chain indirect access fails closed in the chain route. -/
theorem non_chain_fails_closed (s : AccessShape)
    (h : isNonChainShape s = true) :
    chainRouteVerdict s = .failClosedUnknown := by
  have hnc := non_chain_classifies_not_a_chain s h
  simp [chainRouteVerdict, isAdmittedChain, hnc]

/-- Exact characterization of admitted member chains. -/
theorem admitted_chain_iff (s : AccessShape) :
    chainRouteVerdict s = .admitted ↔
    ∃ k, s = .memberChain k true true true ∧ 2 ≤ k ∧ k ≤ ChainedAccess.limit := by
  constructor
  · intro h
    cases s with
    | memberChain k typedRoot validLinks admittedLeaf =>
        simp only [chainRouteVerdict, isAdmittedChain, classify] at h
        by_cases hlt : k < 2
        · simp [hlt] at h
        · by_cases hgt : ChainedAccess.limit < k
          · simp [hlt, hgt] at h
          · cases typedRoot <;> cases validLinks <;> cases admittedLeaf <;>
              simp [hlt, hgt] at h
            exact ⟨k, rfl, Nat.le_of_not_lt hlt, Nat.le_of_not_lt hgt⟩
    | singleSelection => simp [chainRouteVerdict, isAdmittedChain, classify] at h
    | separateArrows => simp [chainRouteVerdict, isAdmittedChain, classify] at h
    | typedDeclarator => simp [chainRouteVerdict, isAdmittedChain, classify] at h
    | pointerDeref => simp [chainRouteVerdict, isAdmittedChain, classify] at h
    | bareSubscript => simp [chainRouteVerdict, isAdmittedChain, classify] at h
    | castRooted => simp [chainRouteVerdict, isAdmittedChain, classify] at h
    | arithOrAddrRooted => simp [chainRouteVerdict, isAdmittedChain, classify] at h
    | callRooted => simp [chainRouteVerdict, isAdmittedChain, classify] at h
  · rintro ⟨k, rfl, hge, hle⟩
    have hnotlt : ¬ k < 2 := Nat.not_lt.mpr hge
    have hnotgt : ¬ ChainedAccess.limit < k := Nat.not_lt.mpr hle
    simp [chainRouteVerdict, isAdmittedChain, classify, hnotlt, hnotgt]

/-! ## Category-specific fail-closed guarantees -/

theorem single_selection_fails_closed :
    chainRouteVerdict .singleSelection = .failClosedUnknown := rfl

theorem separate_arrows_fails_closed :
    chainRouteVerdict .separateArrows = .failClosedUnknown := rfl

theorem typed_declarator_fails_closed :
    chainRouteVerdict .typedDeclarator = .failClosedUnknown := rfl

theorem pointer_deref_fails_closed :
    chainRouteVerdict .pointerDeref = .failClosedUnknown := rfl

theorem bare_subscript_fails_closed :
    chainRouteVerdict .bareSubscript = .failClosedUnknown := rfl

theorem cast_rooted_fails_closed :
    chainRouteVerdict .castRooted = .failClosedUnknown := rfl

theorem arith_or_addr_rooted_fails_closed :
    chainRouteVerdict .arithOrAddrRooted = .failClosedUnknown := rfl

theorem call_rooted_fails_closed :
    chainRouteVerdict .callRooted = .failClosedUnknown := rfl

theorem depth_below_two_not_a_chain (k : Nat) (t v l : Bool) (h : k < 2) :
    classify (.memberChain k t v l) = .notAChain := by
  simp [classify, h]

theorem depth_beyond_limit_refuses (k : Nat) (t v l : Bool)
    (h : ChainedAccess.limit < k) :
    chainRouteVerdict (.memberChain k t v l) = .failClosedUnknown := by
  have hnotlt : ¬ k < 2 := by
    have : ChainedAccess.limit = 4 := rfl
    omega
  simp [chainRouteVerdict, isAdmittedChain, classify, hnotlt, h]

theorem untyped_root_refuses (k : Nat) (v l : Bool) :
    chainRouteVerdict (.memberChain k false v l) = .failClosedUnknown := by
  by_cases hlt : k < 2
  · simp [chainRouteVerdict, isAdmittedChain, classify, hlt]
  · by_cases hgt : ChainedAccess.limit < k
    · simp [chainRouteVerdict, isAdmittedChain, classify, hlt, hgt]
    · simp [chainRouteVerdict, isAdmittedChain, classify, hlt, hgt]

theorem invalid_link_refuses (k : Nat) (t l : Bool) :
    chainRouteVerdict (.memberChain k t false l) = .failClosedUnknown := by
  by_cases hlt : k < 2
  · simp [chainRouteVerdict, isAdmittedChain, classify, hlt]
  · by_cases hgt : ChainedAccess.limit < k
    · simp [chainRouteVerdict, isAdmittedChain, classify, hlt, hgt]
    · cases t <;> simp [chainRouteVerdict, isAdmittedChain, classify, hlt, hgt]

theorem disallowed_leaf_refuses (k : Nat) (t v : Bool) :
    chainRouteVerdict (.memberChain k t v false) = .failClosedUnknown := by
  by_cases hlt : k < 2
  · simp [chainRouteVerdict, isAdmittedChain, classify, hlt]
  · by_cases hgt : ChainedAccess.limit < k
    · simp [chainRouteVerdict, isAdmittedChain, classify, hlt, hgt]
    · cases t <;> cases v <;> simp [chainRouteVerdict, isAdmittedChain, classify, hlt, hgt]

/-- A statement or condition containing only non-chain shapes (for example,
`a->b && c->d` or `T *x = e`) has no admitted chain and fails closed in the
chain route (`with_chains` returns `None`). -/
theorem all_non_chain_list_fails_closed (shapes : List AccessShape)
    (h : ∀ s ∈ shapes, isNonChainShape s = true) :
    exprChainRouteVerdict shapes = .failClosedUnknown := by
  unfold exprChainRouteVerdict
  have hnone : shapes.any isAdmittedChain = false := by
    induction shapes with
    | nil => rfl
    | cons x xs ih =>
        have hx : isNonChainShape x = true := h x (by simp)
        have hnc := non_chain_classifies_not_a_chain x hx
        have hxa : isAdmittedChain x = false := by simp [isAdmittedChain, hnc]
        have hxs : xs.any isAdmittedChain = false :=
          ih (fun s hs => h s (by simp [hs]))
        simp [hxa, hxs]
  simp [hnone]

/-! ## Non-vacuity witnesses -/

theorem witness_admitted_two_hop_chain :
    chainRouteVerdict (.memberChain 2 true true true) = .admitted := by
  decide

theorem witness_admitted_four_hop_chain :
    chainRouteVerdict (.memberChain 4 true true true) = .admitted := by
  decide

theorem witness_cast_rooted_refused :
    chainRouteVerdict .castRooted = .failClosedUnknown := rfl

theorem witness_separate_arrows_refused :
    exprChainRouteVerdict [.singleSelection, .singleSelection] = .failClosedUnknown := by
  decide

theorem witness_pointer_deref_refused :
    exprChainRouteVerdict [.pointerDeref, .bareSubscript] = .failClosedUnknown := by
  decide

end QCore.W44ChainClassNotAChain
