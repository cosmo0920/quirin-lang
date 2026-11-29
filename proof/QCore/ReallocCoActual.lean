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
# A reallocation handed its own object again (card FLB-SDS-REALLOC-CONTRACTS, rule 109)

The abstract rule implemented by `crates/qcore-c-gateway/src/realloc_co_actual.rs`
(`decide_co_actuals`, `co_actual_refused`) and its route-G hook
`legacy_realloc_co_actual.rs`, contract specification §C04.3.

`resource_return_reallocated(p, n)` says that a non-null return consumed `p`'s
object and a NULL one kept it, but not whether the callee reads its other
parameters before or after it frees that object. So a call one of whose other
actuals names a name bound to the reallocated object's identity is refused
(`Unknown`), never accused: the callee may read it first (`cfl_sds_cat`
tolerates a source inside the old object), and no declaration says either.

## The theorems

* `an_aliased_call_never_replaces`, `no_aliased_actual_changes_nothing`,
  `the_rule_never_admits_more`: the rule only turns a replacement into a
  refusal.
* `a_call_handing_the_callee_its_object_is_refused`,
  `the_reallocated_name_read_at_its_own_call_is_refused`,
  `a_safe_call_hands_the_callee_no_alias`,
  `an_unbound_reallocated_name_is_left_to_the_validation`: the replay.
* `co_actual_vectors_hold`, `co_actual_trace_vectors_hold`: the tables shared
  with Rust.

## What this is not

A model over abstract names and sites. That the gateway's co-actual names are
every identifier the call's other actuals mention outside a parenthesised
`sizeof` operand, other than a member name after `->` or `.` (whose base is
read), and that a name aliases the reallocated object when its
binding targets that identity, are review premises (trust boundary 28), pinned
by the shared vectors and
`crates/qcore-c-gateway/tests/slot_move_interior_borrow/flb_sds_contracts.rs`.
-/

namespace QCore.ReallocCoActual

/-- `realloc_co_actual::ReallocOutcome`. -/
inductive ReallocOutcome where
  | replace
  | refuse
  deriving DecidableEq, Repr

/-- `realloc_co_actual::decide_co_actuals`. -/
def decideCoActuals : ReallocOutcome → Bool → ReallocOutcome
  | .replace, true => .refuse
  | o, _ => o

theorem an_aliased_call_never_replaces (o : ReallocOutcome) :
    decideCoActuals o true ≠ .replace := by
  cases o <;> simp [decideCoActuals]

theorem no_aliased_actual_changes_nothing (o : ReallocOutcome) :
    decideCoActuals o false = o := by
  cases o <;> rfl

/-- The rule never admits what the reallocation's validation did not: its
outcome is the validation's, or a refusal. -/
theorem the_rule_never_admits_more (o : ReallocOutcome) (a : Bool) :
    decideCoActuals o a = o ∨ decideCoActuals o a = .refuse := by
  cases o <;> cases a <;> simp [decideCoActuals]

/-! ## The replay -/

/-- The identity a name is bound to after `bs` (a later binding replaces an
earlier one). -/
def bound (bs : List (Nat × Nat)) (n : Nat) : Option Nat :=
  bs.foldl (fun acc b => if b.1 == n then some b.2 else acc) none

/-- `realloc_co_actual::co_actual_refused`. -/
def refused (bs : List (Nat × Nat)) (p : Nat) (reads : List Nat) : Bool :=
  match bound bs p with
  | none => false
  | some s => reads.any (fun r => bound bs r == some s)

/-- **A call handing the callee a name of the reallocated object is refused.** -/
theorem a_call_handing_the_callee_its_object_is_refused (bs : List (Nat × Nat))
    (p s r : Nat) (reads : List Nat) (h : bound bs p = some s) (hr : r ∈ reads)
    (hb : bound bs r = some s) : refused bs p reads = true := by
  simp only [refused, h]
  exact List.any_eq_true.mpr ⟨r, hr, by simp [hb]⟩

/-- `flb_sds_cat(s, s, n)`: the reallocated name read at its own call. -/
theorem the_reallocated_name_read_at_its_own_call_is_refused (bs : List (Nat × Nat))
    (p s : Nat) (reads : List Nat) (h : bound bs p = some s) (hr : p ∈ reads) :
    refused bs p reads = true :=
  a_call_handing_the_callee_its_object_is_refused bs p s p reads h hr h

/-- **A call the rule does not refuse hands the callee no name of the object.** -/
theorem a_safe_call_hands_the_callee_no_alias (bs : List (Nat × Nat)) (p s : Nat)
    (reads : List Nat) (h : bound bs p = some s) (hsafe : refused bs p reads = false) :
    ∀ r ∈ reads, bound bs r ≠ some s := by
  intro r hr hb
  have := a_call_handing_the_callee_its_object_is_refused bs p s r reads h hr hb
  rw [this] at hsafe
  exact Bool.noConfusion hsafe

/-- An unbound reallocated name binds no identity: the reallocation's own
validation decides that call, and this rule adds nothing. -/
theorem an_unbound_reallocated_name_is_left_to_the_validation (bs : List (Nat × Nat))
    (p : Nat) (reads : List Nat) (h : bound bs p = none) : refused bs p reads = false := by
  simp [refused, h]

/-! ## Shared vectors -/

/-- `CO_ACTUAL_VECTORS` of `realloc_co_actual.rs`, row by row. -/
def coActualVectors : List (ReallocOutcome × Bool × ReallocOutcome) := [
  (.replace, false, .replace),
  (.replace, true, .refuse),
  (.refuse, false, .refuse),
  (.refuse, true, .refuse)
]

theorem co_actual_vectors_hold :
    coActualVectors.all (fun (o, a, r) => decideCoActuals o a == r) = true := by
  decide

/-- `CO_ACTUAL_TRACE_VECTORS`: the bindings, the reallocated name, the names
the other actuals read, and whether the call is refused. -/
def coActualTraceVectors : List (List (Nat × Nat) × Nat × List Nat × Bool) := [
  ([(0, 1)], 0, [0], true),
  ([(0, 1), (1, 1)], 0, [1], true),
  ([(0, 1), (1, 2)], 0, [1], false),
  ([(0, 1)], 0, [], false),
  ([(0, 1), (1, 1), (1, 2)], 0, [1], false),
  ([(1, 1)], 0, [1], false)
]

theorem co_actual_trace_vectors_hold :
    coActualTraceVectors.all (fun (bs, p, reads, r) => refused bs p reads == r) = true := by
  decide

end QCore.ReallocCoActual
