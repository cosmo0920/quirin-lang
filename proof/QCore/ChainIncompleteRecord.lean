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
# Member-chain resolution through incomplete records with isolated siblings (card W44-CHAIN-INCOMPLETE-RECORD)

The abstract rule implemented by
`crates/qcore-c-gateway/src/typed_field_access.rs` (`read_chain_record_body`,
`record_definition_is_chain_readable`, `chain_record_pointer_field`,
`chain_scalar_field`, and the `chain_*` accessors) and
`crates/qcore-c-gateway/src/indirect_chain_access.rs` (`parse_chain`,
`resolve_root_type`, `resolve_root_record_array`).

A single-definition, non-`union` `struct` whose only unreadable sibling members
are bitfields, function-pointer declarators, or non-colliding inline aggregates
is chain-readable for its cleanly typed, non-`volatile`, non-`_Atomic` links and
scalar leaves, while:

1. shared `recordComplete` (`record_definition_is_complete`) remains `false` so
   existing consumers keep their exact answers;
2. `union` records are never chain-readable;
3. missing (`definitions = 0`) and ambiguous (`definitions ≥ 2`) records are
   never chain-readable;
4. records with malformed bodies are never chain-readable;
5. accesses to bitfield, function-pointer, inline-aggregate, `volatile`/`_Atomic`,
   or colliding members themselves are always refused fail-closed.
-/

namespace QCore.ChainIncompleteRecord

/-- Record tag kind: `struct` or `union`. -/
inductive RecordKind where
  | struct_
  | union_
  deriving DecidableEq, Repr

/-- Structural status of a record body as read by the lexical record reader. -/
inductive BodyStatus where
  /-- Every top-level member declaration was read cleanly (or only
  function-pointer declarators were isolated under FB-LOOP-CHAIN-ACCESS-IDENTITY-BLOCKERS). -/
  | complete
  /-- Single `struct` body whose only unreadable siblings are bitfields,
  function-pointer declarators, or inline aggregates (`chain_members.is_some()`). -/
  | isolatedSiblings
  /-- Unbalanced braces/parentheses, `=` outside inline aggregates, unparsed
  parenthesised members, or unparseable declarators. -/
  | malformed
  deriving DecidableEq, Repr

/-- Summary of a record tag in a translation unit. -/
structure RecordDef where
  kind : RecordKind
  definitions : Nat
  body : BodyStatus
  deriving DecidableEq, Repr

/-- Per-member classification of a queried field name on a record. -/
inductive MemberClass where
  | scalar
  | recordPointer (pointee : Nat)
  | embeddedRecord (embedded : Nat)
  | pointer
  | bitfield
  | functionPointer
  | inlineAggregate
  | volatileOrAtomic
  | colliding
  | unknown
  deriving DecidableEq, Repr

/-- Shared `record_definition_is_complete`: unchanged from prior cards. -/
def recordComplete (r : RecordDef) : Bool :=
  r.kind == .struct_ && r.definitions == 1 && r.body == .complete

/-- Card W44-CHAIN-INCOMPLETE-RECORD: `record_definition_is_chain_readable`. -/
def recordChainReadable (r : RecordDef) : Bool :=
  r.kind == .struct_ && r.definitions == 1 &&
    (r.body == .complete || r.body == .isolatedSiblings)

/-- Chain pointer-link resolution (`chain_record_pointer_field`). -/
def chainLinkPointee (r : RecordDef) (m : MemberClass) : Option Nat :=
  if recordChainReadable r then
    match m with
    | .recordPointer p => some p
    | _ => none
  else
    none

/-- Chain scalar-leaf resolution (`chain_scalar_field`). -/
def chainLeafScalar (r : RecordDef) (m : MemberClass) : Bool :=
  if recordChainReadable r then
    match m with
    | .scalar => true
    | _ => false
  else
    false

