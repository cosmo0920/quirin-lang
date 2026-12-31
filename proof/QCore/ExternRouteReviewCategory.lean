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
# Checked extern-call refusal preserves review marker clause, reason, and category

Card **W47-EXTERN-ROUTE-REVIEW-CATEGORY** (contract spec §C06.1; checked
extern-call route `source.extern-call.v1`, diagnostic `Q023`). The model of
`qcore_contract::extern_bridge::pending_review_refusal`.

When a declared contract carries one or more `resource_review_pending` markers,
the loader withholds it from the active function map into `pending_review`.
Before this card, `pending_review_refusal` named only the module and the
markers' reason strings joined by `; `, omitting both which clause each marker
defers and its structural category (`acceptable-as-written-after-review` vs.
`must-be-rewritten-before-acceptance`, read strictly from a trailing
`rewrite_before_acceptance`).

## What is proved

* **Strict structural classification.** `rewrite_before_acceptance` classifies
  strictly as `must-be-rewritten-before-acceptance`, and its absence strictly
  as `acceptable-as-written-after-review`; the two published category spellings
  are distinct (injective).
* **Complete, order-preserving attribution.** Every review marker in a withheld
  declaration appears in the `Q023` refusal with its target (`contract` or the
  deferred clause text), its verbatim reason, and its structural category; no
  marker is dropped, invented, or reclassified.
* **Fail-closed extern route.** A callee withheld in `pending_review` is never
  admitted by the checked extern-call route; it is always refused with `Q023`.

The Rust boundary — that `qcore_contract::extern_bridge::pending_review_refusal`
renders each marker in this exact format and that `qcore_verification::driver`
emits `Q023` with that message — is pinned by
`crates/qcore-contract/tests/contract_deferred_review.rs`.
-/

namespace QCore.ExternRouteReviewCategory

/-- Which part of a declaration a review marker defers (contract spec §C06.1). -/
inductive ReviewScope where
  | contract
  | clause (text : String)
  deriving DecidableEq, Repr

/-- The target spelling emitted in the Q023 refusal for a review scope. -/
def ReviewScope.target : ReviewScope → String
  | .contract => "contract"
  | .clause text => text

/-- Structural review disposition (contract spec §C06.1). -/
inductive ReviewDisposition where
  | acceptableAsWrittenAfterReview
  | mustBeRewrittenBeforeAcceptance
  deriving DecidableEq, Repr

/-- Published category string matching `ReviewDisposition::as_str`. -/
def ReviewDisposition.asStr : ReviewDisposition → String
  | .acceptableAsWrittenAfterReview => "acceptable-as-written-after-review"
  | .mustBeRewrittenBeforeAcceptance => "must-be-rewritten-before-acceptance"

/-- Classify a marker strictly from its trailing `rewrite_before_acceptance` flag. -/
def classifyDisposition (rewriteBeforeAcceptance : Bool) : ReviewDisposition :=
  if rewriteBeforeAcceptance then
    .mustBeRewrittenBeforeAcceptance
  else
    .acceptableAsWrittenAfterReview

theorem classifyDisposition_rewrite_iff (r : Bool) :
    classifyDisposition r = .mustBeRewrittenBeforeAcceptance ↔ r = true := by
  cases r <;> simp [classifyDisposition]

theorem classifyDisposition_plain_iff (r : Bool) :
    classifyDisposition r = .acceptableAsWrittenAfterReview ↔ r = false := by
  cases r <;> simp [classifyDisposition]

theorem disposition_asStr_injective {d₁ d₂ : ReviewDisposition}
    (h : d₁.asStr = d₂.asStr) : d₁ = d₂ := by
  cases d₁ <;> cases d₂ <;> simp [ReviewDisposition.asStr] at h ⊢

/-- One review marker as recorded in `PendingHumanReview.deferrals`. -/
structure ReviewDeferral where
  scope : ReviewScope
  reason : String
  rewriteBeforeAcceptance : Bool
  deriving DecidableEq, Repr

def ReviewDeferral.disposition (d : ReviewDeferral) : ReviewDisposition :=
  classifyDisposition d.rewriteBeforeAcceptance

/-- One withheld declaration in `ResourceContracts::pending_review`. -/
structure PendingHumanReview where
  module : String
  deferrals : List ReviewDeferral
  deriving DecidableEq, Repr

/-- One structured marker entry carried by a Q023 refusal. -/
structure RefusalEntry where
  target : String
  category : ReviewDisposition
  categoryStr : String
  reason : String
  deriving DecidableEq, Repr

def refusalEntryOf (d : ReviewDeferral) : RefusalEntry :=
  { target := d.scope.target
    category := d.disposition
    categoryStr := d.disposition.asStr
    reason := d.reason }

/-- Formatting of one review marker matching `extern_bridge::format_review_deferral`. -/
def formatDeferral (d : ReviewDeferral) : String :=
  d.scope.target ++ " [" ++ d.disposition.asStr ++ "]: " ++ d.reason

