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
# Rule W44 reads `B->F` through a base spelled with a struct alias (card FQ-12, gateway rule 61a)

The abstract rule implemented by
`crates/qcore-c-gateway/src/typedef_alias_actual.rs`, with its hook in
`legacy_call_argument_access.rs` (`pointer_read`'s `B->F` arm, and the
admitting-position choice in `candidate_arguments`).

Rule W44 (`QCore.CallArgumentAccess`) takes the recogniser's answer for an
actual as a supplied `Shape`. For `B->F` its recogniser answered a pointer read
only when the shared declaration reader typed `B` as `struct TAG *`, which it
never does for a base spelled through a typedef that defines its struct. Rule
61a supplies that type from rule 61's alias table (`QCore.TypedefAggregateBase`,
`aliasHead`): C11 6.7.8p3 makes the typedef name a synonym for its type, so a
base declared exactly `A * B` with an agreeing alias has type `struct TAG *`.

Proved here:

* **The decision** admits only when every fact holds
  (`a_missing_fact_never_admits`, `every_fact_holds_when_admitted`); the shared
  `decision-vectors/1` rows are `QCore.Vectors.TypedefAliasActualVectors`.
* **The reading is the keyword spelling's**: under an agreeing alias the
  recogniser answers for the alias spelling exactly what it answers for
  `struct TAG *` (`an_admitted_base_reads_as_its_keyword_spelling`), so the
  base enters W44's typed-read obligation exactly as the keyword spelling's
  does (`the_obligation_is_the_keyword_spellings`).
* **Every refusal is kept**: a refused alias, or a member that is not a pointer
  member, recognises nothing (`a_refused_alias_keeps_the_refusal`,
  `a_non_pointer_member_keeps_the_refusal`), so `CallArgumentAccess` never uses
  the actual (`a_refused_reading_is_never_a_candidate`); a position that admits
  no read is given no alias reading at all
  (`a_non_admitting_position_reads_no_alias`), and neither is a statement
  hook H-U lowers as its uncast spelling (`an_uncast_statement_reads_no_alias`,
  the FL-05 cast boundary).

## What this is not

A model of the lexical reader or of Clang. That the Rust's token tests extract
the declarations faithfully, and that the Rust implements this model, is trust
boundary 28; the shared vectors bind the decision table.
-/

namespace QCore.TypedefAliasActual

open QCore.TypedefAggregateBase (CTy Decl aliasHead localType)
open QCore.CallArgumentAccess (Shape Position Actual)

/-! ## The decision -/

/-- The facts rule 61a decides one `B->F` actual on (`AliasBaseFacts`). -/
structure Facts where
  aliasAgrees : Bool
  recordComplete : Bool
  exactSpelling : Bool
  unique : Bool
  sharedOpaque : Bool
  pointerMember : Bool
  deriving DecidableEq, Repr

/-- `typedef_alias_actual::admits`. -/
def admits (f : Facts) : Bool :=
  f.aliasAgrees && f.recordComplete && f.exactSpelling && f.unique && f.sharedOpaque
    && f.pointerMember

/-- Every fact refuses on its own. -/
theorem a_missing_fact_never_admits (f : Facts)
    (h : f.aliasAgrees = false ∨ f.recordComplete = false ∨ f.exactSpelling = false ∨
      f.unique = false ∨ f.sharedOpaque = false ∨ f.pointerMember = false) :
    admits f = false := by
  rcases h with h | h | h | h | h | h <;> simp [admits, h]

/-- An admitted actual has every fact. -/
theorem every_fact_holds_when_admitted (f : Facts) (h : admits f = true) :
    f.aliasAgrees = true ∧ f.recordComplete = true ∧ f.exactSpelling = true ∧
      f.unique = true ∧ f.sharedOpaque = true ∧ f.pointerMember = true := by
  simp [admits] at h
  exact ⟨h.1.1.1.1.1, h.1.1.1.1.2, h.1.1.1.2, h.1.1.2, h.1.2, h.2⟩

/-! ## The recogniser -/

/-- W44's `B->F` arm over the base's declared type: a pointer read exactly when
    the base is `struct t *` and `F` is a pointer member of `t`. -/
def recognises (pointerMember : String → Bool) : Option CTy → Bool
  | some (CTy.ptr (CTy.structT t)) => pointerMember t
  | _ => false

