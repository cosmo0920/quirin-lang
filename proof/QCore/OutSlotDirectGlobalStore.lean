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

import QCore.OutSlotCallGlobalReach

/-!
# A direct by-name mention of a non-automatic object poisons a bound out slot (card OUT-SLOT-DIRECT-GLOBAL-STORE)

The decision implemented by
`crates/qcore-c-gateway/src/legacy_out_slot_direct_global_store.rs` (`keeps`,
`DirectGlobalFrame`) and its use in `legacy_out_slot_call_write.rs` and
`legacy_transfer.rs`.

Rule 11ra (`QCore.OutSlotCallGlobalReach`) reads only calls. In
`static char *g; static int r(char **buf) { char *data = x_alloc(8);
if (!data) return -1; *buf = data; g = 0; return 0; }` no call follows the
slot store, yet `r`'s own body writes the file-scope `g` by name; a caller may
pass `&g` as `buf`, so `g = 0` overwrites the bound out slot (`data` leaks and
the caller reads null).

This module applies rule 11ra's `Mention` reading directly to statements of
the function's own body:

* a bound slot is kept across a statement only when the function's AST was read
  (and every non-excluded mention located on a CFG-covered line) **and** every
  mention on the statement is excluded (`Mention.automatic` or
  `Mention.pointerFreeStaticRead`);
* any `Mention.staticOther` (a direct store, increment, compound assignment,
  address-of, member/element access, or pointer read of a file-scope, `static`,
  or `extern` object), or an unread/unlocated AST, poisons every bound out slot
  to `Abs.ambiguous`;
* an unwritten slot is untouched and stays sound.

## What this is not

A model of the statement-level decision over one slot, not of C's object model.
That automatic variables and pointer-free reads of non-automatic variables do
not overwrite the caller's out slot is carried as `Premises.excluded_mention`;
faithful Clang extraction is trust boundary 28.
-/

namespace QCore.OutSlotDirectGlobalStore

open QCore.OutSlotCallWrite
open QCore.OutSlotCallGlobalReach

/-- `keeps`: a bound slot is kept across a statement of the function's own
body only when the AST was read and every mention on the statement is
excluded. -/
def keeps (astRead : Bool) (mentions : List Mention) : Bool :=
  astRead && mentions.all mentionExcluded

/-- One row of the `keep` vector table: one statement mention and whether the
AST was read. -/
structure KeepQuery where
  astRead : Bool
  mention : Mention
  deriving DecidableEq, Repr

def keepsOne (q : KeepQuery) : Bool :=
  keeps q.astRead [q.mention]

/-- A concrete statement of the slot's own body: whether the AST was read,
each variable mention's class together with whether that mention's effect
writes the slot's object, and the data `d` left when a mention writes it. -/
structure Stmt where
  astRead : Bool
  mentions : List (Mention × Bool)
  d : Nat

def mentionClasses (s : Stmt) : List Mention := s.mentions.map Prod.fst

def designatesSlot (s : Stmt) : Bool := s.mentions.any Prod.snd

def effect (s : Stmt) (v : Val) : Val :=
  if designatesSlot s then .data s.d else v

/-- Whether the gateway keeps a bound slot across the statement. -/
def kept (s : Stmt) : Bool :=
  keeps s.astRead (mentionClasses s)

/-- The transfer after the statement's own effect: a bound slot survives only
when `kept s` holds; unwritten and already-poisoned slots stay as they are. -/
def transfer (s : Stmt) : Abs → Abs
  | .bound site => if kept s then .bound site else .ambiguous
  | a => a

/-- The reading the rule states: an excluded mention (an automatic object or a
pointer-free read of a non-automatic object) does not write the caller's out
slot. -/
structure Premises (s : Stmt) : Prop where
  excluded_mention : ∀ p ∈ s.mentions, mentionExcluded p.1 = true → p.2 = false

