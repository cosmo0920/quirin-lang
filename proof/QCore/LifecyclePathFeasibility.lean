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
# Lifecycle path feasibility across helper null returns (card W47-LIFECYCLE-PATH-FEASIBILITY)

Companion to `crates/qcore-c-gateway/src/condvar_census.rs`,
`crates/qcore-c-gateway/src/condvar_census/lifecycle.rs`, and
`crates/qcore-c-gateway/src/condvar_census/values.rs`.

When a helper such as `test_tail_ctx_create` returns `NULL` on error paths
(before creating `ctx->flb`, or after calling `flb_destroy(ctx->flb)`) and a
non-null pointer on its success path, and the caller guards the result with
`if (!ctx) return;` or `if (!TEST_CHECK(ctx != NULL)) return;`, continuing
the `NULL`-returning paths past the non-null guard is infeasible on every
concrete execution.

This module proves:
1. **Soundness (`armFeasible_sound`, `pruneArm_preserves_feasible`)**:
   pruning `returnsNull` paths on `nonNullArm` and `returnsNonNull` paths on
   `nullArm` never drops any concrete feasible execution.
2. **Fail-closed (`returnsUnknown_never_pruned`, `pruneArm_keeps_unknown`,
   `rebound_disables_pruning`)**: paths tagged `returnsUnknown` are kept on
   both arms, and rebinding the receiver variable before the guard forgets
   its tag to `returnsUnknown`, disabling pruning.
3. **Concrete witness (`test_tail_ctx_create_nonnull_arm_only_conforming`,
   `test_tail_ctx_create_test_check_fallthrough_only_conforming`)**:
   reproduces `test_tail_ctx_create` (error before create + `return NULL`,
   error after destroy + `return NULL`, success + `return ctx`) followed by
   `if (!ctx) return;` / `if (!TEST_CHECK(ctx != NULL)) return;`, leaving
   only the conforming non-null path.
-/

namespace QCore.LifecyclePathFeasibility

/-- Return nullability tag of one helper exit path.
Mirrors `qcore_c_gateway::condvar_census::ReturnNullability`. -/
inductive ReturnNullability where
  | returnsNull
  | returnsNonNull
  | returnsUnknown
  deriving DecidableEq, Repr

/-- Which branch arm of a caller's null guard is being entered.
Mirrors `qcore_c_gateway::condvar_census::GuardArm`. -/
inductive GuardArm where
  | nullArm
  | nonNullArm
  deriving DecidableEq, Repr

/-- Concrete runtime pointer nullability. -/
inductive ConcretePtr where
  | nullPtr
  | nonNullPtr
  deriving DecidableEq, Repr

/-- Whether `tag` soundly over-approximates concrete pointer value `p`. -/
def tagAdmits : ReturnNullability → ConcretePtr → Bool
  | .returnsNull, .nullPtr => true
  | .returnsNull, .nonNullPtr => false
  | .returnsNonNull, .nullPtr => false
  | .returnsNonNull, .nonNullPtr => true
  | .returnsUnknown, _ => true

/-- Whether concrete pointer value `p` can enter `arm`. -/
def armAdmits : GuardArm → ConcretePtr → Bool
  | .nullArm, .nullPtr => true
  | .nullArm, .nonNullPtr => false
  | .nonNullArm, .nullPtr => false
  | .nonNullArm, .nonNullPtr => true

/-- Whether an exit path tagged `tag` is feasible on `arm`.
Mirrors `qcore_c_gateway::condvar_census::arm_feasible`. -/
def armFeasible : ReturnNullability → GuardArm → Bool
  | .returnsNull, .nonNullArm => false
  | .returnsNonNull, .nullArm => false
  | _, _ => true

/-- Caller null-guard syntactic forms recognized by `C5::branch`. -/
inductive GuardForm where
  | bareVar            -- `if (v)`
  | notVar             -- `if (!v)`
  | eqNull             -- `if (v == NULL)` / `if (v == 0)` / `if (NULL == v)`
  | neNull             -- `if (v != NULL)` / `if (v != 0)` / `if (NULL != v)`
  | notTestCheckNeNull -- `if (!TEST_CHECK(v != NULL))`
  | testCheckNeNull    -- `if (TEST_CHECK(v != NULL))`
  deriving DecidableEq, Repr

