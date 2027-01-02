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
# Fail-closed boundary for reference-result body shapes (card `REFCOUNT-REFERENCE-RESULT-BODY-SHAPES`)

Models the fail-closed boundary implemented by gateway rule 13d
(`crates/qcore-c-gateway/src/legacy_reference_result.rs`,
`reference_result_route::{validated, settle}`) together with rule 13b/13c
reference tracking (`legacy_reference_count.rs`, `legacy_retained_by.rs`):

* A returned-reference declaration (`resource_return_owned(n)` with
  `resource_return_kind(reference)`) stands in a unit that defines its body
  only when rule 13d structurally validates every `return` of that body.
* Unvalidated lookup/constructor body shapes — missing `obj_keep` on a member
  read, conditional keep of a member read (`if ((x = b->item)) obj_keep(x);
  return x;`), list-walk kept at `break`, conditional keep missing on one
  non-null exit, formal-or-fresh mixed returns (`rd_kafka_topic_proper`),
  bare allocation returns, `goto` cleanups, dropped or address-taken locals —
  are withdrawn (`references_withdrawn = true`), so callers refuse with
  `reference-withdrawn` (`Unknown`) and no inference publishes a reference
  summary in their place.
* A lookup calling an uncontracted inner helper before `obj_keep` never
  certifies `Safe` at the unit level: either rule 13d withdraws the
  declaration (when the uncontracted call flows through a returned local) or
  the lookup body itself fails closed (`Unknown`) on the uncontracted callee,
  and four-value verdict join (`Safe < Pending < Unknown < Unsafe`) keeps the
  unit non-`Safe`.
* Positive controls — validated keep-and-return wrappers, delegated
  returned-reference wrappers, and direct-creator bodies returning an
  initialized local from a declared allocation — stand under rule 13d and
  certify `Safe` when their body and balanced caller (`obj_put`) discharge
  all obligations.

## What this is not

A model over abstract body shapes and gateway standing decisions, not of full
C semantics. Faithful token/AST extraction of `return` expressions, local
assignments, `goto`, and uncontracted calls are review premises (trust
boundary 28), pinned by `legacy_reference_result.rs` unit tests and
`crates/qcore-c-gateway/tests/refcount_reference_result_body_shapes.rs`.
-/

namespace QCore.RefcountReferenceResultBodyShapes

/-- Four-value QCore verdict (`Safe < Pending < Unknown < Unsafe`). -/
inductive Verdict where
  | Safe
  | Pending
  | Unknown
  | Unsafe
  deriving DecidableEq, Repr

def verdictRank : Verdict → Nat
  | .Safe => 0
  | .Pending => 1
  | .Unknown => 2
  | .Unsafe => 3

