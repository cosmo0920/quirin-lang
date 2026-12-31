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

import QCore.MemberRelease

/-!
# Member-chain releases (card W45-MEMBER-RELEASE-CHAINS)

Formal model of the member-chain release extension in
`crates/qcore-c-gateway/src/legacy_member_release.rs` and
`crates/qcore-c-gateway/src/legacy_call_argument_access.rs`.

A bounded member-chain actual (`a->b->c`, `a->b.c`, up to
`chainSelectionLimit = 4` selections) at a `Released { nullable: true }`
position (or `Released { nullable: false }` when the leaf itself is proven
non-null at the release site) is admitted only when:

1. **Bounded chain shape.** Between 2 and `chainSelectionLimit` (4) member
   selections, dereferencing its formal root (`dereferencedRoot = true`), with
   a pointer-valued leaf (`pointerValued = true`).
2. **Intermediate link obligations (`W44-INDIRECT-CHAIN-ACCESS`).** Every
   intermediate link on the chain is over a complete, non-union, non-volatile
   struct, and every intermediate pointer link (dereferenced by `->`) is
   proven non-null at the release site (`guardedNonNull = true`) and live.
3. **Rule 5k last-use premises on leaf and prefix places.**
   - No non-local jumps and release not inside a loop (P3).
   - Leaf place has exactly one release, no other use after release except at
     most one nullifying store, and no descendant use after release (P2).
   - Every strict prefix place is never aliased/copied/mutated and never
     released before the leaf release.
   - No dangling leaf escapes (P4): either the leaf is unconditionally
     nullified after its release, or every enclosing pointer ancestor up to
     the formal base is unconditionally released in bottom-up order.
4. **Effect preservation.** Rewriting the admitted release position to
   `Borrowed` preserves the call's custody effect on every tracked site when
   the chain actual denotes no tracked identity (checked by `ArgumentReads`).
-/

namespace QCore.MemberReleaseChains

open QCore.MemberRelease (Mode releasesAt effect rewrite)

/-- Maximum number of member selections in an admitted chain (`CHAIN_SELECTION_LIMIT`). -/
def chainSelectionLimit : Nat := 4

/-- Whether an intermediate link satisfies `W44-INDIRECT-CHAIN-ACCESS`'s
typing, liveness, and non-null guard obligations at the release site. -/
structure IntermediateLink where
  isPointer : Bool
  completeStruct : Bool
  nonUnion : Bool
  nonVolatile : Bool
  liveObject : Bool
  guardedNonNull : Bool
  deriving DecidableEq, Repr

/-- Every intermediate link must be a complete, non-union, non-volatile struct
link; every pointer link must additionally be live and guarded non-null. -/
def linkValid (l : IntermediateLink) : Bool :=
  l.completeStruct && l.nonUnion && l.nonVolatile &&
    (!l.isPointer || (l.liveObject && l.guardedNonNull))

/-- All intermediate links on the chain satisfy their obligations. -/
def allLinksValid (links : List IntermediateLink) : Bool :=
  links.all linkValid

/-- Rule 5k last-use premises for the chain's leaf and all strict prefixes. -/
structure ChainLastUse where
  noNonLocalJump : Bool
  notInLoop : Bool
  leafReleaseCount : Nat
  leafUseAfterRelease : Bool
  descendantUseAfterRelease : Bool
  prefixAliasedOrMutated : Bool
  prefixReleasedBeforeLeaf : Bool
  leafUnconditionallyNullified : Bool
  ancestorsCascadeReleased : Bool
  calleeTouchesFirstField : Bool
  deriving DecidableEq, Repr

/-- Rule 5k last-use check for a member-chain release. -/
def lastUseHolds (lu : ChainLastUse) : Bool :=
  lu.noNonLocalJump &&
    lu.notInLoop &&
    (lu.leafReleaseCount == 1) &&
    !lu.leafUseAfterRelease &&
    !lu.descendantUseAfterRelease &&
    !lu.prefixAliasedOrMutated &&
    !lu.prefixReleasedBeforeLeaf &&
    (lu.leafUnconditionallyNullified || lu.ancestorsCascadeReleased) &&
    !lu.calleeTouchesFirstField

