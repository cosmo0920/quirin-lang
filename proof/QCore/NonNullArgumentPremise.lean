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

import QCore.NullPointerConstantPremise

/-!
# The non-null arm of a pointer premise (card FQ-35, `OPENSSL-NONNULL-ARGUMENT-PREMISE`)

Contract specification §C04.5 bounded a declaration to the arm where a
pointer argument is a null pointer constant. `X509_NAME_oneline(a, buf, size)`
allocates when `buf` is NULL and returns `buf` otherwise, and its callers pass
arrays, so the arm worth declaring is the other one. The premise
`requires resource_literal_argument(p, nonnull);` bounds a declaration to
call sites whose actual at the pointer parameter `p` structurally designates
an object: the name of an array object, or `&name`. Every other actual (a
pointer value, a member, a call's result, a cast, a null pointer constant)
withdraws the declaration, exactly as an unmet literal does.

`crates/qcore-c-gateway/src/legacy_literal_premise.rs` classifies an actual
(`classify_nonnull_actual`: the Clang AST says every reference to the name is
an array `VarDecl`, or the tokens are `& name`). The classifier is a
parameter here (`classify`), because spelling and AST reading are the Rust's
and are pinned by its unit tests (trust boundary 28). The C semantics the arm
rests on is a hypothesis of the soundness theorem, named where it is used:
an array object converts to a pointer to its first element (C11 6.3.2.1p3),
the address of an object or function is a pointer to it (C11 6.5.3.2p3), and
such a pointer compares unequal to a null pointer (C11 6.3.2.3p3).

## What is proved

* A literal premise is decided exactly as before
  (`a_literal_premise_is_unchanged`).
* The arm is met only where the actual is classified as an array object or an
  address (`a_met_arm_designates_an_object`), so, under the C semantics
  above, only where the actual is non-null (`a_met_arm_is_never_null`).
* Fail-closed: an actual classified as anything else, a missing actual, and a
  scalar parameter never meet it (`an_unclassified_actual_withdraws`,
  `a_missing_actual_withdraws`, `a_scalar_parameter_withdraws`).
* The two arms are disjoint: when the classifier reads no null pointer
  constant as an object, no actual meets both the non-null arm and a
  null-constant premise on the same parameter
  (`the_two_arms_are_disjoint`).
* The premise still never alters a declaration, and a poisoned environment
  applies nothing (`an_applied_contract_is_still_the_declared_one`,
  `a_poisoned_environment_still_applies_nothing`).
* Non-vacuity (`the_arm_is_met_by_an_array_and_an_address_only`).
-/

namespace QCore.NonNullArgumentPremise

open QCore.LiteralArgumentPremise
open QCore.NullPointerConstantPremise

/-- What a call-site actual structurally designates
(`legacy_literal_premise::NonNullActual`). -/
inductive ActualClass where
  | arrayObject
  | addressOf
  | other
  deriving DecidableEq, Repr

/-- The arm's decision on one classified actual
(`legacy_literal_premise::nonnull_arm_admits`). -/
def admits (pointer : Bool) (actual : ActualClass) : Bool :=
  pointer && (actual == .arrayObject || actual == .addressOf)

/-- A premise: a literal one (with its pointer-ness), or the non-null arm. -/
structure NPremise where
  premise : PPremise
  nonnull : Bool
  deriving DecidableEq, Repr

/-- The decision: the non-null arm reads only the classifier; every other
premise is decided as `QCore.NullPointerConstantPremise` decides it. -/
def satisfiesN (isVoidNull : Tokens → Bool) (classify : Tokens → ActualClass)
    (arguments : List Tokens) (p : NPremise) : Bool :=
  if p.nonnull then
    match arguments[p.premise.premise.index]? with
    | some actual => admits p.premise.pointer (classify actual)
    | none => false
  else satisfiesP isVoidNull arguments p.premise

theorem a_literal_premise_is_unchanged (v : Tokens → Bool) (c : Tokens → ActualClass)
    (arguments : List Tokens) (p : NPremise) (h : p.nonnull = false) :
    satisfiesN v c arguments p = satisfiesP v arguments p.premise := by
  simp [satisfiesN, h]

theorem a_met_arm_designates_an_object (v : Tokens → Bool) (c : Tokens → ActualClass)
    (arguments : List Tokens) (p : NPremise) (hn : p.nonnull = true)
    (h : satisfiesN v c arguments p = true) :
    ∃ actual, arguments[p.premise.premise.index]? = some actual
      ∧ p.premise.pointer = true
      ∧ (c actual = .arrayObject ∨ c actual = .addressOf) := by
  unfold satisfiesN at h
  simp only [hn, ite_true] at h
  cases ha : arguments[p.premise.premise.index]? with
  | none => simp [ha] at h
  | some actual =>
    simp only [ha, admits, Bool.and_eq_true, Bool.or_eq_true, beq_iff_eq] at h
    exact ⟨actual, rfl, h.1, h.2⟩

/-- A run-time pointer value: null, or the address of some object. -/
inductive Pointer where
  | null
  | object (address : Nat)
  deriving DecidableEq, Repr

/-- **Soundness.** Under the C semantics of the two shapes (hypothesis `hc`:
an actual classified as an array object or an address evaluates to a
pointer to an object), a met non-null arm has a non-null actual. -/
theorem a_met_arm_is_never_null (v : Tokens → Bool) (c : Tokens → ActualClass)
    (eval : Tokens → Pointer)
    (hc : ∀ t, (c t = .arrayObject ∨ c t = .addressOf) → eval t ≠ .null)
    (arguments : List Tokens) (p : NPremise) (hn : p.nonnull = true)
    (h : satisfiesN v c arguments p = true) :
    ∃ actual, arguments[p.premise.premise.index]? = some actual ∧ eval actual ≠ .null := by
  obtain ⟨actual, ha, _, hk⟩ := a_met_arm_designates_an_object v c arguments p hn h
  exact ⟨actual, ha, hc actual hk⟩

theorem an_unclassified_actual_withdraws (v : Tokens → Bool) (c : Tokens → ActualClass)
    (arguments : List Tokens) (p : NPremise) (hn : p.nonnull = true) (actual : Tokens)
    (ha : arguments[p.premise.premise.index]? = some actual) (hk : c actual = .other) :
    satisfiesN v c arguments p = false := by
  simp [satisfiesN, hn, ha, hk, admits]

theorem a_missing_actual_withdraws (v : Tokens → Bool) (c : Tokens → ActualClass)
    (arguments : List Tokens) (p : NPremise) (hn : p.nonnull = true)
    (ha : arguments[p.premise.premise.index]? = none) :
    satisfiesN v c arguments p = false := by
  simp [satisfiesN, hn, ha]

theorem a_scalar_parameter_withdraws (v : Tokens → Bool) (c : Tokens → ActualClass)
    (arguments : List Tokens) (p : NPremise) (hn : p.nonnull = true)
    (hp : p.premise.pointer = false) :
    satisfiesN v c arguments p = false := by
  unfold satisfiesN
  simp only [hn, ite_true]
  cases arguments[p.premise.premise.index]? <;> simp [admits, hp]

/-- **Disjointness.** If the classifier reads neither the literal `0` nor a
`(void *) 0` spelling as an object (`hz`), no actual meets both the non-null
arm and a literal premise of `0` on the same parameter: no call reads both
arms' declarations. -/
theorem the_two_arms_are_disjoint (v : Tokens → Bool) (c : Tokens → ActualClass)
    (hz : ∀ t, (t = [0] ∨ v t = true) → c t = .other)
    (arguments : List Tokens) (index : Nat) (pointer : Bool)
    (hnull : satisfiesN v c arguments ⟨⟨⟨index, [0]⟩, pointer⟩, false⟩ = true) :
    satisfiesN v c arguments ⟨⟨⟨index, [0]⟩, pointer⟩, true⟩ = false := by
  cases ha : arguments[index]? with
  | none => simp [satisfiesN, ha]
  | some actual =>
    have hk : c actual = .other := by
      apply hz
      simp [satisfiesN, satisfiesP, satisfies, ha] at hnull
      rcases hnull with h | h
      · exact Or.inl h
      · exact Or.inr h.2
    simp [satisfiesN, ha, hk, admits]

/-- An environment whose premises may be non-null arms. -/
structure NEnvironment where
  contracts : Name → Option Contract
  premises : Name → List NPremise
  poisoned : Bool

def unmetN (v : Tokens → Bool) (c : Tokens → ActualClass) (e : NEnvironment) (call : Call) :
    Bool :=
  e.poisoned || (e.premises call.callee).any (fun p => !satisfiesN v c call.arguments p)

def appliedN (v : Tokens → Bool) (c : Tokens → ActualClass) (e : NEnvironment) (call : Call) :
    Option Contract :=
  if unmetN v c e call then none else e.contracts call.callee

theorem an_applied_contract_is_still_the_declared_one (v : Tokens → Bool)
    (c : Tokens → ActualClass) {e : NEnvironment} {call : Call} {k : Contract}
    (h : appliedN v c e call = some k) : e.contracts call.callee = some k := by
  unfold appliedN at h
  split at h
  · exact absurd h (by simp)
  · exact h

theorem a_poisoned_environment_still_applies_nothing (v : Tokens → Bool)
    (c : Tokens → ActualClass) {e : NEnvironment} {call : Call} (h : e.poisoned = true) :
    appliedN v c e call = none := by
  unfold appliedN unmetN; simp [h]

/-- Token code 8 stands for an array object's name, 9 for `&name`. -/
def classifier (t : Tokens) : ActualClass :=
  if t == [8] then .arrayObject else if t == [9] then .addressOf else .other

theorem the_arm_is_met_by_an_array_and_an_address_only :
    satisfiesN recogniser classifier [[1], [8]] ⟨⟨⟨1, [0]⟩, true⟩, true⟩ = true
      ∧ satisfiesN recogniser classifier [[1], [9]] ⟨⟨⟨1, [0]⟩, true⟩, true⟩ = true
      ∧ satisfiesN recogniser classifier [[1], [3]] ⟨⟨⟨1, [0]⟩, true⟩, true⟩ = false
      ∧ satisfiesN recogniser classifier [[1], [0]] ⟨⟨⟨1, [0]⟩, true⟩, true⟩ = false
      ∧ satisfiesN recogniser classifier [[1], [7]] ⟨⟨⟨1, [0]⟩, true⟩, true⟩ = false
      ∧ satisfiesN recogniser classifier [[1], [8]] ⟨⟨⟨1, [0]⟩, false⟩, true⟩ = false
      ∧ satisfiesN recogniser classifier [[1]] ⟨⟨⟨1, [0]⟩, true⟩, true⟩ = false := by
  decide

end QCore.NonNullArgumentPremise