/-- The shape the recogniser hands `QCore.CallArgumentAccess` for `B->F`
    (`base` the base's name, `place` the actual's own place). -/
def shapeOf (pointerMember : String → Bool) (ty : Option CTy) (base place : Nat) : Shape :=
  if recognises pointerMember ty then .pointer (some base) (some place) else .refused

/-- **The reading is the keyword spelling's**: under an agreeing alias naming
    `t`, the alias spelling `A * B` is recognised exactly as `struct t * B`. -/
theorem an_admitted_base_reads_as_its_keyword_spelling (env : List Decl) (a t : String)
    (h : aliasHead env a = some t) (pointerMember : String → Bool) (base place : Nat) :
    shapeOf pointerMember (localType env a) base place
      = shapeOf pointerMember (some (CTy.ptr (CTy.structT t))) base place := by
  rw [QCore.TypedefAggregateBase.an_admitted_local_is_the_struct_pointer env a t h]

/-- The base enters W44's obligation (`Shape.bases`, the typed read; and
    `Shape.pointerBases`, the second obligation) exactly when the member is a
    pointer member of the alias's struct, as for the keyword spelling. -/
theorem the_obligation_is_the_keyword_spellings (env : List Decl) (a t : String)
    (h : aliasHead env a = some t) (pointerMember : String → Bool) (base place : Nat) :
    (shapeOf pointerMember (localType env a) base place).bases
        = (if pointerMember t then [base] else []) ∧
      (shapeOf pointerMember (localType env a) base place).pointerBases
        = (if pointerMember t then [base] else []) := by
  rw [an_admitted_base_reads_as_its_keyword_spelling env a t h]
  by_cases hm : pointerMember t <;>
    simp [shapeOf, recognises, hm, Shape.bases, Shape.pointerBases]

/-- A refused alias supplies no type, so the actual stays refused. -/
theorem a_refused_alias_keeps_the_refusal (env : List Decl) (a : String)
    (h : aliasHead env a = none) (pointerMember : String → Bool) (base place : Nat) :
    shapeOf pointerMember (localType env a) base place = .refused := by
  simp [shapeOf, recognises, localType, QCore.TypedefAggregateBase.meaning, h]

/-- A member that is not a pointer member stays refused. -/
theorem a_non_pointer_member_keeps_the_refusal (pointerMember : String → Bool) (t : String)
    (hm : pointerMember t = false) (base place : Nat) :
    shapeOf pointerMember (some (CTy.ptr (CTy.structT t))) base place = .refused := by
  simp [shapeOf, recognises, hm]

/-- A refused shape is never a W44 candidate, whatever its position. -/
theorem a_refused_reading_is_never_a_candidate (p : Position) (access : Bool) (names : List Nat) :
    Actual.candidate ⟨p, access, .refused, names⟩ = false := by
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

/-- Integration fix (FL-05 cast boundary): the alias table a statement is
    given. A statement hook H-U (rule 12h (3)) lowers as its uncast spelling
    is given none, so a cast the typed actual reader refuses (rule 10k's FL-05
    amendment: a `punned-view`, a `union` pointee) is never removed into a
    `B->F` read through the alias (`legacy_cast_semantics.rs`,
    `uncast_value_statement`). A statement as spelled keeps the position's
    table. -/
def aliasIn (uncast : Bool) (p : Position) (tag : Option String) : Option String :=
  if uncast then none else aliasAt p tag

/-- An uncast statement reads no alias, at every position. -/
theorem an_uncast_statement_reads_no_alias (p : Position) (tag : Option String) :
    aliasIn true p tag = none := by
  simp [aliasIn]

/-- A statement as spelled reads exactly the position's alias table. -/
theorem a_spelled_statement_reads_the_positions_alias (p : Position) (tag : Option String) :
    aliasIn false p tag = aliasAt p tag := by
  simp [aliasIn]

/-! ## A partly read struct (rule 61a (2)) -/

/-- One member declaration anywhere in a struct body, nested and anonymous
    members included: its name, whether it is declared at the body's top level,
    and whether its declaration is exactly `T * F` (one star, no qualifier,
    array, parenthesis or width). -/
structure Member where
  name : String
  topLevel : Bool
  exactPointer : Bool
  deriving DecidableEq, Repr

/-- `top_level_pointer_members`: `F` is spelled by exactly one member
    declaration of the whole body, and that one is a top-level `T * F`. -/
