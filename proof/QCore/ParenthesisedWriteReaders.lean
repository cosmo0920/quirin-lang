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
The token-adjacency write readers read a parenthesised write (card FQ-75,
follow-up W47-PARENTHESISED-WRITE-READERS, gateway rule 10o amended).

Rule 10d's unrebound formals and derived locals
(`container_publication::CallerFormals`), rule 5l's element-only names, its
`written` set and P-ILI-BODY's cursor check (`list_iteration`) find a write of
a name by the token after it (`x =`, `x op=`, `x ++`) or before it (`& x`,
`++ x`). The macro-expanded spellings `( x ) = …`, `( x ) op= …`, `( x ) ++`,
`++ ( x )` and `& ( x )` put a `)` or a `(` there, so those readers missed
them. The amended readers take the union of the adjacency reading and rule
10o's group reading (`lexical_nested_assignment::parenthesised_names`).

The model classifies one occurrence of a name by its form. It proves:

* **the gap**: a parenthesised write is a write the adjacency reading does not
  see, so the old "never written" answer of a body holding one was unsound;
* **exactness**: the amended reading sees exactly the forms that write or
  address the name, in either spelling;
* **monotone refusal**: a name the amended reader calls unwritten the old
  reader also called unwritten, so the amendment admits nothing new;
* **soundness**: a name the amended reader calls unwritten has no write in the
  body, and a derived local's one amended write is its only write;
* **member release P1** refuses a base with any write, in either spelling,
  because P1 admits only member accesses, null tests and whole actuals of a
  releasing or borrowing call.

The token extraction (that the Rust readers classify each occurrence as its
form) and the Rust-to-Lean correspondence are review premises (standing
constraint 28), bound by the single-source decision vectors
`parenthesised_write_readers.vectors.json`, whose Rust test runs the three
amended readers on a representative of every form.
-/

namespace QCore.ParenthesisedWriteReaders

/-- One occurrence of a name `x` in a body, by its form. -/
inductive WriteForm where
  /-- `x = …` -/
  | plainAssign
  /-- `x op= …` -/
  | plainCompound
  /-- `x ++`, `-- x` -/
  | plainStep
  /-- `& x` -/
  | plainAddress
  /-- `( x ) = …`, the macro-expanded assignment -/
  | parenAssign
  /-- `( x ) op= …` -/
  | parenCompound
  /-- `( x ) ++`, `-- ( x )` -/
  | parenStep
  /-- `& ( x )` -/
  | parenAddress
  /-- `x -> f = …`, `( x ) . f = …`: a sub-object store -/
  | memberStore
  /-- `x == y` -/
  | comparison
  /-- `y = x -> f` -/
  | plainRead
  /-- `y = ( x ) -> f` -/
  | parenRead
  deriving DecidableEq, Repr

/-- C: whether the occurrence modifies the object `x` names or takes its
address (after which it may be modified through the address). -/
def isWrite : WriteForm → Bool
  | .plainAssign | .plainCompound | .plainStep | .plainAddress => true
  | .parenAssign | .parenCompound | .parenStep | .parenAddress => true
  | .memberStore | .comparison | .plainRead | .parenRead => false

/-- The old token-adjacency reading. -/
def adjacencySees : WriteForm → Bool
  | .plainAssign | .plainCompound | .plainStep | .plainAddress => true
  | _ => false

/-- Rule 10o's group reading, `parenthesised_names`. -/
def groupSees : WriteForm → Bool
  | .parenAssign | .parenCompound | .parenStep | .parenAddress => true
  | _ => false

/-- The amended readers: the union of the two readings. -/
def amendedSees (form : WriteForm) : Bool :=
  adjacencySees form || groupSees form

/-! ## The gap, witnessed -/

/-- A parenthesised assignment writes `x`, and the adjacency reading does not
see it. -/
theorem the_adjacency_reading_misses_a_parenthesised_write :
    isWrite .parenAssign = true ∧ adjacencySees .parenAssign = false := by
  decide

/-! ## Exactness and monotonicity over one occurrence -/

/-- The amended reading sees exactly the writes. -/
theorem the_amended_reading_is_exact (form : WriteForm) :
    amendedSees form = isWrite form := by
  cases form <;> rfl

/-- The old reading saw only writes (it was sound where it answered). -/
theorem the_adjacency_reading_sees_only_writes (form : WriteForm)
    (h : adjacencySees form = true) : isWrite form = true := by
  cases form <;> simp_all [adjacencySees, isWrite]

/-- What the old reading saw, the amended reading sees. -/
theorem the_amended_reading_keeps_every_old_write (form : WriteForm)
    (h : adjacencySees form = true) : amendedSees form = true := by
  simp [amendedSees, h]

/-! ## Over a body -/

/-- A body: each occurrence pairs a name with its form. -/
abbrev Body := List (Nat × WriteForm)

/-- A reader's "never written" answer for `n`: no occurrence of `n` it sees. -/
def unwritten (sees : WriteForm → Bool) (body : Body) (n : Nat) : Bool :=
  !(body.any fun occurrence => occurrence.1 == n && sees occurrence.2)

