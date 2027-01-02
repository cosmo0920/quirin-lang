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

import QCore.NullMemberScope

/-!
# In-unit stable-member scope entry inference (card NULL-MEMBER-SCOPE-ENTRY-INFERENCE)

Models the in-unit entry precondition inference for `P->FIELD` of a stable
member (`nonnull_member(TAG, FIELD) where quant #scope [[stable]]`) in
`crates/qcore-c-gateway/src/null_deref/walk.rs` and
`crates/qcore-c-gateway/src/null_deref.rs`, on top of `QCore.NullMemberScope`.

Rule 14p infers `quant null-deref #P;` when every terminating path
dereferences formal `P` before any NULL test, assignment, or widening of `P`.
This module proves the analogous soundness and fail-closed refusal properties
for inferring `nonnull_member_scope(TAG, FIELD, P)` when `TAG.FIELD` is a
declared stable member in force:

* **Necessity of the inferred entry precondition (`inferred_entry_necessity`)**:
  if every terminating path dereferences `P->FIELD` before any NULL test of
  `P->FIELD`, store to `P->FIELD`, call/memory write that could store it,
  reassignment of `P`, or widening, then no terminating execution can start
  with `P->FIELD = NULL` (every such execution faults at the first dereference).
* **Persistence across calls (`inferred_entry_persists_under_stability`)**:
  once a caller discharges the inferred entry obligation (`h o = some false`)
  and `TAG.FIELD` is stable along the body's trace, every read of `P->FIELD`
  in the scope sees non-null, even across intervening calls
  (via `QCore.NullMemberScope.a_scoped_use_sees_non_null`).
* **Fail-closed refusal**: inference refuses whenever:
  - the member is not stable in force (`refuses_without_stability`),
  - there are no terminating paths (`refuses_empty_paths`),
  - any path tests `P->FIELD` before dereferencing it (`refuses_when_branch_tests_first`),
  - any path stores to `P->FIELD` before dereferencing it (`refuses_when_branch_stores_first`),
  - any path calls a function / writes pointer memory before dereferencing it (`refuses_when_branch_calls_first`),
  - any path reassigns `P` before dereferencing `P->FIELD` (`refuses_when_branch_reassigns_base_first`),
  - any path exits without dereferencing `P->FIELD` (`refuses_when_branch_never_derefs`).
* **Why refusal is necessary**: concrete counterexamples show that a branch
  testing, storing, or calling before dereferencing `P->FIELD` can complete
  safely with `P->FIELD = NULL` at entry.
-/

namespace QCore.NullMemberScopeEntryInference

/-! ## Abstract first-use state machine for `P->FIELD` -/

/-- What a path did first with `P->FIELD` (mirrors `qcore_core::null_deref::First`). -/
inductive MemberFirst where
  | pending
  | dereferenced
  | other
  deriving DecidableEq, Repr

/-- Events along one path relevant to `P->FIELD` entry inference. -/
inductive Action where
  /-- Direct dereference of `P->FIELD` (e.g., `p->next->a`, `*p->next`, `p->next[0]`). -/
  | deref
  /-- NULL test of `P->FIELD` (or a copy of it). -/
  | test
  /-- Direct store to `P->FIELD` or whole-object write to `*P`. -/
  | store
  /-- Function call, asm, or arbitrary pointer-memory write (`memory_written`). -/
  | call
  /-- Reassignment of the base formal `P` (`forget_rooted`). -/
  | reassignBase
  /-- Backward goto / widening (`widen_all`). -/
  | widen
  /-- Unrelated action (e.g., reading another field or a wide non-character scalar store). -/
  | nop
  deriving DecidableEq, Repr

/-- Transition of `MemberFirst` on one `Action`. -/
def stepFirst (st : MemberFirst) (a : Action) : MemberFirst :=
  match a with
  | .deref =>
      match st with
      | .pending => .dereferenced
      | prev => prev
  | .test | .store | .call | .reassignBase =>
      match st with
      | .pending => .other
      | prev => prev
  | .widen => .other
  | .nop => st

/-- Abstract summary of a single path starting from `pending`. -/
def evalPath (p : List Action) : MemberFirst :=
  p.foldl stepFirst .pending

