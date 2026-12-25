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
# Closed vtable method dispatch (§C04.19.4, `resource_vtable_invoked`, Card U9)

Formalizes closed vtable method dispatch (`obj->vtable->method(...)`) over a
`VtableScope`:

* `VtableScope.closed impls`: the concrete vtable instances in the closed audit
  scope, each carrying the verdict of its `method` contract (`ImplVerdict`).
* `VtableScope.openScope`: the vtable set is open / unenumerated in the audit
  scope.

Composition follows the QCore-C verdict lattice (`§L21.2`):
`safe < unknown < «unsafe»`.

* A non-empty `closed` scope where every concrete implementation is `safe`
  discharges to `safe`.
* Any `«unsafe»` implementation in a `closed` scope propagates `«unsafe»`.
* Any `unknown` implementation in a `closed` scope (with no `«unsafe»`)
  refuses fail-closed (`unknown`), and never discharges to `safe`.
* `openScope` and empty `closed []` always refuse fail-closed (`unknown`,
  never `safe`).
* Adding an unverified (`unknown` or `«unsafe»`) implementation to a closed
  vtable set can never promote `unknown` to `safe`, and adding any
  implementation to a non-empty closed set is monotone in the verdict lattice.

Bound to `crates/qcore-contract/src/vtable_dispatch.rs` (`DECISION_VECTORS`)
by `decisionVectors` and `decision_vectors_hold`.

## What this is not

A model of C struct layout, pointer aliasing, or vtable enumeration from C
translation units. Faithful extraction of the closed vtable set and per-method
verdicts are gateway and contract-loading premises (trust boundary 28).
-/

namespace QCore.ClosedVtableDispatch

/-- Verification verdict for one concrete vtable method implementation or
for the overall dispatch (`Safe < Unknown < Unsafe`, §L21.2). -/
inductive ImplVerdict where
  | safe
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

namespace ImplVerdict

/-- Lattice rank implementing `safe < unknown < «unsafe»`. -/
def rank : ImplVerdict → Nat
  | .safe => 0
  | .unknown => 1
  | .«unsafe» => 2

/-- Lattice join implementing `safe < unknown < «unsafe»`. -/
def join (a b : ImplVerdict) : ImplVerdict :=
  if a.rank ≤ b.rank then b else a

theorem join_comm (a b : ImplVerdict) : a.join b = b.join a := by
  cases a <;> cases b <;> rfl

