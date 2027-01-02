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

import QCore.RelationalPost

/-!
# Exit-specific blocked helpers fail-closed boundary (card CG23-EXIT-SPECIFIC-BLOCKED-HELPERS)

Formalizes the fail-closed conformance boundary for local integer helpers
returning literal status codes (`return 0;` / `return -1;`) under the
exit-specific summary route (`crates/qcore-c-gateway/src/legacy_relational_summary.rs`,
`crates/qcore-c-gateway/src/legacy_summary.rs`,
`crates/qcore-c-gateway/src/legacy_relational_post.rs`).

## Boundary

1. **All-or-nothing per-value validation**: `infer_exit_specific` replaces
   every non-target `return` with `for (;;);` and runs ordinary summary
   inference and validation (`infer_exit_class_premised`) on every distinct
   returned literal `v`. If *any* per-value restricted body fails verification
   (e.g., due to an uncontracted call `opaque_step(p)` or an unmodeled
   indirect write `*(int *)((char *)p + 4) = 1;`), `infer_exit_specific`
   short-circuits and publishes `none` (no `RelationalContract` is inserted
   into `derivation.environment`).
2. **Helper and caller stay `Unknown` (never `Safe`)**: a blocked helper's own
   body verdict is `Unknown`, and because no exit-specific summary is
   published for it, `relational_condition_plan` declines any caller test
   (`if (blocked_helper(p) == 0) { ... } else { q_free(p); }`, `!= 0`, or
   stored-return `int rc = blocked_helper(p); if (rc == 0) ...`), leaving the
   caller `Unknown` (never `Safe`).
3. **Positive control**: a clean `int` helper whose every literal-return exit
   verifies with distinct dispositions (e.g., `0` -> released, `-1` ->
   borrowed) publishes its exit-specific summary, whose edge selection aligns
   with `QCore.RelationalPost.the_edge_disposition_is_the_returned_class` and
   certifies a discharging caller `Safe`.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain trust
boundary 28 premises.
-/

namespace QCore.ExitSpecificBlockedHelpers

open QCore.RelationalPost

/-- Abstract verdict (`Safe` only when admitted with all obligations
discharged; `Unsafe` on an undischarged violation; `Unknown` on any
refusal or unmodeled construct). -/
inductive Verdict where
  | safe
  | unsafe_
  | unknown
  deriving DecidableEq, Repr

def Verdict.isSafe : Verdict → Bool
  | .safe => true
  | .unsafe_ => false
  | .unknown => false

/-- Reason a helper's per-value body fails verification and blocks exit-specific
summary publication. -/
inductive BodyBlockReason where
  /-- Uncontracted callee inside the helper body (e.g. `opaque_step(p)`). -/
  | uncontractedCall
  /-- Unmodeled indirect memory write (e.g. `*(int *)((char *)p + 4) = 1;`). -/
  | unmodeledIndirectWrite
  /-- Any other unmodeled construct or diagnostic in the helper body. -/
  | otherUnmodeled
  deriving DecidableEq, Repr

/-- Outcome of running ordinary inference and validation (`infer_exit_class`)
on the per-value restricted body for one literal return value. -/
inductive ClassCheckResult (D : Type) where
  | verified (disp : D)
  | blocked (reason : BodyBlockReason)
  | unsafeBody
  deriving DecidableEq, Repr

/-- Extract all verified `(literal, disposition)` pairs if and only if *every*
exit class verified cleanly; fail closed (`none`) as soon as any exit class is
blocked or unsafe. Mirrors the `?` in `infer_exit_specific`'s loop over
`values`. -/
def collectVerified {D : Type} :
    List (Int × ClassCheckResult D) → Option (List (Int × D))
  | [] => some []
  | (v, .verified d) :: rest =>
      match collectVerified rest with
      | some tail => some ((v, d) :: tail)
      | none => none
  | (_, .blocked _) :: _ => none
  | (_, .unsafeBody) :: _ => none

/-- Exit-specific relational summary inference (`infer_exit_specific` followed
by the `summary.join().is_none()` gate in `legacy_summary.rs`). -/
def inferExitSpecific {D : Type} [DecidableEq D]
    (intResult : Bool)
    (allLiteralReturns : Bool)
    (exits : List (Int × ClassCheckResult D)) :
    Option (List (Rel × D)) :=
  if !intResult || !allLiteralReturns || exits.length < 2 then
    none
  else
    match collectVerified exits with
    | none => none
    | some pairs =>
        let classes := classesOf pairs
        match join classes with
        | none => some classes
        | some _ => none

