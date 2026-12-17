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

import QCore.PublicationCustody

/-!
# Every continued-access publication store, wherever it stands (card FQ-78)

Follow-up `W47-PUBLICATION-NESTED-STORE-READER` (gateway rule 10, amended).
`publication::indirect_publications` read a continued-access store into an
object that outlives the call (`g.f = p`, `g->f = p`, `g[i] = p`; card
`CTWIN-RESIDUALS`, `QCore.PublicationCustody`) only from a statement that
*starts* with its destination, at the statement's first top-level `=`. A store
nested in a condition or loop header, a `for` clause, a comma or `?:` operand,
the body of an unbraced `if`, `else` or `do`, a labelled statement, a `*g`
dereference, or spelled through a parenthesised or cast base, was not read.

The direction was fail-closed: the record only ever withdraws a residual
`violation` claim at a statement already refused
(`the_indirect_record_never_certifies`), so a missed store kept an unvalidated
`Leak` and could never add a `Safe`. The amended reader keeps the statement
reading and adds rule 10o's token reader
(`lexical_nested_assignment::member_stores`): a modeled base (the leading name,
or the one name of a parenthesised base) decides by itself; a base it does not
model (a cast, a call's result, a parenthesised dereference) is **refused, not
admitted** — read as a publication into the first destination its spelling
names outside a member position.

Proved here: the amended reading keeps every statement record; the statement
reading misses a nested store; a modeled base is read exactly when it outlives
the call; an unmodeled base naming a destination is refused; every record
still never certifies, and withdraws a published identity's leak claim; merged
same-line records keep every source. Faithful token extraction (which shape a
spelling is, which names stand outside member positions) and the Rust-to-Lean
correspondence are review premises (standing constraint 28); the generated
vector theorem binds the shape table, which the Rust test
`publication_nested_store_reader_vectors_hold` drives through
`indirect_publications`.
-/

namespace QCore.PublicationNestedStoreReader

open QCore.PublicationCustody

/-- Where a continued-access store stands in its `;{}` statement. -/
inductive Position where
  /-- The statement's first top-level `=`. -/
  | statementFirst
  /-- Anywhere else: a condition, a loop header, a `for` clause, a comma or
      `?:` operand, an unbraced body, after a label. -/
  | nested
deriving DecidableEq, Repr

/-- The store's base, as the reader sees it. -/
inductive Base where
  /-- The destination's leading name, or the one name of a parenthesised
      base. -/
  | modeled (n : Name)
  /-- A cast, a call's result or a parenthesised dereference: the names its
      spelling carries outside a member position. -/
  | unmodeled (names : List Name)
deriving DecidableEq, Repr

/-- One continued-access store. -/
structure Store where
  position : Position
  /-- The statement starts with the base name, followed by `.`, `[` or `->`:
      the one spelling the statement reading recognised. -/
  leading : Bool
  base : Base
deriving DecidableEq, Repr

/-- The statement reading (`read_indirect_store`): a statement-first store
    whose statement starts with a destination name. -/
def statementReads (ns : Names) (s : Store) : Bool :=
  s.position == .statementFirst && s.leading &&
    match s.base with
    | .modeled n => ns.outlivesTheCall n
    | .unmodeled _ => false

/-- The nested reading (`read_member_store`): the place a store publishes
    into, wherever it stands. -/
def nestedPlace (ns : Names) (s : Store) : Option Name :=
  match s.base with
  | .modeled n => if ns.outlivesTheCall n then some n else none
  | .unmodeled names => names.find? ns.outlivesTheCall

/-- The amended reader: the statement reading kept, the nested one beside it. -/
def amendedReads (ns : Names) (s : Store) : Bool :=
  statementReads ns s || (nestedPlace ns s).isSome

/-! ## Monotone: the statement reading is kept -/

theorem the_amended_reading_keeps_every_statement_record (ns : Names) (s : Store)
    (h : statementReads ns s = true) : amendedReads ns s = true := by
  simp [amendedReads, h]

/-- And the nested reading already covers it: the statement reading is kept
    for monotonicity by construction, not because the new one needs it. -/
theorem the_nested_reading_covers_the_statement_reading (ns : Names) (s : Store)
    (h : statementReads ns s = true) : (nestedPlace ns s).isSome = true := by
  obtain ⟨position, leading, base⟩ := s
  cases base with
  | modeled n =>
    simp [statementReads] at h
    simp [nestedPlace, h.2]
  | unmodeled names => simp [statementReads] at h

/-! ## The gap, witnessed -/

/-- A store nested in a condition (`if ((g.f = p) != 0)`) on a destination: the
    statement reading missed it, the amended one reads it. -/
theorem the_statement_reading_misses_a_nested_store :
    statementReads (publishedName 7) { position := .nested, leading := true, base := .modeled 7 }
        = false
      ∧ amendedReads (publishedName 7)
          { position := .nested, leading := true, base := .modeled 7 } = true := by
  decide

/-- So is a statement-first store not spelled with a leading name (`(g).f = p`,
    `*g = p`). -/
theorem the_statement_reading_misses_a_parenthesised_base :
    statementReads (publishedName 7)
        { position := .statementFirst, leading := false, base := .modeled 7 } = false
      ∧ amendedReads (publishedName 7)
          { position := .statementFirst, leading := false, base := .modeled 7 } = true := by
  decide

/-! ## What the nested reading decides -/

/-- A modeled base is read exactly when it outlives the call: a local
    aggregate publishes nothing. -/
theorem a_modeled_base_is_read_exactly_when_it_outlives (ns : Names) (p : Position)
    (leading : Bool) (n : Name) :
    (nestedPlace ns { position := p, leading := leading, base := .modeled n }).isSome
      = ns.outlivesTheCall n := by
  cases h : ns.outlivesTheCall n <;> simp [nestedPlace, h]

/-- Refused, not admitted: an unmodeled base whose spelling names a
    destination is read as a publication into one. -/
theorem an_unmodeled_base_naming_a_destination_is_refused (ns : Names) (p : Position)
    (leading : Bool) (names : List Name) (n : Name) (hn : n ∈ names)
    (ho : ns.outlivesTheCall n = true) :
    (nestedPlace ns { position := p, leading := leading, base := .unmodeled names }).isSome
      = true := by
  simp only [nestedPlace, List.find?_isSome]
  exact ⟨n, hn, ho⟩

/-- The place read always outlives the call. -/
theorem the_place_read_outlives_the_call (ns : Names) (s : Store) (n : Name)
    (h : nestedPlace ns s = some n) : ns.outlivesTheCall n = true := by
  obtain ⟨position, leading, base⟩ := s
  cases base with
  | modeled m =>
    by_cases hm : ns.outlivesTheCall m = true
    · simp [nestedPlace, hm] at h
      exact h ▸ hm
    · simp [nestedPlace, hm] at h
  | unmodeled names =>
    exact List.find?_some h

/-- The stated residual (`CTWIN-PUBLISH-INDIRECT-POINTER`): an unmodeled base
    whose spelling names no destination is not read, exactly as a local
    pointer to the object is not. -/
theorem an_unmodeled_base_naming_no_destination_is_not_read (ns : Names) (p : Position)
    (leading : Bool) (names : List Name)
    (h : ∀ n ∈ names, ns.outlivesTheCall n = false) :
    nestedPlace ns { position := p, leading := leading, base := .unmodeled names } = none := by
  simp only [nestedPlace, List.find?_eq_none]
  intro n hn
  simp [h n hn]

/-! ## The record's effect: it never certifies -/

/-- The residual after one store's record, at the (already refused) statement
    it stands in. -/
def withdrawAt (ns : Names) (s : Store) (bound : Bool) (residual : Residual) : Residual :=
  match nestedPlace ns s with
  | some n => withdrawIndirect ns n bound residual
  | none => residual

/-- Every record, nested or not, still never certifies. -/
theorem the_nested_record_never_certifies (ns : Names) (s : Store) (bound : Bool)
    (residual : Residual) :
    unmodeledVerdict (withdrawAt ns s bound residual) ≠ .safe := by
  unfold withdrawAt
  cases nestedPlace ns s with
  | some n => exact the_indirect_record_never_certifies ns n bound residual
  | none => cases residual <;> simp [unmodeledVerdict, residualVerdict]

/-- And a read store of a tracked identity withdraws its leak claim. -/
theorem a_read_store_withdraws_a_published_leak (ns : Names) (s : Store) (n : Name)
    (h : nestedPlace ns s = some n) :
    unmodeledVerdict (withdrawAt ns s true .leaked) = .unresolved := by
  have ho := the_place_read_outlives_the_call ns s n h
  simp [withdrawAt, h, withdrawIndirect, ho, unmodeledVerdict, residualVerdict]

/-- Two records on one line withdraw the union of their sources: every source
    of either is kept (the statement reading kept the last record only). -/
theorem merged_records_keep_every_source (first second : List Name) (x : Name)
    (h : x ∈ first ∨ x ∈ second) : x ∈ first ++ second := by
  simpa [List.mem_append] using h

/-! ## The shape table (bound to Rust by decision vectors) -/

/-- The spellings the vector table drives through `indirect_publications`. -/
inductive StoreShape where
  | statementFirstMember
  | statementFirstArrow
  | statementFirstIndex
  | conditionStore
  | loopHeaderStore
  | forClauseStore
  | commaOperandStore
  | conditionalOperandStore
  | unbracedIfBody
  | unbracedElseBody
  | doBody
  | labelledStore
  | dereference
  | parenthesisedBase
  | castBase
  | callBase
  | parenthesisedDereference
  | variableStore
  | compoundStore
  | comparison
  | memberRead
  | declarator
deriving DecidableEq, Repr

/-- The store a shape spells, with base name `b`; `none` for a spelling that is
    no continued-access store. -/
def StoreShape.store (b : Name) : StoreShape → Option Store
  | .statementFirstMember | .statementFirstArrow | .statementFirstIndex =>
    some { position := .statementFirst, leading := true, base := .modeled b }
  | .conditionStore | .loopHeaderStore | .forClauseStore | .commaOperandStore
  | .conditionalOperandStore | .unbracedIfBody | .unbracedElseBody | .doBody
  | .labelledStore =>
    some { position := .nested, leading := true, base := .modeled b }
  | .dereference | .parenthesisedBase =>
    some { position := .statementFirst, leading := false, base := .modeled b }
  | .castBase | .callBase | .parenthesisedDereference =>
    some { position := .statementFirst, leading := false, base := .unmodeled [b] }
  | .variableStore | .compoundStore | .comparison | .memberRead | .declarator => none

/-- The vector function: whether the amended reader records a publication for
    a shape whose base names a file-scope object (`baseOutlives`) or a local. -/
def nestedReads (shape : StoreShape) (baseOutlives : Bool) : Bool :=
  match shape.store (if baseOutlives then 7 else 3) with
  | some s => amendedReads (publishedName 7) s
  | none => false

/-- Non-vacuity: the amended reader both reads and declines. -/
theorem the_amended_reader_both_reads_and_declines :
    nestedReads .unbracedIfBody true = true
      ∧ nestedReads .castBase true = true
      ∧ nestedReads .unbracedIfBody false = false
      ∧ nestedReads .variableStore true = false := by
  decide

end QCore.PublicationNestedStoreReader
