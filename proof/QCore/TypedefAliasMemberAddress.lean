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

import QCore.TypedefAggregateBase
import QCore.CallArgumentAccess

/-!
# Rule W44 reads `&B->F` through a base spelled with a struct alias (card FQ-21, gateway rule 61b)

The abstract rule implemented by
`crates/qcore-c-gateway/src/typedef_alias_member_address.rs`, with its hook in
`legacy_call_argument_access.rs` (`alias_member_read`, asked after the lexical
recogniser refused and only where the position admits a read, and in rule
12k's reclassification).

Rule W44 (`QCore.CallArgumentAccess`) takes the recogniser's answer for an
actual as a supplied `Shape`. For the member address `&B->F` (a non-pointer
member) its recogniser answered a scalar shape over `B` only when the shared declaration reader typed `B` as
`struct TAG *`, which it never does for a base spelled through a typedef that
defines its struct. Rule 61b supplies that type from rule 61's alias table
(`QCore.TypedefAggregateBase`, `aliasHead`): C11 6.7.8p3 makes the typedef name
a synonym for its type, so a base declared exactly `A * B` with an agreeing
alias has type `struct TAG *`.

Proved here:

* **The decision** admits only when every fact holds
  (`a_missing_fact_never_admits`, `every_fact_holds_when_admitted`); the shared
  `decision-vectors/1` rows are `QCore.Vectors.TypedefAliasMemberAddressVectors`.
* **The reading is the keyword spelling's**: under an agreeing alias the
  recogniser answers for the alias spelling exactly what it answers for
  `struct TAG *` (`an_admitted_base_reads_as_its_keyword_spelling`), so the
  base enters W44's typed-read obligation exactly as the keyword spelling's
  does (`the_obligation_is_the_keyword_spellings`), and never the
  pointer-valued second obligation (`a_member_address_is_never_pointer_valued`).
* **Every refusal is kept**: a refused alias, or a pointer member, recognises
  nothing
  (`a_refused_alias_keeps_the_refusal`, `an_unclassed_member_keeps_the_refusal`),
  so `CallArgumentAccess` never uses the actual
  (`a_refused_reading_is_never_a_candidate`); a position that admits no read is
  given no alias reading at all (`a_non_admitting_position_reads_no_alias`).

## What this is not

A model of the lexical reader or of Clang. That the Rust's token tests extract
the declarations faithfully, and that the Rust implements this model, is trust
boundary 28; the shared vectors bind the decision table.
-/

namespace QCore.TypedefAliasMemberAddress

open QCore.TypedefAggregateBase (CTy Decl aliasHead localType)
open QCore.CallArgumentAccess (Shape Position Actual)

/-! ## The decision -/

/-- The facts rule 61b decides one `&B->F` actual on (`AliasMemberFacts`). -/
structure Facts where
  aliasAgrees : Bool
  recordComplete : Bool
  exactSpelling : Bool
  unique : Bool
  sharedOpaque : Bool
  memberClassed : Bool
  deriving DecidableEq, Repr

/-- `typedef_alias_member_address::admits`. -/
def admits (f : Facts) : Bool :=
  f.aliasAgrees && f.recordComplete && f.exactSpelling && f.unique && f.sharedOpaque
    && f.memberClassed

/-- Every fact refuses on its own. -/
theorem a_missing_fact_never_admits (f : Facts)
    (h : f.aliasAgrees = false ∨ f.recordComplete = false ∨ f.exactSpelling = false ∨
      f.unique = false ∨ f.sharedOpaque = false ∨ f.memberClassed = false) :
    admits f = false := by
  rcases h with h | h | h | h | h | h <;> simp [admits, h]

/-- An admitted actual has every fact. -/
theorem every_fact_holds_when_admitted (f : Facts) (h : admits f = true) :
    f.aliasAgrees = true ∧ f.recordComplete = true ∧ f.exactSpelling = true ∧
      f.unique = true ∧ f.sharedOpaque = true ∧ f.memberClassed = true := by
  simp [admits] at h
  exact ⟨h.1.1.1.1.1, h.1.1.1.1.2, h.1.1.1.2, h.1.1.2, h.1.2, h.2⟩

/-! ## The recogniser -/

/-- W44's `&B->F` arm (`member_address`) over the base's declared type:
    recognised exactly when the base is `struct t *` and `F` is a non-pointer
    member of `t` (`classed t`, `addressable_field`). -/
def recognises (classed : String → Bool) : Option CTy → Bool
  | some (CTy.ptr (CTy.structT t)) => classed t
  | _ => false

/-- The shape the recogniser hands `QCore.CallArgumentAccess`: a scalar value
    carrying the base's typed read, as `member_address` answers for the
    keyword spelling. -/
def shapeOf (classed : String → Bool) (ty : Option CTy) (base : Nat) : Shape :=
  if recognises classed ty then .scalar [base] else .refused

/-- **The reading is the keyword spelling's**: under an agreeing alias naming
    `t`, the alias spelling `A * B` is recognised exactly as `struct t * B`. -/
theorem an_admitted_base_reads_as_its_keyword_spelling (env : List Decl) (a t : String)
    (h : aliasHead env a = some t) (classed : String → Bool) (base : Nat) :
    shapeOf classed (localType env a) base
      = shapeOf classed (some (CTy.ptr (CTy.structT t))) base := by
  rw [QCore.TypedefAggregateBase.an_admitted_local_is_the_struct_pointer env a t h]

/-- The base enters W44's typed-read obligation (`Shape.bases`) exactly when
    the member is a non-pointer member of the alias's struct, as for the
    keyword spelling. -/
theorem the_obligation_is_the_keyword_spellings (env : List Decl) (a t : String)
    (h : aliasHead env a = some t) (classed : String → Bool) (base : Nat) :
    (shapeOf classed (localType env a) base).bases
      = (if classed t then [base] else []) := by
  rw [an_admitted_base_reads_as_its_keyword_spelling env a t h]
  by_cases hm : classed t <;> simp [shapeOf, recognises, hm, Shape.bases]

/-- The value handed on is never a pointer read from memory: the second
    obligation (`Shape.pointerBases`) never names the base. -/
theorem a_member_address_is_never_pointer_valued (classed : String → Bool)
    (ty : Option CTy) (base : Nat) :
    (shapeOf classed ty base).pointerBases = [] := by
  unfold shapeOf
  split <;> rfl

/-- A refused alias supplies no type, so the actual stays refused. -/
theorem a_refused_alias_keeps_the_refusal (env : List Decl) (a : String)
    (h : aliasHead env a = none) (classed : String → Bool) (base : Nat) :
    shapeOf classed (localType env a) base = .refused := by
  simp [shapeOf, recognises, localType, QCore.TypedefAggregateBase.meaning, h]

/-- A pointer member's address (or a missing member) stays refused. -/
theorem an_unclassed_member_keeps_the_refusal (classed : String → Bool) (t : String)
    (hm : classed t = false) (base : Nat) :
    shapeOf classed (some (CTy.ptr (CTy.structT t))) base = .refused := by
  simp [shapeOf, recognises, hm]

/-- A refused shape is never a W44 candidate, whatever its position. -/
theorem a_refused_reading_is_never_a_candidate (p : Position) (access : Bool)
    (names : List Nat) : Actual.candidate ⟨p, access, .refused, names⟩ = false := by
  simp [Actual.candidate, Shape.recognised]

/-! ## Positions -/

/-- The alias table a position is given: the function's table where the
    position admits a read, none elsewhere (a release keeps its own route). -/
def aliasAt (p : Position) (tag : Option String) : Option String :=
  if p.admits then tag else none

/-- A position that admits no read (a custody position, an excess actual, an
    uncontracted callee) reads no alias. -/
theorem a_non_admitting_position_reads_no_alias (p : Position) (h : p.admits = false)
    (tag : Option String) : aliasAt p tag = none := by
  simp [aliasAt, h]

/-- Integration fix FQ6 (the FL-05 cast boundary, as for rule 61a's
    `QCore.TypedefAliasActual.an_uncast_statement_reads_no_alias`): a statement
    hook H-U (rule 12h (3)) lowers as its uncast spelling is given no
    member-address alias table, so a cast the typed actual reader refuses is
    never removed into an `&B->F` read through the alias
    (`legacy_cast_semantics.rs`, `uncast_value_statement`). A statement as
    spelled keeps the position's table. -/
def aliasIn (uncast : Bool) (p : Position) (tag : Option String) : Option String :=
  if uncast then none else aliasAt p tag

/-- An uncast statement reads no member-address alias, at every position. -/
theorem an_uncast_statement_reads_no_alias (p : Position) (tag : Option String) :
    aliasIn true p tag = none := by
  simp [aliasIn]

/-- A statement as spelled reads exactly the position's alias table. -/
theorem a_spelled_statement_reads_the_positions_alias (p : Position) (tag : Option String) :
    aliasIn false p tag = aliasAt p tag := by
  simp [aliasIn]

end QCore.TypedefAliasMemberAddress