/-- Chain embedded-struct step resolution (`chain_record_field`). -/
def chainEmbeddedRecord (r : RecordDef) (m : MemberClass) : Option Nat :=
  if recordChainReadable r then
    match m with
    | .embeddedRecord e => some e
    | _ => none
  else
    none

/-- Whether a member is admitted as either a chain pointer link or scalar leaf. -/
def chainStepAdmitted (r : RecordDef) (m : MemberClass) : Bool :=
  (chainLinkPointee r m).isSome || chainLeafScalar r m

/-! ## Soundness and preservation theorems -/

/-- Every complete record remains chain-readable (monotonicity over complete records). -/
theorem complete_implies_chain_readable (r : RecordDef) :
    recordComplete r = true → recordChainReadable r = true := by
  intro h
  unfold recordComplete at h
  unfold recordChainReadable
  cases hk : r.kind <;> cases hb : r.body <;> simp_all

/-- A single-definition `struct` with isolated bitfield/inline-aggregate siblings
is chain-readable while keeping shared `recordComplete = false`. -/
theorem isolated_siblings_preserves_incomplete (r : RecordDef)
    (hk : r.kind = .struct_) (hd : r.definitions = 1) (hb : r.body = .isolatedSiblings) :
    recordChainReadable r = true ∧ recordComplete r = false := by
  simp [recordChainReadable, recordComplete, hk, hd, hb]

/-- A `union` record is never chain-readable. -/
theorem union_never_chain_readable (r : RecordDef) (hu : r.kind = .union_) :
    recordChainReadable r = false := by
  simp [recordChainReadable, hu]

/-- A missing (`definitions = 0`) or ambiguous (`definitions ≥ 2`) record is
never chain-readable. -/
theorem ambiguous_never_chain_readable (r : RecordDef) (hneq : r.definitions ≠ 1) :
    recordChainReadable r = false := by
  simp [recordChainReadable, hneq]

/-- A record with a malformed body is never chain-readable. -/
theorem malformed_body_never_chain_readable (r : RecordDef) (hm : r.body = .malformed) :
    recordChainReadable r = false := by
  simp [recordChainReadable, hm]

/-- A `union` refuses both pointer links and scalar leaves. -/
theorem union_refuses_link_and_leaf (r : RecordDef) (m : MemberClass) (hu : r.kind = .union_) :
    chainLinkPointee r m = none ∧ chainLeafScalar r m = false ∧ chainStepAdmitted r m = false := by
  have h := union_never_chain_readable r hu
  simp [chainLinkPointee, chainLeafScalar, chainStepAdmitted, h]

/-- A missing or two-definition ambiguous record refuses both pointer links and scalar leaves. -/
theorem ambiguous_refuses_link_and_leaf (r : RecordDef) (m : MemberClass)
    (hneq : r.definitions ≠ 1) :
    chainLinkPointee r m = none ∧ chainLeafScalar r m = false ∧ chainStepAdmitted r m = false := by
  have h := ambiguous_never_chain_readable r hneq
  simp [chainLinkPointee, chainLeafScalar, chainStepAdmitted, h]

/-- Accessing a bitfield member itself is always refused. -/
theorem bitfield_refused_as_link_and_leaf (r : RecordDef) :
    chainLinkPointee r .bitfield = none ∧
    chainLeafScalar r .bitfield = false ∧
    chainStepAdmitted r .bitfield = false := by
  cases h : recordChainReadable r <;> simp [chainLinkPointee, chainLeafScalar, chainStepAdmitted, h]

/-- Accessing a function-pointer member itself is always refused. -/
theorem function_pointer_refused_as_link_and_leaf (r : RecordDef) :
    chainLinkPointee r .functionPointer = none ∧
    chainLeafScalar r .functionPointer = false ∧
    chainStepAdmitted r .functionPointer = false := by
  cases h : recordChainReadable r <;> simp [chainLinkPointee, chainLeafScalar, chainStepAdmitted, h]

