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

import QCore.CountedLoopMeasure

/-!
# `random_uniform` range precondition & rejection-loop fail-closed model (card `W45-FB-SCHED-RANDOM-RANGE`)

Formalizes the arithmetic precondition and fail-closed loop-measure enforcement
for Fluent Bit's scheduler jitter rejection loop (`src/flb_scheduler.c:106-108`,
`random_uniform`, census `EP-L096`):

1. **Range precondition `1 ≤ range ≤ RAND_MAX` for `limit` non-degeneracy.**
   In `random_uniform`, the rejection threshold is
   `limit = RAND_MAX - (RAND_MAX % range)` (equivalently `(RAND_MAX / range) * range`).
   When `1 ≤ range ≤ RAND_MAX`:
   - `limit` is an exact multiple of `range` (`limit % range = 0`),
   - `range ≤ limit ≤ RAND_MAX`, so `limit ≥ 1` (non-degenerate),
   - `2 * limit > RAND_MAX` (acceptance numerator strictly exceeds half of `RAND_MAX`),
   - an exiting draw exists (`r = 0 < limit`).
2. **Precondition failure causes division-by-zero or non-termination.**
   - `range = 0` (reachable when `scheduler.cap = scheduler.base - 1`, since
     `range = cap - base + 1`) triggers C division-by-zero before the loop.
   - `range > RAND_MAX` yields `limit = 0`, making `r ≥ limit` unconditionally
     true for every non-negative draw `r`, so the rejection loop never
     terminates for any draw sequence.
   - Even with `1 ≤ range ≤ RAND_MAX`, whenever `RAND_MAX % range > 0`, an
     unconstrained (non-probabilistic) draw sequence `draws k = RAND_MAX` keeps
     `r ≥ limit` forever, confirming no deterministic loop measure exists.
3. **Fail-closed loop-measure refusal vs bounded counted-loop admission.**
   `CountedLoopMeasure.decide` refuses the rejection `while (r >= limit)` loop
   (`some .noCounter`), a `for (; r >= limit; r = rand())` loop
   (`some .stepNotIncrement`), and a `for (int i = 0; r >= limit; i++)` loop
   (`some .testNotLessThan`), mapping each to `AnalysisStatus.unknown` (never
   `.safe`). By contrast, a bounded counted `for` loop with a valid constant or
   stable bound is admitted (`none`) and bounded by `fixed_bound_runs`.

Corresponds to:
* `crates/qcore-c-gateway/src/loop_measure.rs` (`decide`, `measure`, `measure_shift`)
* `crates/qcore-c-gateway/tests/w45_fb_sched_random_range.rs`
-/

namespace QCore.W45FbSchedRandomRange

open QCore.CountedLoopMeasure

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinStatus_unsafe_absorbs_left (b : AnalysisStatus) :
    joinStatus .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

/-! ## 2. `random_uniform` range precondition and rejection threshold -/

/-- The rejection-sampling threshold `limit = RAND_MAX - (RAND_MAX % range)`. -/
def rejectionLimit (randMax range : Nat) : Nat :=
  randMax - (randMax % range)

/-- The number of complete `range`-sized buckets fitting in `[0, RAND_MAX]`. -/
def rejectionCopies (randMax range : Nat) : Nat :=
  randMax / range

/-- Outcome of checking `random_uniform`'s range precondition `1 ≤ range ≤ RAND_MAX`. -/
inductive RangePrecondOutcome where
  | ok (limit : Nat)
  | divByZero
  | degenerateLimit
  deriving DecidableEq, Repr

/-- Evaluate the `1 ≤ range ≤ RAND_MAX` precondition before entering the
    rejection loop. -/
def evalRangePrecond (randMax range : Nat) : RangePrecondOutcome :=
  if range = 0 then
    .divByZero
  else if randMax < range then
    .degenerateLimit
  else
    .ok (rejectionLimit randMax range)

/-- Range computed from Fluent Bit's `scheduler.base` and `scheduler.cap` at the
    cap ceiling: `cap - base + 1` (saturating to `0` when `cap < base`). -/
def schedulerRange (base cap : Nat) : Nat :=
  if base ≤ cap + 1 then cap + 1 - base else 0

