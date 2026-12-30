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
# Derived adoption summary for a same-unit helper (card CUSTODY-BREAKAGE-HELPER-ADOPTION)

Card CB-3 (gateway rule 74aa, `QCore.UntrackedMemberStore`) withholds every
ordinary derived summary from a body that stores a pointer it never binds into
a member of a tracked aggregate (`obj->variant = v; return obj;`). This module
models the positive reading:

1. **Body eligibility** (`BodyDecision`, `decideBody`): a derived adoption
   summary is published (only in `helper_adoptions`, never in the plain
   function map) iff every untracked pointer-member store writes a distinct
   unrebound formal into a distinct pointer member of the returned fresh
   result `R`, on every path to every exit returning `R`, with no exit
   returning NULL reachable from the store, and an `Owned` result.
2. **Call-site actual classification** (`ActualClass`, `CallDecision`,
   `decideActual`): only a tracked identity actual is field-linked under the
   fresh result site; a known null links nothing; derived, unknown, and
   untracked actuals refuse fail-closed.
3. **Inline-store equivalence at both edges of the result** (`EdgeState`,
   `adoptionCall`, `inlineStore`, `onNonNullEdge`, `onNullEdge`): on the
   non-null edge both leave `result` live with `fieldLink = some true`; on the
   null edge `remove_null_site` drops outgoing `field_links`, leaving `actual`
   live with the caller and no dangling link. A member-releasing destructor
   releases both `result` and its linked `actual`; a plain consumer that only
   consults the plain function map sees `none` and fails closed.
-/

namespace QCore.HelperAdoption

/-! ## 1. Body eligibility -/

/-- Whether a candidate body publishes a derived adoption summary. -/
inductive BodyDecision where
  | publishAdoption
  | withhold
  deriving DecidableEq, Repr

/-- `helper_adoption::decide_body`. -/
def decideBody
    (hasUntrackedStore : Bool)
    (allStoresUnreboundFormalToResult : Bool)
    (storeOnAllResultPaths : Bool)
    (nullExitReachableFromStore : Bool)
    (resultOwned : Bool) : BodyDecision :=
  if hasUntrackedStore
      && allStoresUnreboundFormalToResult
      && storeOnAllResultPaths
      && !nullExitReachableFromStore
      && resultOwned then
    .publishAdoption
  else
    .withhold

theorem publish_iff_all_premises
    (h1 h2 h3 h4 h5 : Bool) :
    decideBody h1 h2 h3 h4 h5 = .publishAdoption ↔
      (h1 = true ∧ h2 = true ∧ h3 = true ∧ h4 = false ∧ h5 = true) := by
  cases h1 <;> cases h2 <;> cases h3 <;> cases h4 <;> cases h5 <;> simp [decideBody]

theorem null_exit_after_store_always_withholds
    (h1 h2 h3 h5 : Bool) :
    decideBody h1 h2 h3 true h5 = .withhold := by
  cases h1 <;> cases h2 <;> cases h3 <;> cases h5 <;> rfl

theorem missing_store_path_always_withholds
    (h1 h2 h4 h5 : Bool) :
    decideBody h1 h2 false h4 h5 = .withhold := by
  cases h1 <;> cases h2 <;> cases h4 <;> cases h5 <;> rfl

/-! ## 2. Call-site actual classification -/

/-- Classification of the caller's actual at an adopted formal position. -/
inductive ActualClass where
  | trackedIdentity
  | nullConstant
  | derivedPointer
  | unknownOrUntracked
  deriving DecidableEq, Repr

/-- Call-site decision for one adopted member link. -/
inductive CallDecision where
  | linkActual
  | noLink
  | refuse
  deriving DecidableEq, Repr

/-- `helper_adoption::decide_actual`. -/
def decideActual : ActualClass → CallDecision
  | .trackedIdentity => .linkActual
  | .nullConstant => .noLink
  | .derivedPointer => .refuse
  | .unknownOrUntracked => .refuse

