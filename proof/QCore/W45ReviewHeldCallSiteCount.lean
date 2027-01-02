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
# Per-unit rewritten held call-site counts beside recorded refusals (card `W45-REVIEW-HELD-CALL-SITE-COUNT`)

Formalizes the counting and fail-closed soundness properties of
`W45-REVIEW-HELD-CALL-SITE-COUNT`:

* `review_hold::hold_call_sites_with_counts` rewrites every call-position token
  naming a pending-review callee in one translation unit and counts the exact
  number of call sites rewritten per callee.
* Path analysis stops at its first refused statement, so a function with `k`
  rewritten call sites of a pending callee on one path records at most `min 1 k`
  held-call refusals (`recordedRefusals ≤ rewrittenCallSites`), with strict
  inequality (`2 < 3`) whenever a repeated call follows a first refusal on the
  same path.
* Multi-unit / checkpoint composition (`absorb`) sums both counts additively
  and preserves the lower-bound invariant `recordedRefusals ≤ rewrittenCallSites`.
* Review-standing settlement (`review_standing::settle_with`) never lowers a
  `Pending` row to `Safe`, never promotes it to `Unsafe`, and leaves the unit's
  rewritten call-site count unchanged.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_review_hold.rs` (`HoldRewrite`, `hold_call_sites_with_counts`)
* `crates/qcore-c-gateway/src/legacy_c.rs` (`LegacyProgramSummary::review_held_call_sites`)
* `crates/qcore-audit/src/pending_review.rs` (`HeldCalls`, `render`)
* `crates/qcore-c-gateway/tests/w45_review_held_call_site_count.rs`
-/

namespace QCore.W45ReviewHeldCallSiteCount

/-! ## 1. Token-stream hold rewrite and exact per-callee count -/

/-- One token-stream site inspected by `review_hold::hold_call_sites_with_counts`. -/
structure TokenSite where
  callee : String
  followedByLParen : Bool
  inCallPosition : Bool
  deriving DecidableEq, Repr

/-- Whether `review_hold::hold_call_sites_with_counts` rewrites `site` under `isPending`. -/
def isRewrittenSite (isPending : String → Bool) (site : TokenSite) : Bool :=
  site.followedByLParen && site.inCallPosition && isPending site.callee

/-- Apply the hold rewrite to a token stream, marking rewritten sites with `Bool`. -/
def applyHoldRewrite (isPending : String → Bool) (sites : List TokenSite) :
    List (TokenSite × Bool) :=
  sites.map fun s => (s, isRewrittenSite isPending s)

/-- Exact count of sites rewritten for `target` in `sites`. -/
def rewrittenCount (isPending : String → Bool) (target : String) (sites : List TokenSite) : Nat :=
  (sites.filter fun s => isRewrittenSite isPending s && s.callee == target).length

/-- Number of marked entries for `target` produced by `applyHoldRewrite`. -/
def markedCount (target : String) (rewritten : List (TokenSite × Bool)) : Nat :=
  (rewritten.filter fun p => p.2 && p.1.callee == target).length

theorem rewrittenCount_eq_markedCount
    (isPending : String → Bool) (target : String) (sites : List TokenSite) :
    rewrittenCount isPending target sites = markedCount target (applyHoldRewrite isPending sites) := by
  induction sites with
  | nil => rfl
  | cons s rest ih =>
    simp only [rewrittenCount, markedCount, applyHoldRewrite, List.map, List.filter]
    cases h : (isRewrittenSite isPending s && (s.callee == target)) <;>
      simp [rewrittenCount, markedCount, applyHoldRewrite] at ih ⊢ <;>
      exact ih

theorem rewrittenCount_non_pending_is_zero
    (isPending : String → Bool) (target : String) (sites : List TokenSite)
    (hnp : isPending target = false) :
    rewrittenCount isPending target sites = 0 := by
  induction sites with
  | nil => rfl
  | cons s rest ih =>
    unfold rewrittenCount at ih ⊢
    simp only [List.filter]
    cases heq : (s.callee == target)
    · simp only [Bool.and_false]
      exact ih
    · have hstr : s.callee = target := beq_iff_eq.mp heq
      simp only [isRewrittenSite, hstr, hnp, Bool.and_false]
      exact ih

theorem rewrittenCount_empty_pending_is_zero (target : String) (sites : List TokenSite) :
    rewrittenCount (fun _ => false) target sites = 0 :=
  rewrittenCount_non_pending_is_zero (fun _ => false) target sites rfl

theorem non_call_position_not_rewritten
    (isPending : String → Bool) (s : TokenSite) (hnc : s.inCallPosition = false) :
    isRewrittenSite isPending s = false := by
  simp [isRewrittenSite, hnc]

theorem not_followed_by_lparen_not_rewritten
    (isPending : String → Bool) (s : TokenSite) (hnl : s.followedByLParen = false) :
    isRewrittenSite isPending s = false := by
  simp [isRewrittenSite, hnl]

theorem rewrittenCount_append
    (isPending : String → Bool) (target : String) (xs ys : List TokenSite) :
    rewrittenCount isPending target (xs ++ ys) =
      rewrittenCount isPending target xs + rewrittenCount isPending target ys := by
  simp [rewrittenCount, List.filter_append, List.length_append]

/-! ## 2. Recorded refusals are a lower bound on rewritten call sites -/

/-- One function's sequential path of rewritten call counts for a callee:
    `pathCalls` is the number of rewritten call sites on the path;
    `recorded` is `min 1 pathCalls` because path analysis stops at the first
    refused statement (or `0` if an earlier call to another pending callee
    already stopped the path). -/
structure FunctionHeldCounts where
  rewritten : Nat
  recorded : Nat
  recorded_le_min_one : recorded ≤ min 1 rewritten

theorem FunctionHeldCounts.recorded_le_rewritten (f : FunctionHeldCounts) :
    f.recorded ≤ f.rewritten :=
  Nat.le_trans f.recorded_le_min_one (Nat.min_le_right 1 f.rewritten)

/-- Fold of per-function counts across a unit. -/
def unitRecorded (fs : List FunctionHeldCounts) : Nat :=
  fs.foldl (fun acc f => acc + f.recorded) 0

def unitRewritten (fs : List FunctionHeldCounts) : Nat :=
  fs.foldl (fun acc f => acc + f.rewritten) 0

private theorem foldl_le_foldl_counts (a b : Nat) (fs : List FunctionHeldCounts) (hab : a ≤ b) :
    fs.foldl (fun acc f => acc + f.recorded) a ≤ fs.foldl (fun acc f => acc + f.rewritten) b := by
  induction fs generalizing a b with
  | nil => exact hab
  | cons f rest ih =>
    simp only [List.foldl]
    exact ih (a + f.recorded) (b + f.rewritten) (Nat.add_le_add hab f.recorded_le_rewritten)

theorem unitRecorded_le_unitRewritten (fs : List FunctionHeldCounts) :
    unitRecorded fs ≤ unitRewritten fs :=
  foldl_le_foldl_counts 0 0 fs (Nat.le_refl 0)

/-! ## 3. Multi-unit and checkpoint composition (`HeldCalls::absorb`) -/

/-- Aggregated counts for one pending callee across one or more units. -/
structure CalleeTally where
  recorded : Nat
  rewritten : Nat
  deriving DecidableEq, Repr

/-- Additive fold corresponding to `HeldCalls::absorb`. -/
def absorbTally (a b : CalleeTally) : CalleeTally :=
  { recorded := a.recorded + b.recorded
    rewritten := a.rewritten + b.rewritten }

theorem absorbTally_preserves_lower_bound (a b : CalleeTally)
    (ha : a.recorded ≤ a.rewritten) (hb : b.recorded ≤ b.rewritten) :
    (absorbTally a b).recorded ≤ (absorbTally a b).rewritten :=
  Nat.add_le_add ha hb

theorem absorbTally_comm (a b : CalleeTally) :
    absorbTally a b = absorbTally b a := by
  cases a; cases b
  simp [absorbTally, Nat.add_comm]

theorem absorbTally_assoc (a b c : CalleeTally) :
    absorbTally (absorbTally a b) c = absorbTally a (absorbTally b c) := by
  cases a; cases b; cases c
  simp [absorbTally, Nat.add_assoc]

/-! ## 4. Review-standing settlement preserves count and fail-closed verdict -/

inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Settlement of a `Pending` row under `review_standing::settle_with`:
    if the second pass (with held declarations in force) is `Safe`, the row
    stays `Pending`; otherwise any standing reason or candidate violation is
    recorded as `Unknown` (never `Safe`, never `Unsafe`). -/
def settlePending (secondPass : AnalysisStatus) : AnalysisStatus :=
  match secondPass with
  | .safe => .pending
  | .pending => .unknown
  | .unknown => .unknown
  | .unsafe_ => .unknown

theorem settlePending_never_safe (s : AnalysisStatus) :
    settlePending s ≠ .safe := by
  cases s <;> decide

theorem settlePending_never_unsafe (s : AnalysisStatus) :
    settlePending s ≠ .unsafe_ := by
  cases s <;> decide

/-- Unit summary record carrying verdict status and rewritten count; settlement
    updates only `status` and leaves `rewritten` invariant. -/
structure UnitStanding where
  status : AnalysisStatus
  rewritten : Nat
  deriving DecidableEq, Repr

def settleUnitStanding (u : UnitStanding) (secondPass : AnalysisStatus) : UnitStanding :=
  match u.status with
  | .pending => { u with status := settlePending secondPass }
  | _ => u

theorem settleUnitStanding_preserves_rewritten (u : UnitStanding) (s : AnalysisStatus) :
    (settleUnitStanding u s).rewritten = u.rewritten := by
  cases u with
  | mk st rw => cases st <;> rfl

/-! ## 5. Concrete witness: repeated call on one path (`2 < 3`) -/

/-- The `every_marker_is_listed_with_its_digest_and_what_it_holds` /
    `w45_review_held_call_site_count` witness: `w` has 2 calls on one path
    (1 recorded refusal), `v` has 1 call (1 recorded refusal); total is 2
    recorded refusals strictly less than 3 rewritten call sites. -/
def repeatedCallFixture : List FunctionHeldCounts :=
  [ { rewritten := 2, recorded := 1, recorded_le_min_one := by decide }
  , { rewritten := 1, recorded := 1, recorded_le_min_one := by decide } ]

theorem repeatedCallFixture_counts_witness :
    unitRecorded repeatedCallFixture = 2 ∧
    unitRewritten repeatedCallFixture = 3 ∧
    unitRecorded repeatedCallFixture < unitRewritten repeatedCallFixture := by
  decide

end QCore.W45ReviewHeldCallSiteCount