theorem rejectionLimit_eq_copies_mul (randMax range : Nat) :
    rejectionLimit randMax range = rejectionCopies randMax range * range := by
  unfold rejectionLimit rejectionCopies
  have h := Nat.div_add_mod randMax range
  rw [Nat.mul_comm] at h
  omega

theorem rejectionLimit_le_randMax (randMax range : Nat) :
    rejectionLimit randMax range ≤ randMax := by
  unfold rejectionLimit
  omega

theorem rejectionLimit_mod_eq_zero {randMax range : Nat} :
    rejectionLimit randMax range % range = 0 := by
  rw [rejectionLimit_eq_copies_mul]
  exact Nat.mul_mod_left (rejectionCopies randMax range) range

theorem precond_ok_iff (randMax range : Nat) :
    evalRangePrecond randMax range = .ok (rejectionLimit randMax range) ↔
      1 ≤ range ∧ range ≤ randMax := by
  unfold evalRangePrecond
  by_cases hz : range = 0
  · subst hz
    simp
  · by_cases hgt : randMax < range
    · simp only [hz, ↓reduceIte, hgt, reduceCtorEq, false_iff]
      omega
    · simp only [hz, ↓reduceIte, hgt, true_iff]
      omega

theorem precond_ok_limit_ge_range {randMax range : Nat}
    (hlo : 1 ≤ range) (hhi : range ≤ randMax) :
    range ≤ rejectionLimit randMax range := by
  rw [rejectionLimit_eq_copies_mul]
  unfold rejectionCopies
  have hq : 1 ≤ randMax / range := Nat.div_pos hhi hlo
  calc
    range = 1 * range := (Nat.one_mul range).symm
    _ ≤ (randMax / range) * range := Nat.mul_le_mul_right range hq

theorem precond_ok_limit_pos {randMax range : Nat}
    (hlo : 1 ≤ range) (hhi : range ≤ randMax) :
    1 ≤ rejectionLimit randMax range := by
  have hge := precond_ok_limit_ge_range hlo hhi
  omega

/-- Under `1 ≤ range ≤ RAND_MAX`, `limit > RAND_MAX / 2` (equivalently
    `RAND_MAX < 2 * limit`), because `RAND_MAX % range < range ≤ limit`. -/
theorem precond_ok_acceptance_at_least_half {randMax range : Nat}
    (hlo : 1 ≤ range) (hhi : range ≤ randMax) :
    randMax < 2 * rejectionLimit randMax range := by
  have hge := precond_ok_limit_ge_range hlo hhi
  have hmod : randMax % range < range := Nat.mod_lt randMax hlo
  unfold rejectionLimit at hge ⊢
  omega

theorem precond_ok_has_exiting_draw {randMax range : Nat}
    (hlo : 1 ≤ range) (hhi : range ≤ randMax) :
    ∃ r : Nat, r ≤ randMax ∧ r < rejectionLimit randMax range := by
  refine ⟨0, Nat.zero_le randMax, ?_⟩
  have hpos := precond_ok_limit_pos hlo hhi
  omega

theorem range_zero_div_by_zero (randMax : Nat) :
    evalRangePrecond randMax 0 = .divByZero := by
  rfl

theorem cap_below_base_gives_range_zero {base : Nat} (hb : 1 ≤ base) :
    schedulerRange base (base - 1) = 0 := by
  unfold schedulerRange
  have h : base - 1 + 1 = base := by omega
  rw [h]
  simp

theorem cap_below_base_div_by_zero {randMax base : Nat} (hb : 1 ≤ base) :
    evalRangePrecond randMax (schedulerRange base (base - 1)) = .divByZero := by
  rw [cap_below_base_gives_range_zero hb]
  exact range_zero_div_by_zero randMax

theorem range_gt_randMax_degenerate {randMax range : Nat} (hgt : randMax < range) :
    evalRangePrecond randMax range = .degenerateLimit ∧
      rejectionLimit randMax range = 0 := by
  have hne : range ≠ 0 := by omega
  have hmod : randMax % range = randMax := Nat.mod_eq_of_lt hgt
  constructor
  · unfold evalRangePrecond
    simp [hne, hgt]
  · unfold rejectionLimit
    omega

/-! ## 3. Rejection-loop semantics and non-termination -/

/-- The rejection-loop guard `r >= limit`. -/
def rejects (limit r : Nat) : Prop := limit ≤ r