/-- Complete admission predicate for a member-chain actual at a call position. -/
structure ChainReleaseSite where
  mode : Option Mode
  selections : Nat
  dereferencedRoot : Bool
  pointerValued : Bool
  leafGuardedNonNull : Bool
  links : List IntermediateLink
  lastUse : ChainLastUse
  deriving DecidableEq, Repr

def admitsChainRelease (site : ChainReleaseSite) : Bool :=
  (site.selections >= 2) &&
    (site.selections <= chainSelectionLimit) &&
    site.dereferencedRoot &&
    site.pointerValued &&
    (site.mode == some .releasedNullable ||
      (site.leafGuardedNonNull && site.mode == some .releasedNonnull)) &&
    allLinksValid site.links &&
    lastUseHolds site.lastUse

/-! ## Soundness and fail-closed refusal theorems -/

theorem only_nullable_or_guarded_nonnull_admits (site : ChainReleaseSite)
    (h : admitsChainRelease site = true) :
    site.mode = some .releasedNullable ∨
      (site.leafGuardedNonNull = true ∧ site.mode = some .releasedNonnull) := by
  simp only [admitsChainRelease, Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq] at h
  exact h.1.1.2

theorem unguarded_nonnull_chain_release_refused (site : ChainReleaseSite)
    (hMode : site.mode = some .releasedNonnull)
    (hUnguarded : site.leafGuardedNonNull = false) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, hMode, hUnguarded]

theorem depth_beyond_limit_refused (site : ChainReleaseSite)
    (hDeep : site.selections > chainSelectionLimit) :
    admitsChainRelease site = false := by
  have hLe : decide (site.selections ≤ chainSelectionLimit) = false := by
    simp [Nat.not_le.mpr hDeep]
  simp [admitsChainRelease, hLe]

theorem single_selection_not_chain (site : ChainReleaseSite)
    (hOne : site.selections < 2) :
    admitsChainRelease site = false := by
  have hGe : decide (2 ≤ site.selections) = false := by
    simp [Nat.not_le.mpr hOne]
  simp [admitsChainRelease, hGe]

theorem invalid_link_refuses_chain (site : ChainReleaseSite) (l : IntermediateLink)
    (hMem : l ∈ site.links) (hBad : linkValid l = false) :
    admitsChainRelease site = false := by
  have hAll : allLinksValid site.links = false := by
    unfold allLinksValid
    rw [List.all_eq_false]
    exact ⟨l, hMem, by simp [hBad]⟩
  simp [admitsChainRelease, hAll]

theorem unguarded_intermediate_link_refused (site : ChainReleaseSite) (l : IntermediateLink)
    (hMem : l ∈ site.links) (hPtr : l.isPointer = true) (hUnguarded : l.guardedNonNull = false) :
    admitsChainRelease site = false := by
  apply invalid_link_refuses_chain site l hMem
  simp [linkValid, hPtr, hUnguarded]

theorem union_intermediate_link_refused (site : ChainReleaseSite) (l : IntermediateLink)
    (hMem : l ∈ site.links) (hUnion : l.nonUnion = false) :
    admitsChainRelease site = false := by
  apply invalid_link_refuses_chain site l hMem
  simp [linkValid, hUnion]

theorem volatile_intermediate_link_refused (site : ChainReleaseSite) (l : IntermediateLink)
    (hMem : l ∈ site.links) (hVol : l.nonVolatile = false) :
    admitsChainRelease site = false := by
  apply invalid_link_refuses_chain site l hMem
  simp [linkValid, hVol]

theorem double_release_chain_refused (site : ChainReleaseSite)
    (hDouble : site.lastUse.leafReleaseCount ≠ 1) :
    admitsChainRelease site = false := by
  have hEq : (site.lastUse.leafReleaseCount == 1) = false := by
    simp [hDouble]
  simp [admitsChainRelease, lastUseHolds, hEq]

