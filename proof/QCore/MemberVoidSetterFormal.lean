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

import QCore.OpCallbacks

/-!
# A `void *` setter formal joins the closed world only over resolved actuals

Card **MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL** (gateway rule 12n, amended
in place). Card LOG-PRINT-BODY-CONTRACTS opened every member stored from a
formal that is not a function pointer (`QCore.MemberFormalType`). This card
refines the `void *` case: such a formal's store reads every actual its calls
hand it at that position, each as `crate::member_erased_formal::actual_flows`
reads it.

The model: an actual's class, its contribution, and the store's closure (the
join of its actuals' contributions, open when the setter's address is taken
or the formal is written in its body). What it shows:

* a formal, any other unresolved actual, or a member read whose own set is
  open opens the store (`a_formal_actual_opens`, `an_other_actual_opens`,
  `an_open_member_read_opens`);
* an address-taken setter or a written formal opens it
  (`an_address_taken_setter_opens`, `a_written_formal_opens`);
* a closed store is closed only over resolved actuals
  (`closed_only_over_resolved_actuals`) and holds every designator handed to
  it (`every_designator_is_a_candidate`) and every candidate of every member
  read handed to it (`every_member_candidate_is_a_candidate`): the closure
  over-approximates what the formal can carry, never under;
* `vectors` are the Rust `ERASED_VECTORS`.

What this is not: a model of Clang's AST. Which actual is a designator through
a pointer cast, a null constant or a function-pointer member read, which
formal is a `void *`, and that every call's actual at a `void *` position is
recorded (a prototyped call converts it; an unprototyped call records every
position) are the reading's own (a rule-28 extraction premise);
`tests/log_print_member_contracts.rs` is its control.
-/

namespace QCore.MemberVoidSetterFormal

open QCore.OpCallbacks (Closure)

/-- An actual handed at a `void *` position, as the reading classifies it. -/
inductive Actual where
  /-- A function designator, through casts to another pointer type. -/
  | designator (name : String)
  /-- A null pointer constant. -/
  | null
  /-- A read of a function-pointer member, with that member's own closure. -/
  | member (c : Closure)
  /-- A formal of the caller. -/
  | formal
  /-- Anything else: a variable, a data member, a call, another cast. -/
  | other
  deriving DecidableEq, Repr

/-- Two contributions joined: closed only when both are. -/
def join : Closure → Closure → Closure
  | .closed a, .closed b => .closed (a ++ b)
  | _, _ => .opened

/-- One actual's contribution. -/
def actualClosure : Actual → Closure
  | .designator n => .closed [n]
  | .null => .closed []
  | .member c => c
  | .formal => .opened
  | .other => .opened

/-- The actuals' joined contribution. -/
def actualsClosure (actuals : List Actual) : Closure :=
  actuals.foldr (fun a acc => join (actualClosure a) acc) (.closed [])

/-- The store of an erased formal: open on an address-taken setter or a
written formal, otherwise its actuals joined. -/
def erasedStore (addressTaken written : Bool) (actuals : List Actual) : Closure :=
  if addressTaken || written then .opened else actualsClosure actuals

theorem join_closed {x y : Closure} {ns : List String} (h : join x y = .closed ns) :
    ∃ a b, x = .closed a ∧ y = .closed b ∧ ns = a ++ b := by
  cases x with
  | opened => simp [join] at h
  | closed a =>
    cases y with
    | opened => simp [join] at h
    | closed b =>
      simp [join] at h
      exact ⟨a, b, rfl, rfl, h.symm⟩

/-- An actual contributing an open set opens the joined actuals. -/
theorem actuals_opened {actuals : List Actual} {a : Actual} (hm : a ∈ actuals)
    (ho : actualClosure a = .opened) : actualsClosure actuals = .opened := by
  induction actuals with
  | nil => cases hm
  | cons x rest ih =>
    simp only [actualsClosure, List.foldr_cons] at *
    rcases List.mem_cons.mp hm with he | hr
    · subst he; rw [ho]; rfl
    · have := ih hr
      rw [this]
      cases actualClosure x <;> rfl

