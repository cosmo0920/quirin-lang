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
# Call-result achievability boundary for null-dereference triage
(card `NULL-TRIAGE-CALL-RESULT-ACHIEVABILITY`)

Formalizes the fail-closed boundary when a nullable pointer dereference is
guarded only by a branch over an integer call result whose returned values
have no achievability evidence (only a sound upper/lower bound such as the C
type's range or a declared `nonnull_result_range`, never a proof that the
callee actually returns a specific value).

Key properties proved (zero `sorry`, zero project axioms):
1. **Fail-closed verdict lattice** (`joinVerdict_eq_safe_iff`): combining any
   non-`Safe` check with `Safe` stays non-`Safe`.
2. **Undecided call-result branch is inexact**
   (`callResult_undecided_reading_is_inexact`,
   `callResult_undecided_explore_is_inexact`,
   `callResult_undecided_never_exact`): when a call result's bound `[lo, hi]`
   admits both the true and false arms of a comparison (`rc == 0`, `rc > 0`,
   `rc != 0`, `switch (rc)`), without achievability evidence the search
   classifies the branch as `.inexact` (`explore = .takenInexact`), never
   `.taken` and never `.infeasible`.
3. **Inexact null reach stays unresolved and non-`Safe`**
   (`inexact_reach_is_unresolved`, `unresolved_candidate_never_safe`): when a
   nullable pointer reaches a dereference only through an inexact call-result
   branch, triage concludes `.unresolved` (neither removing the candidate to
   certify `Safe` nor fabricating a `Finding` without achievability evidence),
   and the function verdict stays `.unknown` (`≠ .safe`).
4. **No free widening** (`call_result_never_exact_witness`): an exact witness
   path may take an undecided arm only over an entry value, never over an
   unconstrained call result.
5. **Negative fail-closed controls**:
   - `nullable_deref_under_unconstrained_eq_zero_never_safe` (`if (rc == 0)`)
   - `nullable_deref_under_unconstrained_gt_zero_never_safe` (`if (rc > 0)`)
   - `nullable_deref_under_bounded_non_excluding_range_never_safe` (`[0, 10]`
     bound admitting both `rc == 0` and `rc != 0`)
   - `nullable_deref_under_switch_unconstrained_call_never_safe` (`switch (rc)`)
6. **Positive controls**:
   - `explicit_null_guard_before_deref_certifies_safe` (`if (!p) return 0;`)
   - `bound_excluding_call_arm_certifies_safe` (`nonnull_result_range(1, 10)`
     excluding `rc == 0`)

Companion Rust integration suite:
`crates/qcore-c-gateway/tests/null_triage_call_result_achievability.rs`.
-/

namespace QCore.NullTriageCallResultAchievability

/-! ## Verdict lattice -/