/-- Verdict of analyzing the helper's own body: any blocked exit class keeps
the helper's own verdict `Unknown` (never `Safe`). -/
def helperBodyVerdict {D : Type} (exits : List (Int × ClassCheckResult D)) : Verdict :=
  if exits.any (fun e => match e.2 with | .blocked _ => true | _ => false) then
    .unknown
  else if exits.any (fun e => match e.2 with | .unsafeBody => true | _ => false) then
    .unsafe_
  else
    .safe

/-- Caller verdict when testing `if (helper(p) OP k) { ... } else { ... }`
against the published relational summary (if any). When `published = none`,
`relational_condition_plan` declines the call and the uncontracted-call
fallback leaves the caller `Unknown`. -/
def callerVerdict {D : Type} [DecidableEq D]
    (published : Option (List (Rel × D)))
    (testRel : Rel)
    (callerDischarges : D → D → Bool) : Verdict :=
  match published with
  | none => .unknown
  | some classes =>
      match select classes testRel, select classes ⟨testRel.op.neg, testRel.k⟩ with
      | some dTrue, some dFalse =>
          if callerDischarges dTrue dFalse then .safe else .unsafe_
      | _, _ => .unknown

/-! ## Fail-closed lemmas on `collectVerified` and `inferExitSpecific` -/

theorem collectVerified_none_of_blocked {D : Type}
    (exits : List (Int × ClassCheckResult D)) (v : Int) (r : BodyBlockReason)
    (hMem : (v, .blocked r) ∈ exits) :
    collectVerified exits = none := by
  induction exits with
  | nil => cases hMem
  | cons head tail ih =>
      rcases List.mem_cons.mp hMem with rfl | hTail
      · rfl
      · rcases head with ⟨v', res⟩
        cases res with
        | verified d =>
            simp only [collectVerified, ih hTail]
        | blocked r' => rfl
        | unsafeBody => rfl

theorem collectVerified_none_of_unsafe {D : Type}
    (exits : List (Int × ClassCheckResult D)) (v : Int)
    (hMem : (v, .unsafeBody) ∈ exits) :
    collectVerified exits = none := by
  induction exits with
  | nil => cases hMem
  | cons head tail ih =>
      rcases List.mem_cons.mp hMem with rfl | hTail
      · rfl
      · rcases head with ⟨v', res⟩
        cases res with
        | verified d =>
            simp only [collectVerified, ih hTail]
        | blocked r' => rfl
        | unsafeBody => rfl

theorem collectVerified_some_mem {D : Type}
    (exits : List (Int × ClassCheckResult D)) (pairs : List (Int × D))
    (h : collectVerified exits = some pairs) :
    ∀ v res, (v, res) ∈ exits → ∃ d, res = .verified d ∧ (v, d) ∈ pairs := by
  induction exits generalizing pairs with
  | nil =>
      intro v res hMem
      cases hMem
  | cons head tail ih =>
      rcases head with ⟨v0, res0⟩
      cases res0 with
      | blocked r => simp [collectVerified] at h
      | unsafeBody => simp [collectVerified] at h
      | verified d0 =>
          simp only [collectVerified] at h
          cases hc : collectVerified tail with
          | none => simp [hc] at h
          | some tailPairs =>
              simp only [hc, Option.some.injEq] at h
              subst h
              intro v res hMem
              rcases List.mem_cons.mp hMem with hEq | hTail
              · injection hEq with hv hres
                subst hv; subst hres
                exact ⟨d0, rfl, List.mem_cons_self⟩
              · obtain ⟨d, hres, hIn⟩ := ih tailPairs hc v res hTail
                exact ⟨d, hres, List.mem_cons_of_mem _ hIn⟩

/-- Any blocked exit class prevents exit-specific summary publication. -/
theorem blocked_exit_prevents_summary {D : Type} [DecidableEq D]
    (intResult allLit : Bool) (exits : List (Int × ClassCheckResult D))
    (v : Int) (r : BodyBlockReason) (hMem : (v, .blocked r) ∈ exits) :
    inferExitSpecific intResult allLit exits = none := by
  unfold inferExitSpecific
  split
  · rfl
  · rw [collectVerified_none_of_blocked exits v r hMem]

