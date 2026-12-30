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

import QCore.CallbackBodyValidation
import QCore.ParenthesisedWriteReaders

/-!
Further token-adjacency write readers read a parenthesised write (card
FQ75-OTHER-ADJACENCY-WRITE-READERS; gateway rules 10o, 13y and 72 amended).

`QCore.ParenthesisedWriteReaders` models one occurrence of a name by its form
and the readers card FQ-75 amended. This module covers the readers that card
left:

* **rule 13y's rebinding check** (`legacy_callback_route::rebound`, read by
  rule 15w too). Its body arrives one token per character, so its old reading
  saw neither a parenthesised write nor a plain step or compound assignment;
* **rule 72's caller roots** (`owned_out_member::caller_roots`), a copy of the
  reading `QCore.ParenthesisedWriteReaders` proves incomplete;
* **the loop-owner census's one member store**
  (`loop_owner_coro_plugin::one_member_store`), which also reads writes around
  the member expression, `( b -> f ) = …` and `++ b -> f`;
* **the group reader itself** (`lexical_nested_assignment::statement_operand`),
  which took a group after any name or `)` for an argument list and so missed
  `if ( c ) ( x ) ++`.

Every amendment is a refusal: what the amended reader admits, the old one
admitted. Token extraction and the Rust-to-Lean correspondence are review
premises (standing constraint 28), bound by
`other_adjacency_write_readers.vectors.json`.
-/

namespace QCore.OtherAdjacencyWriteReaders

open QCore.ParenthesisedWriteReaders

/-- One occurrence of a name, by its form (`QCore.ParenthesisedWriteReaders`). -/
abbrev WriteForm := QCore.ParenthesisedWriteReaders.WriteForm

/-! ## Rule 13y: the rebinding check -/

/-- The old `rebound`: `x =` (with `x = =`, one token at a time) and `& x`. -/
def reboundOldSees : WriteForm → Bool
  | .plainAssign | .plainAddress | .comparison => true
  | _ => false

/-- The amended `rebound` (narrowed by card GROUP-WRITE-READER-OVER-REFUSALS):
the fused-stream adjacency reading plus parenthesised writes, so `x == y`
(`.comparison`) is no longer misread as a write of `x`. -/
def reboundSees (form : WriteForm) : Bool :=
  amendedSees form

/-- The gap: a step, a compound and every parenthesised write is a write the
old check did not see. -/
theorem the_old_check_missed_writes :
    [WriteForm.plainCompound, .plainStep, .parenAssign, .parenCompound, .parenStep,
      .parenAddress].all (fun form => isWrite form && !reboundOldSees form) = true := by
  decide

/-- The narrowed `rebound` sees exactly the writes (exactness). -/
theorem the_amended_check_is_exact (form : WriteForm) :
    reboundSees form = isWrite form := by
  simp [reboundSees, the_amended_reading_is_exact]

/-- Every write is seen. -/
theorem the_amended_check_sees_every_write (form : WriteForm)
    (h : isWrite form = true) : reboundSees form = true := by
  simp [reboundSees, the_amended_reading_is_exact, h]

/-- Precision: `x == y` (`.comparison`) is no longer misread as a write. -/
theorem the_amended_check_does_not_misread_comparison :
    reboundOldSees .comparison = true ∧ reboundSees .comparison = false := by
  decide

/-- Whether the check calls `n` rebound in `body`. -/
def rebound (body : Body) (n : Nat) : Bool :=
  body.any fun occurrence => occurrence.1 == n && reboundSees occurrence.2

/-- A formal the check does not call rebound has no write in the body. -/
theorem an_unrebound_formal_has_no_write (body : Body) (n : Nat)
    (h : rebound body n = false) :
    ∀ occurrence ∈ body, occurrence.1 = n → isWrite occurrence.2 = false := by
  simp only [rebound, List.any_eq_false] at h
  intro occurrence hmem hname
  have hnot := h occurrence hmem
  cases hw : isWrite occurrence.2
  · rfl
  · exact absurd (by simp [hname, the_amended_check_sees_every_write _ hw]) hnot

