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

/-! Soundness model for Cycle 6 formal callback-registry delegation
(`legacy_callback_forward.rs::forwarded_registry_invocation`,
`legacy_callback_route.rs`):
when a helper function `H(..., p, ...)` declares
`resource_callback_registry_invoked(p, _, _, _)` (non-withdrawn) on an unchanged
formal `p`, and invokes a callee `C(..., p, ...)` whose own clause is also
`resource_callback_registry_invoked(p, _, _, _)` with only supplied (non-owned)
callback actuals, the registry obligation is soundly discharged at `H`'s callers
where the concrete registry holder is tracked. -/
namespace QCore.FormalCallbackRegistryDelegation

/-- Classification of a callback-registry clause on a callee. -/
inductive RegistryClauseKind where
  | invokeSuppliedOnly
  | invokeWithOwnedActual
  | registerOrMutate
  deriving DecidableEq, Repr

/-- Whether `H` may delegate a callee's registry clause on formal `p` to `H`'s
own callers. Requires:
1. callee clause is `invokeSuppliedOnly` (no owned actuals, no registration/mutation),
2. `H`'s own contract declares `invokeSuppliedOnly` on `p` and is not withdrawn,
3. `p` is never rebound in `H`'s body. -/
def canDelegate (calleeClause ownClause : RegistryClauseKind)
    (ownWithdrawn formalRebound : Bool) : Bool :=
  (calleeClause == .invokeSuppliedOnly)
    && (ownClause == .invokeSuppliedOnly)
    && !ownWithdrawn
    && !formalRebound

/-- Caller's abstract registry effect: invoking a delegated helper applies the
same callback-registry effect (e.g., frame-interior write) as directly invoking
the underlying callee. -/
inductive RegistryEffect where
  | none
  | invoked
  deriving DecidableEq, Repr

def composeEffect : RegistryEffect → RegistryEffect → RegistryEffect
  | .none, e => e
  | .invoked, _ => .invoked

/-- A withdrawn declaration on `H` never delegates (fail-closed). -/
theorem withdrawn_refuses_delegation (c o : RegistryClauseKind) (rebound : Bool) :
    canDelegate c o true rebound = false := by
  cases c <;> cases o <;> cases rebound <;> rfl

/-- A rebound formal parameter never delegates (fail-closed). -/
theorem rebound_refuses_delegation (c o : RegistryClauseKind) (withdrawn : Bool) :
    canDelegate c o withdrawn true = false := by
  cases c <;> cases o <;> cases withdrawn <;> rfl

/-- A callee that registers/mutates a registry or passes owned callback actuals
is never delegated (fail-closed). -/
theorem non_supplied_callee_refuses_delegation (o : RegistryClauseKind)
    (w r : Bool) :
    canDelegate .invokeWithOwnedActual o w r = false ∧
    canDelegate .registerOrMutate o w r = false := by
  cases o <;> cases w <;> cases r <;> decide

/-- When delegation is admitted, the caller's contract on `H` (`invoked`)
conservatively over-approximates any finite number of delegated invocations
inside `H` (`composeEffect .invoked .invoked = .invoked`). -/
theorem delegation_idempotent_at_caller :
    composeEffect .invoked .invoked = .invoked := by
  rfl

/-- Delegation succeeds iff both clauses are `invokeSuppliedOnly`, the enclosing
declaration is not withdrawn, and the formal is not rebound. -/
theorem delegation_exact (c o : RegistryClauseKind) (w r : Bool) :
    canDelegate c o w r = true ↔
      c = .invokeSuppliedOnly ∧ o = .invokeSuppliedOnly ∧ w = false ∧ r = false := by
  cases c <;> cases o <;> cases w <;> cases r <;> simp [canDelegate]

end QCore.FormalCallbackRegistryDelegation
