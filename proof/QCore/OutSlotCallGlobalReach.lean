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

import QCore.OutSlotCallWrite

/-!
# A callee that may write a non-automatic object poisons a bound out slot (card FQ-30, OUT-SLOT-CALL-GLOBAL-REACH)

The decision implemented by `crates/qcore-c-gateway/src/legacy_out_slot_global_reach.rs`
(`Callee`, `keeps`, `Mention`, `mention_excluded`, the closure in `Reader`) and
its use in `legacy_out_slot_call_write.rs`'s `Frame::writes`, gateway rule 11ra.

Rule 11r(8) keeps a bound slot across a call whose actuals are all excluded
(`QCore.OutSlotCallWrite`). A callee may still write the slot's object
without any actual designating it: the caller may pass `&g` for a file-scope
`g` that the callee writes by name. Rule 11ra classifies every function a
call names (`Callee`):

* **bodiless** (no body in the unit) is excluded under the stated premise
  P-BORROW-FRAME for out slots;
* **global-free** (one body, and every body it reaches mentions only
  automatic objects and pointer-free reads of non-automatic ones, with no
  indirect call; `classify`, `closureFree`) is excluded under the body
  reading;
* everything else reaches: a body with another mention of a non-automatic
  object, an indirect call, several bodies, no AST.

The theorems:

* a kept call designates nothing under the premises (`no_kept_call_designates`),
  so the transfer is sound (`transfer_sound`);
* a call naming a reaching callee poisons a bound slot
  (`a_reaching_callee_poisons`), an unread call too (`an_unread_call_poisons`),
  and a bound slot survives only when every actual and every callee is
  excluded (`kept_only_when_all_excluded`);
* the rule only adds poisoning to 11r(8) (`refines_eleven_r_eight`) and agrees
  with it when every callee is excluded (`agrees_with_eleven_r_eight`);
* 11r(8)'s reading alone is unsound (`the_old_reading_is_unsound`);
* the body reading: a body is global-free exactly when every reachable body's
  every mention is excluded (`classify_global_free_iff`), and one write of a
  non-automatic object makes it reach (`a_static_mention_reaches`).

## What this is not

A model of the decision, not of C's object model or of a callee's body. That
a bodiless callee called with no reaching actual writes no caller object
(P-BORROW-FRAME for out slots), and that a body whose every reachable mention
is automatic or a pointer-free read of a non-automatic object writes no
caller object outside its actuals, are the rule's stated readings, carried
here as the `Premises` hypotheses, not proved. Clang's extraction is trust
boundary 28.
-/

namespace QCore.OutSlotCallGlobalReach

open QCore.OutSlotCallWrite

/-- How one function a call names may reach caller memory outside the
call's actuals (`Callee`). -/
inductive Callee where
  | bodiless
  | globalFree
  | reaching
  | indirect
  | ambiguous
  | unread
  deriving DecidableEq, Repr

/-- The callee classes whose own reach is excluded (`callee_excluded`). -/
def calleeExcluded : Callee → Bool
  | .bodiless | .globalFree => true
  | _ => false

/-- `keeps`: a bound slot is kept only when no actual reaches and every
function the call names is excluded. -/
def keeps (actualReaches : Bool) (callees : List Callee) : Bool :=
  !actualReaches && callees.all calleeExcluded

/-- One row of the `keep` vector table: a call naming one function. -/
structure KeepQuery where
  actualReaches : Bool
  callee : Callee
  deriving DecidableEq, Repr

def keepsOne (q : KeepQuery) : Bool :=
  keeps q.actualReaches [q.callee]

