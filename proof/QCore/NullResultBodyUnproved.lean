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
# Fail-closed `returns_non_null` body inference boundary
(card `NULL-RESULT-BODY-UNPROVED`)

Formalizes the fail-closed boundary between body-inferred `returns_non_null`
summaries (`crates/qcore-c-gateway/src/null_deref.rs`,
`crates/qcore-c-gateway/src/null_deref/walk.rs`) and declared non-null result
assumptions (`crates/qcore-audit/src/null_fold.rs`, gateway rule 14u).

Key properties proved (zero `sorry`, zero project axioms):
1. **Universal non-null exit requirement** (`inferReturnsNonNull_eq_true_iff`):
   a helper body infers `returns_non_null = true` if and only if it has at least
   one pointer return exit and every exit is provably `.nonNull`.
2. **Fail-closed on empty exits** (`empty_exits_never_infer_non_null`):
   a body with no pointer return exits never infers `returns_non_null`.
3. **Fail-closed on any `NULL` exit** (`null_exit_prevents_returns_non_null`,
   `null_exit_sets_returns_null_on_a_path`): if any exit returns `NULL`
   (`.null`), `returns_non_null` stays `false` and `returns_null_on_a_path` is
   `true`, refuting any declared `nonnull_result()` assumption
   (`declared_result_with_null_exit_is_withdrawn`).
4. **Fail-closed on unproved pointers** (`unproved_exit_prevents_returns_non_null`):
   if any exit returns an unproved formal or external pointer (`.maybe _`),
   `returns_non_null` stays `false`.
5. **Unproved bodies stay declared-assumption, never validated**
   (`unproved_formal_body_stays_unvalidated`,
   `declared_result_over_unproved_bodies_stays_declared_assumption`): a body
   like `rd_kafka_topic_keep` returning an unproved formal yields
   `Evidence.unvalidated`, so a declared `nonnull_result()` over such bodies
   remains `"declared-assumption"` rather than `"validated"`.
6. **Caller soundness** (`unguarded_caller_of_unproved_helper_never_safe`,
   `unguarded_caller_of_nullable_branch_helper_never_safe`,
   `unguarded_caller_of_formal_return_helper_never_safe`,
   `unguarded_caller_of_external_return_helper_never_safe`): without a declared
   non-null result, an unguarded caller dereference of a helper whose body does
   not prove `returns_non_null` stays `.unknown` (`≠ .safe`).
7. **Positive controls** (`all_non_null_exits_infer_non_null_and_certify_safe`,
   `explicit_null_guard_in_caller_certifies_safe`): helpers returning provably
   non-null values (e.g., `&static_or_local` or a non-null allocator) on all
   exits infer `returns_non_null = true` and allow unguarded caller
   dereferences to certify `.safe`; callers with an explicit `if (!p)` guard
   certify `.safe` even when the helper is nullable or unproved.

Companion Rust integration suite:
`crates/qcore-c-gateway/tests/null_result_body_unproved.rs`.
-/

namespace QCore.NullResultBodyUnproved

/-! ## Core nullness, verdict, and result-standing domains -/