/-- **Fail closed.** A body that writes the callback formal in any spelling
validates no invocation clause (rule 13y). -/
theorem a_written_callback_validates_nothing (body : Body) (n : Nat)
    (occurrence : Nat × WriteForm) (hmem : occurrence ∈ body) (hname : occurrence.1 = n)
    (hwrite : isWrite occurrence.2 = true) (hasName nullDefault : Bool)
    (mentions : List QCore.CallbackBodyValidation.InvocationMention) :
    QCore.CallbackBodyValidation.invocationValidated hasName (rebound body n) nullDefault
      mentions = false := by
  have hrebound : rebound body n = true := by
    simp only [rebound, List.any_eq_true]
    exact ⟨occurrence, hmem, by
      simp [hname, the_amended_check_sees_every_write _ hwrite]⟩
  rw [hrebound]
  exact QCore.CallbackBodyValidation.invocation_rebound_formal_refused _ _ _

/-! ## Rule 72: caller roots -/

/-- One write of a candidate root: its form and, for a plain assignment,
whether its value is already a caller root. -/
structure RootWrite where
  form : WriteForm
  fromRoot : Bool
  deriving DecidableEq, Repr

/-- The old derived root: some write, and every write adjacency sees is a
plain assignment from a root. -/
def derivedRootOld (writes : List RootWrite) : Bool :=
  let seen := writes.filter fun write => adjacencySees write.form
  !seen.isEmpty && seen.all fun write => write.form == .plainAssign && write.fromRoot

/-- The amended derived root: also no write only the group reader sees. -/
def derivedRoot (writes : List RootWrite) : Bool :=
  derivedRootOld writes && !(writes.any fun write => groupSees write.form)

/-- The gap: `opts = map->opts; (opts) = global->opts;` was a caller root. -/
theorem the_old_root_hid_a_write :
    derivedRootOld [⟨.plainAssign, true⟩, ⟨.parenAssign, false⟩] = true ∧
      derivedRoot [⟨.plainAssign, true⟩, ⟨.parenAssign, false⟩] = false := by
  decide

/-- Every amended derived root was a root before. -/
theorem the_amended_root_admits_nothing_new (writes : List RootWrite)
    (h : derivedRoot writes = true) : derivedRootOld writes = true := by
  simp only [derivedRoot, Bool.and_eq_true] at h
  exact h.1

/-- **Soundness.** Every write of an amended derived root, in any spelling,
assigns it a caller root. -/
theorem a_derived_root_is_written_from_roots_only (writes : List RootWrite)
    (h : derivedRoot writes = true) :
    ∀ write ∈ writes, isWrite write.form = true → write.fromRoot = true := by
  simp only [derivedRoot, derivedRootOld, Bool.and_eq_true, Bool.not_eq_true',
    List.any_eq_false, List.all_eq_true, List.mem_filter] at h
  intro write hmem hwrite
  have hgroup := h.2 write hmem
  have hseen : adjacencySees write.form = true := by
    rw [← the_amended_reading_is_exact] at hwrite
    simp only [amendedSees, Bool.or_eq_true] at hwrite
    exact hwrite.resolve_right hgroup
  exact (h.1.2 write ⟨hmem, hseen⟩).2

/-! ## The group reader: an operand after a name or a `)` -/

/-- What stands before a group `( x )`. -/
inductive Head where
  /-- an operator, `;`, `{`, `else`, `return`, … -/
  | plain
  /-- `if`, `while`, `switch`, `for`, `sizeof`: the group is no operand -/
  | control
  /-- a callee's name or a `]` -/
  | applied
  /-- `)`: a controlling expression's, a cast's or a callee's -/
  | closed
  deriving DecidableEq, Repr

/-- What stands after a group. -/
inductive Suffix where
  /-- `op =` other than `> =` -/
  | compound
  /-- `> =`, which the old reader took for a compound -/
  | greaterEqual
  /-- two equal signs and no operand after them -/
  | step
  /-- two equal signs before an operand: `( x ) - - 1` -/
  | signs
  deriving DecidableEq, Repr