/-- The rejection loop is still executing after `n` draws when every draw
    `draws 0, …, draws (n - 1)` is rejected. -/
def rejectionStillRunning (limit : Nat) (draws : Nat → Nat) (n : Nat) : Prop :=
  ∀ k, k < n → rejects limit (draws k)

theorem degenerate_limit_always_rejects {randMax range : Nat}
    (hgt : randMax < range) (r : Nat) :
    rejects (rejectionLimit randMax range) r := by
  have hlim := (range_gt_randMax_degenerate hgt).2
  unfold rejects
  omega

/-- When `range > RAND_MAX`, `limit = 0` and the rejection loop never
    terminates for any draw sequence `draws` and any iteration count `n`. -/
theorem degenerate_limit_never_terminates {randMax range : Nat}
    (hgt : randMax < range) (draws : Nat → Nat) (n : Nat) :
    rejectionStillRunning (rejectionLimit randMax range) draws n := by
  intro k _
  exact degenerate_limit_always_rejects hgt (draws k)

/-- When `range = 0`, the range precondition never yields a valid limit
    (division by zero occurs before the loop is reached). -/
theorem range_zero_never_ok (randMax limit : Nat) :
    evalRangePrecond randMax 0 ≠ .ok limit := by
  simp [evalRangePrecond]

/-- Even when `1 ≤ range ≤ RAND_MAX`, an unconstrained draw sequence
    (`draws k = RAND_MAX`) keeps the rejection loop running for every `n`
    (since `limit = RAND_MAX - (RAND_MAX % range) ≤ RAND_MAX`): without a
    probabilistic (`PRAND`) premise, no deterministic termination measure exists. -/
theorem adversarial_draws_never_terminate (randMax range n : Nat) :
    rejectionStillRunning (rejectionLimit randMax range) (fun _ => randMax) n := by
  intro k _
  dsimp only [rejects, rejectionLimit]
  omega

/-! ## 4. Fail-closed loop-measure refusal vs bounded counted-loop admission -/

/-- Abstract shape of `while (r >= limit) { r = rand(); }`. -/
def rejectionWhileShape : Shape :=
  { isFor := false
    stepIncrement := false
    counterLocalInteger := false
    counterAddressTaken := false
    opaqueControl := false
    labelInLoop := false
    counterWritten := false
    initConstant := false
    conjuncts := [] }

/-- Abstract shape of `for (; r >= limit; r = rand()) {}`. -/
def rejectionForNoIncrementShape : Shape :=
  { isFor := true
    stepIncrement := false
    counterLocalInteger := false
    counterAddressTaken := false
    opaqueControl := false
    labelInLoop := false
    counterWritten := false
    initConstant := false
    conjuncts := [] }

/-- Abstract shape of `for (int i = 0; r >= limit; i++) { r = rand(); }`:
    counted step, but no `i < B` upper-bound conjunct. -/
def rejectionForNoBoundShape : Shape :=
  { isFor := true
    stepIncrement := true
    counterLocalInteger := true
    counterAddressTaken := false
    opaqueControl := false
    labelInLoop := false
    counterWritten := false
    initConstant := true
    conjuncts := [] }

/-- Abstract shape of a bounded counted `for` loop
    `for (int i = 0; i < MAX_TRIES && r >= limit; i++) { r = rand(); }`. -/
def boundedCountedForShape : Shape :=
  { isFor := true
    stepIncrement := true
    counterLocalInteger := true
    counterAddressTaken := false
    opaqueControl := false
    labelInLoop := false
    counterWritten := false
    initConstant := true
    conjuncts :=
      [{ preserving := true
         constant := true
         isLocal := false
         written := false
         addressTaken := false
         narrow := false
         fitsCounter := true }] }

/-- Fail-closed projection of a loop-measure decision into `AnalysisStatus`. -/
def loopMeasureStatus (s : Shape) : AnalysisStatus :=
  match decide s with
  | none => .safe
  | some _ => .unknown

/-- Fail-closed projection of the range precondition into `AnalysisStatus`. -/
def precondStatus : RangePrecondOutcome → AnalysisStatus
  | .ok _ => .safe
  | .divByZero => .unknown
  | .degenerateLimit => .unknown

/-- Combined status joining the range precondition and the loop-measure check. -/
def combinedSchedRandomStatus (randMax range : Nat) (s : Shape) : AnalysisStatus :=
  joinStatus (precondStatus (evalRangePrecond randMax range)) (loopMeasureStatus s)