theorem use_after_release_leaf_refused (site : ChainReleaseSite)
    (hUaf : site.lastUse.leafUseAfterRelease = true) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, lastUseHolds, hUaf]

theorem descendant_use_after_release_refused (site : ChainReleaseSite)
    (hDesc : site.lastUse.descendantUseAfterRelease = true) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, lastUseHolds, hDesc]

theorem prefix_released_before_leaf_refused (site : ChainReleaseSite)
    (hOrder : site.lastUse.prefixReleasedBeforeLeaf = true) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, lastUseHolds, hOrder]

theorem aliased_prefix_refused (site : ChainReleaseSite)
    (hAlias : site.lastUse.prefixAliasedOrMutated = true) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, lastUseHolds, hAlias]

theorem dangling_leaf_without_nullify_or_cascade_refused (site : ChainReleaseSite)
    (hNoNull : site.lastUse.leafUnconditionallyNullified = false)
    (hNoCascade : site.lastUse.ancestorsCascadeReleased = false) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, lastUseHolds, hNoNull, hNoCascade]

theorem loop_chain_release_refused (site : ChainReleaseSite)
    (hLoop : site.lastUse.notInLoop = false) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, lastUseHolds, hLoop]

theorem callee_double_release_refused (site : ChainReleaseSite)
    (hCallee : site.lastUse.calleeTouchesFirstField = true) :
    admitsChainRelease site = false := by
  simp [admitsChainRelease, lastUseHolds, hCallee]

/-- Rewriting an admitted chain release position to `Borrowed` changes no
tracked custody effect when the chain actual denotes no tracked site (`none`). -/
theorem chain_release_rewrite_preserves_tracked_effect
    (modes : List Mode) (actuals : List (Option Nat)) (index : Nat)
    (released : Nat → Bool) (hUntracked : actuals[index]? = some none) :
    effect (rewrite modes index) actuals released = effect modes actuals released := by
  funext s
  simp only [effect, rewrite]
  rw [QCore.MemberRelease.zip_set_none_any modes actuals index s hUntracked]

/-! ## Concrete witnesses -/

def validPtrLink : IntermediateLink :=
  { isPointer := true
    completeStruct := true
    nonUnion := true
    nonVolatile := true
    liveObject := true
    guardedNonNull := true }

def witnessCascadeSite : ChainReleaseSite :=
  { mode := some .releasedNullable
    selections := 2
    dereferencedRoot := true
    pointerValued := true
    leafGuardedNonNull := false
    links := [validPtrLink]
    lastUse :=
      { noNonLocalJump := true
        notInLoop := true
        leafReleaseCount := 1
        leafUseAfterRelease := false
        descendantUseAfterRelease := false
        prefixAliasedOrMutated := false
        prefixReleasedBeforeLeaf := false
        leafUnconditionallyNullified := false
        ancestorsCascadeReleased := true
        calleeTouchesFirstField := false } }

def witnessNullifySite : ChainReleaseSite :=
  { witnessCascadeSite with
    lastUse :=
      { witnessCascadeSite.lastUse with
        leafUnconditionallyNullified := true
        ancestorsCascadeReleased := false } }

theorem witness_cascade_release_admitted : admitsChainRelease witnessCascadeSite = true := by
  decide

theorem witness_nullify_release_admitted : admitsChainRelease witnessNullifySite = true := by
  decide

theorem witness_unguarded_intermediate_refused :
    admitsChainRelease
      { witnessCascadeSite with
        links := [{ validPtrLink with guardedNonNull := false }] } = false := by
  decide

theorem witness_double_release_refused :
    admitsChainRelease
      { witnessCascadeSite with
        lastUse := { witnessCascadeSite.lastUse with leafReleaseCount := 2 } } = false := by
  decide

end QCore.MemberReleaseChains