/-- Four-valued verdict lattice (§L21.2): `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice join `safe < pending < unknown < unsafe_`. -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .pending, _ => .pending
  | _, .pending => .pending
  | .safe, .safe => .safe

theorem joinVerdict_eq_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

/-! ## Branch readings and exploration steps -/

/-- Consumer's reading of one branch condition on a witness path
(mirrors `qcore_core::null_paths::Reading`). -/
inductive Reading where
  | decided (value : Bool)
  | exact
  | inexact
  deriving DecidableEq, Repr

/-- Exploration outcome for taking one arm
(mirrors `qcore_core::null_paths::Step`). -/
inductive StepOutcome where
  | taken
  | infeasible
  | takenInexact
  deriving DecidableEq, Repr

/-- Pure exploration step (`qcore_core::null_paths::explore`). -/
def explore : Reading → Bool → StepOutcome
  | .decided v, arm => if v = arm then .taken else .infeasible
  | .exact, _ => .taken
  | .inexact, _ => .takenInexact

/-- An inexact arm never keeps a path exact. -/
theorem an_inexact_arm_is_never_exact (arm : Bool) :
    explore .inexact arm ≠ .taken := by
  simp [explore]

/-! ## Integer bounds and branch predicates over call results -/

/-- A sound over-approximation interval `[lo, hi]` for a call's integer result
(its C type range, or narrowed by a checked `nonnull_result_range` contract). -/
structure IntBound where
  lo : Int
  hi : Int
  valid : lo ≤ hi
  deriving Repr

/-- Predicates tested on an integer call result `rc`. -/
inductive CallPred where
  | eqConst (k : Int)
  | neConst (k : Int)
  | gtConst (k : Int)
  | geConst (k : Int)
  | ltConst (k : Int)
  | leConst (k : Int)
  deriving DecidableEq, Repr

/-- Whether at least one integer in `b` satisfies `p`. -/
def admitsTrue (b : IntBound) : CallPred → Bool
  | .eqConst k => decide (b.lo ≤ k ∧ k ≤ b.hi)
  | .neConst k => decide (b.lo < k ∨ k < b.hi)
  | .gtConst k => decide (k < b.hi)
  | .geConst k => decide (k ≤ b.hi)
  | .ltConst k => decide (b.lo < k)
  | .leConst k => decide (b.lo ≤ k)

/-- Whether at least one integer in `b` falsifies `p`. -/
def admitsFalse (b : IntBound) : CallPred → Bool
  | .eqConst k => decide (b.lo < k ∨ k < b.hi)
  | .neConst k => decide (b.lo ≤ k ∧ k ≤ b.hi)
  | .gtConst k => decide (b.lo ≤ k)
  | .geConst k => decide (b.lo < k)
  | .ltConst k => decide (k ≤ b.hi)
  | .leConst k => decide (k < b.hi)

/-- Reading of a branch condition over a call's integer result when only a
bound `b` is known (no achievability proof for individual values in `b`).
Matches `crates/qcore-c-gateway/src/null_deref/witness.rs` (rule 15q). -/
def readCallBranch (b : IntBound) (p : CallPred) : Reading :=
  match admitsTrue b p, admitsFalse b p with
  | true, false => .decided true
  | false, true => .decided false
  | _, _ => .inexact

/-- Whenever a call-result bound admits both the true and false arms, the
branch reading is `.inexact` (never `.exact` and never `.decided`). -/
theorem callResult_undecided_reading_is_inexact (b : IntBound) (p : CallPred)
    (ht : admitsTrue b p = true) (hf : admitsFalse b p = true) :
    readCallBranch b p = .inexact := by
  simp [readCallBranch, ht, hf]

/-- Exploring either arm of an undecided call-result branch yields
`.takenInexact` (never `.taken` and never `.infeasible`). -/
theorem callResult_undecided_explore_is_inexact (b : IntBound) (p : CallPred)
    (ht : admitsTrue b p = true) (hf : admitsFalse b p = true) (arm : Bool) :
    explore (readCallBranch b p) arm = .takenInexact := by
  rw [callResult_undecided_reading_is_inexact b p ht hf]
  rfl

/-- An undecided call-result arm is never exact. -/
theorem callResult_undecided_never_exact (b : IntBound) (p : CallPred)
    (ht : admitsTrue b p = true) (hf : admitsFalse b p = true) (arm : Bool) :
    explore (readCallBranch b p) arm ≠ .taken := by
  rw [callResult_undecided_reading_is_inexact b p ht hf]
  exact an_inexact_arm_is_never_exact arm

/-- When the bound excludes the true arm (`admitsTrue = false`, `admitsFalse = true`),
the branch is `.decided false` and taking the true arm is `.infeasible`. -/
theorem callResult_excluded_true_arm_is_infeasible (b : IntBound) (p : CallPred)
    (ht : admitsTrue b p = false) (hf : admitsFalse b p = true) :
    explore (readCallBranch b p) true = .infeasible := by
  simp [readCallBranch, ht, hf, explore]

/-! ## No free widening on exact witness paths -/

/-- Origin of a branch atom: unconstrained entry value vs. call result. -/
inductive AtomOrigin where
  | entry
  | callResult
  deriving DecidableEq, Repr

/-- One branch step along a witness path. -/
structure PathStep where
  atom : Nat
  decided : Option Bool
  arm : Bool
  deriving DecidableEq, Repr

/-- An exact witness path takes an undecided step only over an entry value. -/
def exactWitness (origin : Nat → AtomOrigin) (path : List PathStep) : Prop :=
  ∀ s ∈ path, s.decided = none → origin s.atom = .entry

/-- Whether atom `a` contributes an undecided branch choice to `path`. -/
def contributes (path : List PathStep) (a : Nat) : Prop :=
  ∃ s ∈ path, s.decided = none ∧ s.atom = a

/-- No exact witness path may rely on an undecided call-result atom. -/
theorem call_result_never_exact_witness
    (origin : Nat → AtomOrigin) (path : List PathStep)
    (h : exactWitness origin path) (a : Nat) (ha : origin a = .callResult) :
    ¬ contributes path a := by
  rintro ⟨s, hs, hd, rfl⟩
  have hEntry := h s hs hd
  rw [ha] at hEntry
  cases hEntry

/-! ## Triage conclusion and function verdict -/

/-- Triage status of a strong-source nullable dereference candidate. -/
inductive TriageStatus where
  | finding
  | infeasible
  | unresolved
  deriving DecidableEq, Repr

/-- Summary of exploring all paths to a candidate dereference, mirroring
`qcore_core::null_paths::Explored`. -/
structure ExploredSummary where
  exactReach : Bool
  inexactReach : Bool
  complete : Bool
  deriving DecidableEq, Repr

/-- Pure conclusion rule matching `qcore_core::null_paths::conclude`. -/
def triageConclude (e : ExploredSummary) : TriageStatus :=
  if e.exactReach then
    .finding
  else if e.inexactReach || !e.complete then
    .unresolved
  else
    .infeasible

/-- Whether triage removes the candidate check as proved infeasible. -/
def removesCandidate : TriageStatus → Bool
  | .infeasible => true
  | _ => false

/-- Row verdict for a candidate whose static null-deref check was not proved
by an explicit null guard (`if (!p)`), after triage. -/
def candidateVerdict : TriageStatus → Verdict
  | .infeasible => .safe
  | .unresolved => .unknown
  | .finding => .unsafe_

/-- When no exact path reaches the dereference NULL but an inexact path does,
triage concludes `.unresolved` (neither `.infeasible` nor `.finding`). -/
theorem inexact_reach_is_unresolved (complete : Bool) :
    triageConclude { exactReach := false, inexactReach := true, complete := complete } =
      .unresolved := by
  simp [triageConclude]

/-- An `.unresolved` triage status never removes the candidate and never
certifies `.safe`. -/
theorem unresolved_candidate_never_safe :
    removesCandidate .unresolved = false ∧ candidateVerdict .unresolved ≠ .safe := by
  decide

/-! ## End-to-end model of a guarded nullable dereference -/

/-- Nullability status of pointer `p` before the dereference `p->val`. -/
inductive PtrGuard where
  /-- Explicit null guard on the path (`if (!p) return 0;`), proving `p` non-null. -/
  | explicitNonNull
  /-- `p` may be NULL (e.g., nullable allocator or `p = 0`), with no null guard. -/
  | nullable
  deriving DecidableEq, Repr

/-- Evaluate a single-branch pattern:
`int rc = check_ready(s); if (p_cond(rc)) { [optional if (!p)] return p->val; }`
returning both the triage status (when `p` is nullable) and the row verdict. -/
def evaluateGuardedDeref (guard : PtrGuard) (b : IntBound) (pred : CallPred)
    (arm : Bool) : Option TriageStatus × Verdict :=
  match guard with
  | .explicitNonNull => (none, .safe)
  | .nullable =>
    let step := explore (readCallBranch b pred) arm
    let explored : ExploredSummary :=
      match step with
      | .infeasible => { exactReach := false, inexactReach := false, complete := true }
      | .takenInexact => { exactReach := false, inexactReach := true, complete := true }
      | .taken => { exactReach := true, inexactReach := false, complete := true }
    let status := triageConclude explored
    (some status, candidateVerdict status)

/-- Standard 32-bit signed C `int` range `[-2^31, 2^31 - 1]`. -/
def cInt32Bound : IntBound :=
  { lo := -2147483648, hi := 2147483647, valid := by decide }

/-- A declared bound `[0, 10]` that still admits both `0` and non-zero values. -/
def nonExcludingRange0To10 : IntBound :=
  { lo := 0, hi := 10, valid := by decide }

/-- A declared bound `[1, 10]` that strictly excludes `0`. -/
def excludingRange1To10 : IntBound :=
  { lo := 1, hi := 10, valid := by decide }

/-! ## Negative fail-closed controls -/

/-- Negative control 1: `int rc = check_ready(s); if (rc == 0) { return p->val; }`
with nullable `p` and unconstrained `int` call result stays `.unresolved` and
`.unknown` (never `.safe` and never a fabricated `.finding`). -/
theorem nullable_deref_under_unconstrained_eq_zero_never_safe :
    let res := evaluateGuardedDeref .nullable cInt32Bound (.eqConst 0) true
    res.1 = some .unresolved ∧ res.2 = .unknown ∧ res.2 ≠ .safe := by
  decide

/-- Negative control 2: `int rc = check_ready(s); if (rc > 0) { return p->val; }`
with nullable `p` and unconstrained `int` call result stays `.unresolved` and
`.unknown` (never `.safe`). -/
theorem nullable_deref_under_unconstrained_gt_zero_never_safe :
    let res := evaluateGuardedDeref .nullable cInt32Bound (.gtConst 0) true
    res.1 = some .unresolved ∧ res.2 = .unknown ∧ res.2 ≠ .safe := by
  decide

/-- Negative control 3: `check_ready` has a declared bound `[0, 10]` that
still admits both `rc == 0` and `rc != 0` without achievability evidence;
triage still stays `.unresolved` and `.unknown` (never `.safe`). -/
theorem nullable_deref_under_bounded_non_excluding_range_never_safe :
    let res := evaluateGuardedDeref .nullable nonExcludingRange0To10 (.eqConst 0) true
    res.1 = some .unresolved ∧ res.2 = .unknown ∧ res.2 ≠ .safe := by
  decide

/-- Negative control 4: `switch (rc) { case 0: return p->val; }` (modeled as
testing `rc == 0` on an unconstrained call result) stays `.unresolved` and
`.unknown` (never `.safe`). -/
theorem nullable_deref_under_switch_unconstrained_call_never_safe :
    let res := evaluateGuardedDeref .nullable cInt32Bound (.eqConst 0) true
    res.1 = some .unresolved ∧ res.2 ≠ .safe := by
  decide

/-! ## Positive controls -/

/-- Positive control 1: explicit null guard `if (!p) return 0;` before
`p->val` (even inside `if (rc == 0)`) certifies `.safe`. -/
theorem explicit_null_guard_before_deref_certifies_safe
    (b : IntBound) (pred : CallPred) (arm : Bool) :
    (evaluateGuardedDeref .explicitNonNull b pred arm).2 = .safe := by
  rfl

/-- Positive control 2: when a checked `nonnull_result_range(1, 10)` strictly
excludes `rc == 0`, the `rc == 0` arm is `.infeasible` and the function
certifies `.safe`. -/
theorem bound_excluding_call_arm_certifies_safe :
    let res := evaluateGuardedDeref .nullable excludingRange1To10 (.eqConst 0) true
    res.1 = some .infeasible ∧ res.2 = .safe := by
  decide

end QCore.NullTriageCallResultAchievability