/-- Any unsafe exit class prevents exit-specific summary publication. -/
theorem unsafe_exit_prevents_summary {D : Type} [DecidableEq D]
    (intResult allLit : Bool) (exits : List (Int × ClassCheckResult D))
    (v : Int) (hMem : (v, .unsafeBody) ∈ exits) :
    inferExitSpecific intResult allLit exits = none := by
  unfold inferExitSpecific
  split
  · rfl
  · rw [collectVerified_none_of_unsafe exits v hMem]

/-- Non-`int` helpers receive no exit-specific summary. -/
theorem non_int_result_prevents_summary {D : Type} [DecidableEq D]
    (allLit : Bool) (exits : List (Int × ClassCheckResult D)) :
    inferExitSpecific false allLit exits = none := by
  simp [inferExitSpecific]

/-- Helpers with any non-literal return receive no exit-specific summary. -/
theorem non_literal_return_prevents_summary {D : Type} [DecidableEq D]
    (intResult : Bool) (exits : List (Int × ClassCheckResult D)) :
    inferExitSpecific intResult false exits = none := by
  simp [inferExitSpecific]

/-- Helpers with fewer than two distinct literal exits receive no
exit-specific summary. -/
theorem single_exit_prevents_summary {D : Type} [DecidableEq D]
    (intResult allLit : Bool) (exits : List (Int × ClassCheckResult D))
    (hLen : exits.length < 2) :
    inferExitSpecific intResult allLit exits = none := by
  simp [inferExitSpecific, hLen]

/-- When all verified classes agree (`join` is `some _`), no exit-specific
summary is published (the ordinary route owns uniform dispositions). -/
theorem agreeing_classes_prevent_exit_specific_summary {D : Type} [DecidableEq D]
    (intResult allLit : Bool) (exits : List (Int × ClassCheckResult D))
    (pairs : List (Int × D)) (dv : D)
    (hCol : collectVerified exits = some pairs)
    (hJoin : join (classesOf pairs) = some dv) :
    inferExitSpecific intResult allLit exits = none := by
  unfold inferExitSpecific
  split
  · rfl
  · simp [hCol, hJoin]

/-- A blocked helper's own body verdict is `Unknown` (never `Safe`). -/
theorem blocked_helper_body_is_unknown {D : Type}
    (exits : List (Int × ClassCheckResult D)) (v : Int) (r : BodyBlockReason)
    (hMem : (v, .blocked r) ∈ exits) :
    helperBodyVerdict exits = .unknown ∧ (helperBodyVerdict exits).isSafe = false := by
  have hAny : exits.any (fun e => match e.2 with | .blocked _ => true | _ => false) = true := by
    rw [List.any_eq_true]
    exact ⟨(v, .blocked r), hMem, rfl⟩
  simp [helperBodyVerdict, hAny, Verdict.isSafe]

/-- Without a published summary, the caller testing the helper's return code
stays `Unknown` (never `Safe`). -/
theorem no_summary_caller_stays_unknown {D : Type} [DecidableEq D]
    (testRel : Rel) (callerDischarges : D → D → Bool) :
    callerVerdict (none : Option (List (Rel × D))) testRel callerDischarges = .unknown ∧
      (callerVerdict (none : Option (List (Rel × D))) testRel callerDischarges).isSafe = false := by
  simp [callerVerdict, Verdict.isSafe]

/-- End-to-end fail-closed boundary: if *any* exit of a helper is blocked,
the helper's body is `Unknown`, no exit-specific summary is published, and
any caller testing its return code stays `Unknown` (never `Safe`). -/
theorem blocked_helper_never_certifies_caller_safe {D : Type} [DecidableEq D]
    (intResult allLit : Bool) (exits : List (Int × ClassCheckResult D))
    (v : Int) (r : BodyBlockReason) (hMem : (v, .blocked r) ∈ exits)
    (testRel : Rel) (callerDischarges : D → D → Bool) :
    helperBodyVerdict exits = .unknown ∧
      inferExitSpecific intResult allLit exits = none ∧
      callerVerdict (inferExitSpecific intResult allLit exits) testRel callerDischarges = .unknown ∧
      (callerVerdict (inferExitSpecific intResult allLit exits) testRel callerDischarges).isSafe = false := by
  have hBody := (blocked_helper_body_is_unknown exits v r hMem).1
  have hSum := blocked_exit_prevents_summary intResult allLit exits v r hMem
  refine ⟨hBody, hSum, ?_, ?_⟩
  · simp [hSum, callerVerdict]
  · simp [hSum, callerVerdict, Verdict.isSafe]

