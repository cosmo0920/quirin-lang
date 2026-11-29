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
FB-LEDGER-ROUTE-WIRING (gateway rule 92, amended): the verdict mapping of the
declared ledger route.

The route reads each declared site configuration with rule 92 and publishes
one row (`qcore_c_gateway::ledger_route::verdict`,
`qcore_audit::ledger_selection`). This module states the mapping and its
fail-closed shape:

* a row is `Safe` exactly when its reading is certified, and `Unknown` for
  every refusal; it is never `Pending` or `Unsafe` (`verdict`,
  `safe_iff_certified`, `never_unsafe`, `never_pending`, `refused_unknown`);
* a site configuration is read under every combination of its getter bodies'
  configurations, and is certified only when every combination certifies the
  same reading: one refusal, or two different readings, refuse it
  (`combine`, `combine_certified`, `combine_refused_of_mem`,
  `combine_disagree`, `combine_nil`);
* composed over a run's rows by the join of `Safe < Pending < Unknown <
  Unsafe` (§L21.2), the rows are `Safe` together exactly when every one is
  certified, and one refusal keeps the composition at `Unknown`
  (`joinAll_safe_iff`, `joinAll_unknown_of_refused`).

What a certified reading claims (rule 92's per-function arithmetic or the
`mem_buf_limit` step tables) and its premises are rule 92's and
`QCore.BacklogLedger`/`QCore.LedgerLoop`/`QCore.MemBufLimitBound`'s; the
Rust/model correspondence and faithful Clang extraction (trust boundary 28)
are premises.
-/
namespace QCore.LedgerRoute

/-- §L21.2's four values. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | «unsafe»
  deriving DecidableEq, Repr

/-- The order `Safe < Pending < Unknown < Unsafe`. -/
def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .«unsafe» => 3

/-- The join: the larger in the order. -/
def join (a b : Verdict) : Verdict :=
  if a.rank ≤ b.rank then b else a

/-- A site configuration's outcome: a certified reading, or a refusal. -/
inductive Outcome (α : Type) where
  | certified (reading : α)
  | refused
  deriving DecidableEq, Repr

/-- `ledger_route::verdict`. -/
def verdict {α : Type} : Outcome α → Verdict
  | .certified _ => .safe
  | .refused => .unknown

theorem safe_iff_certified {α : Type} (o : Outcome α) :
    verdict o = .safe ↔ ∃ r, o = .certified r := by
  cases o with
  | certified r => exact ⟨fun _ => ⟨r, rfl⟩, fun _ => rfl⟩
  | refused =>
    constructor
    · intro h; cases h
    · rintro ⟨_, h⟩; cases h

theorem never_unsafe {α : Type} (o : Outcome α) : verdict o ≠ .«unsafe» := by
  cases o <;> simp [verdict]

theorem never_pending {α : Type} (o : Outcome α) : verdict o ≠ .pending := by
  cases o <;> simp [verdict]

theorem refused_unknown {α : Type} : verdict (Outcome.refused : Outcome α) = .unknown := rfl

/-! ## Getter-body configurations -/

/-- `ledger_selection::read_configuration`: the outcomes of every
combination, in order; the first refusal, or a reading that differs from the
first, refuses; no combination at all refuses. -/
def combine {α : Type} [DecidableEq α] : List (Outcome α) → Outcome α
  | [] => .refused
  | .refused :: _ => .refused
  | .certified r :: rest =>
    if rest.all (fun o => decide (o = .certified r)) then .certified r else .refused

theorem combine_nil {α : Type} [DecidableEq α] : combine ([] : List (Outcome α)) = .refused :=
  rfl

/-- A certified combination: every combination certified that same reading. -/
theorem combine_certified {α : Type} [DecidableEq α] (os : List (Outcome α)) (r : α)
    (h : combine os = .certified r) : ∀ o ∈ os, o = .certified r := by
  cases os with
  | nil => cases h
  | cons head rest =>
    cases head with
    | refused => cases h
    | certified r' =>
      simp only [combine] at h
      split at h
      · rename_i hall
        cases h
        intro o ho
        cases ho with
        | head => rfl
        | tail _ hmem =>
          have := List.all_eq_true.mp hall o hmem
          simpa using this
      · cases h

/-- One refused combination refuses the configuration. -/
theorem combine_refused_of_mem {α : Type} [DecidableEq α] (os : List (Outcome α))
    (h : Outcome.refused ∈ os) : combine os = .refused := by
  cases hc : combine os with
  | refused => rfl
  | certified r =>
    have := combine_certified os r hc _ h
    cases this

/-- Two different certified readings refuse the configuration. -/
theorem combine_disagree {α : Type} [DecidableEq α] (os : List (Outcome α)) (a b : α)
    (ha : Outcome.certified a ∈ os) (hb : Outcome.certified b ∈ os) (hne : a ≠ b) :
    combine os = .refused := by
  cases hc : combine os with
  | refused => rfl
  | certified r =>
    have h1 := combine_certified os r hc _ ha
    have h2 := combine_certified os r hc _ hb
    cases h1; cases h2
    exact absurd rfl hne

/-! ## Composition over a run's rows -/

/-- The join of the rows' verdicts, `Safe` for no row. -/
def joinAll {α : Type} : List (Outcome α) → Verdict
  | [] => .safe
  | o :: rest => join (verdict o) (joinAll rest)

theorem join_safe_iff (a b : Verdict) : join a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [join, Verdict.rank]

theorem joinAll_safe_iff {α : Type} (os : List (Outcome α)) :
    joinAll os = .safe ↔ ∀ o ∈ os, ∃ r, o = .certified r := by
  induction os with
  | nil => simp [joinAll]
  | cons o rest ih =>
    simp only [joinAll, join_safe_iff, ih, safe_iff_certified, List.mem_cons]
    constructor
    · rintro ⟨h1, h2⟩ x hx
      cases hx with
      | inl h => subst h; exact h1
      | inr h => exact h2 x h
    · intro h
      exact ⟨h o (Or.inl rfl), fun x hx => h x (Or.inr hx)⟩

theorem rank_join_ge_left (a b : Verdict) : a.rank ≤ (join a b).rank := by
  cases a <;> cases b <;> simp [join, Verdict.rank]

theorem rank_join_ge_right (a b : Verdict) : b.rank ≤ (join a b).rank := by
  cases a <;> cases b <;> simp [join, Verdict.rank]

theorem joinAll_never_unsafe {α : Type} (os : List (Outcome α)) : joinAll os ≠ .«unsafe» := by
  induction os with
  | nil => simp [joinAll]
  | cons o rest ih =>
    cases o <;> cases h : joinAll rest <;> simp_all [joinAll, verdict, join, Verdict.rank]

/-- One refused row keeps the composition at `Unknown`: it is not `Safe`
and, rows never being `Unsafe`, exactly `Unknown`. -/
theorem joinAll_unknown_of_refused {α : Type} (os : List (Outcome α))
    (h : Outcome.refused ∈ os) : joinAll os = .unknown := by
  induction os with
  | nil => cases h
  | cons o rest ih =>
    cases h with
    | head =>
      cases hr : joinAll rest <;>
        first
        | (exfalso; exact joinAll_never_unsafe rest hr)
        | simp [joinAll, verdict, join, Verdict.rank, hr]
    | tail _ hmem =>
      have := ih hmem
      cases o <;> simp [joinAll, verdict, join, Verdict.rank, this]

/-- The Rust table: `verdict` on each outcome kind. -/
theorem verdict_vectors :
    verdict (Outcome.certified ()) = .safe ∧ verdict (Outcome.refused : Outcome Unit) = .unknown :=
  ⟨rfl, rfl⟩

end QCore.LedgerRoute