theorem join_assoc (a b c : ImplVerdict) : (a.join b).join c = a.join (b.join c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem join_idem (a : ImplVerdict) : a.join a = a := by
  cases a <;> rfl

theorem join_safe_left (a : ImplVerdict) : ImplVerdict.safe.join a = a := by
  cases a <;> rfl

theorem join_safe_right (a : ImplVerdict) : a.join .safe = a := by
  cases a <;> rfl

theorem join_unsafe_left (a : ImplVerdict) : ImplVerdict.«unsafe».join a = .«unsafe» := by
  cases a <;> rfl

theorem join_unsafe_right (a : ImplVerdict) : a.join .«unsafe» = .«unsafe» := by
  cases a <;> rfl

theorem join_rank_ge_left (a b : ImplVerdict) : a.rank ≤ (a.join b).rank := by
  cases a <;> cases b <;> decide

theorem join_rank_ge_right (a b : ImplVerdict) : b.rank ≤ (a.join b).rank := by
  cases a <;> cases b <;> decide

theorem join_eq_safe_iff (a b : ImplVerdict) :
    a.join b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [join, rank]

theorem join_eq_unsafe_iff (a b : ImplVerdict) :
    a.join b = .«unsafe» ↔ a = .«unsafe» ∨ b = .«unsafe» := by
  cases a <;> cases b <;> simp [join, rank]

end ImplVerdict

/-- Whether the concrete vtable set for `obj->vtable->method(...)` is closed
and enumerated in the audit scope, or open. -/
inductive VtableScope where
  | closed (impls : List ImplVerdict)
  | openScope
  deriving DecidableEq, Repr

/-- Diagnostic reason accompanying a vtable dispatch decision. -/
inductive DispatchReason where
  | discharged
  | vtableOpen
  | vtableEmpty
  | implUnverified
  | implUnsafe
  deriving DecidableEq, Repr

/-- Full dispatch decision pairing the verdict with its diagnostic reason. -/
structure DispatchDecision where
  verdict : ImplVerdict
  reason : DispatchReason
  deriving DecidableEq, Repr

/-- Fold a list of implementation verdicts under the lattice join. -/
def joinList (impls : List ImplVerdict) : ImplVerdict :=
  impls.foldl ImplVerdict.join .safe

private theorem foldl_join_init (acc : ImplVerdict) (impls : List ImplVerdict) :
    impls.foldl ImplVerdict.join acc = acc.join (joinList impls) := by
  induction impls generalizing acc with
  | nil =>
    simp [joinList, ImplVerdict.join_safe_right]
  | cons v rest ih =>
    simp only [joinList, List.foldl_cons, ImplVerdict.join_safe_left]
    rw [ih (acc.join v), ih v, ImplVerdict.join_assoc]

theorem joinList_cons (v : ImplVerdict) (impls : List ImplVerdict) :
    joinList (v :: impls) = v.join (joinList impls) := by
  simp only [joinList, List.foldl_cons, ImplVerdict.join_safe_left]
  exact foldl_join_init v impls

theorem joinList_append (xs ys : List ImplVerdict) :
    joinList (xs ++ ys) = (joinList xs).join (joinList ys) := by
  induction xs with
  | nil => simp [joinList, ImplVerdict.join_safe_left]
  | cons x rest ih =>
    simp only [List.cons_append, joinList_cons, ih, ImplVerdict.join_assoc]

theorem joinList_eq_safe_iff (impls : List ImplVerdict) :
    joinList impls = .safe ↔ ∀ v ∈ impls, v = .safe := by
  induction impls with
  | nil => simp [joinList]
  | cons v rest ih =>
    rw [joinList_cons, ImplVerdict.join_eq_safe_iff, ih]
    constructor
    · rintro ⟨hv, hrest⟩ w hw
      rcases List.mem_cons.mp hw with rfl | hw
      · exact hv
      · exact hrest w hw
    · intro hall
      exact ⟨hall v List.mem_cons_self, fun w hw => hall w (List.mem_cons_of_mem v hw)⟩

theorem joinList_eq_unsafe_iff (impls : List ImplVerdict) :
    joinList impls = .«unsafe» ↔ .«unsafe» ∈ impls := by
  induction impls with
  | nil => simp [joinList]
  | cons v rest ih =>
    rw [joinList_cons, ImplVerdict.join_eq_unsafe_iff, ih, List.mem_cons]
    constructor
    · rintro (rfl | h)
      · exact Or.inl rfl
      · exact Or.inr h
    · rintro (h | h)
      · exact Or.inl h.symm
      · exact Or.inr h

theorem joinList_eq_unknown_iff (impls : List ImplVerdict) :
    joinList impls = .unknown ↔ .unknown ∈ impls ∧ .«unsafe» ∉ impls := by
  constructor
  · intro h
    have hnotUnsafe : .«unsafe» ∉ impls := by
      intro hmem
      have hu := (joinList_eq_unsafe_iff impls).mpr hmem
      rw [h] at hu
      cases hu
    have hnotAllSafe : ¬ (∀ v ∈ impls, v = .safe) := by
      intro hall
      have hs := (joinList_eq_safe_iff impls).mpr hall
      rw [h] at hs
      cases hs
    induction impls with
    | nil =>
      exact absurd (fun _ h => nomatch h) hnotAllSafe
    | cons v rest ih =>
      cases v with
      | unknown =>
        exact ⟨List.mem_cons_self, hnotUnsafe⟩
      | «unsafe» =>
        exact absurd List.mem_cons_self hnotUnsafe
      | safe =>
        rw [joinList_cons, ImplVerdict.join_safe_left] at h
        have hnotUnsafeRest : .«unsafe» ∉ rest := fun hm => hnotUnsafe (List.mem_cons_of_mem _ hm)
        have hnotAllSafeRest : ¬ (∀ w ∈ rest, w = .safe) := by
          intro hall
          apply hnotAllSafe
          intro w hw
          rcases List.mem_cons.mp hw with rfl | hw
          · rfl
          · exact hall w hw
        have ⟨hunk, _⟩ := ih h hnotUnsafeRest hnotAllSafeRest
        exact ⟨List.mem_cons_of_mem _ hunk, hnotUnsafe⟩
  · rintro ⟨hunk, hnotUnsafe⟩
    cases h : joinList impls with
    | unknown => rfl
    | «unsafe» =>
      exact absurd ((joinList_eq_unsafe_iff impls).mp h) hnotUnsafe
    | safe =>
      have hEq := (joinList_eq_safe_iff impls).mp h .unknown hunk
      cases hEq

/-- Evaluate closed vtable dispatch with its diagnostic reason. -/
def evaluateDispatch : VtableScope → DispatchDecision
  | .openScope => { verdict := .unknown, reason := .vtableOpen }
  | .closed [] => { verdict := .unknown, reason := .vtableEmpty }
  | .closed impls =>
    match joinList impls with
    | .safe => { verdict := .safe, reason := .discharged }
    | .unknown => { verdict := .unknown, reason := .implUnverified }
    | .«unsafe» => { verdict := .«unsafe», reason := .implUnsafe }

/-- Evaluate closed vtable dispatch to its verdict alone. -/
def evaluate (scope : VtableScope) : ImplVerdict :=
  (evaluateDispatch scope).verdict

private theorem evaluate_closed_nonempty (impls : List ImplVerdict) (hne : impls ≠ []) :
    evaluate (.closed impls) = joinList impls := by
  cases impls with
  | nil => exact absurd rfl hne
  | cons v rest =>
    simp only [evaluate, evaluateDispatch]
    cases joinList (v :: rest) <;> rfl

/-! ## Core dispatch theorems -/

/-- `closed` with all implementations verified `safe` (and non-empty) discharges
to `safe`. -/
theorem closed_all_safe_discharges
    (impls : List ImplVerdict) (hne : impls ≠ []) (hall : ∀ v ∈ impls, v = .safe) :
    evaluate (.closed impls) = .safe := by
  rw [evaluate_closed_nonempty impls hne]
  exact (joinList_eq_safe_iff impls).mpr hall

/-- Exact characterization of `safe` discharge: `closed` scope, non-empty,
every concrete implementation verified `safe`. -/
theorem closed_safe_iff (impls : List ImplVerdict) :
    evaluate (.closed impls) = .safe ↔ impls ≠ [] ∧ ∀ v ∈ impls, v = .safe := by
  cases impls with
  | nil =>
    simp [evaluate, evaluateDispatch]
  | cons v rest =>
    rw [evaluate_closed_nonempty (v :: rest) (List.cons_ne_nil v rest), joinList_eq_safe_iff]
    simp

/-- Any `unknown` implementation in a `closed` scope prevents `safe` discharge. -/
theorem closed_any_unknown_not_safe
    (impls : List ImplVerdict) (hmem : .unknown ∈ impls) :
    evaluate (.closed impls) ≠ .safe := by
  intro hsafe
  have ⟨_, hall⟩ := (closed_safe_iff impls).mp hsafe
  have h := hall .unknown hmem
  cases h

/-- Any `unknown` implementation in a `closed` scope (with no `«unsafe»`)
refuses fail-closed (`unknown`). -/
theorem closed_any_unknown_refuses
    (impls : List ImplVerdict) (hmem : .unknown ∈ impls) (hnoUnsafe : .«unsafe» ∉ impls) :
    evaluate (.closed impls) = .unknown := by
  have hne : impls ≠ [] := by
    intro hnil
    subst hnil
    cases hmem
  rw [evaluate_closed_nonempty impls hne]
  exact (joinList_eq_unknown_iff impls).mpr ⟨hmem, hnoUnsafe⟩

/-- Any `«unsafe»` implementation in a `closed` scope propagates `«unsafe»`. -/
theorem closed_any_unsafe_propagates
    (impls : List ImplVerdict) (hmem : .«unsafe» ∈ impls) :
    evaluate (.closed impls) = .«unsafe» := by
  have hne : impls ≠ [] := by
    intro hnil
    subst hnil
    cases hmem
  rw [evaluate_closed_nonempty impls hne]
  exact (joinList_eq_unsafe_iff impls).mpr hmem

/-- `openScope` always refuses fail-closed (`unknown`). -/
theorem open_scope_refuses :
    evaluate .openScope = .unknown := rfl

/-- `openScope` never discharges to `safe`. -/
theorem open_scope_never_safe :
    evaluate .openScope ≠ .safe := by
  decide

/-- Empty `closed []` always refuses fail-closed (`unknown`). -/
theorem closed_empty_refuses :
    evaluate (.closed []) = .unknown := rfl

/-- Empty `closed []` never discharges to `safe`. -/
theorem closed_empty_never_safe :
    evaluate (.closed []) ≠ .safe := by
  decide

/-! ## Monotonicity theorems -/

/-- Adding an unverified implementation (`v ≠ .safe`) at the head of a closed
vtable set can never yield `safe`. -/
theorem adding_unverified_never_safe_cons
    (v : ImplVerdict) (impls : List ImplVerdict) (hv : v ≠ .safe) :
    evaluate (.closed (v :: impls)) ≠ .safe := by
  intro hsafe
  have ⟨_, hall⟩ := (closed_safe_iff (v :: impls)).mp hsafe
  exact hv (hall v List.mem_cons_self)

/-- Adding an unverified implementation (`v ≠ .safe`) at the tail of a closed
vtable set can never yield `safe`. -/
theorem adding_unverified_never_safe_append
    (v : ImplVerdict) (impls : List ImplVerdict) (hv : v ≠ .safe) :
    evaluate (.closed (impls ++ [v])) ≠ .safe := by
  intro hsafe
  have ⟨_, hall⟩ := (closed_safe_iff (impls ++ [v])).mp hsafe
  exact hv (hall v (List.mem_append_right impls List.mem_cons_self))

/-- Adding an unverified implementation to a closed vtable set can never
promote `unknown` to `safe` (holds even when `impls = []`). -/
theorem adding_unverified_never_promotes_unknown
    (v : ImplVerdict) (impls : List ImplVerdict)
    (hv : v ≠ .safe) (_hunk : evaluate (.closed impls) = .unknown) :
    evaluate (.closed (v :: impls)) ≠ .safe :=
  adding_unverified_never_safe_cons v impls hv

/-- For any non-empty closed vtable set, adding any implementation is monotone
in the verdict rank (`Safe < Unknown < Unsafe`). -/
theorem closed_monotone_nonempty
    (v : ImplVerdict) (impls : List ImplVerdict) (hne : impls ≠ []) :
    (evaluate (.closed impls)).rank ≤ (evaluate (.closed (v :: impls))).rank := by
  rw [evaluate_closed_nonempty impls hne,
      evaluate_closed_nonempty (v :: impls) (List.cons_ne_nil v impls),
      joinList_cons]
  exact ImplVerdict.join_rank_ge_right v (joinList impls)

/-- Adding any implementation (even a `safe` one) to a non-empty `unknown`
closed vtable set can never promote it to `safe`. -/
theorem adding_any_impl_never_promotes_nonempty_unknown
    (v : ImplVerdict) (impls : List ImplVerdict)
    (hne : impls ≠ []) (hunk : evaluate (.closed impls) = .unknown) :
    evaluate (.closed (v :: impls)) ≠ .safe := by
  intro hsafe
  have hmono := closed_monotone_nonempty v impls hne
  rw [hunk, hsafe] at hmono
  exact absurd hmono (by decide)

/-- The diagnostic reason is `.discharged` iff the verdict is `.safe`. -/
theorem decision_reason_discharged_iff (scope : VtableScope) :
    (evaluateDispatch scope).reason = .discharged ↔ (evaluateDispatch scope).verdict = .safe := by
  cases scope with
  | openScope => simp [evaluateDispatch]
  | closed impls =>
    cases impls with
    | nil => simp [evaluateDispatch]
    | cons v rest =>
      simp only [evaluateDispatch]
      cases joinList (v :: rest) <;> simp

/-! ## Exhaustive decision vectors bound to Rust `vtable_dispatch::DECISION_VECTORS` -/

/-- Exhaustive decision vectors covering `openScope`, empty `closed []`, and
single/multi-implementation closed scopes across `{safe, unknown, «unsafe»}`. -/
def decisionVectors : List (VtableScope × DispatchDecision) := [
  (.openScope, { verdict := .unknown, reason := .vtableOpen }),
  (.closed [], { verdict := .unknown, reason := .vtableEmpty }),
  (.closed [.safe], { verdict := .safe, reason := .discharged }),
  (.closed [.safe, .safe], { verdict := .safe, reason := .discharged }),
  (.closed [.safe, .safe, .safe], { verdict := .safe, reason := .discharged }),
  (.closed [.unknown], { verdict := .unknown, reason := .implUnverified }),
  (.closed [.safe, .unknown], { verdict := .unknown, reason := .implUnverified }),
  (.closed [.unknown, .safe], { verdict := .unknown, reason := .implUnverified }),
  (.closed [.«unsafe»], { verdict := .«unsafe», reason := .implUnsafe }),
  (.closed [.safe, .«unsafe»], { verdict := .«unsafe», reason := .implUnsafe }),
  (.closed [.«unsafe», .safe], { verdict := .«unsafe», reason := .implUnsafe }),
  (.closed [.unknown, .«unsafe»], { verdict := .«unsafe», reason := .implUnsafe }),
  (.closed [.«unsafe», .unknown], { verdict := .«unsafe», reason := .implUnsafe }),
  (.closed [.safe, .unknown, .«unsafe»], { verdict := .«unsafe», reason := .implUnsafe })
]

theorem decision_vectors_hold :
    decisionVectors.all (fun (s, d) => evaluateDispatch s == d) = true := by
  decide

theorem decision_vectors_count :
    decisionVectors.length = 14 := by
  decide

end QCore.ClosedVtableDispatch