/-- In-unit inference predicate: the member is stable in force, there is at
least one terminating path, and every terminating path dereferences `P->FIELD`
before any test, store, call, base reassignment, or widening. -/
def inferEntry (stableInForce : Bool) (paths : List (List Action)) : Bool :=
  stableInForce && !paths.isEmpty && paths.all (fun p => evalPath p == .dereferenced)

/-! ## Concrete execution semantics with `P->FIELD` nullness -/

/-- Concrete execution of a path tracking whether `P->FIELD` is currently NULL
(`true` = NULL, `false` = non-null). Returns `none` if a NULL dereference
faults, or `some v'` if the path completes with final nullness `v'`.
An oracle chooses the resulting nullness after any store, call, base
reassignment, or widening (which may initialize `P->FIELD` to non-null). -/
def exec (oracle : Nat → Bool) : Bool → List Action → Option Bool
  | v, [] => some v
  | v, .deref :: rest => if v then none else exec oracle false rest
  | v, .test :: rest => exec oracle v rest
  | _, .store :: rest => exec oracle (oracle rest.length) rest
  | _, .call :: rest => exec oracle (oracle rest.length) rest
  | _, .reassignBase :: rest => exec oracle (oracle rest.length) rest
  | _, .widen :: rest => exec oracle (oracle rest.length) rest
  | v, .nop :: rest => exec oracle v rest

/-! ## Structural lemmas on `stepFirst` and `evalPath` -/

theorem foldl_other (p : List Action) :
    p.foldl stepFirst .other = .other := by
  induction p with
  | nil => rfl
  | cons a rest ih =>
      cases a <;> simpa [stepFirst] using ih

theorem foldl_dereferenced_of_no_widen (p : List Action) (hw : .widen ∉ p) :
    p.foldl stepFirst .dereferenced = .dereferenced := by
  induction p with
  | nil => rfl
  | cons a rest ih =>
      have hne : a ≠ .widen := fun h => hw (by simp [h])
      have hrest : .widen ∉ rest := fun h => hw (by simp [h])
      cases a with
      | widen => exact absurd rfl hne
      | deref | test | store | call | reassignBase | nop =>
          simpa [stepFirst] using ih hrest

/-- If `evalPath p = .dereferenced`, then executing `p` from `P->FIELD = NULL`
(`v = true`) MUST fault before completing, for every oracle. -/
theorem dereferenced_path_faults_on_null_entry (oracle : Nat → Bool) :
    ∀ (p : List Action), evalPath p = .dereferenced → exec oracle true p = none := by
  intro p
  induction p with
  | nil =>
      intro h
      simp [evalPath] at h
  | cons a rest ih =>
      intro h
      cases a with
      | deref =>
          simp [exec]
      | nop =>
          have hrest : evalPath rest = .dereferenced := by
            simpa [evalPath, stepFirst] using h
          simpa [exec] using ih hrest
      | test =>
          have : rest.foldl stepFirst .other = .dereferenced := by
            simpa [evalPath, stepFirst] using h
          rw [foldl_other] at this
          cases this
      | store =>
          have : rest.foldl stepFirst .other = .dereferenced := by
            simpa [evalPath, stepFirst] using h
          rw [foldl_other] at this
          cases this
      | call =>
          have : rest.foldl stepFirst .other = .dereferenced := by
            simpa [evalPath, stepFirst] using h
          rw [foldl_other] at this
          cases this
      | reassignBase =>
          have : rest.foldl stepFirst .other = .dereferenced := by
            simpa [evalPath, stepFirst] using h
          rw [foldl_other] at this
          cases this
      | widen =>
          have : rest.foldl stepFirst .other = .dereferenced := by
            simpa [evalPath, stepFirst] using h
          rw [foldl_other] at this
          cases this

/-- **Soundness (necessity) of inferred stable-member entry precondition.**
When `inferEntry stable paths = true`, every terminating path `p ∈ paths`
faults if `P->FIELD` is NULL at entry, regardless of what stores/calls later
occur. Hence `P->FIELD` non-null at entry is a sound necessary precondition. -/
theorem inferred_entry_necessity (stable : Bool) (paths : List (List Action))
    (hinf : inferEntry stable paths = true) :
    stable = true ∧ paths ≠ [] ∧
    ∀ p ∈ paths, ∀ oracle, exec oracle true p = none := by
  simp only [inferEntry, Bool.and_eq_true, Bool.not_eq_true', List.isEmpty_eq_false_iff,
    List.all_eq_true, beq_iff_eq] at hinf
  obtain ⟨⟨hs, hne⟩, hall⟩ := hinf
  refine ⟨hs, hne, ?_⟩
  intro p hp oracle
  exact dereferenced_path_faults_on_null_entry oracle p (hall p hp)