/-- Whether keeping a bound slot across a call rests on `P-BORROW-FRAME` for
out slots: the call keeps the slot and names a bodiless function (directly or
through a global-free body's closure). -/
def restsOnBorrowFrame (actualReaches : Bool) (callees : List Callee) : Bool :=
  keeps actualReaches callees && callees.any (· == .bodiless)

def restsOnBorrowFrameOne (q : KeepQuery) : Bool :=
  restsOnBorrowFrame q.actualReaches [q.callee]

/-- One mention a body makes (`Mention`). -/
inductive Mention where
  | automatic
  | pointerFreeStaticRead
  | staticOther
  | indirectCall
  deriving DecidableEq, Repr

/-- `mention_excluded`. -/
def mentionExcluded : Mention → Bool
  | .automatic | .pointerFreeStaticRead => true
  | _ => false

/-- A body is own-free when every mention it makes is excluded. -/
def ownFree (mentions : List Mention) : Bool :=
  mentions.all mentionExcluded

/-- The closure: every body reachable from the root (the root included). -/
def closureFree (bodies : List (List Mention)) : Bool :=
  bodies.all ownFree

/-- `Reader::classify`: no body is bodiless, one body is read through the
closure, several bodies are ambiguous. -/
def classify (bodyCount : Nat) (closure : List (List Mention)) : Callee :=
  if bodyCount = 0 then .bodiless
  else if bodyCount = 1 then (if closureFree closure then .globalFree else .reaching)
  else .ambiguous

/-- A concrete call over the slot: each actual's 11r(8) class and whether it
designates the slot's object, each named function's class and whether its
own writes (outside the actuals) designate the slot's object; `d` is the
data left when something designates it. -/
structure Call where
  actuals : List (Reach × Bool)
  callees : List (Callee × Bool)
  d : Nat

def actualClasses (c : Call) : List Reach := c.actuals.map Prod.fst

def calleeClasses (c : Call) : List Callee := c.callees.map Prod.fst

def designatesSlot (c : Call) : Bool :=
  c.actuals.any Prod.snd || c.callees.any Prod.snd

def effect (c : Call) (v : Val) : Val :=
  if designatesSlot c then .data c.d else v

/-- Whether the gateway keeps a bound slot across the call. -/
def kept (c : Call) : Bool :=
  keeps (OutSlotCallWrite.writes (actualClasses c)) (calleeClasses c)

/-- The transfer after the call's own effect. -/
def transfer (c : Call) : Abs → Abs
  | .bound s => if kept c then .bound s else .ambiguous
  | a => a

/-- The readings the rule states: an excluded actual designates nothing
(11r(8)); an excluded callee's own writes designate nothing (P-BORROW-FRAME
for out slots, and the global-free body reading). -/
structure Premises (c : Call) : Prop where
  excluded_actual : ∀ p ∈ c.actuals, excluded p.1 = true → p.2 = false
  excluded_callee : ∀ p ∈ c.callees, calleeExcluded p.1 = true → p.2 = false

