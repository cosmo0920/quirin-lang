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

import QCore.IndirectCalls

/-!
# Callback candidate contracts conformance boundary
(card CG22-CALLBACK-CANDIDATE-CONTRACTS, gateway rules 4a amended, 11p, 13u)

Formalizes the fail-closed conformance boundary for synchronous indirect calls
over a resolved candidate set, corresponding to:

* `crates/qcore-c-gateway/src/indirect_calls.rs` (`resolve`, `join_over`, `Open`)
* `crates/qcore-c-gateway/src/legacy_indirect_calls.rs` (`function_edits`,
  `branch_edit`, `rewrite_unit`)
* `crates/qcore-c-gateway/tests/callback_candidate_contracts.rs`

Key invariants proved:
1. A closed candidate set containing ANY candidate without a contract in force
   (or whose body is `Unknown` / uncontracted) can never certify `Safe` under
   the join over candidates (`Safe ⊔ Unknown = Unknown`).
2. A closed local (`fn = c ? r_borrow_code : uncontracted_cb; fn(p);`) or
   `static const` table (`TABLE[i & 1](p)`) mixing a contracted `Borrowed`
   candidate with an uncontracted candidate evaluates to `Unknown` (never
   `Safe`).
3. A closed candidate set where ANY candidate releases `p` while the caller
   also frees `p` catches double-release (`Unsafe`, never `Safe`).
4. Positive control: a non-empty closed candidate set where EVERY candidate has
   a valid `Borrowed` contract (`fn = c ? r_borrow_code : r_borrow_code_b; fn(p);`)
   certifies `Safe` when the caller frees `p` before exit.
5. Equivalence: the route-G branch rewrite (`if (c) S[f₁]; else S[f₂];`
   followed by caller `q_free(p)` checking the may-released bit) agrees
   exactly with the per-candidate join over `(candidate + caller free)`.
-/

namespace QCore.CallbackCandidateContracts

open QCore.IndirectCalls (Verdict join joinOver join_rank join_over_ge_each
  safe_needs_a_cover safe_means_every_candidate_safe an_open_set_is_unknown)

/-! ## Candidate contract status -/

/-- Contract status in force for one candidate in a synchronous indirect call
    receiving an `owned` pointer `p` when the caller subsequently frees `p`. -/
inductive CandidateContract where
  /-- Valid contract in force: borrows `p` without releasing it (`Safe` call,
      `p` remains `owned`). -/
  | borrowed
  /-- Valid contract in force: releases `p` (`Safe` call, `p` becomes
      `released`, so a subsequent caller `q_free(p)` is a double-release). -/
  | released
  /-- No contract in force (or body is `Unknown` / uncontracted): the call
      itself is refused (`Unknown`). -/
  | uncontracted
  deriving DecidableEq, Repr

/-- Verdict of calling one candidate on `owned` pointer `p`, before the
    caller's post-call `q_free(p)`. -/
def candidateCallVerdict : CandidateContract → Verdict
  | .borrowed => .safe
  | .released => .safe
  | .uncontracted => .unknown

/-- Combined verdict of calling one candidate on `owned` pointer `p` followed
    by the caller's `q_free(p)`. -/
def candidateVerdictWithCallerFree : CandidateContract → Verdict
  | .borrowed => .safe
  | .released => .unsafe_
  | .uncontracted => .unknown

/-- Per-candidate join over a candidate set (`covers = true` for a closed set,
    `covers = false` for an open set). -/
def evalClosedSet (covers : Bool) (candidates : List CandidateContract) : Verdict :=
  joinOver covers (candidates.map candidateVerdictWithCallerFree)

/-- Route-G branch-rewrite model (`legacy_indirect_calls.rs`):
    1. Rewrite the indirect call to a branch over all candidates (when closed
       and non-empty), joining their call verdicts.
    2. Join custody across arms: `mayReleased` is `true` iff any candidate in
       the closed set releases `p`.
    3. At the caller's subsequent `q_free(p)`, `DoubleRelease` (`Unsafe`) fires
       whenever `mayReleased` is `true` (`status & RELEASED != 0`). -/
def evalBranchJoin (covers : Bool) (candidates : List CandidateContract) : Verdict :=
  match covers, candidates with
  | false, _ => .unknown
  | true, [] => .unknown
  | true, cs =>
    let callVerdict := joinOver true (cs.map candidateCallVerdict)
    if cs.any (fun k => k == .released) then
      join callVerdict .unsafe_
    else
      callVerdict

/-! ## Join helpers -/

theorem join_unsafe_right (v : Verdict) : join v .unsafe_ = .unsafe_ := by
  cases v <;> decide

theorem join_safe_left (v : Verdict) : join .safe v = v := by
  cases v <;> decide

theorem foldl_join_all_safe (vs : List Verdict) (h : ∀ v ∈ vs, v = .safe) :
    vs.foldl join .safe = .safe := by
  induction vs with
  | nil => rfl
  | cons v vs ih =>
    have hv : v = .safe := h v (by simp)
    subst hv
    simp only [List.foldl, join_safe_left]
    exact ih (fun w hw => h w (List.mem_cons_of_mem _ hw))