/-- C: whether the suffix writes the group's name. A callee's group before a
step or a compound assignment is no C (a call's result is no lvalue). -/
def groupIsWritten : Head → Suffix → Bool
  | .plain, .compound | .plain, .step | .closed, .compound | .closed, .step => true
  | _, _ => false

/-- The old group reading: a write unless a name or a `)` stands before. -/
def groupWritesOld : Head → Suffix → Bool
  | .plain, _ | .control, _ => true
  | _, _ => false

/-- The amended group reading (`parenthesised_writes` / `parenthesised_names`,
narrowed by card GROUP-WRITE-READER-OVER-REFUSALS): excludes controlling
expressions (`if (p) ++q;`), `(p) >= 1`, and `(p) - -1`. -/
def groupWrites : Head → Suffix → Bool
  | .plain, .compound | .plain, .step | .closed, .compound | .closed, .step => true
  | _, _ => false

/-- `written_in_parentheses`: coincides with `groupWrites` after card
GROUP-WRITE-READER-OVER-REFUSALS. -/
def strictGroupWrites (head : Head) (suffix : Suffix) : Bool :=
  groupWrites head suffix

/-- Both group readings are exact for C's group writes. -/
theorem the_group_reading_is_exact (head : Head) (suffix : Suffix) :
    groupWrites head suffix = groupIsWritten head suffix ∧
      strictGroupWrites head suffix = groupIsWritten head suffix := by
  cases head <;> cases suffix <;> decide

/-- Precision: `if (p) ++q;`, `(p) >= 1`, and `(p) - -1` are not misread as writes. -/
theorem the_group_reading_does_not_misread_reads :
    groupWrites .control .step = false ∧
      groupWrites .plain .greaterEqual = false ∧
      groupWrites .plain .signs = false := by
  decide

/-- Both readings see every write. -/
theorem every_group_write_is_seen (head : Head) (suffix : Suffix)
    (h : groupIsWritten head suffix = true) :
    groupWrites head suffix = true ∧ strictGroupWrites head suffix = true := by
  cases head <;> cases suffix <;> simp_all [groupIsWritten, groupWrites, strictGroupWrites]

/-- The gap: `if ( c ) ( x ) ++;`. -/
theorem the_old_group_reading_missed_a_statement :
    groupIsWritten .closed .step = true ∧ groupWritesOld .closed .step = false := by
  decide

/-! ## The loop-owner census: one member store -/

/-- One mention of a member `b -> f` on a line. -/
inductive MemberForm where
  /-- `b -> f = …`, `b -> f op= …`, `b -> f ++` -/
  | store
  /-- `++ b -> f` -/
  | prefixStep
  /-- `( b -> f ) = …` -/
  | groupAssign
  /-- `( b -> f ) op= …` -/
  | groupCompound
  /-- `( b -> f ) ++`, `if ( c ) ( b -> f ) ++` -/
  | groupStep
  /-- `-- ( b -> f )` -/
  | groupPrefixStep
  /-- `y = b -> f`, `g ( b -> f )` -/
  | read
  /-- `( b -> f ) == y` -/
  | comparison
  /-- `if ( b -> f ) ++ y` -/
  | condition
  deriving DecidableEq, Repr

/-- C: whether the mention writes the member. -/
def memberWrites : MemberForm → Bool
  | .read | .comparison | .condition => false
  | _ => true

/-- `assigned_after`: the token after the member's name. -/
def storeSees : MemberForm → Bool
  | .store => true
  | _ => false

/-- `member_written_around`. -/
def aroundSees : MemberForm → Bool
  | .prefixStep | .groupAssign | .groupCompound | .groupStep | .groupPrefixStep => true
  | _ => false

/-- The two readings together see exactly the writes. -/
theorem the_member_reading_is_exact (form : MemberForm) :
    (storeSees form || aroundSees form) = memberWrites form := by
  cases form <;> rfl

/-- The old check: one store on the line. -/
def oneStoreOld (line : List MemberForm) : Bool :=
  (line.filter storeSees).length == 1

/-- The amended check: one store, and no write in another spelling. -/
def oneStore (line : List MemberForm) : Bool :=
  oneStoreOld line && !(line.any aroundSees)

theorem the_old_line_hid_a_write :
    oneStoreOld [.store, .groupAssign] = true ∧ oneStore [.store, .groupAssign] = false := by
  decide

theorem the_amended_line_admits_nothing_new (line : List MemberForm)
    (h : oneStore line = true) : oneStoreOld line = true := by
  simp only [oneStore, Bool.and_eq_true] at h
  exact h.1

/-- **Soundness.** An admitted line writes the member exactly once. -/
theorem an_admitted_line_has_one_write (line : List MemberForm)
    (h : oneStore line = true) : (line.filter memberWrites).length = 1 := by
  simp only [oneStore, oneStoreOld, Bool.and_eq_true, beq_iff_eq, Bool.not_eq_true',
    List.any_eq_false] at h
  have hsame : line.filter memberWrites = line.filter storeSees := by
    apply List.filter_congr
    intro form hmem
    rw [← the_member_reading_is_exact]
    simp [h.2 form hmem]
  rw [hsame]
  exact h.1

/-- Non-vacuity: a store beside reads is admitted. -/
theorem a_store_beside_reads_is_admitted :
    oneStore [.read, .store, .comparison, .condition] = true := by
  decide

end QCore.OtherAdjacencyWriteReaders