theorem rejection_while_refused :
    decide rejectionWhileShape = some .noCounter ∧
      Refusal.code .noCounter = "no-counter" ∧
      loopMeasureStatus rejectionWhileShape = .unknown := by
  decide

theorem rejection_for_no_increment_refused :
    decide rejectionForNoIncrementShape = some .stepNotIncrement ∧
      Refusal.code .stepNotIncrement = "step-not-increment" ∧
      loopMeasureStatus rejectionForNoIncrementShape = .unknown := by
  decide

theorem rejection_for_no_bound_refused :
    decide rejectionForNoBoundShape = some .testNotLessThan ∧
      Refusal.code .testNotLessThan = "test-not-less-than" ∧
      loopMeasureStatus rejectionForNoBoundShape = .unknown := by
  decide

theorem bounded_counted_for_admitted :
    decide boundedCountedForShape = none ∧
      loopMeasureStatus boundedCountedForShape = .safe := by
  decide

theorem unbounded_rejection_loop_never_safe (randMax range : Nat) :
    combinedSchedRandomStatus randMax range rejectionWhileShape ≠ .safe := by
  unfold combinedSchedRandomStatus
  have h : loopMeasureStatus rejectionWhileShape = .unknown :=
    rejection_while_refused.2.2
  rw [h]
  exact joinStatus_unknown_never_safe _

theorem invalid_range_never_safe {randMax range : Nat}
    (hbad : range = 0 ∨ randMax < range) (s : Shape) :
    combinedSchedRandomStatus randMax range s ≠ .safe := by
  unfold combinedSchedRandomStatus
  rcases hbad with rfl | hgt
  · rw [range_zero_div_by_zero]
    exact joinStatus_unknown_left_never_safe _
  · rw [(range_gt_randMax_degenerate hgt).1]
    exact joinStatus_unknown_left_never_safe _

theorem valid_range_and_bounded_loop_safe {randMax range : Nat}
    (hlo : 1 ≤ range) (hhi : range ≤ randMax) :
    combinedSchedRandomStatus randMax range boundedCountedForShape = .safe := by
  unfold combinedSchedRandomStatus
  have hok : evalRangePrecond randMax range = .ok (rejectionLimit randMax range) :=
    (precond_ok_iff randMax range).2 ⟨hlo, hhi⟩
  rw [hok, bounded_counted_for_admitted.2]
  rfl

/-- Positive control: a counted loop starting at `0` with fixed upper bound
    `maxTries` executes at most `maxTries` iterations. -/
theorem bounded_loop_run_terminates_within_bound {maxTries n : Nat}
    (hrun : Run (fun _ => (maxTries : Int)) 0 n) :
    n ≤ maxTries := by
  have hb := fixed_bound_runs hrun
  omega

/-! ## 5. Concrete conformance witness -/

theorem concrete_w45_fb_sched_random_range_witness :
    -- Default Fluent Bit settings: base = 5, cap = 2000, RAND_MAX = 2147483647.
    let randMax := 2147483647
    let defaultRange := schedulerRange 5 2000
    defaultRange = 1996 ∧
      evalRangePrecond randMax defaultRange = .ok (rejectionLimit randMax defaultRange) ∧
      1 ≤ rejectionLimit randMax defaultRange ∧
      randMax < 2 * rejectionLimit randMax defaultRange ∧
      -- Misconfigured cap = base - 1 (4, 5) gives range = 0 -> division by zero.
      schedulerRange 5 4 = 0 ∧
      evalRangePrecond randMax (schedulerRange 5 4) = .divByZero ∧
      -- Overflowed range > RAND_MAX gives degenerate limit = 0.
      evalRangePrecond randMax (randMax + 1) = .degenerateLimit ∧
      rejectionLimit randMax (randMax + 1) = 0 ∧
      -- Unbounded rejection loop is refused; bounded counted loop is admitted.
      decide rejectionWhileShape = some .noCounter ∧
      decide boundedCountedForShape = none ∧
      combinedSchedRandomStatus randMax defaultRange rejectionWhileShape = .unknown ∧
      combinedSchedRandomStatus randMax defaultRange boundedCountedForShape = .safe := by
  decide

end QCore.W45FbSchedRandomRange