theorem joinOver_all_safe (vs : List Verdict) (hne : vs ≠ [])
    (h : ∀ v ∈ vs, v = .safe) : joinOver true vs = .safe := by
  cases vs with
  | nil => contradiction
  | cons v ws =>
    have hv : v = .safe := h v (by simp)
    subst hv
    exact foldl_join_all_safe ws (fun w hw => h w (List.mem_cons_of_mem _ hw))

theorem joinOver_has_unsafe (vs : List Verdict) (h : .unsafe_ ∈ vs) :
    joinOver true vs = .unsafe_ := by
  have hge := join_over_ge_each vs .unsafe_ h
  cases hres : joinOver true vs with
  | safe => simp [hres, Verdict.rank] at hge
  | pending => simp [hres, Verdict.rank] at hge
  | unknown => simp [hres, Verdict.rank] at hge
  | unsafe_ => rfl

theorem foldl_join_le_unknown (acc : Verdict) (vs : List Verdict)
    (hacc : acc.rank ≤ Verdict.unknown.rank)
    (hvs : ∀ v ∈ vs, v.rank ≤ Verdict.unknown.rank) :
    (vs.foldl join acc).rank ≤ Verdict.unknown.rank := by
  induction vs generalizing acc with
  | nil => exact hacc
  | cons v ws ih =>
    simp only [List.foldl]
    apply ih
    · rw [join_rank]
      have hv := hvs v (by simp)
      omega
    · intro w hw
      exact hvs w (List.mem_cons_of_mem _ hw)

theorem joinOver_unknown_when_bounded (vs : List Verdict)
    (hmem : .unknown ∈ vs)
    (hbound : ∀ v ∈ vs, v.rank ≤ Verdict.unknown.rank) :
    joinOver true vs = .unknown := by
  have hge := join_over_ge_each vs .unknown hmem
  cases vs with
  | nil => simp at hmem
  | cons v ws =>
    have hle : (joinOver true (v :: ws)).rank ≤ Verdict.unknown.rank :=
      foldl_join_le_unknown v ws (hbound v (by simp))
        (fun w hw => hbound w (List.mem_cons_of_mem _ hw))
    have heq : (joinOver true (v :: ws)).rank = Verdict.unknown.rank := by omega
    exact QCore.IndirectCalls.rank_injective heq

/-! ## Open and empty candidate sets stay fail-closed -/

/-- An open candidate set is always `Unknown` (never `Safe`). -/
theorem open_candidate_set_is_unknown (candidates : List CandidateContract) :
    evalClosedSet false candidates = .unknown ∧
      evalClosedSet false candidates ≠ .safe := by
  constructor
  · exact an_open_set_is_unknown _
  · unfold evalClosedSet
    rw [an_open_set_is_unknown]
    decide

/-- An empty candidate set is always `Unknown` (never `Safe`). -/
theorem empty_candidate_set_is_unknown (covers : Bool) :
    evalClosedSet covers [] = .unknown ∧
      evalClosedSet covers [] ≠ .safe := by
  cases covers <;> decide

/-! ## Uncontracted candidate refusal theorems -/

/-- If ANY candidate in a closed set lacks a contract in force (`uncontracted`),
    the indirect call can never certify `Safe`. -/
theorem uncontracted_candidate_prevents_safe (candidates : List CandidateContract)
    (hmem : .uncontracted ∈ candidates) :
    evalClosedSet true candidates ≠ .safe := by
  intro hsafe
  have hall := safe_means_every_candidate_safe _ hsafe
  have hcontra := hall .unknown
    (List.mem_map.mpr ⟨.uncontracted, hmem, rfl⟩)
  cases hcontra

/-- When a closed set contains an uncontracted candidate and no releasing
    candidate, the join is exactly `Unknown` (`Safe ⊔ Unknown = Unknown`). -/
theorem uncontracted_without_release_is_unknown (candidates : List CandidateContract)
    (hmem : .uncontracted ∈ candidates)
    (hnorel : .released ∉ candidates) :
    evalClosedSet true candidates = .unknown := by
  unfold evalClosedSet
  apply joinOver_unknown_when_bounded
  · exact List.mem_map.mpr ⟨.uncontracted, hmem, rfl⟩
  · intro v hv
    rcases List.mem_map.mp hv with ⟨k, hk, rfl⟩
    cases k with
    | borrowed => decide
    | uncontracted => decide
    | released => exact absurd hk hnorel

/-- Concrete negative control: a closed local (`fn = c ? r_borrow_code : uncontracted_cb;`)
    or `static const` table (`TABLE[i & 1](p)`) mixing one contracted `Borrowed`
    candidate and one uncontracted candidate evaluates to `Unknown` (never `Safe`). -/
theorem mixed_borrowed_uncontracted_is_unknown :
    evalClosedSet true [.borrowed, .uncontracted] = .unknown ∧
      evalClosedSet true [.borrowed, .uncontracted] ≠ .safe := by
  decide

/-! ## Releasing candidate + caller free catches double-release (`Unsafe`) -/