theorem no_kept_stmt_designates (s : Stmt) (h : Premises s) (hk : kept s = true) :
    designatesSlot s = false := by
  unfold kept keeps at hk
  simp only [Bool.and_eq_true] at hk
  obtain ⟨_, hall⟩ := hk
  unfold designatesSlot
  rw [List.any_eq_false]
  intro p hp
  have hx : mentionExcluded p.1 = true := by
    unfold mentionClasses at hall
    rw [List.all_eq_true] at hall
    exact hall p.1 (List.mem_map.mpr ⟨p, hp, rfl⟩)
  simp [h.excluded_mention p hp hx]

theorem transfer_sound (orig v : Val) (a : Abs) (s : Stmt) (h : Premises s)
    (hv : admits orig a v) : admits orig (transfer s a) (effect s v) := by
  cases a with
  | unwritten =>
    unfold effect
    split
    · exact Or.inr ⟨s.d, rfl⟩
    · exact hv
  | bound site =>
    cases hk : kept s
    · simp [transfer, hk, admits]
    · simp [transfer, hk, effect, no_kept_stmt_designates s h hk, hv]
  | ambiguous => simp [transfer, admits]

theorem a_static_other_mention_poisons (s : Stmt) (site : Nat)
    (hm : Mention.staticOther ∈ mentionClasses s) :
    transfer s (.bound site) = .ambiguous := by
  have : kept s = false := by
    unfold kept keeps
    cases hr : s.astRead
    · simp
    · simp only [Bool.true_and]
      rw [List.all_eq_false]
      exact ⟨.staticOther, hm, by decide⟩
  simp [transfer, this]

theorem an_unread_ast_poisons (mentions : List Mention) :
    keeps false mentions = false := by
  simp [keeps]

theorem an_unread_stmt_poisons (s : Stmt) (site : Nat) (hr : s.astRead = false) :
    transfer s (.bound site) = .ambiguous := by
  simp [transfer, kept, keeps, hr]

theorem kept_only_when_read_and_all_excluded (s : Stmt) (site : Nat)
    (h : transfer s (.bound site) = .bound site) :
    s.astRead = true ∧ ∀ m ∈ mentionClasses s, mentionExcluded m = true := by
  cases hk : kept s
  · simp [transfer, hk] at h
  · unfold kept keeps at hk
    simp only [Bool.and_eq_true] at hk
    exact ⟨hk.1, List.all_eq_true.mp hk.2⟩

theorem unwritten_stays_sound (orig v : Val) (s : Stmt) (hv : admits orig .unwritten v) :
    transfer s .unwritten = .unwritten ∧ admits orig .unwritten (effect s v) := by
  refine ⟨rfl, ?_⟩
  unfold effect
  split
  · exact Or.inr ⟨s.d, rfl⟩
  · exact hv

/-- Keeping a bound slot across a direct by-name store `g = 0` (no call) is
unsound: the caller may pass `&g`, so `g = 0` overwrites the slot with data
while the abstract state still claims `.bound site`. -/
theorem the_old_reading_is_unsound :
    ∃ (s : Stmt) (orig v : Val) (site : Nat), Premises s ∧ admits orig (.bound site) v ∧
      ¬ admits orig (.bound site) (effect s v) := by
  refine ⟨⟨true, [(.staticOther, true)], 0⟩, .data 1, .site 7, 7, ?_, rfl, ?_⟩
  · constructor
    intro p hp hx
    simp at hp
    subst hp
    simp [mentionExcluded] at hx
  · simp [admits, effect, designatesSlot]

theorem the_direct_global_store_poisons :
    transfer ⟨true, [(.staticOther, true)], 0⟩ (.bound 3) = .ambiguous := by
  decide

theorem a_pointer_free_global_read_keeps :
    transfer ⟨true, [(.pointerFreeStaticRead, false)], 0⟩ (.bound 3) = .bound 3 := by
  decide

theorem an_automatic_store_keeps :
    transfer ⟨true, [(.automatic, false)], 0⟩ (.bound 3) = .bound 3 := by
  decide

theorem an_unlocated_stmt_poisons :
    transfer ⟨false, [(.automatic, false)], 0⟩ (.bound 3) = .ambiguous := by
  decide

end QCore.OutSlotDirectGlobalStore
