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

import QCore.TypedSourceControl

/-!
# Loop and recursion residuals (card CG27-LOOP-RECURSION-RESIDUALS)

Conforms the fail-closed boundary for loop and recursion shapes that CG27
leaves refused across Route T (`crates/qcore-c-gateway/src/typed_source.rs`,
`typed_source_control.rs`) and Route G (`legacy_c`):

* **Route T back-edges and direct self-recursion**: `while` loops, non-scan
  `for` loops, non-zero `do { ... } while (cond)` loops, backward `goto`
  edges, and direct self-recursive calls are refused fail-closed under every
  [`TypedSourceControl.Admission`], while acyclic `do { ... } while (0)` macro
  wrappers and non-recursive calls are admitted.
* **Route G loop and recursion custody**: a loop whose body acquires a resource
  without releasing it (`while (n > 0) { p = q_alloc(); n = n - 1; }`) or an
  unguarded/unranked recursive call stays non-`Safe`, while an acyclic
  `do { void *p = q_alloc(); q_free(p); } while (0);` wrapper certifies `Safe`.
-/

namespace QCore.LoopRecursionResiduals

open QCore.TypedSourceControl

/-! ## Route T residual boundary -/

/-- The Route T control and call shapes in CG27's residual boundary. -/
inductive RouteTShape where
  | whileLoop
  | forLoop (isCanonicalScan : Bool)
  | doWhile (isLiteralZero : Bool)
  | gotoStmt (targetAlreadySeen : Bool)
  | directCall (calleeIsSelf : Bool)
  | acyclicControl (form : String)
  deriving DecidableEq, Repr

/-- Route T's admission decision for a [`RouteTShape`]. -/
inductive RouteTOutcome where
  | admitted
  | refusedBackEdge (spelling : String)
  | refusedNotAdmitted (form : String)
  deriving DecidableEq, Repr

/-- Standard acyclic control admission (`switch`, `break`, `continue`,
    forward `goto`). -/
def acyclicAdmission : Admission := ["switch", "break", "continue", "goto"]

/-- Route T's fail-closed check over `RouteTShape` under admission `a`. -/
def checkRouteT (a : Admission) : RouteTShape → RouteTOutcome
  | .whileLoop => .refusedBackEdge "loop while"
  | .forLoop false => .refusedBackEdge "loop for"
  | .forLoop true => .admitted
  | .doWhile false => .refusedBackEdge "loop do"
  | .doWhile true => .admitted
  | .gotoStmt true => .refusedBackEdge "goto backward"
  | .gotoStmt false =>
    if admit a "goto" then .admitted else .refusedNotAdmitted "goto"
  | .directCall true => .refusedBackEdge "direct recursion"
  | .directCall false => .admitted
  | .acyclicControl form =>
    if admit a form then .admitted else .refusedNotAdmitted form

theorem acyclicAdmission_valid : valid acyclicAdmission = true := by
  decide

theorem while_loop_always_refused (a : Admission) :
    checkRouteT a .whileLoop = .refusedBackEdge "loop while" := rfl

theorem general_for_loop_always_refused (a : Admission) :
    checkRouteT a (.forLoop false) = .refusedBackEdge "loop for" := rfl

theorem nonzero_do_while_always_refused (a : Admission) :
    checkRouteT a (.doWhile false) = .refusedBackEdge "loop do" := rfl

theorem backward_goto_always_refused (a : Admission) :
    checkRouteT a (.gotoStmt true) = .refusedBackEdge "goto backward" := rfl

theorem direct_self_recursion_always_refused (a : Admission) :
    checkRouteT a (.directCall true) = .refusedBackEdge "direct recursion" := rfl

theorem all_back_edges_never_admitted (a : Admission) :
    checkRouteT a .whileLoop ≠ .admitted ∧
    checkRouteT a (.forLoop false) ≠ .admitted ∧
    checkRouteT a (.doWhile false) ≠ .admitted ∧
    checkRouteT a (.gotoStmt true) ≠ .admitted ∧
    checkRouteT a (.directCall true) ≠ .admitted := by
  simp [checkRouteT]

theorem do_while_zero_admitted (a : Admission) :
    checkRouteT a (.doWhile true) = .admitted := rfl

theorem non_recursive_call_admitted (a : Admission) :
    checkRouteT a (.directCall false) = .admitted := rfl

theorem forward_goto_admitted_under_acyclic :
    checkRouteT acyclicAdmission (.gotoStmt false) = .admitted := by
  decide

theorem forward_goto_refused_under_legacy :
    checkRouteT legacy (.gotoStmt false) = .refusedNotAdmitted "goto" := by
  decide

/-! ## Route G loop and recursion custody boundary -/

/-- Three-valued Route G verdict for the conformance boundary. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Abstract loop and recursion custody shapes checked by Route G. -/
inductive LoopCustodyShape where
  | doWhileZero (acquires : Bool) (releases : Bool)
  | whileLoop (acquiresInBody : Bool) (releasesInBody : Bool) (hasSettledInvariant : Bool)
  | recursiveCall (hasSignedRank : Bool) (strictlyDecreases : Bool) (custodyBalanced : Bool)
  deriving DecidableEq, Repr

/-- Route G's fail-closed custody verdict over [`LoopCustodyShape`]. -/
def checkRouteG : LoopCustodyShape → Verdict
  | .doWhileZero acq rel =>
    if acq == rel then .safe else .unsafe_
  | .whileLoop acq rel inv =>
    if acq && !rel then .unsafe_
    else if inv then .safe
    else .unknown
  | .recursiveCall rank dec bal =>
    if !rank || !dec then .unknown
    else if bal then .safe
    else .unsafe_

theorem routeG_leaking_while_loop_is_unsafe (inv : Bool) :
    checkRouteG (.whileLoop true false inv) = .unsafe_ := rfl

theorem routeG_leaking_while_loop_never_safe (inv : Bool) :
    checkRouteG (.whileLoop true false inv) ≠ .safe := by
  simp [checkRouteG]

theorem routeG_unsettled_while_loop_never_safe (acq rel : Bool) :
    checkRouteG (.whileLoop acq rel false) ≠ .safe := by
  cases acq <;> cases rel <;> decide

theorem routeG_unranked_recursion_is_unknown (dec bal : Bool) :
    checkRouteG (.recursiveCall false dec bal) = .unknown := by
  simp [checkRouteG]

theorem routeG_nondecreasing_recursion_is_unknown (rank bal : Bool) :
    checkRouteG (.recursiveCall rank false bal) = .unknown := by
  cases rank <;> simp [checkRouteG]

theorem routeG_unguarded_recursion_never_safe (rank dec bal : Bool)
    (h : rank = false ∨ dec = false) :
    checkRouteG (.recursiveCall rank dec bal) ≠ .safe := by
  rcases h with rfl | rfl
  · simp [checkRouteG]
  · cases rank <;> simp [checkRouteG]

theorem routeG_do_while_zero_balanced_safe :
    checkRouteG (.doWhileZero true true) = .safe := rfl

theorem routeG_do_while_zero_unreleased_unsafe :
    checkRouteG (.doWhileZero true false) = .unsafe_ := rfl

end QCore.LoopRecursionResiduals
