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

import QCore.DeclaredMemberWrite

/-!
# Redundant parentheses around a place

Card **PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE**. The Rust is
`crates/qcore-c-gateway/src/grouped_place.rs`, which rewrites the tokens the
parallel-race extractor, the condvar census and the summary derivation of a
declared body read. The last two class a pair after `(NAME)` as `call`: it may
hold the arguments of a function named in parentheses.

* `drops` decides which pairs go: only those around a place
  (`a_dropped_pair_holds_a_place`), never a call's or a statement's
  (`a_statement_or_call_keeps_its_parentheses`).
* The rewriting keeps the object: `DeclaredMemberWrite.parentheses_change_no_object`
  for `(e)`, `a_dereferenced_selection_is_the_arrow` for `(*p).f` and
  `an_address_selection_is_the_dot` for `(&s)->f`.

Whether the token before a pair is classified rightly is a review premise
(trust boundary 28), held by the unit tests of the Rust module.
-/

namespace QCore.GroupedPlace

open QCore.DeclaredMemberWrite

/-- What stands before an opening parenthesis (Rust `grouped_place::Before`). -/
inductive Before where
  | expression
  | statement
  | cast
  | control
  | call
  deriving DecidableEq, Repr

/-- What a pair of parentheses holds (Rust `grouped_place::Content`). -/
inductive Content where
  | name
  | pointed
  | place
  | other
  deriving DecidableEq, Repr

/-- Rust `grouped_place::drops`: whether a pair is redundant around a place. -/
def drops (before : Before) (content : Content) (selected : Bool) : Bool :=
  match before, content with
  | .control, _ | .call, _ => false
  | _, .place => true
  | _, .name | _, .pointed => selected
  | _, .other => false

/-- The parentheses of a statement or of a call are never dropped. -/
theorem a_statement_or_call_keeps_its_parentheses (content : Content) (selected : Bool) :
    drops .control content selected = false ∧ drops .call content selected = false :=
  ⟨rfl, rfl⟩

/-- Only a pair around a place is dropped, and one that may be a cast's only
before a member selection. -/
theorem a_dropped_pair_holds_a_place (before : Before) (content : Content) (selected : Bool)
    (h : drops before content selected = true) :
    content = .place ∨ (selected = true ∧ (content = .name ∨ content = .pointed)) := by
  cases before <;> cases content <;> cases selected <;> simp_all [drops]

/-- `(*p).f` and `(&s)->f`, read as `p->f` and `s.f`: a member of the object
`e` designates, `->` being `.` of the pointee (C11 6.5.2.3p4), and `&`
followed by `*` the operand itself (6.5.3.2p3). -/
def arrow (env : Env) (place : Place) (field : String) : Nat :=
  env.member (env.deref (denote env place)) field

theorem a_dereferenced_selection_is_the_arrow (env : Env) (place : Place) (field : String) :
    denote env (.member (.paren (.deref place)) field) = arrow env place field := rfl

theorem an_address_selection_is_the_dot (env : Env) (place : Place) (field : String)
    (cancels : ∀ object, env.deref (env.address object) = object) :
    arrow env (.paren (.address place)) field = denote env (.member place field) := by
  simp [arrow, denote, cancels]

end QCore.GroupedPlace
