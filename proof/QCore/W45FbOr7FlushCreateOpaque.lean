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

import QCore.CountedUsers

/-!
# OR-7 `-1` clause undecidedness under opaque header-inline callee (card `W45-FB-OR7-FLUSH-CREATE-OPAQUE`)

Formalizes the fail-closed counted-user derivation for header-inline helpers
(specifically `flb_output_flush_create` called on every non-threaded path of
`flb_output_task_flush`, obligation OR-7) in
`crates/qcore-c-gateway/src/legacy_counted_users.rs` (`Unit::call_effect`,
`Unit::derive_body`, `decide`):

1. **Header-inline neutrality derivation is fail-closed.** When a header-inline
   helper body reaches an uncontracted callee (such as
   `flb_processor_is_active`), a counter write, an indirect call, or a callee
   with counted-user effects/exits, `deriveInlineEffect` yields `.opaque`.
   Declaring the header-inline wrapper itself `resource_user_neutral()` does
   not bypass body verification (`DECLARED-NEUTRAL-UNVERIFIED-AT-CALL`).
2. **OR-7 `-1` clause is undecided under an opaque callee.** Because every
   non-threaded `-1` exit of `flb_output_task_flush` passes through
   `flb_output_flush_create`, an `.opaque` derivation leaves the path's net
   count `none` and `resource_user_exit(task, -1, restored)` decides as
   `ClauseVerdict.undecided` (`AnalysisStatus.unknown`), never `.held` /
   `.safe`.
3. **Threaded-arm refutation survives undecided non-threaded paths.** In the
   verdict lattice (`refuted` beats `undecided` beats `held`), the threaded
   N2 failure arm (adds a user, pool dispatch fails, rolls back the user,
   falls through to `return 0`) still refutes `resource_user_exit(task, 0,
   added)` as `ClauseVerdict.refuted` (`AnalysisStatus.unsafe_`).