/-- Join a list of strings with a separator (matching Rust's `slice::join`). -/
def joinWith (sep : String) : List String → String
  | [] => ""
  | [s] => s
  | s :: ss => s ++ sep ++ joinWith sep ss

/-- The Q023 refusal produced for a withheld extern callee. -/
structure Q023Refusal where
  callee : String
  module : String
  entries : List RefusalEntry
  rendered : String
  deriving DecidableEq, Repr

/-- Model of `qcore_contract::extern_bridge::pending_review_refusal`. -/
def pendingReviewRefusal (name : String)
    (pendingEnv : String → Option PendingHumanReview) : Option Q023Refusal :=
  match pendingEnv name with
  | none => none
  | some pending =>
    let entries := pending.deferrals.map refusalEntryOf
    let markers := joinWith "; " (pending.deferrals.map formatDeferral)
    let rendered :=
      "`" ++ name ++ "`'s declared contract in " ++ pending.module ++
      " awaits human review (awaiting-human-review), so it admits no call: " ++ markers
    some { callee := name, module := pending.module, entries, rendered }

theorem rewrite_marker_has_rewrite_category_str (d : ReviewDeferral)
    (h : d.rewriteBeforeAcceptance = true) :
    (refusalEntryOf d).category = .mustBeRewrittenBeforeAcceptance ∧
    (refusalEntryOf d).categoryStr = "must-be-rewritten-before-acceptance" := by
  simp [refusalEntryOf, ReviewDeferral.disposition, classifyDisposition,
    ReviewDisposition.asStr, h]

theorem plain_marker_has_acceptable_category_str (d : ReviewDeferral)
    (h : d.rewriteBeforeAcceptance = false) :
    (refusalEntryOf d).category = .acceptableAsWrittenAfterReview ∧
    (refusalEntryOf d).categoryStr = "acceptable-as-written-after-review" := by
  simp [refusalEntryOf, ReviewDeferral.disposition, classifyDisposition,
    ReviewDisposition.asStr, h]

/-- Every marker in a withheld declaration is preserved in the Q023 refusal
with its target (clause or `"contract"`), verbatim reason, and category. -/
theorem pendingReviewRefusal_preserves_every_marker
    {name : String} {env : String → Option PendingHumanReview}
    {pending : PendingHumanReview} {refusal : Q023Refusal}
    (hEnv : env name = some pending)
    (hRef : pendingReviewRefusal name env = some refusal)
    {d : ReviewDeferral} (hMem : d ∈ pending.deferrals) :
    refusalEntryOf d ∈ refusal.entries := by
  simp only [pendingReviewRefusal, hEnv, Option.some.injEq] at hRef
  subst hRef
  exact List.mem_map.mpr ⟨d, hMem, rfl⟩

/-- Every entry in the Q023 refusal originates from a declared marker and
preserves its clause/target, verbatim reason, and structural category. -/
theorem pendingReviewRefusal_invents_nothing
    {name : String} {env : String → Option PendingHumanReview}
    {pending : PendingHumanReview} {refusal : Q023Refusal}
    (hEnv : env name = some pending)
    (hRef : pendingReviewRefusal name env = some refusal)
    {e : RefusalEntry} (hMem : e ∈ refusal.entries) :
    ∃ d ∈ pending.deferrals,
      e.target = d.scope.target ∧
      e.reason = d.reason ∧
      e.category = d.disposition ∧
      e.categoryStr = d.disposition.asStr := by
  simp only [pendingReviewRefusal, hEnv, Option.some.injEq] at hRef
  subst hRef
  rcases List.mem_map.mp hMem with ⟨d, hd, rfl⟩
  exact ⟨d, hd, rfl, rfl, rfl, rfl⟩

/-- Clause-level markers preserve their exact clause text in the refusal. -/
theorem pendingReviewRefusal_preserves_clause_target
    {name : String} {env : String → Option PendingHumanReview}
    {pending : PendingHumanReview} {refusal : Q023Refusal}
    (hEnv : env name = some pending)
    (hRef : pendingReviewRefusal name env = some refusal)
    {clauseText reason : String} {rewrite : Bool}
    (hMem : ReviewDeferral.mk (.clause clauseText) reason rewrite ∈ pending.deferrals) :
    ∃ e ∈ refusal.entries,
      e.target = clauseText ∧
      e.reason = reason ∧
      e.category = classifyDisposition rewrite := by
  refine ⟨refusalEntryOf ⟨.clause clauseText, reason, rewrite⟩,
    pendingReviewRefusal_preserves_every_marker hEnv hRef hMem, rfl, rfl, rfl⟩

/-- Contract-level markers attribute their target as `"contract"`. -/
theorem pendingReviewRefusal_preserves_contract_target
    {name : String} {env : String → Option PendingHumanReview}
    {pending : PendingHumanReview} {refusal : Q023Refusal}
    (hEnv : env name = some pending)
    (hRef : pendingReviewRefusal name env = some refusal)
    {reason : String} {rewrite : Bool}
    (hMem : ReviewDeferral.mk .contract reason rewrite ∈ pending.deferrals) :
    ∃ e ∈ refusal.entries,
      e.target = "contract" ∧
      e.reason = reason ∧
      e.category = classifyDisposition rewrite := by
  refine ⟨refusalEntryOf ⟨.contract, reason, rewrite⟩,
    pendingReviewRefusal_preserves_every_marker hEnv hRef hMem, rfl, rfl, rfl⟩

/-- No marker is dropped or duplicated. -/
theorem pendingReviewRefusal_entry_count
    {name : String} {env : String → Option PendingHumanReview}
    {pending : PendingHumanReview} {refusal : Q023Refusal}
    (hEnv : env name = some pending)
    (hRef : pendingReviewRefusal name env = some refusal) :
    refusal.entries.length = pending.deferrals.length := by
  simp only [pendingReviewRefusal, hEnv, Option.some.injEq] at hRef
  subst hRef
  simp

/-- A callee not in `pending_review` produces no pending-review refusal. -/
theorem pendingReviewRefusal_none_when_not_pending
    {name : String} {env : String → Option PendingHumanReview}
    (hEnv : env name = none) :
    pendingReviewRefusal name env = none := by
  simp [pendingReviewRefusal, hEnv]

/-- Checked extern-call route decision for a callee name. -/
inductive ExternCallDecision where
  | admitted
  | refusedQ023Pending (refusal : Q023Refusal)
  | refusedQ023Uncontracted
  deriving DecidableEq, Repr

/-- Model of `qcore_verification::driver`'s callee lookup in `source.extern-call.v1`:
only a callee present in the admitted function map can be admitted; otherwise,
a pending-review callee is refused with `Q023` naming its markers, and any
other uncontracted callee is refused with generic `Q023`. -/
def decideExternCall (admitted : String → Bool)
    (pendingEnv : String → Option PendingHumanReview) (name : String) : ExternCallDecision :=
  if admitted name then
    .admitted
  else
    match pendingReviewRefusal name pendingEnv with
    | some r => .refusedQ023Pending r
    | none => .refusedQ023Uncontracted

/-- Fail-closed invariant: because the loader withholds every pending-review
declaration from the admitted map, a held extern callee is never admitted and
always receives a `Q023` refusal naming all of its markers. -/
theorem pending_callee_is_always_refused_Q023
    {admitted : String → Bool} {pendingEnv : String → Option PendingHumanReview}
    (hWithheld : ∀ n, (pendingEnv n).isSome = true → admitted n = false)
    {name : String} {pending : PendingHumanReview}
    (hPending : pendingEnv name = some pending) :
    ∃ refusal,
      decideExternCall admitted pendingEnv name = .refusedQ023Pending refusal ∧
      refusal.entries = pending.deferrals.map refusalEntryOf := by
  have hNotAdmitted : admitted name = false := hWithheld name (by simp [hPending])
  exact ⟨{ callee := name
           module := pending.module
           entries := pending.deferrals.map refusalEntryOf
           rendered :=
             "`" ++ name ++ "`'s declared contract in " ++ pending.module ++
             " awaits human review (awaiting-human-review), so it admits no call: " ++
             joinWith "; " (pending.deferrals.map formatDeferral) },
         by simp [decideExternCall, hNotAdmitted, pendingReviewRefusal, hPending],
         rfl⟩

/-- Concrete witness: a multi-marker declaration preserves both clauses, both
categories, and both verbatim reasons in order. -/
theorem multi_marker_entries_witness :
    let pending : PendingHumanReview :=
      { module := "k.qcore"
        deferrals :=
          [ { scope := .clause "ensures normal resource_released(h, nonnull)"
              reason := "frees h?"
              rewriteBeforeAcceptance := false }
          , { scope := .clause "ensures normal resource_borrowed(n)"
              reason := "retained, not borrowed"
              rewriteBeforeAcceptance := true } ] }
    let env : String → Option PendingHumanReview :=
      fun n => if n == "k_close" then some pending else none
    (pendingReviewRefusal "k_close" env).map (·.entries) =
      some
        [ { target := "ensures normal resource_released(h, nonnull)"
            category := .acceptableAsWrittenAfterReview
            categoryStr := "acceptable-as-written-after-review"
            reason := "frees h?" }
        , { target := "ensures normal resource_borrowed(n)"
            category := .mustBeRewrittenBeforeAcceptance
            categoryStr := "must-be-rewritten-before-acceptance"
            reason := "retained, not borrowed" } ] := by
  rfl

end QCore.ExternRouteReviewCategory