def readsPointer (body : List Member) (f : String) : Bool :=
  (body.filter (fun m => m.name == f)).length == 1 &&
    body.any (fun m => m.name == f && m.topLevel && m.exactPointer)

/-- **The member read is the one `B->F` designates**: every member of the body
    that answers to `F` (a nested anonymous member's included, C11 6.7.2.1p13)
    is the top-level pointer member read. -/
theorem a_read_member_is_the_designated_pointer (body : List Member) (f : String)
    (h : readsPointer body f = true) :
    ∀ m ∈ body, m.name = f → m.topLevel = true ∧ m.exactPointer = true := by
  simp only [readsPointer, Bool.and_eq_true, beq_iff_eq, List.any_eq_true] at h
  obtain ⟨hlen, w, hw, hwp⟩ := h
  obtain ⟨x, hx⟩ := List.length_eq_one_iff.mp hlen
  intro m hm hname
  have hmf : m ∈ body.filter (fun m => m.name == f) :=
    List.mem_filter.mpr ⟨hm, by simp [hname]⟩
  have hwf : w ∈ body.filter (fun m => m.name == f) :=
    List.mem_filter.mpr ⟨hw, by simp [hwp.1.1]⟩
  rw [hx, List.mem_singleton] at hmf hwf
  rw [hmf, ← hwf]
  exact ⟨hwp.1.2, hwp.2⟩

/-- A name two member declarations spell (a nested or anonymous member beside
    the top-level one) is never read. -/
theorem a_name_spelled_twice_is_never_read (body : List Member) (f : String)
    (h : 2 ≤ (body.filter (fun m => m.name == f)).length) : readsPointer body f = false := by
  simp only [readsPointer, Bool.and_eq_false_iff, beq_eq_false_iff_ne]
  exact Or.inl (by omega)

/-- A member declared only inside a nested definition is never read. -/
theorem a_nested_member_is_never_read (body : List Member) (f : String)
    (h : ∀ m ∈ body, m.name = f → m.topLevel = false) : readsPointer body f = false := by
  cases hr : readsPointer body f with
  | false => rfl
  | true =>
    simp only [readsPointer, Bool.and_eq_true, List.any_eq_true] at hr
    obtain ⟨_, w, hw, hwp⟩ := hr
    simp only [beq_iff_eq] at hwp
    have := h w hw hwp.1.1
    rw [this] at hwp
    exact absurd hwp.1.2 (by simp)

/-! ## Keyword-spelled base of a partly read struct (CG10-W44-NESTED-RECORD-KEYWORD-BASE) -/

/-- The facts deciding whether rule W44's `B->F` arm reads a top-level pointer
    member through a keyword-spelled `struct TAG *` base whose body the shared
    record reader did not read completely (`KeywordPartialFacts`). -/
structure KeywordPartialFacts where
  sharedRecordPointer : Bool
  sharedBodyIncomplete : Bool
  uniqueStructDefinition : Bool
  topLevelPointerMember : Bool
  positionAdmits : Bool
  deriving DecidableEq, Repr

/-- `typedef_alias_actual::admits_keyword_partial`. -/
def admitsKeywordPartial (f : KeywordPartialFacts) : Bool :=
  f.sharedRecordPointer && f.sharedBodyIncomplete && f.uniqueStructDefinition
    && f.topLevelPointerMember && f.positionAdmits

/-- Every keyword-partial fact refuses on its own. -/
theorem a_missing_keyword_partial_fact_never_admits (f : KeywordPartialFacts)
    (h : f.sharedRecordPointer = false ∨ f.sharedBodyIncomplete = false ∨
      f.uniqueStructDefinition = false ∨ f.topLevelPointerMember = false ∨
      f.positionAdmits = false) :
    admitsKeywordPartial f = false := by
  rcases h with h | h | h | h | h <;> simp [admitsKeywordPartial, h]

/-- An admitted keyword-partial read has every fact. -/
theorem every_keyword_partial_fact_holds_when_admitted (f : KeywordPartialFacts)
    (h : admitsKeywordPartial f = true) :
    f.sharedRecordPointer = true ∧ f.sharedBodyIncomplete = true ∧
      f.uniqueStructDefinition = true ∧ f.topLevelPointerMember = true ∧
      f.positionAdmits = true := by
  simp [admitsKeywordPartial] at h
  exact ⟨h.1.1.1.1, h.1.1.1.2, h.1.1.2, h.1.2, h.2⟩

/-- The partial-record body available to a keyword-spelled base at position `p`
    in a statement (`uncast = true` for hook H-U's uncast lowering). -/
def keywordPartialIn (uncast : Bool) (p : Position) (body : Option (List Member)) :
    Option (List Member) :=
  if uncast || !p.admits then none else body

/-- Combined pointer-member predicate for a keyword-spelled `struct TAG *` base:
    when the shared record reader read `TAG`'s body completely
    (`sharedComplete = true`), its answer is sole authority and `partial` is
    never consulted; otherwise `partial` supplies rule 61a (2)'s `readsPointer`. -/
def keywordPointerMember (sharedComplete sharedPointerMember : Bool)
    (partialBody : Option (List Member)) (f : String) : Bool :=
  if sharedComplete then sharedPointerMember
  else sharedPointerMember || match partialBody with
    | some body => readsPointer body f
    | none => false

/-- A completely read struct keeps the shared reader's answer verbatim. -/
theorem a_complete_struct_keeps_the_shared_pointer_member_answer
    (sharedPM : Bool) (partialBody : Option (List Member)) (f : String) :
    keywordPointerMember true sharedPM partialBody f = sharedPM := by
  simp [keywordPointerMember]

/-- When a keyword-spelled base of an incompletely read struct is admitted via
    rule 61a (2)'s partial body, every member answering to `f` is that
    top-level pointer member. -/
theorem a_keyword_partial_read_is_the_designated_pointer
    (body : List Member) (f : String)
    (h : keywordPointerMember false false (some body) f = true) :
    ∀ m ∈ body, m.name = f → m.topLevel = true ∧ m.exactPointer = true := by
  simp [keywordPointerMember] at h
  exact a_read_member_is_the_designated_pointer body f h

/-- A non-admitting position (custody, release, beyond, uncontracted) reads no
    partial record for a keyword-spelled base, keeping the refusal. -/
theorem a_keyword_partial_read_at_non_admitting_position_is_refused
    (uncast : Bool) (p : Position) (hp : p.admits = false)
    (body : Option (List Member)) (f : String) (t : String) (base place : Nat) :
    shapeOf (fun _ => keywordPointerMember false false (keywordPartialIn uncast p body) f)
      (some (CTy.ptr (CTy.structT t))) base place = .refused := by
  simp [shapeOf, recognises, keywordPointerMember, keywordPartialIn, hp]

/-- Hook H-U's uncast lowering reads no partial record for a keyword-spelled
    base, preserving the FL-05 cast boundary. -/
theorem a_keyword_partial_read_in_uncast_statement_is_refused
    (p : Position) (body : Option (List Member)) (f : String) (t : String) (base place : Nat) :
    shapeOf (fun _ => keywordPointerMember false false (keywordPartialIn true p body) f)
      (some (CTy.ptr (CTy.structT t))) base place = .refused := by
  simp [shapeOf, recognises, keywordPointerMember, keywordPartialIn]

/-- An incomplete, duplicate, or union struct (`partialBody = none`) keeps the
    refusal and is never a W44 candidate. -/
theorem an_incomplete_or_union_keyword_base_keeps_the_refusal
    (p : Position) (access : Bool) (names : List Nat)
    (f t : String) (base place : Nat) :
    Actual.candidate ⟨p, access,
      shapeOf (fun _ => keywordPointerMember false false none f)
        (some (CTy.ptr (CTy.structT t))) base place,
      names⟩ = false := by
  simp [shapeOf, recognises, keywordPointerMember, Actual.candidate, Shape.recognised]

/-- An admitted keyword-partial read carries the same W44 base obligations
    (`Shape.bases` for W43's typed read, `Shape.pointerBases` for W44's
    `ArgumentReads` sub-custody check) as any `struct TAG *` pointer read. -/
theorem a_keyword_partial_read_carries_w44_base_obligations
    (body : List Member) (f t : String) (base place : Nat)
    (h : keywordPointerMember false false (some body) f = true) :
    (shapeOf (fun _ => keywordPointerMember false false (some body) f)
      (some (CTy.ptr (CTy.structT t))) base place).bases = [base] ∧
    (shapeOf (fun _ => keywordPointerMember false false (some body) f)
      (some (CTy.ptr (CTy.structT t))) base place).pointerBases = [base] := by
  simp [shapeOf, recognises, h, Shape.bases, Shape.pointerBases]

end QCore.TypedefAliasActual