/-- **Persistence of the inferred entry fact across calls.**
Once a caller discharges the inferred entry obligation (`h o = some false`)
and the member is stable along the body's trace, every read of `P->FIELD`
in the scope sees a non-null member (connecting directly to
`QCore.NullMemberScope.a_scoped_use_sees_non_null`). -/
theorem inferred_entry_persists_under_stability (oracle : Nat → Bool)
    (trace : List QCore.NullMemberScope.Ev) (h : QCore.NullMemberScope.Heap) (o : Nat)
    (hwf : QCore.NullMemberScope.wf oracle h trace)
    (hs : QCore.NullMemberScope.stable trace = true)
    (hk : QCore.NullMemberScope.keeps o trace = true)
    (hentry : h o = some false) :
    QCore.NullMemberScope.readsSeeNonNull oracle o h trace :=
  QCore.NullMemberScope.a_scoped_use_sees_non_null oracle trace h o hwf hs hk hentry

/-! ## Fail-closed refusal theorems -/

theorem refuses_without_stability (paths : List (List Action)) :
    inferEntry false paths = false := by
  simp [inferEntry]

theorem refuses_empty_paths (stable : Bool) :
    inferEntry stable [] = false := by
  simp [inferEntry]

/-- Helper: a path whose prefix of `nop`s is followed by a non-deref action
never evaluates to `.dereferenced`. -/
theorem evalPath_prefix_nops_then_invalid (nops rest : List Action) (a : Action)
    (hnops : ∀ x ∈ nops, x = .nop)
    (ha : a = .test ∨ a = .store ∨ a = .call ∨ a = .reassignBase ∨ a = .widen) :
    evalPath (nops ++ a :: rest) ≠ .dereferenced := by
  have hpref : nops.foldl stepFirst .pending = .pending := by
    induction nops with
    | nil => rfl
    | cons x xs ih =>
        have hx : x = .nop := hnops x (by simp)
        subst hx
        simpa [stepFirst] using ih (fun y hy => hnops y (by simp [hy]))
  simp only [evalPath, List.foldl_append, hpref, List.foldl_cons]
  have hstep : stepFirst .pending a = .other := by
    rcases ha with rfl | rfl | rfl | rfl | rfl <;> rfl
  rw [hstep, foldl_other]
  decide

/-- Helper: any single path in `paths` with `evalPath p ≠ .dereferenced` forces
`inferEntry` to return `false`. -/
theorem refuses_if_any_path_not_dereferenced (stable : Bool) (paths : List (List Action))
    (p : List Action) (hp : p ∈ paths) (hnd : evalPath p ≠ .dereferenced) :
    inferEntry stable paths = false := by
  cases h : inferEntry stable paths with
  | false => rfl
  | true =>
      simp only [inferEntry, Bool.and_eq_true, List.all_eq_true, beq_iff_eq] at h
      exact absurd (h.2 p hp) hnd

/-- **Fail-closed refusal when a branch tests `P->FIELD` first.** -/
theorem refuses_when_branch_tests_first (stable : Bool) (paths : List (List Action))
    (nops rest : List Action) (hnops : ∀ x ∈ nops, x = .nop)
    (hp : (nops ++ .test :: rest) ∈ paths) :
    inferEntry stable paths = false :=
  refuses_if_any_path_not_dereferenced stable paths _ hp
    (evalPath_prefix_nops_then_invalid nops rest .test hnops (Or.inl rfl))

/-- **Fail-closed refusal when a branch stores to `P->FIELD` first.** -/
theorem refuses_when_branch_stores_first (stable : Bool) (paths : List (List Action))
    (nops rest : List Action) (hnops : ∀ x ∈ nops, x = .nop)
    (hp : (nops ++ .store :: rest) ∈ paths) :
    inferEntry stable paths = false :=
  refuses_if_any_path_not_dereferenced stable paths _ hp
    (evalPath_prefix_nops_then_invalid nops rest .store hnops (Or.inr (Or.inl rfl)))