/-- Four-valued verdict lattice (§L21.2): `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Proof of non-nullness on a reaching path (`qcore_core::null_deref::Proof`). -/
inductive Proof where
  | tested
  | asserted
  | precondition
  | nonNullResult
  | address
  | moved (site : Nat)
  | infeasible
  deriving DecidableEq, Repr

/-- Source of possible nullness (`qcore_core::null_deref::Source`). -/
inductive Source where
  | allocation
  | nullableResult
  | lookup
  | uncontracted
  | formal
  | memoryField
  | global
  | nullLiteral
  | uninitialized
  | other
  deriving DecidableEq, Repr

/-- Abstract pointer nullness (`qcore_core::null_deref::Nullness`). -/
inductive Nullness where
  | nonNull (proofs : List Proof)
  | null
  | maybe (sources : List Source)
  deriving DecidableEq, Repr

/-- `Nullness::join` (`crates/qcore-core/src/null_deref.rs`). -/
def joinNullness : Nullness → Nullness → Nullness
  | .nonNull a, .nonNull b => .nonNull (a ++ b)
  | .null, .null => .null
  | .maybe a, .maybe b => .maybe (a ++ b)
  | .maybe a, .nonNull _ => .maybe a
  | .nonNull _, .maybe b => .maybe b
  | .maybe a, .null => .maybe (a ++ [.nullLiteral])
  | .null, .maybe b => .maybe (b ++ [.nullLiteral])
  | .nonNull _, .null => .maybe [.nullLiteral]
  | .null, .nonNull _ => .maybe [.nullLiteral]

/-- One analysed body's evidence for a declared `nonnull_result()`
(`qcore_core::null_triage::ResultEvidence`). -/
inductive Evidence where
  | validated
  | unvalidated
  | refuted
  deriving DecidableEq, Repr

/-- `null_triage::result_standing` (rule 14u). -/
def resultStanding (units : List Evidence) : String :=
  if units.contains .refuted then "withdrawn"
  else if !units.isEmpty && units.all (· == .validated) then "validated"
  else "declared-assumption"

/-! ## Return-exit join and `returns_non_null` inference -/

/-- Join of all pointer `ReturnStmt` values collected by the forward walk
(`walk.rs`: `self.returns = Some(match &self.returns { Some(p) => p.join(&r), None => r })`). -/
def joinReturns : List Nullness → Option Nullness
  | [] => none
  | e :: es =>
      match joinReturns es with
      | none => some e
      | some acc => some (joinNullness e acc)

/-- `null_deref.rs`: `walked.returns.as_ref().is_some_and(Nullness::is_non_null)`. -/
def inferReturnsNonNull (exits : List Nullness) : Bool :=
  match joinReturns exits with
  | some (.nonNull _) => true
  | _ => false

/-- `walk.rs`: whether the joined return nullness carries a definite `NULL` or
`Source::NullLiteral` from some path. -/
def returnsNullOnAPath (exits : List Nullness) : Bool :=
  match joinReturns exits with
  | some .null => true
  | some (.maybe srcs) => srcs.contains .nullLiteral
  | _ => false

/-- `null_fold.rs`: one analysed body's evidence for a declared `nonnull_result()`. -/
def bodyEvidence (exits : List Nullness) : Evidence :=
  if inferReturnsNonNull exits then .validated
  else if returnsNullOnAPath exits then .refuted
  else .unvalidated

/-! ## Helper lemmas on `joinNullness` and `joinReturns` -/

theorem joinNullness_is_nonNull_iff (a b : Nullness) :
    (∃ ps, joinNullness a b = .nonNull ps) ↔
      (∃ pa, a = .nonNull pa) ∧ (∃ pb, b = .nonNull pb) := by
  cases a <;> cases b <;> simp [joinNullness]

theorem joinNullness_null_left_has_null (b : Nullness) :
    joinNullness .null b = .null ∨
      ∃ srcs, joinNullness .null b = .maybe srcs ∧ Source.nullLiteral ∈ srcs := by
  cases b with
  | nonNull _ =>
      right
      exact ⟨[.nullLiteral], rfl, List.mem_cons_self⟩
  | null =>
      left
      rfl
  | maybe bs =>
      right
      refine ⟨bs ++ [.nullLiteral], rfl, ?_⟩
      simp

theorem joinNullness_null_right_has_null (a : Nullness) :
    joinNullness a .null = .null ∨
      ∃ srcs, joinNullness a .null = .maybe srcs ∧ Source.nullLiteral ∈ srcs := by
  cases a with
  | nonNull _ =>
      right
      exact ⟨[.nullLiteral], rfl, List.mem_cons_self⟩
  | null =>
      left
      rfl
  | maybe as =>
      right
      refine ⟨as ++ [.nullLiteral], rfl, ?_⟩
      simp

theorem joinNullness_maybe_nullLiteral_right (a : Nullness) (bs : List Source)
    (h : Source.nullLiteral ∈ bs) :
    ∃ srcs, joinNullness a (.maybe bs) = .maybe srcs ∧ Source.nullLiteral ∈ srcs := by
  cases a with
  | nonNull _ =>
      exact ⟨bs, rfl, h⟩
  | null =>
      refine ⟨bs ++ [.nullLiteral], rfl, ?_⟩
      simp
  | maybe as =>
      refine ⟨as ++ bs, rfl, ?_⟩
      simp [h]

theorem joinReturns_eq_none_iff (exits : List Nullness) :
    joinReturns exits = none ↔ exits = [] := by
  cases exits with
  | nil => simp [joinReturns]
  | cons e es =>
      cases h : joinReturns es <;> simp [joinReturns, h]

theorem joinReturns_nonNull_iff (exits : List Nullness) :
    (∃ ps, joinReturns exits = some (.nonNull ps)) ↔
      exits ≠ [] ∧ ∀ e ∈ exits, ∃ pe, e = .nonNull pe := by
  induction exits with
  | nil =>
      simp [joinReturns]
  | cons e es ih =>
      cases h : joinReturns es with
      | none =>
          have hes : es = [] := (joinReturns_eq_none_iff es).mp h
          subst hes
          simp [joinReturns]
      | some acc =>
          have hne : es ≠ [] := by
            intro hnil
            rw [hnil] at h
            simp [joinReturns] at h
          constructor
          · intro ⟨ps, hjoin⟩
            simp [joinReturns, h] at hjoin
            have ⟨he, hacc⟩ := (joinNullness_is_nonNull_iff e acc).mp ⟨ps, hjoin⟩
            have ⟨_, hall⟩ := ih.mp (by rcases hacc with ⟨pb, rfl⟩; exact ⟨pb, h⟩)
            refine ⟨List.cons_ne_nil e es, ?_⟩
            intro x hx
            rcases List.mem_cons.mp hx with rfl | hmem
            · exact he
            · exact hall x hmem
          · intro ⟨_, hall⟩
            have he := hall e List.mem_cons_self
            have hes_all : ∀ x ∈ es, ∃ pe, x = .nonNull pe :=
              fun x hx => hall x (List.mem_cons_of_mem e hx)
            have ⟨pb, hpb⟩ := ih.mpr ⟨hne, hes_all⟩
            rw [h] at hpb
            cases hpb
            rcases he with ⟨pa, rfl⟩
            exact ⟨pa ++ pb, by simp [joinReturns, h, joinNullness]⟩

/-! ## Core fail-closed theorems on `returns_non_null` inference -/

/-- **Universal non-null exit requirement**: `inferReturnsNonNull` is `true`
if and only if the body has at least one pointer return exit and every exit
is provably `.nonNull`. -/
theorem inferReturnsNonNull_eq_true_iff (exits : List Nullness) :
    inferReturnsNonNull exits = true ↔
      exits ≠ [] ∧ ∀ e ∈ exits, ∃ pe, e = .nonNull pe := by
  rw [← joinReturns_nonNull_iff]
  unfold inferReturnsNonNull
  cases h : joinReturns exits with
  | none => simp
  | some n =>
      cases n <;> simp

/-- **Empty exits fail closed**: a body with no pointer return exits never
infers `returns_non_null`. -/
theorem empty_exits_never_infer_non_null :
    inferReturnsNonNull [] = false := by
  rfl

/-- **Any `NULL` exit prevents `returns_non_null`**. -/
theorem null_exit_prevents_returns_non_null (exits : List Nullness)
    (hnull : Nullness.null ∈ exits) :
    inferReturnsNonNull exits = false := by
  cases h : inferReturnsNonNull exits with
  | false => rfl
  | true =>
      have ⟨_, hall⟩ := (inferReturnsNonNull_eq_true_iff exits).mp h
      rcases hall .null hnull with ⟨_, hcontra⟩
      cases hcontra

/-- **Any `NULL` exit sets `returns_null_on_a_path = true`**. -/
theorem null_exit_sets_returns_null_on_a_path (exits : List Nullness)
    (hnull : Nullness.null ∈ exits) :
    returnsNullOnAPath exits = true := by
  induction exits with
  | nil => cases hnull
  | cons e es ih =>
      rcases List.mem_cons.mp hnull with rfl | hmem
      · unfold returnsNullOnAPath
        cases h : joinReturns es with
        | none => simp [joinReturns, h]
        | some acc =>
            simp only [joinReturns, h]
            rcases joinNullness_null_left_has_null acc with hq | ⟨srcs, hq, hmem'⟩
            · simp [hq]
            · simp [hq, hmem']
      · have ih' := ih hmem
        unfold returnsNullOnAPath at ih' ⊢
        cases h : joinReturns es with
        | none =>
            simp [h] at ih'
        | some acc =>
            simp only [h] at ih'
            simp only [joinReturns, h]
            cases acc with
            | nonNull _ => simp at ih'
            | null =>
                rcases joinNullness_null_right_has_null e with hq | ⟨srcs, hq, hmem'⟩
                · simp [hq]
                · simp [hq, hmem']
            | maybe bs =>
                simp only at ih'
                have hbs : Source.nullLiteral ∈ bs := by simpa using ih'
                rcases joinNullness_maybe_nullLiteral_right e bs hbs with ⟨srcs, hq, hmem'⟩
                simp [hq, hmem']

/-- **Any unproved pointer exit (`.maybe _`) prevents `returns_non_null`**. -/
theorem unproved_exit_prevents_returns_non_null (exits : List Nullness)
    (srcs : List Source) (hmem : Nullness.maybe srcs ∈ exits) :
    inferReturnsNonNull exits = false := by
  cases h : inferReturnsNonNull exits with
  | false => rfl
  | true =>
      have ⟨_, hall⟩ := (inferReturnsNonNull_eq_true_iff exits).mp h
      rcases hall (.maybe srcs) hmem with ⟨_, hcontra⟩
      cases hcontra

/-! ## Interaction with declared `nonnull_result()` standing (rule 14u) -/

/-- **Unproved formal body stays unvalidated**: returning an unproved formal
pointer (the `rd_kafka_topic_keep` shape) yields `returns_non_null = false`,
`returns_null_on_a_path = false`, and `bodyEvidence = .unvalidated`. -/
theorem unproved_formal_body_stays_unvalidated :
    inferReturnsNonNull [.maybe [.formal]] = false ∧
    returnsNullOnAPath [.maybe [.formal]] = false ∧
    bodyEvidence [.maybe [.formal]] = .unvalidated := by
  decide

/-- **Declared result over unproved bodies stays `declared-assumption`**:
when every analysed body of a declared `nonnull_result()` returns an unproved
pointer (`bodyEvidence = .unvalidated`), `resultStanding` is
`"declared-assumption"`, never `"validated"`. -/
theorem declared_result_over_unproved_bodies_stays_declared_assumption
    (bodies : List (List Nullness))
    (h_unval : ∀ b ∈ bodies, bodyEvidence b = .unvalidated) :
    resultStanding (bodies.map bodyEvidence) = "declared-assumption" := by
  unfold resultStanding
  have h_no_ref : (bodies.map bodyEvidence).contains .refuted = false := by
    have hnotmem : Evidence.refuted ∉ bodies.map bodyEvidence := by
      intro hmem
      rcases List.mem_map.mp hmem with ⟨b, hb, heq⟩
      rw [h_unval b hb] at heq
      cases heq
    simpa using hnotmem
  rw [h_no_ref]
  simp only [Bool.false_eq_true, ↓reduceIte]
  cases bodies with
  | nil => rfl
  | cons b bs =>
      have hb : bodyEvidence b = .unvalidated := h_unval b List.mem_cons_self
      simp [hb]

/-- **A `NULL` exit refutes and withdraws a declared `nonnull_result()`**. -/
theorem declared_result_with_null_exit_is_withdrawn
    (bodies : List (List Nullness)) (b : List Nullness)
    (hb : b ∈ bodies) (hnull : Nullness.null ∈ b) :
    resultStanding (bodies.map bodyEvidence) = "withdrawn" := by
  have h_not_nn : inferReturnsNonNull b = false :=
    null_exit_prevents_returns_non_null b hnull
  have h_has_null : returnsNullOnAPath b = true :=
    null_exit_sets_returns_null_on_a_path b hnull
  have h_ref : bodyEvidence b = .refuted := by
    simp [bodyEvidence, h_not_nn, h_has_null]
  unfold resultStanding
  have h_mem : Evidence.refuted ∈ bodies.map bodyEvidence :=
    List.mem_map.mpr ⟨b, hb, h_ref⟩
  simp [h_mem]

/-! ## Caller dereference verdicts -/

/-- Nullness of a call's return value at the caller (`walk.rs:2758-2776`):
only a declared non-null result or an inferred `returns_non_null` summary
proves the return non-null; otherwise it stays `.maybe [.uncontracted]`. -/
def callerReturnNullness (declaredNonNull : Bool) (bodyReturnsNonNull : Bool) : Nullness :=
  if declaredNonNull || bodyReturnsNonNull then
    .nonNull [.nonNullResult]
  else
    .maybe [.uncontracted]

/-- Single dereference check verdict (`qcore_core::null_deref::check` + `null_verdict`). -/
def derefVerdict : Nullness → Verdict
  | .nonNull _ => .safe
  | .null => .unsafe_
  | .maybe _ => .unknown

/-- Caller verdict for dereferencing the returned pointer, with or without an
explicit `if (!p)` guard before the dereference. -/
def callerDerefVerdict (retNull : Nullness) (guarded : Bool) : Verdict :=
  if guarded then
    derefVerdict (.nonNull [.tested])
  else
    derefVerdict retNull

/-- **Fail-closed caller soundness**: without a declared non-null result, if
the helper's body does not infer `returns_non_null`, an unguarded caller
dereference stays `.unknown` (`≠ .safe`). -/
theorem unguarded_caller_of_unproved_helper_never_safe
    (exits : List Nullness) (h : inferReturnsNonNull exits = false) :
    callerDerefVerdict (callerReturnNullness false (inferReturnsNonNull exits)) false = .unknown ∧
    callerDerefVerdict (callerReturnNullness false (inferReturnsNonNull exits)) false ≠ .safe := by
  simp [h, callerReturnNullness, callerDerefVerdict, derefVerdict]

/-! ## Concrete negative and positive controls -/

/-- Negative control 1: helper returning `&x` on one branch and `0` (`NULL`)
on another has `returns_non_null = false` and an unguarded caller stays non-`Safe`. -/
theorem unguarded_caller_of_nullable_branch_helper_never_safe :
    inferReturnsNonNull [.nonNull [.address], .null] = false ∧
    returnsNullOnAPath [.nonNull [.address], .null] = true ∧
    callerDerefVerdict
      (callerReturnNullness false (inferReturnsNonNull [.nonNull [.address], .null])) false ≠ .safe := by
  decide

/-- Negative control 2: helper returning an unproved formal pointer has
`returns_non_null = false` and an unguarded caller stays non-`Safe`. -/
theorem unguarded_caller_of_formal_return_helper_never_safe :
    inferReturnsNonNull [.maybe [.formal]] = false ∧
    callerDerefVerdict
      (callerReturnNullness false (inferReturnsNonNull [.maybe [.formal]])) false ≠ .safe := by
  decide

/-- Negative control 3: helper returning an uncontracted external pointer has
`returns_non_null = false` and an unguarded caller stays non-`Safe`. -/
theorem unguarded_caller_of_external_return_helper_never_safe :
    inferReturnsNonNull [.maybe [.uncontracted]] = false ∧
    callerDerefVerdict
      (callerReturnNullness false (inferReturnsNonNull [.maybe [.uncontracted]])) false ≠ .safe := by
  decide

/-- Positive control 1: helper returning provably non-null values on every exit
(e.g., `&local_or_static` or a non-null allocator) infers `returns_non_null = true`
and an unguarded caller dereference certifies `.safe`. -/
theorem all_non_null_exits_infer_non_null_and_certify_safe
    (exits : List Nullness) (hne : exits ≠ [])
    (hall : ∀ e ∈ exits, ∃ pe, e = .nonNull pe) :
    inferReturnsNonNull exits = true ∧
    callerDerefVerdict (callerReturnNullness false (inferReturnsNonNull exits)) false = .safe := by
  have hnn : inferReturnsNonNull exits = true :=
    (inferReturnsNonNull_eq_true_iff exits).mpr ⟨hne, hall⟩
  refine ⟨hnn, ?_⟩
  simp [hnn, callerReturnNullness, callerDerefVerdict, derefVerdict]

/-- Positive control 2: an explicit `if (!p)` guard in the caller certifies
`.safe` regardless of whether the helper proved `returns_non_null`. -/
theorem explicit_null_guard_in_caller_certifies_safe (exits : List Nullness) :
    callerDerefVerdict (callerReturnNullness false (inferReturnsNonNull exits)) true = .safe := by
  simp [callerDerefVerdict, derefVerdict]

end QCore.NullResultBodyUnproved
