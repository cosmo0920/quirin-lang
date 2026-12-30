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

import QCore.ScalarRouteBranchPruning

namespace QCore.InferredReleaseNullability

open QCore.ScalarRouteBranchPruning

/-! Card `FQ77-PRUNING-NARROWS-INFERRED-RELEASE`: branch pruning during W4
summary inference (`infer_cfg_summary` in
`crates/qcore-c-gateway/src/legacy_summary.rs`) must not spuriously narrow a
sound null-guarded release contract (`otlp_kvpair_destroy` shape:
`if (kvpair == NULL) return; ... flb_free(kvpair);`) into a `SummaryConflict`
against a declared `Released { nullable: true }`, while keeping genuine
release conflicts strictly refused fail-closed.

* `probe_prunes_null_arm`: under the non-null probe (`Binding.knownNonNull`),
  `refine_pointer_null` returns `Infeasible` on the null edge (`assumeNull = true`).
* `nullable_entry_keeps_both_arms`: under a nullable entry binding
  (`Binding.nullableSingle`), `refine_pointer_null` keeps both edges.
* `otlp_null_arm_pruned_under_probe` and `otlp_both_arms_reached_under_nullable`:
  on the two-arm `otlp_kvpair_destroy` CFG shape, the non-null probe never
  reaches the null-return arm, whereas the nullable entry reaches both the
  null-return arm and the non-null release arm.
* `weakenRelease`: models `weaken_null_guarded_releases` in `legacy_summary.rs`.
  A validated `Released { nullable: false }` formal is weakened to
  `Released { nullable: true }` if and only if the CFG has a `BranchOnNull` on
  that formal **and** a fresh full validation under `nullable: true` passes
  `observations_match_contract`.
* `unguarded_wrapper_stays_nonnull`, `failed_null_arm_stays_nonnull`,
  `weakening_requires_validated_null_arm`, and
  `conflict_cleared_iff_sound_nullable`: fail-closed boundaries.
-/

/-! ### Why the non-null probe prunes the null-return arm -/

/-- Under the non-null probe (`Owned { nullable: false }`), `refine_pointer_null`
prunes the null edge of `if (p == NULL) return;`. -/
theorem probe_prunes_null_arm : refine .knownNonNull true = .infeasible := rfl

/-- Under a nullable entry (`Released { nullable: true }`), `refine_pointer_null`
keeps both edges of `if (p == NULL) return;`. -/
theorem nullable_entry_keeps_both_arms :
    refine .nullableSingle true = .refined ∧ refine .nullableSingle false = .refined :=
  ⟨rfl, rfl⟩

/-- The `otlp_kvpair_destroy` CFG shape parameterized by the entry binding `b`
of the formal parameter: node 0 is `if (kvpair == NULL)` (edge 0 assumes null
and jumps to node 1, the early `return;`; edge 1 assumes non-null and jumps to
node 2, the release body). -/
def otlpCfg (b : Binding) : Nat → Node := fun n =>
  if n = 0 then
    { edgeCount := 2, target := fun e => if e = 0 then 1 else 2,
      binding := b, assumeNull := fun e => e = 0, loopExitEdge := none }
  else
    { edgeCount := 0, target := fun _ => n, binding := .unbound,
      assumeNull := fun _ => false, loopExitEdge := none }

/-- Under the non-null probe, the null-return arm (node 1) is pruned and never
visited. -/
theorem otlp_null_arm_pruned_under_probe : ¬ Reach (otlpCfg .knownNonNull) 0 1 := by
  intro h
  generalize hm : (1 : Nat) = m at h
  induction h with
  | start => exact absurd hm (by decide)
  | @step n e hr hp _ =>
      by_cases hn : n = 0
      · subst hn
        have he : e < 2 := hp.1
        rcases hp.2 with hr' | hx
        · have : e ≠ 0 := by
            intro he0
            subst he0
            exact hr' (by simp [otlpCfg, refine])
          have : e = 1 := by omega
          subst this
          simp [otlpCfg] at hm
        · simp [otlpCfg] at hx
      · have : e < 0 := by
          have hp1 := hp.1
          simp [otlpCfg, hn] at hp1
        omega

/-- Under the weakened nullable entry, both the null-return arm (node 1) and
the non-null release arm (node 2) are visited by the validation run. -/
theorem otlp_both_arms_reached_under_nullable :
    Reach (otlpCfg .nullableSingle) 0 1 ∧ Reach (otlpCfg .nullableSingle) 0 2 := by
  constructor
  · have h0 : Reach (otlpCfg .nullableSingle) 0 0 := Reach.start
    have h1 := Reach.step (e := 0) h0 ⟨by simp [otlpCfg], Or.inl (by simp [otlpCfg, refine])⟩
    simpa [otlpCfg] using h1
  · have h0 : Reach (otlpCfg .nullableSingle) 0 0 := Reach.start
    have h2 := Reach.step (e := 1) h0 ⟨by simp [otlpCfg], Or.inl (by simp [otlpCfg, refine])⟩
    simpa [otlpCfg] using h2