/-- The `GuardArm` corresponding to the taken (`taken = true`) or fallthrough
(`taken = false`) branch of a recognized null guard. -/
def guardArmOf (form : GuardForm) (taken : Bool) : GuardArm :=
  let zeroTaken : Bool :=
    match form with
    | .bareVar => false
    | .notVar => true
    | .eqNull => true
    | .neNull => false
    | .notTestCheckNeNull => true
    | .testCheckNeNull => false
  if taken == zeroTaken then .nullArm else .nonNullArm

/-- Concrete evaluation of a recognized null guard on a concrete pointer `p`. -/
def evalGuard (form : GuardForm) (p : ConcretePtr) : Bool :=
  match form, p with
  | .bareVar, .nullPtr => false
  | .bareVar, .nonNullPtr => true
  | .notVar, .nullPtr => true
  | .notVar, .nonNullPtr => false
  | .eqNull, .nullPtr => true
  | .eqNull, .nonNullPtr => false
  | .neNull, .nullPtr => false
  | .neNull, .nonNullPtr => true
  | .notTestCheckNeNull, .nullPtr => true
  | .notTestCheckNeNull, .nonNullPtr => false
  | .testCheckNeNull, .nullPtr => false
  | .testCheckNeNull, .nonNullPtr => true

/-- Every recognized guard form maps concrete execution to the matching
`GuardArm`. -/
theorem evalGuard_matches_guardArmOf (form : GuardForm) (p : ConcretePtr) (taken : Bool)
    (hEval : evalGuard form p = taken) :
    armAdmits (guardArmOf form taken) p = true := by
  cases form <;> cases p <;> cases taken <;> simp_all [evalGuard, guardArmOf, armAdmits]

/-- Core soundness: pruning contradicting tags never drops any concrete
feasible execution. -/
theorem armFeasible_sound (tag : ReturnNullability) (arm : GuardArm) (p : ConcretePtr)
    (hTag : tagAdmits tag p = true) (hArm : armAdmits arm p = true) :
    armFeasible tag arm = true := by
  cases tag <;> cases arm <;> cases p <;> simp_all [tagAdmits, armAdmits, armFeasible]

/-- Fail-closed: `returnsUnknown` is never pruned on either guard arm. -/
theorem returnsUnknown_never_pruned (arm : GuardArm) :
    armFeasible .returnsUnknown arm = true := by
  cases arm <;> rfl

/-- `returnsNull` is pruned on `nonNullArm` and kept on `nullArm`. -/
theorem returnsNull_arm_classification :
    armFeasible .returnsNull .nonNullArm = false ∧
    armFeasible .returnsNull .nullArm = true := by
  exact ⟨rfl, rfl⟩

/-- `returnsNonNull` is pruned on `nullArm` and kept on `nonNullArm`. -/
theorem returnsNonNull_arm_classification :
    armFeasible .returnsNonNull .nullArm = false ∧
    armFeasible .returnsNonNull .nonNullArm = true := by
  exact ⟨rfl, rfl⟩

/-- Lifecycle events recorded along a helper exit path. -/
inductive PathLifeEvent where
  | create
  | startOk
  | startFail
  | stop
  | destroy
  deriving DecidableEq, Repr

/-- One helper exit path: its lifecycle history on the context key and its
return nullability tag. -/
structure HelperExitPath where
  history : List PathLifeEvent
  tag : ReturnNullability
  deriving DecidableEq, Repr

/-- Forget a path's return tag when the caller's receiver variable is rebound
before the null guard (fail-closed). -/
def forgetTag (p : HelperExitPath) : HelperExitPath :=
  { p with tag := .returnsUnknown }

/-- Filter helper exit paths entering `arm`, forgetting tags first if the
receiver variable was rebound in between. -/
def prunePaths (rebound : Bool) (arm : GuardArm) (paths : List HelperExitPath) :
    List HelperExitPath :=
  let active := if rebound then paths.map forgetTag else paths
  active.filter (fun path => armFeasible path.tag arm)

/-- List-level soundness: if a helper exit path admits concrete pointer `p` and
`p` enters `arm`, then `prunePaths false arm` keeps that path. -/
theorem prunePaths_preserves_feasible (arm : GuardArm) (paths : List HelperExitPath)
    (path : HelperExitPath) (p : ConcretePtr)
    (hMem : path ∈ paths)
    (hTag : tagAdmits path.tag p = true)
    (hArm : armAdmits arm p = true) :
    path ∈ prunePaths false arm paths := by
  simp only [prunePaths, Bool.false_eq_true, ↓reduceIte, List.mem_filter]
  exact ⟨hMem, armFeasible_sound path.tag arm p hTag hArm⟩