/-- Accessing an inline-aggregate (anonymous/named union or struct) member itself is always refused. -/
theorem inline_aggregate_refused_as_link_and_leaf (r : RecordDef) :
    chainLinkPointee r .inlineAggregate = none ∧
    chainLeafScalar r .inlineAggregate = false ∧
    chainStepAdmitted r .inlineAggregate = false := by
  cases h : recordChainReadable r <;> simp [chainLinkPointee, chainLeafScalar, chainStepAdmitted, h]

/-- Accessing a `volatile` or `_Atomic` member is always refused. -/
theorem volatile_or_atomic_refused_as_link_and_leaf (r : RecordDef) :
    chainLinkPointee r .volatileOrAtomic = none ∧
    chainLeafScalar r .volatileOrAtomic = false ∧
    chainStepAdmitted r .volatileOrAtomic = false := by
  cases h : recordChainReadable r <;> simp [chainLinkPointee, chainLeafScalar, chainStepAdmitted, h]

/-- Accessing a member whose name collided with an anonymous aggregate or duplicate is always refused. -/
theorem colliding_member_refused_as_link_and_leaf (r : RecordDef) :
    chainLinkPointee r .colliding = none ∧
    chainLeafScalar r .colliding = false ∧
    chainStepAdmitted r .colliding = false := by
  cases h : recordChainReadable r <;> simp [chainLinkPointee, chainLeafScalar, chainStepAdmitted, h]

/-- On a single-definition `struct` with isolated siblings, a clean `struct P *`
link resolves to `some p` and a clean scalar leaf resolves to `true`. -/
theorem clean_link_and_scalar_admitted_with_isolated_siblings (r : RecordDef) (p : Nat)
    (hk : r.kind = .struct_) (hd : r.definitions = 1) (hb : r.body = .isolatedSiblings) :
    chainLinkPointee r (.recordPointer p) = some p ∧ chainLeafScalar r .scalar = true := by
  simp [chainLinkPointee, chainLeafScalar, recordChainReadable, hk, hd, hb]

/-! ## Non-vacuity witnesses -/

/-- Positive witness: single-definition struct with isolated siblings admits
a clean link and clean scalar leaf while keeping `recordComplete = false`. -/
theorem witness_isolated_siblings_admitted :
    let r : RecordDef := { kind := .struct_, definitions := 1, body := .isolatedSiblings }
    recordChainReadable r = true ∧
    recordComplete r = false ∧
    chainLinkPointee r (.recordPointer 2) = some 2 ∧
    chainLeafScalar r .scalar = true := by
  decide

/-- Negative witness: a `union` record refuses a clean scalar leaf. -/
theorem witness_union_refused :
    let u : RecordDef := { kind := .union_, definitions := 1, body := .complete }
    recordChainReadable u = false ∧ chainLeafScalar u .scalar = false := by
  decide

/-- Negative witness: a two-definition ambiguous `struct` refuses a clean link. -/
theorem witness_two_def_refused :
    let d : RecordDef := { kind := .struct_, definitions := 2, body := .complete }
    recordChainReadable d = false ∧ chainLinkPointee d (.recordPointer 1) = none := by
  decide

/-- Negative witness: accessing a bitfield member on a chain-readable struct refuses. -/
theorem witness_bitfield_access_refused :
    let r : RecordDef := { kind := .struct_, definitions := 1, body := .isolatedSiblings }
    recordChainReadable r = true ∧ chainStepAdmitted r .bitfield = false := by
  decide

/-- Negative witness: accessing a `volatile`/`_Atomic` member on a chain-readable struct refuses. -/
theorem witness_volatile_access_refused :
    let r : RecordDef := { kind := .struct_, definitions := 1, body := .isolatedSiblings }
    recordChainReadable r = true ∧ chainStepAdmitted r .volatileOrAtomic = false := by
  decide

end QCore.ChainIncompleteRecord