theorem links_iff_tracked_identity (c : ActualClass) :
    decideActual c = .linkActual ↔ c = .trackedIdentity := by
  cases c <;> simp [decideActual]

theorem untracked_and_derived_always_refuse :
    decideActual .derivedPointer = .refuse ∧ decideActual .unknownOrUntracked = .refuse := by
  decide

/-! ## 3. Inline-store equivalence at both edges of the result -/

/-- Abstract caller state for the fresh result `R` and the caller's live
    actual `a` across the adoption call and the result's null test. -/
structure EdgeState where
  resultLive : Bool
  actualLive : Bool
  outgoingFieldLink : Bool
  deriving DecidableEq, Repr

/-- State immediately after `obj = adopt(v);` for a tracked live actual `v`. -/
def adoptionCall (actualLive : Bool) : EdgeState :=
  { resultLive := true, actualLive := actualLive, outgoingFieldLink := true }

/-- State immediately after the inline equivalent `obj = create(); obj->m = v;`
    on the non-null path (and before the null edge is taken). -/
def inlineStore (actualLive : Bool) : EdgeState :=
  { resultLive := true, actualLive := actualLive, outgoingFieldLink := true }

/-- Non-null edge (`obj != NULL`): result and outgoing field link stand. -/
def onNonNullEdge (s : EdgeState) : EdgeState := s

/-- Null edge (`obj == NULL`, `remove_null_site`): result is absent and its
    outgoing field link is dropped; the actual keeps its caller obligation. -/
def onNullEdge (s : EdgeState) : EdgeState :=
  { resultLive := false, actualLive := s.actualLive, outgoingFieldLink := false }

/-- Inline null branch (`obj = create(); if (!obj) ...`): result is absent,
    no link was ever created, and the actual keeps its caller obligation. -/
def inlineNullBranch (actualLive : Bool) : EdgeState :=
  { resultLive := false, actualLive := actualLive, outgoingFieldLink := false }

/-- Member-releasing destructor on `obj` (`quant live #o: T.m |-> #released;`):
    releases both `obj` and its linked actual, dropping the link. -/
def memberReleasingDestroy (s : EdgeState) : EdgeState :=
  if s.resultLive && s.outgoingFieldLink then
    { resultLive := false, actualLive := false, outgoingFieldLink := false }
  else
    { s with resultLive := false }

theorem adoption_equals_inline_on_nonnull_edge (a : Bool) :
    onNonNullEdge (adoptionCall a) = onNonNullEdge (inlineStore a) := rfl

theorem adoption_equals_inline_on_null_edge (a : Bool) :
    onNullEdge (adoptionCall a) = inlineNullBranch a := rfl

theorem null_edge_drops_outgoing_link_and_keeps_actual_live :
    onNullEdge (adoptionCall true) =
      { resultLive := false, actualLive := true, outgoingFieldLink := false } := rfl

theorem member_releasing_destructor_releases_both :
    memberReleasingDestroy (onNonNullEdge (adoptionCall true)) =
      { resultLive := false, actualLive := false, outgoingFieldLink := false } := rfl

/-! ## 4. Plain function map withholding -/

/-- A summary environment separating the plain function map from the
    helper-adoption side table. -/
structure SummaryEnv where
  inPlainMap : Bool
  inAdoptionMap : Bool
  deriving DecidableEq, Repr

/-- Installing a derived adoption summary puts it only in `inAdoptionMap`,
    never in `inPlainMap`. -/
def installAdoption (d : BodyDecision) : SummaryEnv :=
  match d with
  | .publishAdoption => { inPlainMap := false, inAdoptionMap := true }
  | .withhold => { inPlainMap := false, inAdoptionMap := false }

theorem plain_function_map_never_exposes_adoption (d : BodyDecision) :
    (installAdoption d).inPlainMap = false := by
  cases d <;> rfl

end QCore.HelperAdoption