/-- **A formal handed to a `void *` formal opens the store.** -/
theorem a_formal_actual_opens (t w : Bool) {actuals : List Actual}
    (h : Actual.formal ∈ actuals) : erasedStore t w actuals = .opened := by
  unfold erasedStore
  split
  · rfl
  · exact actuals_opened h rfl

/-- **Any other unresolved actual opens the store.** -/
theorem an_other_actual_opens (t w : Bool) {actuals : List Actual}
    (h : Actual.other ∈ actuals) : erasedStore t w actuals = .opened := by
  unfold erasedStore
  split
  · rfl
  · exact actuals_opened h rfl

/-- **A member read whose own set is open opens the store.** -/
theorem an_open_member_read_opens (t w : Bool) {actuals : List Actual}
    (h : Actual.member .opened ∈ actuals) : erasedStore t w actuals = .opened := by
  unfold erasedStore
  split
  · rfl
  · exact actuals_opened h rfl

/-- **An address-taken setter opens the store.** -/
theorem an_address_taken_setter_opens (w : Bool) (actuals : List Actual) :
    erasedStore true w actuals = .opened := rfl

/-- **A formal written in its function's body opens the store.** -/
theorem a_written_formal_opens (t : Bool) (actuals : List Actual) :
    erasedStore t true actuals = .opened := by
  cases t <;> rfl

/-- Every resolved actual's candidates are in a closed joined set. -/
theorem actuals_closed_contains {actuals : List Actual} {ns : List String}
    (h : actualsClosure actuals = .closed ns) :
    ∀ a ∈ actuals, ∃ c, actualClosure a = .closed c ∧ ∀ n ∈ c, n ∈ ns := by
  induction actuals generalizing ns with
  | nil => intro a ha; cases ha
  | cons x rest ih =>
    simp only [actualsClosure, List.foldr_cons] at h
    obtain ⟨a, b, hx, hr, hns⟩ := join_closed h
    intro y hy
    rcases List.mem_cons.mp hy with he | hm
    · subst he
      exact ⟨a, hx, fun n hn => by rw [hns]; exact List.mem_append_left _ hn⟩
    · obtain ⟨c, hc, hin⟩ := ih (ns := b) hr y hm
      exact ⟨c, hc, fun n hn => by rw [hns]; exact List.mem_append_right _ (hin n hn)⟩

/-- **A closed store is closed only over resolved actuals**: the setter's
address is not taken, the formal is not written, and no actual is a formal,
an unresolved value or a member read whose set is open. -/
theorem closed_only_over_resolved_actuals {t w : Bool} {actuals : List Actual}
    {ns : List String} (h : erasedStore t w actuals = .closed ns) :
    t = false ∧ w = false ∧
      ∀ a ∈ actuals, a ≠ .formal ∧ a ≠ .other ∧ a ≠ .member .opened := by
  unfold erasedStore at h
  split at h
  · cases h
  · rename_i hc
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at hc
    refine ⟨hc.1, hc.2, fun a ha => ?_⟩
    obtain ⟨c, hcl, _⟩ := actuals_closed_contains h a ha
    refine ⟨?_, ?_, ?_⟩ <;> intro he <;> subst he <;> simp [actualClosure] at hcl

/-- **Every designator handed to the formal is a candidate.** -/
theorem every_designator_is_a_candidate {t w : Bool} {actuals : List Actual}
    {ns : List String} {n : String} (h : erasedStore t w actuals = .closed ns)
    (hm : Actual.designator n ∈ actuals) : n ∈ ns := by
  unfold erasedStore at h
  split at h
  · cases h
  · obtain ⟨c, hc, hin⟩ := actuals_closed_contains h _ hm
    simp [actualClosure] at hc
    exact hin n (by rw [← hc]; exact List.mem_singleton_self n)