/-! ## Concrete custody dispositions for negative and positive controls -/

/-- Abstract custody disposition of a single pointer parameter `p`. -/
inductive CustodyDisp where
  | released
  | borrowed
  deriving DecidableEq, Repr

/-- Caller discharge predicate for `if (helper(p) == 0) { } else { q_free(p); }`:
the true edge expects `released` and the false edge expects `borrowed` (which
the caller then releases with `q_free(p)`). -/
def callerReleasesOnFalse : CustodyDisp → CustodyDisp → Bool
  | .released, .borrowed => true
  | _, _ => false

/-- Caller discharge predicate for `if (helper(p) != 0) { q_free(p); }`:
the true edge expects `borrowed` (released by `q_free(p)`) and the false edge
expects `released`. -/
def callerReleasesOnTrue : CustodyDisp → CustodyDisp → Bool
  | .borrowed, .released => true
  | _, _ => false

/-- Negative control: helper returning `0` / `-1` with an uncontracted call
(`opaque_step(p)`) inside its body yields `Unknown` for the helper, publishes
no summary, and keeps the caller `Unknown` (never `Safe`). -/
theorem blocked_helper_uncontracted_call_caller_unknown (testRel : Rel) :
    let exits : List (Int × ClassCheckResult CustodyDisp) :=
      [(0, .blocked .uncontractedCall), (-1, .verified .borrowed)]
    helperBodyVerdict exits = .unknown ∧
      inferExitSpecific true true exits = none ∧
      callerVerdict (inferExitSpecific true true exits) testRel callerReleasesOnFalse = .unknown ∧
      (callerVerdict (inferExitSpecific true true exits) testRel callerReleasesOnFalse).isSafe = false :=
  blocked_helper_never_certifies_caller_safe true true
    [(0, .blocked .uncontractedCall), (-1, .verified .borrowed)]
    0 .uncontractedCall List.mem_cons_self testRel callerReleasesOnFalse

/-- Negative control: helper returning `0` / `-1` with an unmodeled indirect
write (`*(int *)((char *)p + 4) = 1;`) on the `-1` branch yields `Unknown` for
the helper, publishes no summary, and keeps the caller `Unknown` (never `Safe`). -/
theorem blocked_helper_indirect_write_caller_unknown (testRel : Rel) :
    let exits : List (Int × ClassCheckResult CustodyDisp) :=
      [(0, .verified .released), (-1, .blocked .unmodeledIndirectWrite)]
    helperBodyVerdict exits = .unknown ∧
      inferExitSpecific true true exits = none ∧
      callerVerdict (inferExitSpecific true true exits) testRel callerReleasesOnFalse = .unknown ∧
      (callerVerdict (inferExitSpecific true true exits) testRel callerReleasesOnFalse).isSafe = false :=
  blocked_helper_never_certifies_caller_safe true true
    [(0, .verified .released), (-1, .blocked .unmodeledIndirectWrite)]
    (-1) .unmodeledIndirectWrite (List.mem_cons_of_mem _ List.mem_cons_self)
    testRel callerReleasesOnFalse

/-- Positive control: a clean `int` helper returning `0` on release and `-1`
on borrow publishes its exit-specific summary and certifies the `== 0` caller
`Safe`. -/
theorem clean_helper_publishes_summary_and_certifies_caller_safe :
    let exits : List (Int × ClassCheckResult CustodyDisp) :=
      [(0, .verified .released), (-1, .verified .borrowed)]
    inferExitSpecific true true exits =
        some [(⟨.eq, 0⟩, .released), (⟨.eq, -1⟩, .borrowed)] ∧
      callerVerdict (inferExitSpecific true true exits) ⟨.eq, 0⟩ callerReleasesOnFalse = .safe := by
  decide