/-- The occurrences of `n` a reader sees as writes. -/
def writesOf (sees : WriteForm → Bool) (body : Body) (n : Nat) : Body :=
  body.filter fun occurrence => occurrence.1 == n && sees occurrence.2

/-- **Monotone refusal.** A name the amended reader calls unwritten, the old
reader called unwritten: the amendment admits no name the old reader refused
(rule 10d's stable formals, rule 5l's element-only names, P-ILI-BODY). -/
theorem the_amended_reader_admits_nothing_new (body : Body) (n : Nat)
    (h : unwritten amendedSees body n = true) : unwritten adjacencySees body n = true := by
  simp only [unwritten, Bool.not_eq_true', List.any_eq_false] at h ⊢
  intro occurrence hmem hsee
  apply h occurrence hmem
  simp only [Bool.and_eq_true] at hsee ⊢
  exact ⟨hsee.1, the_amended_reading_keeps_every_old_write _ hsee.2⟩

/-- **Soundness.** A name the amended reader calls unwritten has no
occurrence in the body that writes it. -/
theorem an_unwritten_name_has_no_write (body : Body) (n : Nat)
    (h : unwritten amendedSees body n = true) :
    ∀ occurrence ∈ body, occurrence.1 = n → isWrite occurrence.2 = false := by
  simp only [unwritten, Bool.not_eq_true', List.any_eq_false] at h
  intro occurrence hmem hname
  have hnot := h occurrence hmem
  rw [the_amended_reading_is_exact] at hnot
  simpa [hname] using hnot

/-- The amended reader's writes of a name are exactly its writes in C. -/
theorem the_amended_writes_are_the_writes (body : Body) (n : Nat) :
    writesOf amendedSees body n = writesOf isWrite body n := by
  have hfun : amendedSees = isWrite := funext the_amended_reading_is_exact
  rw [hfun]

/-- **Derived locals (rule 10d).** A local whose one amended write is its
declaration has exactly one write: no second, parenthesised write hides. -/
theorem a_derived_local_has_one_write (body : Body) (n : Nat)
    (h : (writesOf amendedSees body n).length = 1) :
    (writesOf isWrite body n).length = 1 := by
  rwa [the_amended_writes_are_the_writes] at h

/-- The old reading's one write could hide a second, parenthesised one. -/
theorem the_old_derived_reading_missed_a_write :
    (writesOf adjacencySees [(1, .plainAssign), (1, .parenAssign)] 1).length = 1 ∧
      (writesOf isWrite [(1, .plainAssign), (1, .parenAssign)] 1).length = 2 := by
  decide

/-- The old "unwritten" answer was unsound on the follow-up's shape
(`TAILQ_FOREACH`'s macro-expanded `(var) = …`), and the amended reader
refuses it. -/
theorem the_old_unwritten_answer_was_unsound :
    unwritten adjacencySees [(1, .parenAssign), (1, .plainRead)] 1 = true ∧
      unwritten amendedSees [(1, .parenAssign), (1, .plainRead)] 1 = false := by
  decide

/-- Non-vacuity: a body that only reads `n`, in either spelling, keeps `n`
unwritten under the amended reader. -/
theorem a_read_only_name_stays_unwritten :
    unwritten amendedSees
      [(1, .plainRead), (1, .parenRead), (1, .comparison), (1, .memberStore),
        (2, .parenAssign)] 1 = true := by
  decide

/-! ## Member release P1 -/

/-- An occurrence of a member-release base, as P1 reads it. -/
inductive BaseOccurrence where
  /-- `B -> G` -/
  | memberAccess
  /-- a null test of `B` in an `if` condition -/
  | nullTest
  /-- `R ( B )` with `R` releasing its only parameter -/
  | releaseActual
  /-- `H ( B )` with `H` strictly borrowing its only parameter -/
  | borrowActual
  /-- any other occurrence, in the given form -/
  | other (form : WriteForm)
  deriving DecidableEq, Repr

/-- P1 admits an occurrence only in the four named shapes. -/
def p1Admits : BaseOccurrence → Bool
  | .memberAccess | .nullTest | .releaseActual | .borrowActual => true
  | .other _ => false

/-- P1 over a base's occurrences. -/
def p1 (occurrences : List BaseOccurrence) : Bool :=
  occurrences.all p1Admits

/-- **P1 already refuses every write, parenthesised or not**: an occurrence
in a writing form is an `other` occurrence, so the base is not admitted.
(`R ( B ) = …` assigns to a call result, which is not C.) -/
theorem p1_refuses_a_written_base (occurrences : List BaseOccurrence) (form : WriteForm)
    (hmem : BaseOccurrence.other form ∈ occurrences) : p1 occurrences = false := by
  simp only [p1, List.all_eq_false]
  exact ⟨_, hmem, by simp [p1Admits]⟩

theorem p1_refuses_a_parenthesised_assignment :
    p1 [.memberAccess, .other .parenAssign, .releaseActual] = false := by
  decide

/-- Non-vacuity: P1 admits a base read only through its admitted shapes. -/
theorem p1_admits_its_shapes : p1 [.nullTest, .memberAccess, .releaseActual] = true := by
  decide

end QCore.ParenthesisedWriteReaders
