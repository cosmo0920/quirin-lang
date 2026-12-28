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
# Declared members a callee may fill

Card **DECLARED-MEMBER-FILLED-BY-CALLEE** (gateway rules 10e and 38c amended).
The Rust is `declared_member_write.rs` (`Handed`, `fill_escapes`), read by
`legacy_declared_member_fill.rs`, and `legacy_declared_member_birth.rs`
(`initialises`).

* `Handed` is what is known of a call that is handed storage with a declared
  member in it. `fillEscapes` says the call may write the member although no
  declaration says so. **What does not escape is accounted for**
  (`an_admitted_fill_is_accounted_for`): the declaration states the effect, the
  object ends, the object is new, or the callee takes the record as itself (or
  as `const`) and states no store. An untyped parameter alone is never enough
  (`an_untyped_fill_escapes`).
* **An escaping fill holds no clause** (`an_escaping_fill_is_never_held`). The
  pass before this card held one the body breaks
  (`the_skipped_fill_held_a_clause`).
* `Step` is what one statement before the fill does to the name the fill is
  handed. `newborn` reads the steps backwards from the fill. **A newborn object
  is none that existed when the body began, and no other name reaches it**
  (`a_newborn_object_is_fresh_and_unshared`), so filling it writes the member of
  no object that a caller, a formal or an earlier statement knows
  (`filling_a_newborn_object_keeps_every_older_count`).
* **Vectors.** `fill` and `birth`, shared with Rust.

**Not modelled** (trust boundary 28): that a statement is classified rightly,
that the actual designates what the reader says, and that a function C declares
with the attribute `malloc` or `alloc_size` returns new memory.
-/

namespace QCore.DeclaredMemberFill

open QCore.CountedUsers

/-- Rust `declared_member_write::Handed`. -/
structure Handed where
  stated : Bool
  ended : Bool
  newborn : Bool
  written : Bool
  readOnly : Bool
  typed : Bool
  deriving DecidableEq, Repr

/-- Rust `declared_member_write::fill_escapes`. -/
def fillEscapes (stated ended newborn written readOnly typed : Bool) : Bool :=
  !(stated || ended || newborn) && (written || !(readOnly || typed))

def Handed.escapes (h : Handed) : Bool :=
  fillEscapes h.stated h.ended h.newborn h.written h.readOnly h.typed

theorem an_admitted_fill_is_accounted_for (h : Handed) (admitted : h.escapes = false) :
    h.stated = true ∨ h.ended = true ∨ h.newborn = true ∨
      (h.written = false ∧ (h.readOnly = true ∨ h.typed = true)) := by
  obtain ⟨stated, ended, newborn, written, readOnly, typed⟩ := h
  revert admitted
  cases stated <;> cases ended <;> cases newborn <;> cases written <;> cases readOnly <;>
    cases typed <;> simp [Handed.escapes, fillEscapes]

theorem an_untyped_fill_escapes (written : Bool) :
    fillEscapes false false false written false false = true := by
  cases written <;> rfl

theorem a_stated_store_escapes (readOnly typed : Bool) :
    fillEscapes false false false true readOnly typed = true := by
  cases readOnly <;> cases typed <;> rfl

/-- What the pass appends to every path of a body that makes these calls. -/
def unseen (calls : List Handed) : List UOp :=
  if calls.any Handed.escapes then [.opaque] else []

theorem an_escaping_fill_is_never_held (calls : List Handed) (call : Handed)
    (made : call ∈ calls) (h : call.escapes = true) (ret d : Int)
    (operations : List UOp) (paths : List Path) :
    clauseVerdict ret d (⟨operations ++ unseen calls, ret⟩ :: paths) ≠ .held := by
  have any : calls.any Handed.escapes = true := List.any_eq_true.mpr ⟨call, made, h⟩
  simp only [unseen, any, ↓reduceIte]
  exact an_opaque_call_is_never_held ret d operations [] paths

/-- `memset(t, 0, sizeof(*t)); return 0;`: with the call skipped the path
restored the count. -/
theorem the_skipped_fill_held_a_clause :
    clauseVerdict 0 0 [⟨[], 0⟩] = .held ∧
      clauseVerdict 0 0
        [⟨unseen [⟨false, false, false, false, false, false⟩], 0⟩] ≠ .held := by
  decide

