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

import QCore.CorrelatedGuard
import QCore.SwitchConditional

/-!
# Switch-value and branch-correlation fail-closed boundary (card CG20-SWITCH-AND-CORRELATION-PRECISION)

Formalizes the fail-closed conformance boundary for switch-value case pruning
(C04) and multi-branch arithmetic/flag correlation (C05) alongside rule 11qc's
proved correlated-guard refinement:

* `crates/qcore-c-gateway/src/legacy_cfg_builder.rs` (`CompileFrame::FinishSwitch`):
  every `case` entry (plus `default`, or the continuation when no `default`
  exists) is a CFG successor of the switch dispatch; no case is pruned by the
  controlling expression's value.
* `crates/qcore-c-gateway/src/correlated_guard.rs` and
  `crates/qcore-c-gateway/src/legacy_correlated_guard.rs` (rule 11qc):
  only outermost-block `if` pairs satisfying all positive premises (G1–G6:
  pure conjunctions over frame-protected slots, token-for-token entailment,
  no intervening write to the second test's operands, no jump/`setjmp`/
  `volatile`/`__block`/`asm`, acyclic tests, and site produced solely under
  the first test's true edge) drop the site on the second test's false edge.
  Every other branch correlation declines and keeps the unrefined CFG edge.

## Boundary

1. **Single balanced switch (positive control)**:
   when every case arm (and `default`, or fallthrough when no `default`
   exists) balances its own acquire/release without leaving a live resource or
   releasing an unacquired one, every path in the unpruned switch CFG
   discharges cleanly (`Verdict.safe`).
2. **Constant-value switch without case pruning (C04 negative control)**:
   even if a switch's controlling expression is a known constant (`k = 1`) and
   `case 1` releases the acquired resource, any other arm (e.g. `case 2` or
   missing `default`) that leaves the resource live remains reachable in the
   over-approximated CFG (`QCore.SwitchConditional.dispatch_over_approximates`),
   exposing a leak path (`Verdict.unsafe_`, never `Verdict.safe`).
3. **Two separate `switch (tag)` statements (cross-case negative control)**:
   without switch-value correlation across separate switches, the CFG product
   includes cross-case paths `(case 1 acquire, case 2/fallthrough no-op)`
   (leak) and `(case 2/fallthrough no-op, case 1 release)` (invalid/null
   release). Both stay non-`Safe`.
4. **Multi-branch arithmetic/flag correlation (C05 negative control)**:
   `int k = 0; void *p = 0; if (c) { p = q_alloc(); k = 2; } if (k == 2) { q_free(p); }`
   fails rule 11qc's entailment (`c` does not entail `k == 2`) and
   unchanged-operand (`k` written in the first arm) premises; rule 11qc
   declines refinement, leaving the false-edge leak and true-edge null-release
   intact (non-`Safe`).
5. **Complementary-flag release (C05 negative control)**:
   `void *p = q_alloc(); if (flag) q_free(p); if (!flag) q_free(p);`
   fails rule 11qc's entailment (`flag` does not entail `!flag`) and
   guarded-acquisition premises; rule 11qc declines, exposing both leak and
   double-release (non-`Safe`).
6. **Proved rule 11qc correlated guard (positive control)**:
   when all rule 11qc premises hold (`flag == 1 && n > 0` entailing
   `flag == 1`, `flag` unchanged, acquisition only under the first test's true
   edge), the false-edge drop (`QCore.CorrelatedGuard.no_acquisition_on_the_false_edge`)
   eliminates the infeasible leak while preserving all reachable concrete
   states (`Verdict.safe`).

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.SwitchCorrelationBoundary

/-- Four-value verdict lattice ordered `safe < pending < unknown < unsafe_`
(`§L21.2`). -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank of a verdict. -/
def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join of two verdicts (`Safe < Pending < Unknown < Unsafe`). -/
def Verdict.join (a b : Verdict) : Verdict :=
  if a.rank ≥ b.rank then a else b

/-- Fold join over a list of path verdicts, starting from `Verdict.safe`. -/
def joinAll : List Verdict → Verdict
  | [] => .safe
  | v :: vs => Verdict.join v (joinAll vs)

theorem join_safe_left (v : Verdict) : Verdict.join .safe v = v := by
  cases v <;> rfl

theorem join_safe_right (v : Verdict) : Verdict.join v .safe = v := by
  cases v <;> rfl

theorem join_unsafe_left (v : Verdict) : Verdict.join .unsafe_ v = .unsafe_ := by
  cases v <;> rfl

theorem join_unsafe_right (v : Verdict) : Verdict.join v .unsafe_ = .unsafe_ := by
  cases v <;> rfl

theorem join_eq_safe_iff (a b : Verdict) :
    Verdict.join a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

theorem joinAll_eq_safe_iff (vs : List Verdict) :
    joinAll vs = .safe ↔ ∀ v ∈ vs, v = .safe := by
  induction vs with
  | nil => simp [joinAll]
  | cons v rest ih =>
    simp only [joinAll, join_eq_safe_iff, ih, List.mem_cons, forall_eq_or_imp]

theorem joinAll_non_safe_of_mem {vs : List Verdict} {v : Verdict}
    (hmem : v ∈ vs) (hne : v ≠ .safe) : joinAll vs ≠ .safe := by
  intro hsafe
  exact hne ((joinAll_eq_safe_iff vs).mp hsafe v hmem)

/-! ## Custody path state for switch and branch-correlation models -/

/-- Abstract single-resource custody state along one CFG path. -/
inductive CustodyState where
  /-- No live resource (e.g., null or already balanced). -/
  | empty
  /-- One live acquired resource. -/
  | live
  /-- Custody violation observed (leak, double-release, or non-nullable null release). -/
  | violated
  deriving DecidableEq, Repr

/-- Custody effect of one switch arm or branch body. -/
inductive ArmEffect where
  /-- No custody event (`break;` or scalar work). -/
  | noop
  /-- Acquires and releases its own fresh resource within the arm. -/
  | balanced
  /-- Acquires a resource into the tracked variable. -/
  | acquire
  /-- Releases the tracked variable (non-nullable: fails if `empty`). -/
  | releaseStrict
  /-- Releases the tracked variable (nullable: no-op if `empty`). -/
  | releaseNullable
  deriving DecidableEq, Repr

/-- Step one custody state through an arm's effect. -/
def stepArm : CustodyState → ArmEffect → CustodyState
  | .violated, _ => .violated
  | s, .noop => s
  | s, .balanced => s
  | .empty, .acquire => .live
  | .live, .acquire => .violated -- overwrite leaks previous resource
  | .empty, .releaseStrict => .violated -- null / unacquired release
  | .live, .releaseStrict => .empty
  | .empty, .releaseNullable => .empty
  | .live, .releaseNullable => .empty

/-- Exit verdict of a path ending in `CustodyState`. -/
def exitVerdict : CustodyState → Verdict
  | .empty => .safe
  | .live => .unsafe_ -- leak at function exit
  | .violated => .unsafe_

/-! ## Part 1: Switch dispatch without value pruning (C04) -/

/-- Abstract `switch` statement: case arm effects, whether a `default` arm
exists, and the `default` arm's effect (used only when `hasDefault = true`). -/
structure SwitchStmt where
  caseArms : List ArmEffect
  hasDefault : Bool
  defaultArm : ArmEffect
  deriving DecidableEq, Repr

/-- All CFG-reachable arm effects of `sw` under route G's unpruned dispatch
(`CompileFrame::FinishSwitch`: every case entry, plus `default` if present or
continuation `noop` if no `default` exists). -/
def SwitchStmt.reachableArms (sw : SwitchStmt) : List ArmEffect :=
  sw.caseArms ++ [if sw.hasDefault then sw.defaultArm else .noop]

/-- Unpruned switch analysis starting from `init`: joins the exit verdict of
every reachable arm. -/
def analyzeSingleSwitch (init : CustodyState) (sw : SwitchStmt) : Verdict :=
  joinAll (sw.reachableArms.map (fun arm => exitVerdict (stepArm init arm)))

/-- Unpruned sequential analysis of two separate `switch` statements (no
switch-value correlation between `sw1` and `sw2`): evaluates every pair
`(arm₁, arm₂)` in the Cartesian product of their reachable arms. -/
def analyzeTwoSwitches (init : CustodyState) (sw1 sw2 : SwitchStmt) : Verdict :=
  joinAll (sw1.reachableArms.flatMap fun a1 =>
    sw2.reachableArms.map fun a2 =>
      exitVerdict (stepArm (stepArm init a1) a2))

/-- Positive control: a single `switch` where every reachable arm is `balanced`
or `noop` starting from `empty` certifies `Safe`. -/
theorem single_balanced_switch_certifies_safe (sw : SwitchStmt)
    (h : ∀ a ∈ sw.reachableArms, a = .balanced ∨ a = .noop) :
    analyzeSingleSwitch .empty sw = .safe := by
  unfold analyzeSingleSwitch
  rw [joinAll_eq_safe_iff]
  intro v hv
  rw [List.mem_map] at hv
  rcases hv with ⟨a, ha, rfl⟩
  rcases h a ha with rfl | rfl <;> rfl

/-- C04 negative control: when a resource is live on entry to a `switch` and
any reachable arm leaves it live (e.g., `case 2: break;` or missing `default`),
unpruned dispatch never certifies `Safe` (even if the controlling value is a
constant matching a releasing case). -/
theorem constant_switch_unpruned_leak_not_safe (sw : SwitchStmt)
    (hNoop : .noop ∈ sw.reachableArms) :
    analyzeSingleSwitch .live sw ≠ .safe := by
  unfold analyzeSingleSwitch
  apply joinAll_non_safe_of_mem (v := .unsafe_)
  · exact List.mem_map.mpr ⟨.noop, hNoop, rfl⟩
  · decide

/-- Two-switch negative control (leak path): if `sw1` has an acquiring arm and
`sw2` has a non-releasing (`noop`) arm, then without switch-value correlation
the cross-case path `(acquire, noop)` leaks, so `analyzeTwoSwitches` is never
`Safe`. -/
theorem two_switches_cross_case_leak_not_safe (sw1 sw2 : SwitchStmt)
    (hAcq : .acquire ∈ sw1.reachableArms)
    (hNoop : .noop ∈ sw2.reachableArms) :
    analyzeTwoSwitches .empty sw1 sw2 ≠ .safe := by
  unfold analyzeTwoSwitches
  apply joinAll_non_safe_of_mem (v := .unsafe_)
  · rw [List.mem_flatMap]
    refine ⟨.acquire, hAcq, ?_⟩
    exact List.mem_map.mpr ⟨.noop, hNoop, rfl⟩
  · decide

/-- Two-switch negative control (null/unacquired release path): if `sw1` has a
`noop` arm and `sw2` has a strict-release arm, the cross-case path
`(noop, releaseStrict)` violates custody, so `analyzeTwoSwitches` is never
`Safe`. -/
theorem two_switches_cross_case_null_release_not_safe (sw1 sw2 : SwitchStmt)
    (hNoop : .noop ∈ sw1.reachableArms)
    (hRel : .releaseStrict ∈ sw2.reachableArms) :
    analyzeTwoSwitches .empty sw1 sw2 ≠ .safe := by
  unfold analyzeTwoSwitches
  apply joinAll_non_safe_of_mem (v := .unsafe_)
  · rw [List.mem_flatMap]
    refine ⟨.noop, hNoop, ?_⟩
    exact List.mem_map.mpr ⟨.releaseStrict, hRel, rfl⟩
  · decide

/-! ## Part 2: Multi-branch correlation vs. rule 11qc positive gate (C05 / 11qc) -/

/-- The six positive premises of gateway rule 11qc (`correlated_guard.rs` /
`legacy_correlated_guard.rs`). -/
structure Rule11qcPremises where
  /-- G1/G2: both conditions are pure conjunctions over frame-protected slots. -/
  pureConjunction : Bool
  /-- G3: every conjunct of the second test is token-for-token in the first. -/
  entails : Bool
  /-- G4: no operand of the second test is written between the two tests. -/
  operandsUnchanged : Bool
  /-- G5: both tests are outermost statements, no `goto`/`setjmp`/`volatile`/`__block`/`asm`. -/
  outermostBodyAdmits : Bool
  /-- G6a: neither test lies on a CFG cycle. -/
  acyclic : Bool
  /-- G6b: every producer of the site is reachable only through the first test's true edge. -/
  acquiredOnlyUnderFirst : Bool
  deriving DecidableEq, Repr

/-- Rule 11qc admits false-edge site pruning iff every positive premise holds. -/
def Rule11qcPremises.admits (p : Rule11qcPremises) : Bool :=
  p.pureConjunction &&
  p.entails &&
  p.operandsUnchanged &&
  p.outermostBodyAdmits &&
  p.acyclic &&
  p.acquiredOnlyUnderFirst

/-- Abstract two-branch sequence: initial custody state, true-arm effect of
first `if`, true-arm effect of second `if`, and whether rule 11qc's premises
hold for the pair. -/
structure TwoBranchSpec where
  init : CustodyState
  firstTrue : ArmEffect
  secondTrue : ArmEffect
  premises : Rule11qcPremises
  deriving DecidableEq, Repr

/-- Abstract analysis of `TwoBranchSpec`:
- Four CFG paths: `(T, T)`, `(T, F)`, `(F, T)`, `(F, F)`.
- Only when `premises.admits = true` (and `init = empty`, `firstTrue = acquire`)
  does rule 11qc drop the site on the second test's false edge `(T, F)`,
  turning `.live` into `.empty` on that edge (justified by
  `QCore.CorrelatedGuard.no_acquisition_on_the_false_edge`).
- On every declined premise, all four paths keep their unrefined states. -/
def analyzeTwoBranches (spec : TwoBranchSpec) : Verdict :=
  let sT := stepArm spec.init spec.firstTrue
  let sF := spec.init
  let sTT := stepArm sT spec.secondTrue
  let sTF_raw := sT
  let sTF :=
    if spec.premises.admits && spec.init == .empty && spec.firstTrue == .acquire then
      .empty
    else
      sTF_raw
  let sFT := stepArm sF spec.secondTrue
  let sFF := sF
  joinAll [exitVerdict sTT, exitVerdict sTF, exitVerdict sFT, exitVerdict sFF]

/-- Any missing rule 11qc premise declines refinement (`admits = false`). -/
theorem declined_correlation_refuses_refinement (p : Rule11qcPremises)
    (h : p.pureConjunction = false ∨
         p.entails = false ∨
         p.operandsUnchanged = false ∨
         p.outermostBodyAdmits = false ∨
         p.acyclic = false ∨
         p.acquiredOnlyUnderFirst = false) :
    p.admits = false := by
  unfold Rule11qcPremises.admits
  rcases h with h | h | h | h | h | h <;> simp [h]

/-- Arithmetic-flag correlation negative control:
`int k = 0; void *p = 0; if (c) { p = q_alloc(); k = 2; } if (k == 2) { q_free(p); }`
(whether `q_free` is strict or nullable). Because `entails = false` and
`operandsUnchanged = false`, rule 11qc declines and the unrefined `(T, F)` path
leaks, so `analyzeTwoBranches` is never `Safe`. -/
theorem arithmetic_flag_correlation_not_safe
    (rel : ArmEffect)
    (p : Rule11qcPremises)
    (hNoEntail : p.entails = false ∨ p.operandsUnchanged = false) :
    analyzeTwoBranches ⟨.empty, .acquire, rel, p⟩ ≠ .safe := by
  have hDecl : p.admits = false := by
    apply declined_correlation_refuses_refinement
    rcases hNoEntail with h | h
    · exact Or.inr (Or.inl h)
    · exact Or.inr (Or.inr (Or.inl h))
  unfold analyzeTwoBranches
  simp only [hDecl, Bool.false_and, Bool.false_eq_true, ↓reduceIte, stepArm, exitVerdict]
  apply joinAll_non_safe_of_mem (v := .unsafe_)
  · simp
  · decide

/-- C05 complementary-flag release negative control:
`void *p = q_alloc(); if (flag) q_free(p); if (!flag) q_free(p);`
starts with `init = live` (unconditional acquisition before both tests) and
fails rule 11qc (`entails = false`, `acquiredOnlyUnderFirst = false`), so both
`(F, F)` (leak) and `(T, T)` (double-release) keep the verdict non-`Safe`. -/
theorem complementary_flag_release_not_safe (p : Rule11qcPremises) :
    analyzeTwoBranches ⟨.live, .releaseStrict, .releaseStrict, p⟩ ≠ .safe := by
  unfold analyzeTwoBranches
  simp only [stepArm, exitVerdict]
  apply joinAll_non_safe_of_mem (v := .unsafe_)
  · simp
  · decide

/-- Positive control: a proved rule 11qc correlated guard with nullable release
(`if (flag == 1 && n > 0) { p = q_maybe_alloc(); if (!p) return -1; }
  if (flag == 1) { q_nullable_free(p); }`)
satisfies all six premises and certifies `Safe`. -/
theorem proved_rule_11qc_guard_certifies_safe :
    analyzeTwoBranches
      ⟨.empty, .acquire, .releaseNullable, ⟨true, true, true, true, true, true⟩⟩ = .safe := by
  decide

/-! ## Part 3: Combined fail-closed boundary soundness -/

/-- General boundary soundness: in the two-branch acquire-then-release pattern
(`init = empty`, `firstTrue = acquire`), `analyzeTwoBranches` can certify
`Safe` ONLY when every rule 11qc premise holds (`spec.premises.admits = true`)
AND the second branch releases without failing on null (`secondTrue = releaseNullable`). -/
theorem two_branch_acquire_safe_only_when_rule_11qc_admits
    (rel : ArmEffect) (p : Rule11qcPremises)
    (hsafe : analyzeTwoBranches ⟨.empty, .acquire, rel, p⟩ = .safe) :
    p.admits = true ∧ rel = .releaseNullable := by
  cases ha : p.admits <;> cases rel <;>
    simp [analyzeTwoBranches, ha, stepArm, exitVerdict, joinAll, Verdict.join, Verdict.rank] at hsafe
  exact ⟨rfl, rfl⟩

/-- Combined conformance boundary soundness over both switch dispatch (C04) and
multi-branch correlation (C05 / rule 11qc):
1. A single balanced switch certifies `Safe`.
2. Any constant-value switch with an unpruned leaking arm stays non-`Safe`.
3. Any two-switch cross-case acquire/release pair stays non-`Safe`.
4. Any two-branch acquire/release without full rule 11qc admission stays non-`Safe`.
5. A proved rule 11qc guard certifies `Safe`. -/
theorem switch_correlation_boundary_soundness :
    (∀ sw : SwitchStmt, (∀ a ∈ sw.reachableArms, a = .balanced ∨ a = .noop) →
      analyzeSingleSwitch .empty sw = .safe) ∧
    (∀ sw : SwitchStmt, .noop ∈ sw.reachableArms →
      analyzeSingleSwitch .live sw ≠ .safe) ∧
    (∀ sw1 sw2 : SwitchStmt, .acquire ∈ sw1.reachableArms → .noop ∈ sw2.reachableArms →
      analyzeTwoSwitches .empty sw1 sw2 ≠ .safe) ∧
    (∀ rel p, (p.entails = false ∨ p.operandsUnchanged = false) →
      analyzeTwoBranches ⟨.empty, .acquire, rel, p⟩ ≠ .safe) ∧
    (analyzeTwoBranches
      ⟨.empty, .acquire, .releaseNullable, ⟨true, true, true, true, true, true⟩⟩ = .safe) :=
  ⟨single_balanced_switch_certifies_safe,
   constant_switch_unpruned_leak_not_safe,
   two_switches_cross_case_leak_not_safe,
   arithmetic_flag_correlation_not_safe,
   proved_rule_11qc_guard_certifies_safe⟩

/-! ## Concrete conformance vectors (matching `switch_correlation_boundary.rs`) -/

/-- Concrete boundary scenarios corresponding directly to the Rust integration
suite `crates/qcore-c-gateway/tests/switch_correlation_boundary.rs`. -/
def concreteBoundaryVectors : List (String × Verdict × Bool) :=
  [ -- Positive: single switch where every case balances its own acquire/release
    ("single_balanced_switch",
      analyzeSingleSwitch .empty ⟨[.balanced, .balanced], true, .noop⟩, true),
    -- Negative (C04): constant switch value k = 1, case 1 frees, case 2 breaks
    ("c04_constant_switch_unpruned",
      analyzeSingleSwitch .live ⟨[.releaseStrict, .noop], false, .noop⟩, false),
    -- Negative: two separate switch(tag) statements (strict release)
    ("two_switches_strict_release",
      analyzeTwoSwitches .empty
        ⟨[.acquire, .noop], false, .noop⟩
        ⟨[.releaseStrict, .noop], false, .noop⟩, false),
    -- Negative: two separate switch(tag) statements (nullable release, still leaks)
    ("two_switches_nullable_release",
      analyzeTwoSwitches .empty
        ⟨[.acquire, .noop], true, .noop⟩
        ⟨[.releaseNullable, .noop], true, .noop⟩, false),
    -- Negative (C05): arithmetic-flag correlation k = 0; if (c) { p = alloc(); k = 2; } if (k == 2) free(p);
    ("c05_arithmetic_flag_strict",
      analyzeTwoBranches ⟨.empty, .acquire, .releaseStrict, ⟨true, false, false, true, true, true⟩⟩,
      false),
    ("c05_arithmetic_flag_nullable",
      analyzeTwoBranches ⟨.empty, .acquire, .releaseNullable, ⟨true, false, false, true, true, true⟩⟩,
      false),
    -- Negative (C05): complementary-flag release if (flag) free(p); if (!flag) free(p);
    ("c05_complementary_flag_release",
      analyzeTwoBranches ⟨.live, .releaseStrict, .releaseStrict, ⟨true, false, true, true, true, false⟩⟩,
      false),
    -- Negative (11qc): disjunction does not entail
    ("11qc_disjunction_declined",
      analyzeTwoBranches ⟨.empty, .acquire, .releaseNullable, ⟨false, false, true, true, true, true⟩⟩,
      false),
    -- Positive (11qc): proved correlated guard with nullable release
    ("11qc_proved_correlated_guard",
      analyzeTwoBranches ⟨.empty, .acquire, .releaseNullable, ⟨true, true, true, true, true, true⟩⟩,
      true)
  ]

theorem concrete_boundary_vectors_hold :
    concreteBoundaryVectors.all (fun (_, v, expectSafe) => (v == .safe) == expectSafe) = true := by
  decide

end QCore.SwitchCorrelationBoundary
