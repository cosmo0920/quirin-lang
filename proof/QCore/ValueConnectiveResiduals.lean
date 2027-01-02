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

import QCore.ValueConnectives

/-!
# Value connective residuals conformance boundary (card CG06-VALUE-CONNECTIVE-RESIDUALS)

Formalizes the fail-closed conformance boundary for value connectives
(`&&`, `||`, `C ? A : B`, and GNU omitted-middle `X ?: B`) across:

* `crates/qcore-c-gateway/src/value_connective.rs` (`TRANSPARENT`, `MAX_LEAVES`,
  `admit`, `admit_composed`, `regions`, `Refusal`),
* `crates/qcore-c-gateway/src/connective_footprints.rs` (`compose`, `Composed`), and
* `crates/qcore-c-gateway/src/legacy_value_connective.rs` (`connective`,
  `connective_lowering`, `branch`, `decision`, `leaf`, `edge`, `Decline`).

Every residual refused by rule 10z / rule 11m — an uncontracted or unmodeled
arm, a refused deciding operand (such as an assignment inside `&&`/`||` or an
uncontracted call in `?:`), an impure GNU omitted-middle operand `X ?: B`, a
non-transparent enclosing position (nested `=`, `,`, `StmtExpr`, indirect
callee), an exceeded leaf budget (`> 8`), or an uncomposed sibling effect —
stays fail-closed (`Unknown`, never `Safe`). Furthermore, an admitted value
conditional whose arms produce a partial release or leak (such as
`void *p = c ? q_alloc() : 0;` without release, or `void *q = c ? p : 0; q_free(q);`)
never certifies `Safe`, and releasing through a merged binding of two owned
identities is refused. Clean scalar value connectives (`int x = c ? 1 : 2;`,
`int ok = (a > 0) && (b > 0);`) discharge both edges and certify `Safe`.

Every theorem is audited in `proof/AuditValueConnectiveResiduals.lean` with
`#print axioms` (zero `sorry`, zero project axioms).
-/

namespace QCore.ValueConnectiveResiduals

open QCore.ValueConnectives (admit admitComposed positionAdmits transparent join release)

/-! ## Verdict lattice -/

/-- Gateway verdict for a value-connective conformance obligation. -/
inductive ResidualVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Sticky fail-closed verdict join (`safe < unknown < unsafe_`). -/
def joinVerdict : ResidualVerdict → ResidualVerdict → ResidualVerdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Function-level verdict over a list of value-connective sites. -/
def functionVerdict (outcomes : List ResidualVerdict) : ResidualVerdict :=
  outcomes.foldl joinVerdict .safe

theorem joinVerdict_safe_iff (a b : ResidualVerdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict]

theorem joinVerdict_comm (a b : ResidualVerdict) :
    joinVerdict a b = joinVerdict b a := by
  cases a <;> cases b <;> rfl