/-- Positive control: the same clean helper certifies `!= 0` and `< 0` callers
`Safe`. -/
theorem clean_helper_ne_and_lt_zero_certify_safe :
    let exits : List (Int × ClassCheckResult CustodyDisp) :=
      [(0, .verified .released), (-1, .verified .borrowed)]
    callerVerdict (inferExitSpecific true true exits) ⟨.ne, 0⟩ callerReleasesOnTrue = .safe ∧
      callerVerdict (inferExitSpecific true true exits) ⟨.lt, 0⟩ callerReleasesOnTrue = .safe := by
  decide

/-! ## Soundness converse and alignment with `QCore.RelationalPost` -/

/-- Whenever `inferExitSpecific` publishes a summary `some classes`, the helper
returned `int`, every return was a literal, there were at least two distinct
exits, *every* exit verified cleanly (no blocked or unsafe exit), and the
classes disagree (`join classes = none`). -/
theorem published_summary_implies_all_exits_verified {D : Type} [DecidableEq D]
    (intResult allLit : Bool) (exits : List (Int × ClassCheckResult D))
    (classes : List (Rel × D))
    (hPub : inferExitSpecific intResult allLit exits = some classes) :
    intResult = true ∧
      allLit = true ∧
      exits.length ≥ 2 ∧
      (∀ v res, (v, res) ∈ exits → ∃ d, res = .verified d) ∧
      join classes = none := by
  unfold inferExitSpecific at hPub
  split at hPub
  · cases hPub
  · rename_i hGuard
    cases hCol : collectVerified exits with
    | none => simp [hCol] at hPub
    | some pairs =>
        simp only [hCol] at hPub
        cases hJoin : join (classesOf pairs) with
        | some dv => simp [hJoin] at hPub
        | none =>
            simp only [hJoin, Option.some.injEq] at hPub
            subst hPub
            simp only [Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq, not_or] at hGuard
            obtain ⟨⟨hInt, hLit⟩, hLen⟩ := hGuard
            have hIntT : intResult = true := by cases intResult <;> simp_all
            have hLitT : allLit = true := by cases allLit <;> simp_all
            have hLenGe : exits.length ≥ 2 := Nat.le_of_not_lt hLen
            refine ⟨hIntT, hLitT, hLenGe, ?_, hJoin⟩
            intro v res hMem
            obtain ⟨d, hres, _⟩ := collectVerified_some_mem exits pairs hCol v res hMem
            exact ⟨d, hres⟩

/-- Alignment with `QCore.RelationalPost.the_edge_disposition_is_the_returned_class`:
for any published exit-specific summary, every verified exit `(v, .verified d)`
selects its own disposition `d` on whichever edge of a caller test `v` reaches. -/
theorem alignment_with_relational_post_select {D : Type} [DecidableEq D]
    (intResult allLit : Bool) (exits : List (Int × ClassCheckResult D))
    (classes : List (Rel × D))
    (hPub : inferExitSpecific intResult allLit exits = some classes)
    (v : Int) (d : D) (hMem : (v, .verified d) ∈ exits)
    (t : Rel) (dv : D)
    (hSel : select classes (if t.sat v then t else ⟨t.op.neg, t.k⟩) = some dv) :
    d = dv := by
  unfold inferExitSpecific at hPub
  split at hPub
  · cases hPub
  · cases hCol : collectVerified exits with
    | none => simp [hCol] at hPub
    | some pairs =>
        simp only [hCol] at hPub
        cases hJoin : join (classesOf pairs) with
        | some _ => simp [hJoin] at hPub
        | none =>
            simp only [hJoin, Option.some.injEq] at hPub
            subst hPub
            obtain ⟨d', hEq, hPair⟩ := collectVerified_some_mem exits pairs hCol v (.verified d) hMem
            injection hEq with hdd
            subst hdd
            have hClass : ((⟨.eq, v⟩ : Rel), d) ∈ classesOf pairs := by
              simp only [classesOf, List.mem_map]
              exact ⟨(v, d), hPair, rfl⟩
            exact the_edge_disposition_is_the_returned_class (classesOf pairs) t ⟨.eq, v⟩ d
              hClass v (by simp [Rel.sat, holds]) dv hSel

end QCore.ExitSpecificBlockedHelpers