/-- If ANY candidate in a closed set releases `p` while the caller also frees
    `p`, the join catches double-release (`Unsafe`, never `Safe`). -/
theorem releasing_candidate_with_caller_free_is_unsafe (candidates : List CandidateContract)
    (hmem : .released ∈ candidates) :
    evalClosedSet true candidates = .unsafe_ ∧
      evalClosedSet true candidates ≠ .safe := by
  have h : evalClosedSet true candidates = .unsafe_ := by
    unfold evalClosedSet
    exact joinOver_has_unsafe _ (List.mem_map.mpr ⟨.released, hmem, rfl⟩)
  exact ⟨h, by rw [h]; decide⟩

/-- Concrete negative control: a closed candidate set with one `Borrowed`
    candidate and one `Released` candidate, followed by caller `q_free(p)`,
    evaluates to `Unsafe` (never `Safe`). -/
theorem mixed_borrowed_released_with_caller_free_is_unsafe :
    evalClosedSet true [.borrowed, .released] = .unsafe_ ∧
      evalClosedSet true [.borrowed, .released] ≠ .safe := by
  decide

/-! ## Positive control and exact `Safe` characterization -/

/-- Positive control: a non-empty closed candidate set where EVERY candidate is
    contracted `Borrowed` certifies `Safe` when the caller frees `p`. -/
theorem all_borrowed_nonempty_is_safe (candidates : List CandidateContract)
    (hne : candidates ≠ [])
    (hall : ∀ k ∈ candidates, k = .borrowed) :
    evalClosedSet true candidates = .safe := by
  unfold evalClosedSet
  apply joinOver_all_safe
  · intro hnil
    exact hne (List.map_eq_nil_iff.mp hnil)
  · intro v hv
    rcases List.mem_map.mp hv with ⟨k, hk, rfl⟩
    rw [hall k hk]
    rfl

/-- Concrete positive control: `fn = c ? r_borrow_code : r_borrow_code_b; fn(p);`
    with both candidates contracted `Borrowed` certifies `Safe`. -/
theorem two_borrowed_candidates_is_safe :
    evalClosedSet true [.borrowed, .borrowed] = .safe := by
  decide

/-- Converse (exact characterization): `Safe` holds ONLY when the candidate set
    is closed (`covers = true`), non-empty, and EVERY candidate is contracted
    `Borrowed`. -/
theorem safe_implies_closed_nonempty_all_borrowed (covers : Bool)
    (candidates : List CandidateContract)
    (hsafe : evalClosedSet covers candidates = .safe) :
    covers = true ∧ candidates ≠ [] ∧ ∀ k ∈ candidates, k = .borrowed := by
  unfold evalClosedSet at hsafe
  have hcov : covers = true := safe_needs_a_cover covers _ hsafe
  subst hcov
  have hne : candidates ≠ [] := by
    intro hnil
    subst hnil
    simp [joinOver] at hsafe
  refine ⟨rfl, hne, ?_⟩
  intro k hk
  have hv := safe_means_every_candidate_safe _ hsafe
    (candidateVerdictWithCallerFree k) (List.mem_map.mpr ⟨k, hk, rfl⟩)
  cases k <;> simp_all [candidateVerdictWithCallerFree]

/-! ## Equivalence with route-G branch rewrite + may-released join -/

/-- Route-G's branch rewrite (`legacy_indirect_calls.rs`) followed by the
    may-released `DoubleRelease` check at caller `q_free(p)` agrees identically
    with the per-candidate join over all candidate sets and cover flags. -/
theorem branch_join_agrees_with_candidate_join (covers : Bool)
    (candidates : List CandidateContract) :
    evalBranchJoin covers candidates = evalClosedSet covers candidates := by
  cases covers with
  | false =>
    simp [evalBranchJoin, evalClosedSet, an_open_set_is_unknown]
  | true =>
    cases candidates with
    | nil => rfl
    | cons k ks =>
      simp only [evalBranchJoin]
      by_cases hrel : (k :: ks).any (fun c => c == .released) = true
      · simp only [hrel, ite_true, join_unsafe_right]
        have hmem : .released ∈ k :: ks := by
          rcases List.any_eq_true.mp hrel with ⟨c, hc, hce⟩
          have : c = .released := beq_iff_eq.mp hce
          subst this
          exact hc
        exact (releasing_candidate_with_caller_free_is_unsafe (k :: ks) hmem).1.symm
      · simp only [hrel, Bool.false_eq_true, ite_false]
        have hnorel : ∀ c ∈ k :: ks, c ≠ .released := by
          intro c hc heq
          subst heq
          exact hrel (List.any_eq_true.mpr ⟨.released, hc, by decide⟩)
        have hmap : (k :: ks).map candidateCallVerdict =
            (k :: ks).map candidateVerdictWithCallerFree := by
          apply List.map_congr_left
          intro c hc
          have hne := hnorel c hc
          cases c with
          | borrowed => rfl
          | uncontracted => rfl
          | released => exact absurd rfl hne
        simp [evalClosedSet, hmap]

end QCore.CallbackCandidateContracts