/-! ### The validated weakening rule (`weaken_null_guarded_releases`) -/

/-- Nullability of a validated `Released` parameter mode. -/
inductive ReleaseNullability where
  | nonNull
  | nullable
  deriving DecidableEq, Repr

/-- `weaken_null_guarded_releases`: a validated `Released { nullable: false }`
formal is weakened to `Released { nullable: true }` only when the CFG contains
a `BranchOnNull` on that formal (`hasNullBranch = true`) and a fresh full
validation under `Released { nullable: true }` passes
`observations_match_contract` (`nullArmValid = true`). -/
def weakenRelease (mode : ReleaseNullability) (hasNullBranch nullArmValid : Bool) :
    ReleaseNullability :=
  match mode with
  | .nonNull => if hasNullBranch && nullArmValid then .nullable else .nonNull
  | .nullable => .nullable

/-- Whether the inferred release nullability conflicts with a declared release
nullability (`SummaryConflict` on the defining row). -/
def releaseConflicts (declared inferred : ReleaseNullability) : Bool :=
  !decide (declared = inferred)

/-- On the `otlp_kvpair_destroy` shape (null-guarded release whose unpruned
validation passes), weakening recovers `nullable` and clears the spurious
`SummaryConflict` against a declared `Released { nullable: true }`. -/
theorem otlp_shape_clears_spurious_conflict :
    weakenRelease .nonNull true true = .nullable ∧
      releaseConflicts .nullable (weakenRelease .nonNull true true) = false := by
  decide

/-- An unguarded release wrapper (`hasNullBranch = false`, e.g. `rd_free`) is
never weakened and preserves its existing `nonNull` inferred summary. -/
theorem unguarded_wrapper_stays_nonnull (nullArmValid : Bool) :
    weakenRelease .nonNull false nullArmValid = .nonNull := by
  cases nullArmValid <;> rfl

/-- Fail-closed: if the fresh unpruned validation under `nullable` fails
(`nullArmValid = false`, e.g. leak, non-null call, or unmodeled effect on the
null arm), the inferred mode stays `nonNull` and conflicts with a declared
`nullable` contract. -/
theorem failed_null_arm_stays_nonnull (hasNullBranch : Bool) :
    weakenRelease .nonNull hasNullBranch false = .nonNull ∧
      releaseConflicts .nullable (weakenRelease .nonNull hasNullBranch false) = true := by
  cases hasNullBranch <;> decide

/-- Soundness of weakening: `weakenRelease .nonNull` produces `.nullable` only
when both a null branch is present and the fresh unpruned validation succeeded. -/
theorem weakening_requires_validated_null_arm (hasNullBranch nullArmValid : Bool)
    (h : weakenRelease .nonNull hasNullBranch nullArmValid = .nullable) :
    hasNullBranch = true ∧ nullArmValid = true := by
  cases hasNullBranch <;> cases nullArmValid <;> simp [weakenRelease] at h ⊢

/-- Exact characterization of conflict clearance against a declared `nullable`
release contract. -/
theorem conflict_cleared_iff_sound_nullable (hasNullBranch nullArmValid : Bool) :
    releaseConflicts .nullable (weakenRelease .nonNull hasNullBranch nullArmValid) = false ↔
      hasNullBranch = true ∧ nullArmValid = true := by
  cases hasNullBranch <;> cases nullArmValid <;> decide

/-- Rust `weaken_null_guarded_releases` with `ExitClassInference`: the mode of
one exit class of a body is never weakened; only a whole body's is. -/
def weakenOnRoute (exitClass : Bool) (mode : ReleaseNullability)
    (hasNullBranch nullArmValid : Bool) : ReleaseNullability :=
  if exitClass then mode else weakenRelease mode hasNullBranch nullArmValid

/-- The exit classes of a body are published together only when they agree on
the formal's nullability. -/
def classesAgree (a b : ReleaseNullability) : Bool := decide (a = b)

theorem an_exit_class_keeps_its_validated_mode (m : ReleaseNullability) (b v : Bool) :
    weakenOnRoute true m b v = m := rfl

theorem a_whole_body_is_weakened_as_before (m : ReleaseNullability) (b v : Bool) :
    weakenOnRoute false m b v = weakenRelease m b v := rfl

/-- `if (err) return -1; if (h != 0) CloseHandle(h); return 0;`: weakening the
releasing class alone withdrew a summary both classes validated. -/
theorem weakening_one_class_broke_the_agreement :
    classesAgree .nonNull (weakenRelease .nonNull true true) = false ∧
      classesAgree .nonNull (weakenOnRoute true .nonNull true true) = true := by
  decide

/-- Weakening is idempotent. -/
theorem weakenRelease_idempotent (m : ReleaseNullability) (b v : Bool) :
    weakenRelease (weakenRelease m b v) b v = weakenRelease m b v := by
  cases m <;> cases b <;> cases v <;> rfl

end QCore.InferredReleaseNullability