/-- What one statement before the fill does to the name `t`. -/
inductive Step where
  /-- `t` is given the result of an allocation, or declared as an object. -/
  | birth
  /-- `t` is compared with null, or does not occur. -/
  | quiet
  /-- Anything else: `t` may name any object, and that object may be shared. -/
  | used
  deriving DecidableEq, Repr

/-- The object `t` names, the first number no object has yet, and whether
another name may reach `t`'s object. -/
structure State where
  name : Nat
  next : Nat
  shared : Bool

/-- One statement. `quiet` may create other objects. -/
inductive Runs : State → Step → State → Prop where
  | birth (s : State) (made : Nat) :
      Runs s .birth ⟨s.next + made, s.next + made + 1, false⟩
  | quiet (s : State) (made : Nat) : Runs s .quiet ⟨s.name, s.next + made, s.shared⟩
  | used (s : State) (name made : Nat) (shared : Bool) :
      Runs s .used ⟨name, s.next + made, shared⟩

/-- The statements before the fill, the last one first. -/
inductive Reaches : State → List Step → State → Prop where
  | start (s : State) : Reaches s [] s
  | step {s mid last : State} {step : Step} {before : List Step} :
      Reaches s before mid → Runs mid step last → Reaches s (step :: before) last

/-- Rust `declared_member_birth::initialises`, over the statements that always
run before the fill, the last one first. -/
def newborn : List Step → Bool
  | [] => false
  | .birth :: _ => true
  | .quiet :: before => newborn before
  | .used :: _ => false

theorem objects_are_never_reused {s last : State} {steps : List Step}
    (run : Reaches s steps last) : s.next ≤ last.next := by
  induction run with
  | start => exact Nat.le_refl _
  | step _ one ih =>
      cases one with
      | birth made => simp only; omega
      | quiet made => simp only; omega
      | used name made shared => simp only; omega

theorem a_newborn_object_is_fresh_and_unshared {s last : State} {steps : List Step}
    (run : Reaches s steps last) (h : newborn steps = true) :
    s.next ≤ last.name ∧ last.shared = false := by
  induction run with
  | start => simp [newborn] at h
  | step earlier one ih =>
      cases one with
      | birth made =>
          have := objects_are_never_reused earlier
          exact ⟨by simp only; omega, rfl⟩
      | quiet made => exact ih h
      | used name made shared => simp [newborn] at h

/-- The counts after the fill: any value at `t`'s object. -/
def fill (counts : Nat → Int) (name : Nat) (value : Int) : Nat → Int :=
  fun object => if object = name then value else counts object

theorem filling_a_newborn_object_keeps_every_older_count {s last : State} {steps : List Step}
    (run : Reaches s steps last) (h : newborn steps = true) (counts : Nat → Int) (value : Int)
    (object : Nat) (older : object < s.next) :
    fill counts last.name value object = counts object := by
  have fresh := (a_newborn_object_is_fresh_and_unshared run h).1
  have other : object ≠ last.name := by omega
  simp [fill, other]

/-- Without the birth the fill may write an older object's count. -/
theorem a_used_name_may_be_an_older_object :
    ∃ last, Reaches ⟨0, 1, false⟩ [.used, .birth] last ∧ last.name < 1 :=
  ⟨⟨0, 2, true⟩,
    .step (.step (.start _) (.birth _ 0)) (.used _ 0 0 true), by decide⟩

/-- The bodies of the shared vectors. -/
inductive Body where
  | formal
  | allocated
  | tested
  | testedInside
  | assigned
  | declared
  | aliased
  | handedOn
  | rebound
  | allocatedOnOnePath
  | reallocated
  | labelled
  | looped
  deriving DecidableEq, Repr

/-- The steps the reader sees, the last one first. -/
def Body.steps : Body → List Step
  | .formal => []
  | .allocated => [.birth]
  | .tested => [.quiet, .birth]
  | .testedInside => [.quiet, .birth]
  | .assigned => [.quiet, .birth, .quiet]
  | .declared => [.birth]
  | .aliased => [.used, .birth]
  | .handedOn => [.used, .quiet, .birth]
  | .rebound => [.used, .birth]
  | .allocatedOnOnePath => [.used]
  | .reallocated => [.used]
  | .labelled => [.used, .birth]
  | .looped => [.used, .birth]

/-- The table `birth`. -/
def isNewborn (body : Body) : Bool := newborn body.steps

end QCore.DeclaredMemberFill
