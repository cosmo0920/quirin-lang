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

import QCore.NullMemberScope

/-!
# A tested copy of a member decides its path (card FQ-79, NULL-MEMBER-COPY-TEST-PATH, gateway rule 14z)

The abstract rules of `qcore_core::null_member_scope::{copy_link_after,
join_copy_links, copy_fact_for_path}` and of the walk's copy links
(`crates/qcore-c-gateway/src/null_deref/walk.rs`, `State.copies`), on top of
`QCore.NullMemberScope`'s heap.

A tracked local `C` assigned from a memory path `V->FIELD` (`p = ins->p;`) is
linked to it. The member of the object `o` that `V` points to is `h o`.

* **Exact** (`inv .exact`): `C`'s null-ness is the member's, `h o = some c`.
  Set by the assignment; ended by any assignment of `C`, `V` or the path, and
  by a scalar store.
* **Kept** (`inv .kept`): `C` non-null gives the member non-null. A call or a
  store to memory keeps a link only as `kept` and only for a stable member in
  force (`after`); the stable store check makes every step keep a non-null
  member non-null (`QCore.NullMemberScope.step_keeps`), so the invariant
  survives (`a_link_survives_a_stable_write`).
* **Only non-null is carried** (`transfer`): a test of the copy decides the
  path non-null, never NULL (`only_non_null_is_carried`), and a carried fact
  is true of the member (`a_carried_fact_holds`); with the entry obligation
  discharged so, every read in the scope sees the member non-null
  (`a_tested_copy_discharges_the_scope_entry`, through
  `a_scoped_use_sees_non_null`).
* **Fail-closed**: without a stable member a memory write ends every link
  (`nothing_survives_without_stability`), and an unproved store does break
  the equality (`an_unstable_write_breaks_the_link`); a NULL copy says
  nothing of a kept link's member (`a_kept_link_carries_no_null`).

## What this is not

A model of C or of the gateway's reading of Clang's AST. That the walk sees
every assignment of a tracked local (its address is never taken), every
assignment of the root and of the path, and treats every call, asm and store
it cannot place as a memory write, are review premises (trust boundary 28),
pinned by the controls in
`crates/qcore-c-gateway/tests/null_member_invariant_scope.rs`.
-/

namespace QCore.NullMemberCopy

open QCore.NullMemberScope

/-! ## Links and events -/

inductive Link where
  | exact | kept
  deriving DecidableEq, Repr

inductive CopyEvent where
  | copyAssigned | pathAssigned | rootAssigned | memoryWritten | scalarStored
  deriving DecidableEq, Repr

/-- `copy_link_after`: the link after an event; `stable`, the path names a
stable member in force. -/
def after : Link → CopyEvent → Bool → Option Link
  | _, .memoryWritten, true => some .kept
  | _, _, _ => none

/-- `join_copy_links` (the same copy, the same path on both sides). -/
def join : Link → Link → Link
  | .exact, .exact => .exact
  | _, _ => .kept

/-- `copy_fact_for_path`: the fact a refinement of the copy carries. -/
def transfer : Link → Fact → Option Fact
  | .exact, .nonNull => some .nonNull
  | .kept, f => persist f true
  | _, _ => none

/-! ## The invariants -/

/-- What a link states of the copy's null-ness `c` (true, NULL) and the
member `h o`. -/
def inv : Link → Bool → Heap → Nat → Prop
  | .exact, c, h, o => h o = some c
  | .kept, c, h, o => c = false → h o = some false

/-- A fact of the copy. -/
def holds : Fact → Bool → Prop
  | .nonNull, c => c = false
  | .null, c => c = true
  | .maybe, _ => True

theorem exact_gives_kept (c : Bool) (h : Heap) (o : Nat) (hi : inv .exact c h o) :
    inv .kept c h o := by
  intro hc
  subst hc
  exact hi