4. **Declaring neutral callees restores decidability.** When every callee
   reached by `flb_output_flush_create` is declared neutral (or satisfies
   UC-FRAME with no counted-user clauses), `deriveInlineEffect` yields
   `.neutral`:
   * on a balanced `flb_output_task_flush`, both `resource_user_exit(task, -1,
     restored)` and `resource_user_exit(task, 0, added)` decide as `.held`
     (`AnalysisStatus.safe`);
   * with the threaded N2 arm present, `resource_user_exit(task, -1,
     restored)` becomes `.held` while `resource_user_exit(task, 0, added)`
     remains `.refuted` (`AnalysisStatus.unsafe_`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_counted_users.rs`
  (`Unit::call_effect`, `Unit::derive_body`, `Unit::verify_declared`, `decide`)
* `crates/qcore-c-gateway/tests/w45_fb_or7_flush_create_opaque.rs`
-/

namespace QCore.W45FbOr7FlushCreateOpaque

open QCore.CountedUsers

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

/-- Projection of a counted-user `ClauseVerdict` into `AnalysisStatus`. -/
def clauseToStatus : ClauseVerdict → AnalysisStatus
  | .held => .safe
  | .undecided => .unknown
  | .refuted => .unsafe_

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinStatus_unsafe_absorbs_left (b : AnalysisStatus) :
    joinStatus .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

/-! ## 2. Header-inline counted-user neutrality derivation -/

/-- Contract classification of an external callee (no body in the unit),
    mirroring `Unit::call_effect` in `legacy_counted_users.rs`. -/
inductive ExternalCalleeContract where
  /-- No contract in force and no body in this unit. -/
  | uncontracted
  /-- Declared `resource_user_neutral()`. -/
  | declaredNeutral
  /-- Contracted with no counted-user clauses (premise UC-FRAME). -/
  | ucFrameNoClauses
  /-- Declares counted-user effects or exit clauses. -/
  | countedUserEffect
  deriving DecidableEq, Repr

/-- Abstract call/effect tree of a header-inline helper body defined in the
    translation unit (such as `flb_output_flush_create`). -/
inductive InlineBody where
  /-- No calls and no counter writes (pure scalar computation). -/
  | pure
  /-- A direct or unnamed write to a declared counter. -/
  | counterWrite
  /-- An indirect call through a function pointer or expression. -/
  | indirectCall
  /-- A direct call to an external callee (no body in this unit). -/
  | externalCall (contract : ExternalCalleeContract)
  /-- A direct call to another header-inline helper defined in this unit
      (whether or not declared `resource_user_neutral()`, its body is checked). -/
  | inlineCall (body : InlineBody)
  /-- Sequential composition of two sub-fragments of a header-inline body. -/
  | seq (first second : InlineBody)
  deriving DecidableEq, Repr

/-- Result of `Unit::derive_body`: neutral or opaque. -/
inductive DerivedEffect where
  | neutral
  | opaque
  deriving DecidableEq, Repr

/-- Combine two derived effects; opacity is absorbing. -/
def combineDerived : DerivedEffect → DerivedEffect → DerivedEffect
  | .neutral, .neutral => .neutral
  | _, _ => .opaque

/-- External callee effect under `Unit::call_effect`. -/
def externalEffect : ExternalCalleeContract → DerivedEffect
  | .uncontracted => .opaque
  | .declaredNeutral => .neutral
  | .ucFrameNoClauses => .neutral
  | .countedUserEffect => .opaque

/-- Flow-insensitive neutrality derivation for a header-inline body
    (mirrors `Unit::derive_body` + `Unit::call_effect`). -/
def deriveInlineEffect : InlineBody → DerivedEffect
  | .pure => .neutral
  | .counterWrite => .opaque
  | .indirectCall => .opaque
  | .externalCall c => externalEffect c
  | .inlineCall inner => deriveInlineEffect inner
  | .seq first second => combineDerived (deriveInlineEffect first) (deriveInlineEffect second)

/-- Embed a derived call effect into `QCore.CountedUsers.UOp`. -/
def toUOp : DerivedEffect → UOp
  | .neutral => .neutral
  | .opaque => .opaque

/-- Predicate: `body` reaches at least one uncontracted external callee. -/
def reachesUncontracted : InlineBody → Prop
  | .pure => False
  | .counterWrite => False
  | .indirectCall => False
  | .externalCall c => c = .uncontracted
  | .inlineCall inner => reachesUncontracted inner
  | .seq first second => reachesUncontracted first ∨ reachesUncontracted second

/-- Predicate: every leaf of `body` is pure or a neutral external call
    (`declaredNeutral` or `ucFrameNoClauses`). -/
def allNeutralCallees : InlineBody → Prop
  | .pure => True
  | .counterWrite => False
  | .indirectCall => False
  | .externalCall c => c = .declaredNeutral ∨ c = .ucFrameNoClauses
  | .inlineCall inner => allNeutralCallees inner
  | .seq first second => allNeutralCallees first ∧ allNeutralCallees second

theorem combineDerived_opaque_left (d : DerivedEffect) :
    combineDerived .opaque d = .opaque := by
  cases d <;> rfl

theorem combineDerived_opaque_right (d : DerivedEffect) :
    combineDerived d .opaque = .opaque := by
  cases d <;> rfl

/-- Reaching any uncontracted callee anywhere in a header-inline body
    (including transitively through nested inline helpers) forces `.opaque`. -/
theorem reachesUncontracted_derives_opaque (body : InlineBody)
    (h : reachesUncontracted body) :
    deriveInlineEffect body = .opaque := by
  induction body with
  | pure => cases h
  | counterWrite => cases h
  | indirectCall => cases h
  | externalCall c =>
    cases h
    rfl
  | inlineCall inner ih =>
    exact ih h
  | seq first second ih1 ih2 =>
    rcases h with h1 | h2
    · simp [deriveInlineEffect, ih1 h1, combineDerived_opaque_left]
    · simp [deriveInlineEffect, ih2 h2, combineDerived_opaque_right]

/-- Wrapping an opaque body in another header-inline helper (even one
    declared `resource_user_neutral()`) cannot make it neutral. -/
theorem inline_wrapper_preserves_derived_effect (inner : InlineBody) :
    deriveInlineEffect (.inlineCall inner) = deriveInlineEffect inner :=
  rfl

/-- If every leaf of a header-inline body is pure or a neutral external call,
    `deriveInlineEffect` derives `.neutral`. -/
theorem allNeutralCallees_derives_neutral (body : InlineBody)
    (h : allNeutralCallees body) :
    deriveInlineEffect body = .neutral := by
  induction body with
  | pure => rfl
  | counterWrite => cases h
  | indirectCall => cases h
  | externalCall c =>
    rcases h with rfl | rfl <;> rfl
  | inlineCall inner ih =>
    exact ih h
  | seq first second ih1 ih2 =>
    simp [deriveInlineEffect, ih1 h.1, ih2 h.2, combineDerived]

/-! ## 3. OR-7 (`flb_output_task_flush`) paths and clause verdicts -/

/-- Non-threaded failure path of `flb_output_task_flush`: acquires a user,
    calls header-inline `flb_output_flush_create`, pipe write fails, rolls back
    the user, and returns `-1`. -/
def nonThreadedFailPath (eff : DerivedEffect) : Path :=
  ⟨[.add, toUOp eff, .drop], -1⟩

/-- Non-threaded success path of `flb_output_task_flush`: acquires a user,
    calls header-inline `flb_output_flush_create`, and returns `0`. -/
def nonThreadedOkPath (eff : DerivedEffect) : Path :=
  ⟨[.add, toUOp eff], 0⟩

/-- Threaded N2 failure arm: acquires a user, pool dispatch fails (neutral),
    rolls back the user, and falls through to `return 0`. -/
def threadedN2BugPath : Path :=
  ⟨[.add, .neutral, .drop], 0⟩

/-- Fixed threaded failure arm: rolls back the user and returns `-1`. -/
def threadedCleanFailPath : Path :=
  ⟨[.add, .neutral, .drop], -1⟩

/-- Threaded success arm: acquires a user, pool dispatch succeeds, returns `0`. -/
def threadedOkPath : Path :=
  ⟨[.add, .neutral], 0⟩

/-- Combined OR-7 status from its `-1` (`restored`) and `0` (`added`) clauses. -/
def or7Status (paths : List Path) : AnalysisStatus :=
  joinStatus
    (clauseToStatus (clauseVerdict (-1) 0 paths))
    (clauseToStatus (clauseVerdict 0 1 paths))

/-- When `flb_output_flush_create` derives `.opaque`, the non-threaded `-1`
    path has an unknown net count (`delta = none`). -/
theorem opaque_flush_create_makes_nonthreaded_fail_delta_none :
    delta (nonThreadedFailPath .opaque).ops = none := by
  simpa [nonThreadedFailPath, toUOp] using
    an_opaque_call_leaves_the_count_unknown [.add] [.drop]

/-- When `flb_output_flush_create` reaches an uncontracted callee, the OR-7
    `-1` clause (`resource_user_exit(task, -1, restored)`) is never `.held`
    over any path list containing the non-threaded failure path. -/
theorem opaque_flush_create_minus1_never_held (body : InlineBody)
    (h : reachesUncontracted body) (rest : List Path) :
    clauseVerdict (-1) 0 (nonThreadedFailPath (deriveInlineEffect body) :: rest) ≠ .held := by
  rw [reachesUncontracted_derives_opaque body h]
  simpa [nonThreadedFailPath, toUOp] using
    an_opaque_call_is_never_held (-1) 0 [.add] [.drop] rest

/-- On the non-threaded paths alone, an uncontracted callee in
    `flb_output_flush_create` makes the OR-7 `-1` clause `.undecided` and the
    overall OR-7 status `.unknown` (fail-closed, never `.safe`). -/
theorem opaque_flush_create_nonthreaded_is_undecided (body : InlineBody)
    (h : reachesUncontracted body) :
    let eff := deriveInlineEffect body
    let paths := [nonThreadedFailPath eff, nonThreadedOkPath eff]
    clauseVerdict (-1) 0 paths = .undecided ∧
      clauseVerdict 0 1 paths = .undecided ∧
      or7Status paths = .unknown := by
  have hopaque := reachesUncontracted_derives_opaque body h
  simp only [hopaque]
  decide

/-- Even when `flb_output_flush_create` reaches an uncontracted callee (leaving
    the `-1` clause `.undecided`), the threaded N2 arm still refutes the `0`
    clause (`resource_user_exit(task, 0, added)` = `.refuted`) and drives the
    overall OR-7 status to `.unsafe_`. -/
theorem opaque_flush_create_threaded_arm_still_refutes_zero (body : InlineBody)
    (h : reachesUncontracted body) :
    let eff := deriveInlineEffect body
    let paths := [nonThreadedFailPath eff, nonThreadedOkPath eff, threadedN2BugPath, threadedOkPath]
    clauseVerdict (-1) 0 paths = .undecided ∧
      clauseVerdict 0 1 paths = .refuted ∧
      or7Status paths = .unsafe_ := by
  have hopaque := reachesUncontracted_derives_opaque body h
  simp only [hopaque]
  decide

/-- When every callee reached by `flb_output_flush_create` is neutral,
    decidability of the OR-7 `-1` clause is restored: on a balanced flush body
    both clauses hold and `or7Status` certifies `.safe`. -/
theorem neutral_flush_create_restores_decidability_safe (body : InlineBody)
    (h : allNeutralCallees body) :
    let eff := deriveInlineEffect body
    let paths := [nonThreadedFailPath eff, nonThreadedOkPath eff, threadedCleanFailPath, threadedOkPath]
    clauseVerdict (-1) 0 paths = .held ∧
      clauseVerdict 0 1 paths = .held ∧
      or7Status paths = .safe := by
  have hneut := allNeutralCallees_derives_neutral body h
  simp only [hneut]
  decide

/-- When every callee reached by `flb_output_flush_create` is neutral and the
    threaded N2 arm is still present, the `-1` clause is `.held` (decidability
    restored) while the `0` clause remains `.refuted` (`AnalysisStatus.unsafe_`). -/
theorem neutral_flush_create_restores_minus1_while_threaded_refutes_zero (body : InlineBody)
    (h : allNeutralCallees body) :
    let eff := deriveInlineEffect body
    let paths := [nonThreadedFailPath eff, nonThreadedOkPath eff, threadedN2BugPath, threadedOkPath]
    clauseVerdict (-1) 0 paths = .held ∧
      clauseVerdict 0 1 paths = .refuted ∧
      or7Status paths = .unsafe_ := by
  have hneut := allNeutralCallees_derives_neutral body h
  simp only [hneut]
  decide

/-- Rolling back the path's own user addition on the non-threaded `-1` path or
    the threaded N2 arm owes no release check of its own. -/
theorem rollbacks_owe_no_release_check :
    pending (nonThreadedFailPath .neutral).ops = false ∧
      pending threadedN2BugPath.ops = false := by
  decide

/-! ## 4. Concrete conformance witness -/

/-- Concrete `flb_output_flush_create` shape with `flb_output_thread_instance_get`
    contracted (UC-FRAME) and `flb_processor_is_active` uncontracted. -/
def flbOutputFlushCreateOpaque : InlineBody :=
  .inlineCall (.seq (.externalCall .ucFrameNoClauses) (.externalCall .uncontracted))

/-- Concrete `flb_output_flush_create` shape after declaring
    `flb_processor_is_active` neutral (`resource_user_neutral()`). -/
def flbOutputFlushCreateNeutral : InlineBody :=
  .inlineCall (.seq (.externalCall .ucFrameNoClauses) (.externalCall .declaredNeutral))

/-- End-to-end conformance witness covering all three regimes of card
    `W45-FB-OR7-FLUSH-CREATE-OPAQUE`:
    1. uncontracted `flb_processor_is_active` -> `-1` clause undecided, `0`
       clause still refuted by the threaded N2 arm;
    2. neutral `flb_processor_is_active` on a balanced body -> both clauses
       held (`Safe`);
    3. neutral `flb_processor_is_active` with the threaded N2 arm -> `-1`
       clause held, `0` clause refuted (`Unsafe`). -/
theorem concrete_w45_fb_or7_flush_create_opaque_witness :
    let effOpaque := deriveInlineEffect flbOutputFlushCreateOpaque
    let effNeutral := deriveInlineEffect flbOutputFlushCreateNeutral
    let opaqueWithThreadedBug :=
      [nonThreadedFailPath effOpaque, nonThreadedOkPath effOpaque, threadedN2BugPath, threadedOkPath]
    let neutralBalanced :=
      [nonThreadedFailPath effNeutral, nonThreadedOkPath effNeutral, threadedCleanFailPath, threadedOkPath]
    let neutralWithThreadedBug :=
      [nonThreadedFailPath effNeutral, nonThreadedOkPath effNeutral, threadedN2BugPath, threadedOkPath]
    effOpaque = .opaque ∧
      effNeutral = .neutral ∧
      clauseVerdict (-1) 0 opaqueWithThreadedBug = .undecided ∧
      clauseVerdict 0 1 opaqueWithThreadedBug = .refuted ∧
      or7Status opaqueWithThreadedBug = .unsafe_ ∧
      clauseVerdict (-1) 0 neutralBalanced = .held ∧
      clauseVerdict 0 1 neutralBalanced = .held ∧
      or7Status neutralBalanced = .safe ∧
      clauseVerdict (-1) 0 neutralWithThreadedBug = .held ∧
      clauseVerdict 0 1 neutralWithThreadedBug = .refuted ∧
      or7Status neutralWithThreadedBug = .unsafe_ := by
  decide

end QCore.W45FbOr7FlushCreateOpaque