/-- List-level fail-closed property: any path tagged `returnsUnknown` is kept
on both arms. -/
theorem prunePaths_keeps_unknown (arm : GuardArm) (paths : List HelperExitPath)
    (path : HelperExitPath)
    (hMem : path ∈ paths)
    (hUnknown : path.tag = .returnsUnknown) :
    path ∈ prunePaths false arm paths := by
  simp only [prunePaths, Bool.false_eq_true, ↓reduceIte, List.mem_filter, hUnknown]
  exact ⟨hMem, returnsUnknown_never_pruned arm⟩

/-- Rebinding the receiver variable before the guard disables pruning: every
path is preserved (with `returnsUnknown` tag) on both arms. -/
theorem rebound_disables_pruning (arm : GuardArm) (paths : List HelperExitPath) :
    prunePaths true arm paths = paths.map forgetTag := by
  induction paths with
  | nil => rfl
  | cons hd tl ih =>
    simp only [prunePaths, ↓reduceIte, List.map_cons, List.filter_cons, forgetTag,
      returnsUnknown_never_pruned]
    exact congrArg (List.cons { hd with tag := .returnsUnknown }) ih

/-! ## Concrete witness: `test_tail_ctx_create` + caller null guard -/

/-- Error path 1: `ctx` allocation failed before `flb_create`, `return NULL;`. -/
def pathBeforeCreate : HelperExitPath :=
  { history := [], tag := .returnsNull }

/-- Error path 2: `flb_create` succeeded, later setup failed, `flb_destroy(ctx->flb)`
ran, then `return NULL;`. -/
def pathAfterDestroy : HelperExitPath :=
  { history := [.create, .destroy], tag := .returnsNull }

/-- Success path: `flb_create` succeeded and setup succeeded, `return ctx;`. -/
def pathConforming : HelperExitPath :=
  { history := [.create], tag := .returnsNonNull }

/-- All exit paths of `test_tail_ctx_create`. -/
def testTailCtxCreatePaths : List HelperExitPath :=
  [pathBeforeCreate, pathAfterDestroy, pathConforming]

/-- After `if (!ctx) return;`, the fallthrough arm (`taken = false`) is
`nonNullArm`, pruning both error paths (`[]` and `[create, destroy]`) and
leaving only the conforming `[create]` path. -/
theorem test_tail_ctx_create_not_var_fallthrough_only_conforming :
    prunePaths false (guardArmOf .notVar false) testTailCtxCreatePaths =
      [pathConforming] := by
  rfl

/-- After `if (!TEST_CHECK(ctx != NULL)) return;`, the fallthrough arm
(`taken = false`) is `nonNullArm`, leaving only the conforming path. -/
theorem test_tail_ctx_create_test_check_fallthrough_only_conforming :
    prunePaths false (guardArmOf .notTestCheckNeNull false) testTailCtxCreatePaths =
      [pathConforming] := by
  rfl

/-- On the taken arm of `if (!ctx) return;` (`nullArm`), only the two
`NULL`-returning error paths enter the early return. -/
theorem test_tail_ctx_create_null_arm_takes_error_paths :
    prunePaths false (guardArmOf .notVar true) testTailCtxCreatePaths =
      [pathBeforeCreate, pathAfterDestroy] := by
  rfl

/-- Fail-closed witness: if the destroy-error path has `returnsUnknown` instead
of `returnsNull`, it is NOT pruned on `nonNullArm`. -/
theorem test_tail_ctx_create_unknown_error_path_preserved :
    let unknownDestroy : HelperExitPath := { history := [.create, .destroy], tag := .returnsUnknown }
    prunePaths false .nonNullArm [pathBeforeCreate, unknownDestroy, pathConforming] =
      [unknownDestroy, pathConforming] := by
  rfl

/-- Fail-closed witness: if `ctx` is rebound before `if (!ctx) return;`, all
three paths survive on `nonNullArm` (pruning disabled). -/
theorem test_tail_ctx_create_rebound_preserves_all_three :
    (prunePaths true (guardArmOf .notVar false) testTailCtxCreatePaths).length = 3 := by
  rfl

end QCore.LifecyclePathFeasibility
