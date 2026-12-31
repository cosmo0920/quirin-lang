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

import QCore.FunctionPointerFormal

/-!
# Called function-pointer formals (card CG10-CALLED-FUNCTION-POINTER-FORMALS)

Rule 74b (`QCore.FunctionPointerFormal`) keeps the shared W4 parameter reader
refusing any function whose body calls through a function-pointer formal
`R (*f)(A)`, so no plain custody summary is published for such a body.

This module models the fail-closed lowering and flow-sensitive transfer of
direct calls through a function-pointer formal (`f(...)` or `(*f)(...)`)
inside the function's own CFG (`called_function_pointer_formal.rs`):

* **Decision vectors** (`decisionVectors`), bound 1-to-1 to Rust's
  `DECISION_VECTORS` by `lean_vectors_match_the_rust_table`;
* **Every fail-closed refusal arm** (`volatile`, `rebound`, unmodeled argument,
  unguarded nullable formal, tracked pointer argument, tracked destination)
  never returns `.admit`;
* **Admission characterization** (`admit_iff`): `.admit` holds if and only if
  all six safety premises hold simultaneously;
* **Summary publication withholding** (`summary_withheld_for_called_fp_formal`):
  no plain summary is published for a body that calls a function-pointer formal;
* **Path-join null-guard soundness** (`partial_guard_refuses`): joining
  `guarded_nonnull` by intersection ensures a formal guarded on only one branch
  is unguarded after the join and refuses fail-closed;
* **Local leak soundness** (`local_leak_still_detected`): an admitted callback
  invocation receives no tracked allocation and preserves all live local
  allocations, so an unfreed local allocation remains live at exit.
-/

namespace QCore.CalledFunctionPointerFormal

/-- The decision of `called_function_pointer_formal::decide`. -/
inductive CallDecision where
  | admit
  | refuseRebound
  | refuseVolatile
  | refuseUnguardedNull
  | refuseTrackedArgument
  | refuseTrackedDestination
  | refuseUnmodeledArgument
  deriving DecidableEq, Repr

/-- Pure decision function matching `called_function_pointer_formal::decide`. -/
def decide
    (rebound volatile unmodeledArg guardedNonnull trackedArg trackedDest : Bool) :
    CallDecision :=
  if volatile then .refuseVolatile
  else if rebound then .refuseRebound
  else if unmodeledArg then .refuseUnmodeledArgument
  else if !guardedNonnull then .refuseUnguardedNull
  else if trackedArg then .refuseTrackedArgument
  else if trackedDest then .refuseTrackedDestination
  else .admit

/-- Plain summary publication policy matching
`called_function_pointer_formal::summary_publication_allowed`. -/
def summaryPublicationAllowed (hasCalledFpFormal : Bool) : Bool :=
  !hasCalledFpFormal

/-- Bound 1-to-1 to Rust's `DECISION_VECTORS`. -/
def decisionVectors : List (Bool × Bool × Bool × Bool × Bool × Bool × CallDecision) :=
  [ (false, false, false, true,  false, false, .admit),
    (false, true,  false, true,  false, false, .refuseVolatile),
    (true,  true,  false, true,  false, false, .refuseVolatile),
    (true,  false, false, true,  false, false, .refuseRebound),
    (false, false, true,  true,  false, false, .refuseUnmodeledArgument),
    (false, false, false, false, false, false, .refuseUnguardedNull),
    (false, false, false, true,  true,  false, .refuseTrackedArgument),
    (false, false, false, true,  false, true,  .refuseTrackedDestination) ]

theorem decision_vectors_hold :
    decisionVectors.all (fun (r, v, u, g, ta, td, expected) =>
      decide r v u g ta td == expected) = true := by
  decide

theorem summary_withheld_for_called_fp_formal :
    summaryPublicationAllowed true = false := rfl

theorem admit_iff (r v u g ta td : Bool) :
    decide r v u g ta td = .admit ↔
      r = false ∧ v = false ∧ u = false ∧ g = true ∧ ta = false ∧ td = false := by
  cases r <;> cases v <;> cases u <;> cases g <;> cases ta <;> cases td <;> simp [decide]

theorem volatile_refuses (r u g ta td : Bool) :
    decide r true u g ta td = .refuseVolatile := by
  simp [decide]

theorem rebound_refuses (u g ta td : Bool) :
    decide true false u g ta td = .refuseRebound := by
  simp [decide]

theorem unmodeled_arg_refuses (g ta td : Bool) :
    decide false false true g ta td = .refuseUnmodeledArgument := by
  simp [decide]

theorem unguarded_null_refuses (ta td : Bool) :
    decide false false false false ta td = .refuseUnguardedNull := by
  simp [decide]

theorem tracked_arg_refuses (td : Bool) :
    decide false false false true true td = .refuseTrackedArgument := by
  simp [decide]

theorem tracked_dest_refuses :
    decide false false false true false true = .refuseTrackedDestination := by
  simp [decide]

/-- Joining two paths' `guarded_nonnull` facts by intersection. -/
def joinGuarded (g1 g2 : Bool) : Bool := g1 && g2

/-- A formal guarded on only one branch is unguarded after the join and refuses. -/
theorem partial_guard_refuses (ta td : Bool) :
    decide false false false (joinGuarded true false) ta td = .refuseUnguardedNull := by
  simp [joinGuarded, decide]

/-- Minimal resource state for local leak soundness: the list of currently live
local allocation sites. -/
structure LocalState where
  liveSites : List Nat
  deriving DecidableEq, Repr

/-- Transfer of an admitted callback invocation on `LocalState`: because no
tracked allocation is passed to the callback and no tracked destination is
overwritten, the set of live local allocations is preserved unchanged. -/
def transferAdmitted (s : LocalState) : LocalState := s

theorem admitted_callback_preserves_live_sites (s : LocalState) :
    (transferAdmitted s).liveSites = s.liveSites := rfl

/-- Local leak soundness: if a local allocation `site` is live before an
admitted callback invocation, it remains live afterwards and is still detected
at function exit. -/
theorem local_leak_still_detected (s : LocalState) (site : Nat)
    (hLive : site ∈ s.liveSites) :
    site ∈ (transferAdmitted s).liveSites := hLive

end QCore.CalledFunctionPointerFormal