/-- **Fail-closed refusal when a branch calls / writes pointer memory first.** -/
theorem refuses_when_branch_calls_first (stable : Bool) (paths : List (List Action))
    (nops rest : List Action) (hnops : ∀ x ∈ nops, x = .nop)
    (hp : (nops ++ .call :: rest) ∈ paths) :
    inferEntry stable paths = false :=
  refuses_if_any_path_not_dereferenced stable paths _ hp
    (evalPath_prefix_nops_then_invalid nops rest .call hnops (Or.inr (Or.inr (Or.inl rfl))))

/-- **Fail-closed refusal when a branch reassigns `P` first.** -/
theorem refuses_when_branch_reassigns_base_first (stable : Bool) (paths : List (List Action))
    (nops rest : List Action) (hnops : ∀ x ∈ nops, x = .nop)
    (hp : (nops ++ .reassignBase :: rest) ∈ paths) :
    inferEntry stable paths = false :=
  refuses_if_any_path_not_dereferenced stable paths _ hp
    (evalPath_prefix_nops_then_invalid nops rest .reassignBase hnops
      (Or.inr (Or.inr (Or.inr (Or.inl rfl)))))

/-- **Fail-closed refusal when a branch exits without dereferencing `P->FIELD`.** -/
theorem refuses_when_branch_never_derefs (stable : Bool) (paths : List (List Action))
    (p : List Action) (hp : p ∈ paths) (hno : .deref ∉ p) :
    inferEntry stable paths = false := by
  have hnd : evalPath p ≠ .dereferenced := by
    have haux : ∀ (xs : List Action) (st : MemberFirst),
        .deref ∉ xs → st ≠ .dereferenced → xs.foldl stepFirst st ≠ .dereferenced := by
      intro xs
      induction xs with
      | nil => intro st _ hst; exact hst
      | cons a rest ih =>
          intro st hno hst
          have ha : a ≠ .deref := fun h => hno (by simp [h])
          have hr : .deref ∉ rest := fun h => hno (by simp [h])
          have hst' : stepFirst st a ≠ .dereferenced := by
            cases a with
            | deref => exact absurd rfl ha
            | test | store | call | reassignBase =>
                cases st <;> simp [stepFirst] at hst ⊢
            | widen => simp [stepFirst]
            | nop => simpa [stepFirst] using hst
          exact ih (stepFirst st a) hr hst'
    exact haux p .pending hno (by decide)
  exact refuses_if_any_path_not_dereferenced stable paths p hp hnd

/-! ## Positive control and necessity counterexamples -/

/-- A call or store *after* the initial dereference does not prevent inference. -/
theorem call_after_deref_still_infers :
    inferEntry true [[.deref, .call, .deref], [.nop, .deref, .store, .deref]] = true := by
  decide

/-- Counterexample: a path that tests `P->FIELD` and returns safely can complete
with `P->FIELD = NULL` at entry. -/
theorem test_before_deref_completes_with_null_entry :
    ∃ (p : List Action) (oracle : Nat → Bool),
      exec oracle true p = some true ∧ inferEntry true [p] = false :=
  ⟨[.test], fun _ => true, rfl, by decide⟩

/-- Counterexample: a path that stores a non-null pointer into `P->FIELD` before
dereferencing it can complete with `P->FIELD = NULL` at entry. -/
theorem store_before_deref_completes_with_null_entry :
    ∃ (p : List Action) (oracle : Nat → Bool),
      exec oracle true p = some false ∧ inferEntry true [p] = false :=
  ⟨[.store, .deref], fun _ => false, rfl, by decide⟩

/-- Counterexample: a path that calls a helper initializing `P->FIELD` before
dereferencing it can complete with `P->FIELD = NULL` at entry. -/
theorem call_before_deref_completes_with_null_entry :
    ∃ (p : List Action) (oracle : Nat → Bool),
      exec oracle true p = some false ∧ inferEntry true [p] = false :=
  ⟨[.call, .deref], fun _ => false, rfl, by decide⟩

end QCore.NullMemberScopeEntryInference