theorem joinVerdict_non_safe_left (a b : ResidualVerdict) (ha : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro h
  exact ha ((joinVerdict_safe_iff a b).mp h).1

theorem joinVerdict_non_safe_right (a b : ResidualVerdict) (hb : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro h
  exact hb ((joinVerdict_safe_iff a b).mp h).2

private theorem foldl_joinVerdict_non_safe (acc : ResidualVerdict) (xs : List ResidualVerdict)
    (hacc : acc ≠ .safe) :
    xs.foldl joinVerdict acc ≠ .safe := by
  induction xs generalizing acc with
  | nil => exact hacc
  | cons x rest ih =>
    exact ih (joinVerdict acc x) (joinVerdict_non_safe_left acc x hacc)

/-- If any site in a function yields a non-`Safe` verdict, the function verdict
is never `Safe`. -/
theorem functionVerdict_non_safe_if_any_non_safe (xs : List ResidualVerdict)
    (v : ResidualVerdict) (hmem : v ∈ xs) (hv : v ≠ .safe) :
    functionVerdict xs ≠ .safe := by
  unfold functionVerdict
  suffices h : ∀ (l : List ResidualVerdict) (acc : ResidualVerdict),
      v ∈ l → l.foldl joinVerdict acc ≠ .safe from h xs .safe hmem
  intro l
  induction l with
  | nil => intro _ h; cases h
  | cons x rest ih =>
    intro acc h
    simp only [List.mem_cons] at h
    rcases h with rfl | hrest
    · exact foldl_joinVerdict_non_safe (joinVerdict acc v) rest
        (joinVerdict_non_safe_right acc v hv)
    · exact ih (joinVerdict acc x) hrest

/-! ## Lowering model matching `value_connective.rs` and `legacy_value_connective.rs` -/

/-- Maximum number of leaves (`MAX_LEAVES = 8` in `value_connective.rs`). -/
def maxLeaves : Nat := 8

/-- Hook position where rule 10z / 10za is consulted (`Site` in `legacy_value_connective.rs`). -/
inductive Site where
  | statement
  | returnPos
  | switchPos
  deriving DecidableEq, Repr

/-- Value connective form (`Shape` in `value_connective.rs`). -/
inductive RegionKind where
  | booleanAnd
  | booleanOr
  | select
  | omittedMiddle
  deriving DecidableEq, Repr

/-- Outcome of `Parser::decision` on the region's deciding operand. -/
inductive ConditionOutcome where
  | decided
  | refusedCondition
  deriving DecidableEq, Repr

/-- Outcome of lowering and analyzing one edge (`Parser::leaf` / `Parser::edge`). -/
inductive ArmOutcome where
  | admittedSafe
  | admittedUnsafe
  | refusedLeaf
  deriving DecidableEq, Repr

def armVerdict : ArmOutcome → ResidualVerdict
  | .admittedSafe => .safe
  | .admittedUnsafe => .unsafe_
  | .refusedLeaf => .unknown

/-- Abstract description of a value-connective site consulted by route G. -/
structure ValueConnectiveSite where
  site : Site
  kind : RegionKind
  /-- Enclosing AST position checked against `TRANSPARENT`. -/
  positionNode : String
  /-- Whether all siblings are effect-free (`effect_free`). -/
  siblingsEffectFree : Bool
  /-- Whether the deciding operand is effect-free (`effect_free`). -/
  decisionEffectFree : Bool
  /-- Whether all siblings are inert (`inert`). -/
  siblingsInert : Bool
  /-- For `X ?: B`, `some (effect_free X)`; `none` for other forms. -/
  omittedMiddleReadsOnly : Option Bool
  /-- Rule 11m composition outcome (`connective_footprints::compose`), when asked. -/
  footprintCompose : Option Bool
  /-- Total leaf count (`Region::leaves` product). -/
  leafCount : Nat
  /-- Whether `Parser::decision` decided the deciding operand. -/
  conditionOutcome : ConditionOutcome
  /-- Lowering and custody outcome on the non-zero edge. -/
  yesArm : ArmOutcome
  /-- Lowering and custody outcome on the zero edge. -/
  noArm : ArmOutcome
  deriving DecidableEq, Repr

/-- Whether `value_connective::regions` admits the site's structural and order
premises (`TRANSPARENT`, `MAX_LEAVES`, and `admit_composed`). -/
def regionsAdmit (s : ValueConnectiveSite) : Bool :=
  positionAdmits s.positionNode &&
    decide (0 < s.leafCount ∧ s.leafCount ≤ maxLeaves) &&
    admitComposed s.siblingsEffectFree s.decisionEffectFree s.siblingsInert
      s.omittedMiddleReadsOnly s.footprintCompose

/-- Full route-G verdict for a value-connective site. Any refusal in region
reading, condition lowering, or either edge leaf declines to fail-closed
`unknown`; an admitted site joins the two edges' custody verdicts. -/
def loweringDecision (s : ValueConnectiveSite) : ResidualVerdict :=
  if !regionsAdmit s then
    .unknown
  else
    match s.conditionOutcome with
    | .refusedCondition => .unknown
    | .decided =>
      match s.yesArm, s.noArm with
      | .refusedLeaf, _ => .unknown
      | _, .refusedLeaf => .unknown
      | y, n => joinVerdict (armVerdict y) (armVerdict n)

/-! ## Soundness and fail-closed boundary theorems -/

/-- Exact characterization: a value-connective site certifies `Safe` if and only
if its regions are admitted, its deciding operand is decided, and both edges
certify `Safe`. -/
theorem loweringDecision_safe_iff (s : ValueConnectiveSite) :
    loweringDecision s = .safe ↔
      regionsAdmit s = true ∧
        s.conditionOutcome = .decided ∧
        s.yesArm = .admittedSafe ∧
        s.noArm = .admittedSafe := by
  unfold loweringDecision
  cases hreg : regionsAdmit s
  · simp
  · cases hcond : s.conditionOutcome
    · cases hy : s.yesArm <;> cases hn : s.noArm <;> simp [armVerdict, joinVerdict]
    · simp

/-- **Uncontracted or unmodeled arm refused**: if either arm declines in `leaf`
(e.g. an uncontracted call `opaque()` in a `?:` arm or `a ?: opaque()`), the
site is fail-closed `Unknown`, never `Safe`. -/
theorem uncontracted_arm_refused (s : ValueConnectiveSite)
    (h : s.yesArm = .refusedLeaf ∨ s.noArm = .refusedLeaf) :
    loweringDecision s = .unknown ∧ loweringDecision s ≠ .safe := by
  have hunk : loweringDecision s = .unknown := by
    unfold loweringDecision
    cases hreg : regionsAdmit s
    · rfl
    · cases hcond : s.conditionOutcome
      · rcases h with hy | hn
        · simp [hy]
        · cases s.yesArm <;> simp [hn]
      · rfl
  exact ⟨hunk, by rw [hunk]; decide⟩

/-- **Refused deciding operand**: an assignment inside `&&`/`||` or an
uncontracted call in a `?:` condition causes `Parser::decision` to decline,
leaving the site fail-closed `Unknown`, never `Safe`. -/
theorem refused_condition_is_unknown (s : ValueConnectiveSite)
    (h : s.conditionOutcome = .refusedCondition) :
    loweringDecision s = .unknown ∧ loweringDecision s ≠ .safe := by
  have hunk : loweringDecision s = .unknown := by
    unfold loweringDecision
    cases regionsAdmit s <;> simp [h]
  exact ⟨hunk, by rw [hunk]; decide⟩

/-- **Impure GNU omitted-middle operand**: `X ?: B` with `X` not reads-only
(increment, assignment, call, volatile) is always refused fail-closed `Unknown`,
even if `footprintCompose = some true`. -/
theorem omitted_middle_impure_always_unknown (s : ValueConnectiveSite)
    (h : s.omittedMiddleReadsOnly = some false) :
    loweringDecision s = .unknown ∧ loweringDecision s ≠ .safe := by
  have hreg : regionsAdmit s = false := by
    simp [regionsAdmit, h, ValueConnectives.composition_never_rereads]
  have hunk : loweringDecision s = .unknown := by
    simp [loweringDecision, hreg]
  exact ⟨hunk, by rw [hunk]; decide⟩

/-- **Non-transparent position refused**: a value connective under a nested
`=`, `,`, `StmtExpr`, `InitListExpr`, `_Generic`, or indirect callee is refused
fail-closed `Unknown`. -/
theorem non_transparent_position_refused (s : ValueConnectiveSite)
    (h : s.positionNode ∉ transparent) :
    loweringDecision s = .unknown ∧ loweringDecision s ≠ .safe := by
  have hpos : positionAdmits s.positionNode = false :=
    ValueConnectives.unlisted_position_refused s.positionNode h
  have hreg : regionsAdmit s = false := by
    simp [regionsAdmit, hpos]
  have hunk : loweringDecision s = .unknown := by
    simp [loweringDecision, hreg]
  exact ⟨hunk, by rw [hunk]; decide⟩

/-- **Leaf budget exceeded**: a full expression exceeding `MAX_LEAVES` (8)
refuses fail-closed `Unknown`. -/
theorem leaf_budget_exceeded_refused (s : ValueConnectiveSite)
    (h : maxLeaves < s.leafCount) :
    loweringDecision s = .unknown ∧ loweringDecision s ≠ .safe := by
  have hle : ¬ (0 < s.leafCount ∧ s.leafCount ≤ maxLeaves) := by
    intro ⟨_, h2⟩
    exact Nat.not_le.mpr h h2
  have hreg : regionsAdmit s = false := by
    simp [regionsAdmit, hle]
  have hunk : loweringDecision s = .unknown := by
    simp [loweringDecision, hreg]
  exact ⟨hunk, by rw [hunk]; decide⟩

/-- **Uncomposed sibling effect**: a sibling carrying an effect (non-call
effect, uncontracted call, or conflicting footprint) refuses fail-closed
`Unknown` when rule 11m's composition does not admit it. -/
theorem sibling_effect_without_composition_refused (s : ValueConnectiveSite)
    (hs : s.siblingsEffectFree = false)
    (hc : s.footprintCompose ≠ some true) :
    loweringDecision s = .unknown ∧ loweringDecision s ≠ .safe := by
  have hadm : admitComposed false s.decisionEffectFree s.siblingsInert
      s.omittedMiddleReadsOnly s.footprintCompose = false := by
    unfold admitComposed
    rw [ValueConnectives.sibling_effect_refused]
    cases hcomp : s.footprintCompose with
    | none => simp
    | some b =>
      cases b with
      | false => simp
      | true => exact absurd hcomp hc
  have hreg : regionsAdmit s = false := by
    simp [regionsAdmit, hs, hadm]
  have hunk : loweringDecision s = .unknown := by
    simp [loweringDecision, hreg]
  exact ⟨hunk, by rw [hunk]; decide⟩

/-- **Partial release or one-arm tracked allocation leak**: if either edge of
a value conditional violates custody (e.g. `void *p = c ? q_alloc() : 0;`
without release, or `void *q = c ? p : 0; q_free(q);`), the site never
certifies `Safe`. -/
theorem partial_release_or_one_arm_leak_never_safe (s : ValueConnectiveSite)
    (h : s.yesArm = .admittedUnsafe ∨ s.noArm = .admittedUnsafe) :
    loweringDecision s ≠ .safe := by
  intro hsafe
  have ⟨_, _, hy, hn⟩ := (loweringDecision_safe_iff s).mp hsafe
  rcases h with h | h
  · rw [hy] at h; cases h
  · rw [hn] at h; cases h

/-- **Merged owned identities refuse release**: releasing through a binding
that merges two distinct owned identities from the arms of `c ? a : b` never
resolves to either identity (`ValueConnectives.release_merged_refuses`). -/
theorem merged_identities_release_refused (a b : Nat) :
    release (join [a] [b]) = none :=
  ValueConnectives.release_merged_refuses a b

/-! ## Positive controls -/

/-- Positive control: pure scalar value conditional `int x = c ? 1 : 2;` in
declaration initializer position certifies `Safe`. -/
def pureScalarConditionalSite : ValueConnectiveSite :=
  { site := .statement
    kind := .select
    positionNode := "root declaration"
    siblingsEffectFree := true
    decisionEffectFree := true
    siblingsInert := true
    omittedMiddleReadsOnly := none
    footprintCompose := none
    leafCount := 2
    conditionOutcome := .decided
    yesArm := .admittedSafe
    noArm := .admittedSafe }

theorem pure_scalar_conditional_safe :
    loweringDecision pureScalarConditionalSite = .safe := by
  decide

/-- Positive control: pure scalar conjunction `int ok = (a > 0) && (b > 0);`
in declaration initializer position certifies `Safe`. -/
def pureScalarConjunctionSite : ValueConnectiveSite :=
  { site := .statement
    kind := .booleanAnd
    positionNode := "root declaration"
    siblingsEffectFree := true
    decisionEffectFree := true
    siblingsInert := true
    omittedMiddleReadsOnly := none
    footprintCompose := none
    leafCount := 2
    conditionOutcome := .decided
    yesArm := .admittedSafe
    noArm := .admittedSafe }

theorem pure_scalar_conjunction_safe :
    loweringDecision pureScalarConjunctionSite = .safe := by
  decide

end QCore.ValueConnectiveResiduals