/-- **Every candidate of a member read handed to the formal is a
candidate.** -/
theorem every_member_candidate_is_a_candidate {t w : Bool} {actuals : List Actual}
    {ns ms : List String} {n : String} (h : erasedStore t w actuals = .closed ns)
    (hm : Actual.member (.closed ms) ∈ actuals) (hn : n ∈ ms) : n ∈ ns := by
  unfold erasedStore at h
  split at h
  · cases h
  · obtain ⟨c, hc, hin⟩ := actuals_closed_contains h _ hm
    simp [actualClosure] at hc
    exact hin n (by rw [← hc]; exact hn)

/-- The Rust `ERASED_VECTORS`: address taken, written, actuals, and the
closure (`some names` closed, `none` open). -/
def vectors : List (Bool × Bool × List Actual × Option (List String)) :=
  [ (false, false, [], some []),
    (false, false, [.designator "a", .designator "b"], some ["a", "b"]),
    (false, false, [.designator "a", .null], some ["a"]),
    (false, false, [.member (.closed ["a"]), .designator "b"], some ["a", "b"]),
    (false, false, [.member .opened, .designator "b"], none),
    (false, false, [.designator "a", .formal], none),
    (false, false, [.other], none),
    (true, false, [.designator "a"], none),
    (false, true, [.designator "a"], none) ]

/-- A closure as the vectors spell it. -/
def asOption : Closure → Option (List String)
  | .closed ns => some ns
  | .opened => none

/-- **The vectors hold.** -/
theorem vectors_hold :
    vectors.all (fun (t, w, actuals, expected) =>
      asOption (erasedStore t w actuals) == expected) = true := by
  decide

/-! ## A candidate name that may denote several static functions

Candidates are function names, and a candidate's contract or in-unit summary
is found by name. A designator stored in one unit whose name another unit
also gives a static function (`log_cb` in `flb_storage.c`, `flb_fstore.c`,
`tools/cio.c` and `tests/internal/input_chunk.c`) may denote a function the
deciding unit's summary does not describe, so it opens the member. -/

/-- Whether a designator stored in `unit` is ambiguous: some other unit
defines a static function of that name. -/
def ambiguous (defining : List Nat) (unit : Nat) : Bool :=
  defining.any (· ≠ unit)

/-- A designator's contribution under the guard. -/
def designatorClosure (defining : List Nat) (unit : Nat) (name : String) : Closure :=
  if ambiguous defining unit then .opened else .closed [name]

/-- **A name another unit also defines as static opens the member.** -/
theorem another_units_static_opens {defining : List Nat} {unit other : Nat}
    (hm : other ∈ defining) (hne : other ≠ unit) (name : String) :
    designatorClosure defining unit name = .opened := by
  have : ambiguous defining unit = true := by
    unfold ambiguous
    exact List.any_eq_true.mpr ⟨other, hm, by simpa using hne⟩
  simp [designatorClosure, this]

/-- **A designator closes only when no other unit defines a static of its
name.** -/
theorem closed_only_when_unique {defining : List Nat} {unit : Nat} {name : String}
    {ns : List String} (h : designatorClosure defining unit name = .closed ns) :
    ∀ other ∈ defining, other = unit := by
  intro other hm
  refine Classical.byContradiction fun hne => ?_
  rw [another_units_static_opens hm hne] at h
  cases h

/-- The Rust `STATIC_VECTORS`: defining units, storing unit, ambiguous. -/
def staticVectors : List (List Nat × Nat × Bool) :=
  [([], 0, false), ([0], 0, false), ([0, 1], 0, true), ([1], 0, true)]

/-- **The static vectors hold.** -/
theorem static_vectors_hold :
    staticVectors.all (fun (d, u, expected) => ambiguous d u == expected) = true := by
  decide

end QCore.MemberVoidSetterFormal