theorem no_kept_call_designates (c : Call) (h : Premises c) (hk : kept c = true) :
    designatesSlot c = false := by
  unfold kept keeps at hk
  simp only [Bool.and_eq_true, Bool.not_eq_true'] at hk
  obtain ⟨hw, hall⟩ := hk
  unfold designatesSlot
  simp only [Bool.or_eq_false_iff]
  constructor
  · rw [List.any_eq_false]
    intro p hp
    have hx : excluded p.1 = true := by
      unfold OutSlotCallWrite.writes actualClasses at hw
      rw [List.any_eq_false] at hw
      have := hw p.1 (List.mem_map.mpr ⟨p, hp, rfl⟩)
      simpa using this
    simp [h.excluded_actual p hp hx]
  · rw [List.any_eq_false]
    intro p hp
    have hx : calleeExcluded p.1 = true := by
      unfold calleeClasses at hall
      rw [List.all_eq_true] at hall
      exact hall p.1 (List.mem_map.mpr ⟨p, hp, rfl⟩)
    simp [h.excluded_callee p hp hx]

theorem transfer_sound (orig v : Val) (a : Abs) (c : Call) (h : Premises c)
    (hv : admits orig a v) : admits orig (transfer c a) (effect c v) := by
  cases a with
  | unwritten =>
    unfold effect
    split
    · exact Or.inr ⟨c.d, rfl⟩
    · exact hv
  | bound s =>
    cases hk : kept c
    · simp [transfer, hk, admits]
    · simp [transfer, hk, effect, no_kept_call_designates c h hk, hv]
  | ambiguous => simp [transfer, admits]

theorem a_reaching_callee_poisons (c : Call) (s : Nat) (k : Callee)
    (hk : k ∈ calleeClasses c) (hx : calleeExcluded k = false) :
    transfer c (.bound s) = .ambiguous := by
  have : kept c = false := by
    unfold kept keeps
    cases hw : OutSlotCallWrite.writes (actualClasses c)
    · simp only [Bool.not_false, Bool.true_and]
      rw [List.all_eq_false]
      exact ⟨k, hk, by simp [hx]⟩
    · simp
  simp [transfer, this]

theorem an_unread_call_poisons (actualReaches : Bool) :
    keeps actualReaches [.unread] = false := by
  cases actualReaches <;> decide

theorem kept_only_when_all_excluded (c : Call) (s : Nat)
    (h : transfer c (.bound s) = .bound s) :
    (∀ a ∈ actualClasses c, excluded a = true) ∧
      (∀ k ∈ calleeClasses c, calleeExcluded k = true) := by
  cases hk : kept c
  · simp [transfer, hk] at h
  · unfold kept keeps at hk
    simp only [Bool.and_eq_true, Bool.not_eq_true'] at hk
    obtain ⟨hw, hall⟩ := hk
    refine ⟨?_, ?_⟩
    · intro a ha
      unfold OutSlotCallWrite.writes at hw
      rw [List.any_eq_false] at hw
      simpa using hw a ha
    · rw [List.all_eq_true] at hall
      exact hall

theorem agrees_with_eleven_r_eight (c : Call) (a : Abs)
    (hall : ∀ k ∈ calleeClasses c, calleeExcluded k = true) :
    transfer c a = OutSlotCallWrite.transfer (actualClasses c) a := by
  have hcall : (calleeClasses c).all calleeExcluded = true := List.all_eq_true.mpr hall
  cases a with
  | bound s =>
    cases hw : OutSlotCallWrite.writes (actualClasses c) <;>
      simp [transfer, kept, keeps, hw, hcall, OutSlotCallWrite.transfer]
  | unwritten => simp [transfer, OutSlotCallWrite.transfer]
  | ambiguous => simp [transfer, OutSlotCallWrite.transfer]

theorem refines_eleven_r_eight (c : Call) (a : Abs) :
    transfer c a = OutSlotCallWrite.transfer (actualClasses c) a ∨
      transfer c a = .ambiguous := by
  cases a with
  | bound s =>
    cases hk : kept c
    · exact Or.inr (by simp [transfer, hk])
    · left
      unfold kept keeps at hk
      simp only [Bool.and_eq_true, Bool.not_eq_true'] at hk
      simp [transfer, kept, keeps, hk.1, hk.2, OutSlotCallWrite.transfer]
  | unwritten => exact Or.inl (by simp [transfer, OutSlotCallWrite.transfer])
  | ambiguous => exact Or.inl (by simp [transfer, OutSlotCallWrite.transfer])

/-- 11r(8)'s reading alone keeps the slot across `reset()`, whose body writes
the file-scope object the caller passed as the slot. -/
theorem the_old_reading_is_unsound :
    ∃ (c : Call) (orig v : Val) (s : Nat), Premises c ∧ admits orig (.bound s) v ∧
      ¬ admits orig (OutSlotCallWrite.transfer (actualClasses c) (.bound s)) (effect c v) := by
  refine ⟨⟨[], [(.reaching, true)], 0⟩, .data 1, .site 7, 7, ?_, rfl, ?_⟩
  · constructor
    · intro p hp
      simp at hp
    · intro p hp hx
      simp at hp
      subst hp
      simp [calleeExcluded] at hx
  · simp [OutSlotCallWrite.transfer, OutSlotCallWrite.writes, actualClasses, admits, effect,
      designatesSlot]

theorem the_reset_shape_poisons :
    transfer ⟨[], [(.reaching, true)], 0⟩ (.bound 3) = .ambiguous := by
  decide

theorem a_bodiless_scalar_call_keeps :
    transfer ⟨[(.scalar, false)], [(.bodiless, false)], 0⟩ (.bound 3) = .bound 3 := by
  decide

theorem a_global_free_helper_keeps :
    transfer ⟨[(.scalar, false)], [(.globalFree, false)], 0⟩ (.bound 3) = .bound 3 := by
  decide

theorem classify_global_free_iff (closure : List (List Mention)) :
    classify 1 closure = .globalFree ↔ ∀ b ∈ closure, ∀ m ∈ b, mentionExcluded m = true := by
  unfold classify closureFree ownFree
  constructor
  · intro h b hb m hm
    cases hc : closure.all (fun ms => ms.all mentionExcluded)
    · simp [hc] at h
    · rw [List.all_eq_true] at hc
      have := hc b hb
      rw [List.all_eq_true] at this
      exact this m hm
  · intro h
    have : closure.all (fun ms => ms.all mentionExcluded) = true := by
      rw [List.all_eq_true]
      intro b hb
      rw [List.all_eq_true]
      exact h b hb
    simp [this]

theorem a_static_mention_reaches (before after : List Mention)
    (rest : List (List Mention)) :
    classify 1 ((before ++ .staticOther :: after) :: rest) = .reaching := by
  simp [classify, closureFree, ownFree, mentionExcluded]

theorem an_indirect_call_reaches (rest : List (List Mention)) :
    classify 1 ([.indirectCall] :: rest) = .reaching := by
  simp [classify, closureFree, ownFree, mentionExcluded]

/-- Whether keeping a bound slot across `c` rests on `P-BORROW-FRAME` for
out slots. -/
def callRestsOnBorrowFrame (c : Call) : Bool :=
  restsOnBorrowFrame (OutSlotCallWrite.writes (actualClasses c)) (calleeClasses c)

/-- The premises needed when `P-BORROW-FRAME` for out slots is NOT invoked:
only excluded actuals (11r(8)) and global-free bodies, with no hypothesis
for bodiless callees. -/
structure GlobalFreePremises (c : Call) : Prop where
  excluded_actual : ∀ p ∈ c.actuals, excluded p.1 = true → p.2 = false
  excluded_global_free : ∀ p ∈ c.callees, p.1 = .globalFree → p.2 = false

theorem rests_on_borrow_frame_implies_kept (actualReaches : Bool) (callees : List Callee)
    (h : restsOnBorrowFrame actualReaches callees = true) :
    keeps actualReaches callees = true := by
  unfold restsOnBorrowFrame at h
  simp only [Bool.and_eq_true] at h
  exact h.1

theorem no_borrow_frame_without_bodiless (actualReaches : Bool) (callees : List Callee)
    (h : ∀ k ∈ callees, k ≠ .bodiless) :
    restsOnBorrowFrame actualReaches callees = false := by
  unfold restsOnBorrowFrame
  have hany : callees.any (· == .bodiless) = false := by
    rw [List.any_eq_false]
    intro k hk
    simp [h k hk]
  simp [hany]

theorem bodiless_kept_call_rests_on_borrow_frame (c : Call)
    (hk : kept c = true) (hb : .bodiless ∈ calleeClasses c) :
    callRestsOnBorrowFrame c = true := by
  unfold callRestsOnBorrowFrame restsOnBorrowFrame
  rw [Bool.and_eq_true]
  refine ⟨hk, ?_⟩
  rw [List.any_eq_true]
  exact ⟨.bodiless, hb, by decide⟩

theorem global_free_only_needs_no_borrow_frame (c : Call)
    (hg : ∀ k ∈ calleeClasses c, k = .globalFree) :
    callRestsOnBorrowFrame c = false := by
  apply no_borrow_frame_without_bodiless
  intro k hk
  rw [hg k hk]
  decide

theorem no_kept_call_designates_without_borrow_frame (c : Call)
    (h : GlobalFreePremises c) (hk : kept c = true)
    (hn : callRestsOnBorrowFrame c = false) :
    designatesSlot c = false := by
  unfold kept keeps at hk
  simp only [Bool.and_eq_true, Bool.not_eq_true'] at hk
  obtain ⟨hw, hall⟩ := hk
  have hnobod : ∀ k ∈ calleeClasses c, k ≠ .bodiless := by
    intro k hkmem hkeq
    subst hkeq
    have htrue : callRestsOnBorrowFrame c = true :=
      bodiless_kept_call_rests_on_borrow_frame c (by
        unfold kept keeps
        simp [hw, hall]) hkmem
    rw [hn] at htrue
    cases htrue
  unfold designatesSlot
  simp only [Bool.or_eq_false_iff]
  constructor
  · rw [List.any_eq_false]
    intro p hp
    have hx : excluded p.1 = true := by
      unfold OutSlotCallWrite.writes actualClasses at hw
      rw [List.any_eq_false] at hw
      have := hw p.1 (List.mem_map.mpr ⟨p, hp, rfl⟩)
      simpa using this
    simp [h.excluded_actual p hp hx]
  · rw [List.any_eq_false]
    intro p hp
    have hmem : p.1 ∈ calleeClasses c := List.mem_map.mpr ⟨p, hp, rfl⟩
    have hx : calleeExcluded p.1 = true := by
      rw [List.all_eq_true] at hall
      exact hall p.1 hmem
    have hne : p.1 ≠ .bodiless := hnobod p.1 hmem
    have hgf : p.1 = .globalFree := by
      cases h1 : p.1 <;> simp [h1, calleeExcluded] at hx hne ⊢
    simp [h.excluded_global_free p hp hgf]

end QCore.OutSlotCallGlobalReach