/-- Fail-closed verdict join (`Safe < Pending < Unknown < Unsafe`). -/
def verdictJoin (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

/-- What a returned or assigned expression is in `legacy_reference_result::Source`. -/
inductive Source where
  | null
  /-- A call of a declared keep (alias result) or declared returned reference. -/
  | reference
  /-- A call of a declared heap allocation (constructor's fresh object). -/
  | allocation
  | other
  deriving DecidableEq, Repr

/-- One `return` statement of a candidate reference-returning body. -/
inductive Ret where
  | expr (s : Source)
  | loc (assigns : List Source) (givenAway addressTaken : Bool)
  | formal
  deriving DecidableEq, Repr

/-- Whether `s` is a reference or fresh allocation obtained by the body. -/
def obtained (s : Source) : Bool :=
  s == .reference || s == .allocation

/-- Rule 13d local-variable validation (`legacy_reference_result::local_validates`). -/
def admitsLocal (nullable : Bool) (assigns : List Source)
    (givenAway addressTaken : Bool) : Bool :=
  !givenAway && !addressTaken && assigns.any obtained &&
    assigns.all (fun s => obtained s || (s == .null && nullable))

/-- Rule 13d single-return admission. -/
def admits (nullable : Bool) : Ret → Bool
  | .expr .reference => true
  | .expr .null => nullable
  | .expr _ => false
  | .loc a g ad => admitsLocal nullable a g ad
  | .formal => false

/-- Rule 13d body validation (`legacy_reference_result::validated`). -/
def validated (nullable hasGoto : Bool) (rs : List Ret) : Bool :=
  !hasGoto && !rs.isEmpty && rs.all (admits nullable)

/-- Abstract body shapes of reference-returning lookups and creators covered
by card `REFCOUNT-REFERENCE-RESULT-BODY-SHAPES`. -/
inductive BodyShape where
  /-- Validated keep-and-return wrapper: `if (p) return obj_keep(p); return NULL;`. -/
  | directKeepReturn (nullable : Bool)
  /-- Validated delegated lookup wrapper: `p = obj_lookup(k); return p;`. -/
  | delegatedReferenceLocal (nullable : Bool)
  /-- Validated direct creator: `q = obj_alloc(n); init(q); return q;`. -/
  | directCreatorLocal (nullable : Bool)
  /-- Member read returned without `obj_keep`: `return b->item;` / `p = b->item; return p;`. -/
  | memberReadNoKeep
  /-- Conditional keep of a member read (`rd_kafka_q_fwd_get` / `rd_kafka_toppar_broker` shape):
  `if ((x = b->item)) obj_keep(x); return x;`. -/
  | conditionalKeepMemberRead
  /-- List walk kept at `break`, NULL when walk ends (`rd_kafka_topic_find_fl` shape). -/
  | listWalkBreakKeep
  /-- Lookup calling an uncontracted inner helper before `obj_keep`.
  `directReturnKeep = false`: `p = raw_find(b); if (p) obj_keep(p); return p;`.
  `directReturnKeep = true`: `p = raw_find(b); if (!p) return 0; return obj_keep(p);`. -/
  | uncontractedLookupBeforeKeep (directReturnKeep : Bool)
  /-- Conditional keep missing on one non-null exit:
  `if (!p) return 0; if (flag) return obj_keep(p); return p;`. -/
  | conditionalKeepMissingOneExit
  /-- Returns its formal argument on one path, a new object on the other
  (`rd_kafka_topic_proper` shape). -/
  | formalOrFreshMixed
  /-- Bare allocation returned directly without a local: `return obj_alloc(n);`. -/
  | bareAllocationReturn
  /-- Body contains `goto`. -/
  | gotoCleanup
  /-- Local obtained from a reference call but dropped/released before return. -/
  | givenAwayBeforeReturn
  /-- Local obtained from a reference call whose address is taken before return. -/
  | addressTakenLocal
  deriving DecidableEq, Repr

/-- Projection of each concrete body shape onto rule 13d's
`(nullable, hasGoto, returns)` inputs for `validated`. -/
def toRule13dSpec : BodyShape → Bool × Bool × List Ret
  | .directKeepReturn nullable =>
      (nullable, false, [.expr .reference, .expr .null])
  | .delegatedReferenceLocal nullable =>
      (nullable, false, [.expr .null, .loc [.reference] false false])
  | .directCreatorLocal nullable =>
      (nullable, false, [.loc [.allocation] false false])
  | .memberReadNoKeep =>
      (true, false, [.expr .other])
  | .conditionalKeepMemberRead =>
      (true, false, [.loc [.other] false false])
  | .listWalkBreakKeep =>
      (true, false, [.loc [.null, .other] false false])
  | .uncontractedLookupBeforeKeep false =>
      (true, false, [.loc [.other] false false])
  | .uncontractedLookupBeforeKeep true =>
      (true, false, [.expr .null, .expr .reference])
  | .conditionalKeepMissingOneExit =>
      (true, false, [.expr .null, .expr .reference, .loc [.other] false false])
  | .formalOrFreshMixed =>
      (true, false, [.formal, .loc [.allocation] false false])
  | .bareAllocationReturn =>
      (true, false, [.expr .allocation])
  | .gotoCleanup =>
      (true, true, [.loc [.reference] false false])
  | .givenAwayBeforeReturn =>
      (true, false, [.loc [.reference] true false])
  | .addressTakenLocal =>
      (true, false, [.loc [.reference] false true])

/-- Whether the body itself invokes an uncontracted inner helper. -/
def hasUncontractedInnerCall : BodyShape → Bool
  | .uncontractedLookupBeforeKeep _ => true
  | _ => false

/-- Standing of a reference-returning function in a unit that defines its body. -/
inductive DeclarationStanding where
  /-- No returned-reference declaration exists; rule 13d/13b never infers one. -/
  | undeclared
  /-- Declared and structurally validated by rule 13d. -/
  | declaredValidated
  /-- Declared, but withdrawn by rule 13d (`references_withdrawn = true`). -/
  | declaredWithdrawn
  deriving DecidableEq, Repr

/-- Rule 13d settlement of a defining body. -/
def settleStanding (declared : Bool) (shape : BodyShape) : DeclarationStanding :=
  if !declared then
    .undeclared
  else
    let spec := toRule13dSpec shape
    if validated spec.1 spec.2.1 spec.2.2 then
      .declaredValidated
    else
      .declaredWithdrawn

/-- Verdict of analyzing the lookup/creator body itself. -/
def bodyVerdict (shape : BodyShape) (otherObligationsDischarged : Bool) : Verdict :=
  if hasUncontractedInnerCall shape then
    .Unknown
  else if otherObligationsDischarged then
    .Safe
  else
    .Unknown

/-- Verdict of a caller that receives the lookup/creator result and balances
it with `obj_put` (when `callerBalanced = true`). -/
def callerVerdict (standing : DeclarationStanding) (callerBalanced : Bool) : Verdict :=
  match standing with
  | .declaredValidated => if callerBalanced then .Safe else .Unknown
  | .declaredWithdrawn => .Unknown
  | .undeclared => .Unknown

/-- Whole-unit verdict combining the defining body and its caller. -/
def unitVerdict (declared : Bool) (shape : BodyShape)
    (bodyDischarged callerBalanced : Bool) : Verdict :=
  verdictJoin (bodyVerdict shape bodyDischarged)
    (callerVerdict (settleStanding declared shape) callerBalanced)

/-! ## Fail-closed refusal theorems -/

theorem undeclared_never_publishes_validated_standing (shape : BodyShape) :
    settleStanding false shape = .undeclared := by
  simp [settleStanding]

theorem undeclared_caller_never_safe (callerBalanced : Bool) :
    callerVerdict .undeclared callerBalanced ≠ .Safe := by
  simp [callerVerdict]

theorem member_read_no_keep_withdrawn :
    settleStanding true .memberReadNoKeep = .declaredWithdrawn := by
  decide

theorem member_read_no_keep_never_safe (declared bodyDischarged callerBalanced : Bool) :
    unitVerdict declared .memberReadNoKeep bodyDischarged callerBalanced ≠ .Safe := by
  cases declared <;> cases bodyDischarged <;> cases callerBalanced <;> decide

theorem conditional_keep_member_read_withdrawn :
    settleStanding true .conditionalKeepMemberRead = .declaredWithdrawn := by
  decide

theorem conditional_keep_member_read_never_safe (declared bodyDischarged callerBalanced : Bool) :
    unitVerdict declared .conditionalKeepMemberRead bodyDischarged callerBalanced ≠ .Safe := by
  cases declared <;> cases bodyDischarged <;> cases callerBalanced <;> decide

theorem list_walk_break_keep_withdrawn :
    settleStanding true .listWalkBreakKeep = .declaredWithdrawn := by
  decide

theorem list_walk_break_keep_never_safe (declared bodyDischarged callerBalanced : Bool) :
    unitVerdict declared .listWalkBreakKeep bodyDischarged callerBalanced ≠ .Safe := by
  cases declared <;> cases bodyDischarged <;> cases callerBalanced <;> decide

theorem uncontracted_lookup_local_withdrawn :
    settleStanding true (.uncontractedLookupBeforeKeep false) = .declaredWithdrawn := by
  decide

theorem uncontracted_lookup_before_keep_never_safe
    (declared directReturnKeep bodyDischarged callerBalanced : Bool) :
    unitVerdict declared (.uncontractedLookupBeforeKeep directReturnKeep)
      bodyDischarged callerBalanced ≠ .Safe := by
  cases declared <;> cases directReturnKeep <;> cases bodyDischarged <;> cases callerBalanced <;>
    decide

theorem conditional_keep_missing_one_exit_withdrawn :
    settleStanding true .conditionalKeepMissingOneExit = .declaredWithdrawn := by
  decide

theorem conditional_keep_missing_one_exit_never_safe
    (declared bodyDischarged callerBalanced : Bool) :
    unitVerdict declared .conditionalKeepMissingOneExit bodyDischarged callerBalanced ≠ .Safe := by
  cases declared <;> cases bodyDischarged <;> cases callerBalanced <;> decide

theorem formal_or_fresh_mixed_withdrawn :
    settleStanding true .formalOrFreshMixed = .declaredWithdrawn := by
  decide

theorem formal_or_fresh_mixed_never_safe (declared bodyDischarged callerBalanced : Bool) :
    unitVerdict declared .formalOrFreshMixed bodyDischarged callerBalanced ≠ .Safe := by
  cases declared <;> cases bodyDischarged <;> cases callerBalanced <;> decide

theorem bare_allocation_return_withdrawn :
    settleStanding true .bareAllocationReturn = .declaredWithdrawn := by
  decide

theorem goto_cleanup_withdrawn :
    settleStanding true .gotoCleanup = .declaredWithdrawn := by
  decide

theorem given_away_before_return_withdrawn :
    settleStanding true .givenAwayBeforeReturn = .declaredWithdrawn := by
  decide

theorem address_taken_local_withdrawn :
    settleStanding true .addressTakenLocal = .declaredWithdrawn := by
  decide

theorem nonnull_keep_returning_null_withdrawn :
    settleStanding true (.directKeepReturn false) = .declaredWithdrawn := by
  decide

/-! ## Positive controls -/

theorem validated_keep_and_return_safe :
    unitVerdict true (.directKeepReturn true) true true = .Safe := by
  decide

theorem validated_delegated_reference_local_safe :
    unitVerdict true (.delegatedReferenceLocal true) true true = .Safe := by
  decide

theorem validated_direct_creator_safe :
    unitVerdict true (.directCreatorLocal false) true true = .Safe := by
  decide

/-! ## Converse soundness and verdict composition -/

theorem validated_body_never_returns_formal (n g : Bool) (rs : List Ret)
    (h : validated n g rs = true) : Ret.formal ∉ rs := by
  intro hm
  simp only [validated, Bool.and_eq_true, List.all_eq_true] at h
  have := h.2 _ hm
  simp [admits] at this

theorem safe_requires_declared_validated_and_clean_body
    (declared : Bool) (shape : BodyShape) (bodyDischarged callerBalanced : Bool)
    (h : unitVerdict declared shape bodyDischarged callerBalanced = .Safe) :
    declared = true ∧
    settleStanding declared shape = .declaredValidated ∧
    hasUncontractedInnerCall shape = false ∧
    bodyDischarged = true ∧
    callerBalanced = true := by
  unfold unitVerdict verdictJoin at h
  cases huc : hasUncontractedInnerCall shape
  · cases hbd : bodyDischarged
    · simp [bodyVerdict, huc, hbd, verdictRank] at h
      cases hst : settleStanding declared shape <;>
        cases callerBalanced <;>
        simp [callerVerdict, hst] at h
    · cases hdec : declared
      · simp [bodyVerdict, huc, hbd, settleStanding, hdec, callerVerdict, verdictRank] at h
      · cases hst : settleStanding true shape
        · simp [bodyVerdict, huc, hbd, hdec, hst, callerVerdict, verdictRank] at h
        · cases hcb : callerBalanced
          · simp [bodyVerdict, huc, hbd, hdec, hst, callerVerdict, hcb, verdictRank] at h
          · exact ⟨rfl, rfl, rfl, rfl, rfl⟩
        · simp [bodyVerdict, huc, hbd, hdec, hst, callerVerdict, verdictRank] at h
  · simp [bodyVerdict, huc, verdictRank] at h
    cases hst : settleStanding declared shape <;>
      cases callerBalanced <;>
      simp [callerVerdict, hst] at h

theorem verdict_join_unknown_never_safe_left (v : Verdict) :
    verdictJoin .Unknown v ≠ .Safe := by
  cases v <;> decide

theorem verdict_join_unknown_never_safe_right (v : Verdict) :
    verdictJoin v .Unknown ≠ .Safe := by
  cases v <;> decide

end QCore.RefcountReferenceResultBodyShapes