/-- **A link survives a stable write.** A memory write that keeps the link
(`after l .memoryWritten true = some l'`) is a step of a stable trace that
does not end `o`; the kept invariant holds after it. -/
theorem a_link_survives_a_stable_write (oracle : Nat → Bool) (l l' : Link) (c : Bool)
    (h : Heap) (o : Nat) (e : Ev)
    (hwf : match e with | .fresh x _ => h x = none | _ => True)
    (hs : stable [e] = true) (hk : keeps o [e] = true)
    (hi : inv l c h o) (ha : after l .memoryWritten true = some l') :
    inv l' c (step oracle h e) o := by
  have hl' : l' = .kept := by
    cases l <;> simp [after] at ha <;> exact ha.symm
  subst hl'
  have hkept : inv .kept c h o := by
    cases l with
    | exact => exact exact_gives_kept c h o hi
    | kept => exact hi
  intro hc
  exact step_keeps oracle h e o hwf hs hk (hkept hc)

/-- **Assignments and scalar stores end every link.** -/
theorem assignments_end_the_link (l : Link) (s : Bool) :
    after l .copyAssigned s = none ∧ after l .pathAssigned s = none ∧
      after l .rootAssigned s = none ∧ after l .scalarStored s = none := by
  cases l <;> cases s <;> simp [after]

/-- **Without a stable member a memory write ends every link.** -/
theorem nothing_survives_without_stability (l : Link) :
    after l .memoryWritten false = none := by
  cases l <;> rfl

/-- **Only a non-null fact is carried.** -/
theorem only_non_null_is_carried (l : Link) (f g : Fact) (ht : transfer l f = some g) :
    f = .nonNull ∧ g = .nonNull := by
  cases l <;> cases f <;> simp_all [transfer, persist]

/-- **A carried fact is true of the member.** -/
theorem a_carried_fact_holds (l : Link) (f g : Fact) (c : Bool) (h : Heap) (o : Nat)
    (hi : inv l c h o) (hf : holds f c) (ht : transfer l f = some g) :
    g = .nonNull ∧ h o = some false := by
  obtain ⟨rfl, rfl⟩ := only_non_null_is_carried l f g ht
  refine ⟨rfl, ?_⟩
  simp only [holds] at hf
  subst hf
  cases l with
  | exact => exact hi
  | kept => exact hi rfl

/-- **A join keeps a link true on either side.** -/
theorem join_is_sound (a b : Link) (c : Bool) (h : Heap) (o : Nat)
    (hi : inv a c h o ∨ inv b c h o) : inv (join a b) c h o := by
  cases a <;> cases b <;> simp only [join]
  · rcases hi with hi | hi <;> exact hi
  all_goals
    rcases hi with hi | hi
    all_goals first
      | exact hi
      | exact exact_gives_kept c h o hi

/-- **A tested copy discharges the scope entry.** A copy tested non-null,
linked to the actual's member, gives the entry obligation; with the member
stable along the callee's trace, every read in the scope sees it non-null
(`QCore.NullMemberScope.a_scoped_use_sees_non_null`). -/
theorem a_tested_copy_discharges_the_scope_entry (oracle : Nat → Bool) (l : Link)
    (h : Heap) (o : Nat) (trace : List Ev)
    (hi : inv l false h o) (hwf : wf oracle h trace) (hs : stable trace = true)
    (hk : keeps o trace = true) : readsSeeNonNull oracle o h trace := by
  have hl : transfer l .nonNull = some .nonNull := by
    cases l <;> rfl
  have ho := (a_carried_fact_holds l .nonNull .nonNull false h o hi rfl hl).2
  exact a_scoped_use_sees_non_null oracle trace h o hwf hs hk ho

/-- **An unproved store breaks the equality**: why a memory write without a
stable member ends the link. -/
theorem an_unstable_write_breaks_the_link :
    ∃ (h : Heap) (e : Ev), inv .exact false h 0 ∧ ¬ inv .kept false (step (fun _ => true) h e) 0 := by
  refine ⟨fun _ => some false, .store 0 false, rfl, ?_⟩
  simp [inv, step]

/-- **A NULL copy says nothing of a kept link's member**: why only a
non-null fact is carried. -/
theorem a_kept_link_carries_no_null :
    ∃ (h : Heap), inv .kept true h 0 ∧ holds .null true ∧ h 0 = some false := by
  refine ⟨fun _ => some false, ?_, rfl, rfl⟩
  intro hc
  cases hc

/-! ## Decision outcomes (bound to the Rust by `null_member_copy.vectors.json`) -/

inductive LinkOutcome where
  | exact | kept | dropped
  deriving DecidableEq, Repr

def linkOutcome : Option Link → LinkOutcome
  | some .exact => .exact
  | some .kept => .kept
  | none => .dropped

def afterOutcome (l : Link) (e : CopyEvent) (s : Bool) : LinkOutcome :=
  linkOutcome (after l e s)

def joinOutcome (a b : Link) : LinkOutcome :=
  linkOutcome (some (join a b))

inductive Carried where
  | carried | notCarried
  deriving DecidableEq, Repr

def transferOutcome (l : Link) (f : Fact) : Carried :=
  match transfer l f with
  | some _ => .carried
  | none => .notCarried

theorem a_link_is_never_strengthened (l : Link) (e : CopyEvent) (s : Bool) :
    afterOutcome l e s ≠ .exact := by
  cases l <;> cases e <;> cases s <;> decide

end QCore.NullMemberCopy
