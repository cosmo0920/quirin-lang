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
# A released clean fresh object does not poison a bound out slot (card OUT-SLOT-CALL-WRITE-FRESH-OBJECT)

The decision implemented by `crates/qcore-c-gateway/src/legacy_out_slot_fresh_object.rs`
(`Mention`, `Source`, `clean`, `spares`) and its use in
`legacy_out_slot_call_write.rs`'s `Frame::writes`, gateway rule 11r(9).

Rule 11r(8) reads the value of a local pointer as reaching caller memory. A
local is *clean* when its initialiser is a null pointer constant or a fresh
constructor call handed no address, and every mention of it is a null test,
a scalar member read, a member store of a value carrying no address, a clean
assignment, or an actual of a call with a scalar or `void` result whose
other actuals carry no address (`clean`).

* **The object's reach.** An abstract bit says whether the object, or what
  its members designate, may reach caller memory. Under the frame premise
  (`FramePremise`: an allowed mention leaves the bit as it is; a constructor
  handed no address starts it clear), a clean local's object never reaches
  (`a_clean_object_reaches_nothing`). Every mention outside the list can set
  it (`an_unlisted_mention_can_reach`), so the list is needed.
* **The call.** An actual is 11r(8)'s class or a candidate local with its
  cleanliness and whether the call releases it. Such an actual is spared
  only when it is clean and released (`spared`). The transfer is sound under
  the premises (`transfer_sound`). It agrees with 11r(8) on every call with
  no candidate actual (`agrees_with_eleven_r_eight`). A clean but unreleased
  local and an unclean released one both poison a bound slot
  (`an_unreleased_clean_local_poisons`, `an_unclean_released_local_poisons`).
* **The vectors.** `freshVectors` is the Rust `FRESH_VECTORS`, one per
  fixture (`fresh_vectors_hold`).

## What this is not

A model of the decision, not of C's object model. That a callee reaches
caller memory only through what its actuals designate and what is reachable
from there (11r(8)'s own frame, extended to a constructor's result), and that
a fresh heap result is distinct from every object live at the function's
entry, are the rule's stated premises, carried here as hypotheses
(`FramePremise`, `Premises`), not proved. File-scope reach is
OUT-SLOT-CALL-GLOBAL-REACH's.
-/

namespace QCore.OutSlotCallWriteFresh

open QCore.OutSlotCallWrite

/-- The Rust `Mention`. -/
inductive Mention where
  | assignClean
  | assignOther
  | nullTest
  | scalarMemberRead
  | cleanMemberStore
  | memberStoreAddress
  | cleanCall
  | callWithAddress
  | pointerResultCall
  | pointerMemberRead
  | other
  deriving DecidableEq, Repr

def Mention.allowed : Mention → Bool
  | .assignClean | .nullTest | .scalarMemberRead | .cleanMemberStore | .cleanCall => true
  | _ => false

/-- The Rust `Source`. -/
inductive Source where
  | null
  | freshClean
  | freshAddress
  | other
  deriving DecidableEq, Repr

def Source.clean : Source → Bool
  | .null | .freshClean => true
  | _ => false

/-- The Rust `clean`. -/
def clean (s : Source) (ms : List Mention) : Bool :=
  s.clean && ms.all Mention.allowed

/-- The Rust `spares`. -/
def spares (c released : Bool) : Bool := c && released

/-! ## The object's reach -/

/-- What one mention, then the initialiser, may do to the reach bit. -/
structure FramePremise (step : Mention → Bool → Bool) (start : Source → Bool) : Prop where
  allowed_keeps : ∀ m b, m.allowed = true → step m b = b
  clean_start : ∀ s, s.clean = true → start s = false

/-- The reach bit after the mentions, in order. -/
def reach (step : Mention → Bool → Bool) (start : Bool) (ms : List Mention) : Bool :=
  ms.foldl (fun b m => step m b) start

theorem allowed_mentions_keep (step : Mention → Bool → Bool) (start : Source → Bool)
    (h : FramePremise step start) (b : Bool) (ms : List Mention)
    (ha : ms.all Mention.allowed = true) : reach step b ms = b := by
  induction ms generalizing b with
  | nil => rfl
  | cons m ms ih =>
    simp only [List.all_cons, Bool.and_eq_true] at ha
    simp only [reach, List.foldl_cons] at ih ⊢
    rw [h.allowed_keeps m b ha.1]
    exact ih b ha.2

theorem a_clean_object_reaches_nothing (step : Mention → Bool → Bool) (start : Source → Bool)
    (h : FramePremise step start) (s : Source) (ms : List Mention)
    (hc : clean s ms = true) : reach step (start s) ms = false := by
  simp only [clean, Bool.and_eq_true] at hc
  rw [allowed_mentions_keep step start h _ ms hc.2]
  exact h.clean_start s hc.1

/-- Each unlisted mention can make the object reach caller memory: the
list cannot be widened to it under the frame premise alone. -/
theorem an_unlisted_mention_can_reach (m : Mention) (hm : m.allowed = false) :
    ∃ step start, FramePremise step start ∧ reach step (start .freshClean) [m] = true := by
  refine ⟨fun m' b => if m'.allowed then b else true, fun s => !s.clean, ?_, ?_⟩
  · constructor
    · intro m' b h'
      simp [h']
    · intro s hs
      simp [hs]
  · simp [reach, hm]

/-- An unclean initialiser can start the object reaching. -/
theorem an_unclean_source_can_reach (s : Source) (hs : s.clean = false) :
    ∃ step start, FramePremise step start ∧ reach step (start s) [] = true := by
  refine ⟨fun _ b => b, fun s' => !s'.clean, ?_, ?_⟩
  · exact ⟨fun _ _ _ => rfl, fun s' h' => by simp [h']⟩
  · simp [reach, hs]

/-! ## The call -/

/-- An actual: 11r(8)'s class, or a candidate local (clean, released). -/
inductive Actual where
  | base (r : Reach)
  | local (c : Bool) (released : Bool)
  deriving DecidableEq, Repr

def spared : Actual → Bool
  | .base r => excluded r
  | .local c released => spares c released

/-- `Frame::writes` under 11r(9). -/
def writes' (actuals : List Actual) : Bool :=
  actuals.any fun a => !spared a

def transfer' (actuals : List Actual) : Abs → Abs
  | .bound s => if writes' actuals then .ambiguous else .bound s
  | a => a

/-- A concrete call: each actual and whether it designates (or leads the
callee to) the slot's object. -/
structure Call' where
  actuals : List (Actual × Bool)
  d : Nat

def classes' (c : Call') : List Actual := c.actuals.map Prod.fst

def designatesSlot' (c : Call') : Bool := c.actuals.any Prod.snd

def effect' (c : Call') (v : Val) : Val :=
  if designatesSlot' c then .data c.d else v

/-- The readings the rule states: 11r(8)'s excluded classes designate
nothing, and a clean local the call releases leads the callee to no caller
object (`a_clean_object_reaches_nothing` under the frame premise, with the
fresh object distinct from every object live at entry). -/
structure Premises (c : Call') : Prop where
  spared_designates_nothing : ∀ p ∈ c.actuals, spared p.1 = true → p.2 = false

theorem no_unspared_actual_designates (c : Call') (h : Premises c)
    (hw : writes' (classes' c) = false) : designatesSlot' c = false := by
  unfold writes' classes' at hw
  unfold designatesSlot'
  rw [List.any_eq_false] at hw ⊢
  intro p hp
  have hx : spared p.1 = true := by
    have := hw p.1 (List.mem_map.mpr ⟨p, hp, rfl⟩)
    simpa using this
  simp [h.spared_designates_nothing p hp hx]

theorem kept_when_every_actual_is_spared (actuals : List Actual) (a : Abs)
    (hw : writes' actuals = false) : transfer' actuals a = a := by
  cases a <;> simp [transfer', hw]

theorem transfer_sound (orig v : Val) (a : Abs) (c : Call') (h : Premises c)
    (hv : admits orig a v) : admits orig (transfer' (classes' c) a) (effect' c v) := by
  cases hw : writes' (classes' c)
  · rw [kept_when_every_actual_is_spared _ a hw]
    simp [effect', no_unspared_actual_designates c h hw, hv]
  · cases a with
    | unwritten =>
      unfold effect'
      split
      · exact Or.inr ⟨c.d, rfl⟩
      · exact hv
    | bound s => simp [transfer', hw, admits]
    | ambiguous => simp [transfer', admits]

/-- Every other position keeps 11r(8)'s reading byte for byte. -/
theorem agrees_with_eleven_r_eight (rs : List Reach) :
    writes' (rs.map .base) = writes rs := by
  induction rs with
  | nil => rfl
  | cons r rs ih =>
    simp only [List.map_cons, writes', List.any_cons, spared] at ih ⊢
    unfold writes at ih ⊢
    simp only [List.any_cons]
    rw [ih]

theorem transfer_agrees (rs : List Reach) (a : Abs) :
    transfer' (rs.map .base) a = transfer rs a := by
  cases a <;> simp [transfer', transfer, agrees_with_eleven_r_eight]

theorem an_unreleased_clean_local_poisons (s : Nat) :
    transfer' [.local true false] (.bound s) = .ambiguous := by
  simp [transfer', writes', spared, spares, excluded]

theorem an_unclean_released_local_poisons (s : Nat) :
    transfer' [.local false true] (.bound s) = .ambiguous := by
  simp [transfer', writes', spared, spares, excluded]

theorem a_clean_released_local_keeps (s : Nat) :
    transfer' [.local true true] (.bound s) = .bound s := by
  simp [transfer', writes', spared, spares, excluded]

/-- A spared local beside a reaching actual still poisons. -/
theorem a_reaching_actual_beside_a_spared_local_poisons (s : Nat) :
    transfer' [.local true true, .base .formal] (.bound s) = .ambiguous := by
  simp [transfer', writes', spared, spares, excluded]

/-! ## The vectors -/

/-- The Rust `FRESH_VECTORS`: initialiser, mentions, released, kept. -/
def freshVectors : List (Source × List Mention × Bool × Bool) := [
  -- a_fresh_object_released_after_the_slot
  (.freshClean, [.cleanCall], true, true),
  -- a_fresh_object_with_scalar_members_released_after_the_slot
  (.freshClean, [.nullTest, .cleanMemberStore, .cleanMemberStore, .nullTest,
    .scalarMemberRead, .cleanCall], true, true),
  -- a_possibly_null_fresh_object_released_under_its_test
  (.freshClean, [.nullTest, .cleanCall], true, true),
  -- a_fresh_object_assigned_after_a_null_initialiser
  (.null, [.assignClean, .cleanCall], true, true),
  -- a_fresh_object_used_by_a_clean_call_before_the_slot
  (.freshClean, [.cleanCall, .cleanCall], true, true),
  -- a_borrowed_or_global_object_still_poisons (the non-owning result)
  (.other, [.cleanCall], true, false),
  -- a_member_stored_from_caller_memory_still_poisons
  (.freshClean, [.nullTest, .memberStoreAddress, .cleanCall], true, false),
  -- a_call_handing_the_object_caller_memory_still_poisons (attach)
  (.freshClean, [.callWithAddress, .cleanCall], true, false),
  -- a_call_handing_the_object_caller_memory_still_poisons (second actual)
  (.freshClean, [.callWithAddress], true, false),
  -- a_const_source_copied_into_the_object_still_poisons
  (.freshClean, [.callWithAddress, .cleanCall], true, false),
  -- a_call_that_does_not_release_the_object_still_poisons
  (.freshClean, [.cleanCall, .cleanCall], false, false),
  -- a_constructor_handed_caller_memory_still_poisons
  (.freshAddress, [.cleanCall], true, false),
  -- a_copied_or_address_taken_object_still_poisons (the copy `q`)
  (.other, [.cleanCall], true, false),
  -- a_copied_or_address_taken_object_still_poisons (`&o`)
  (.freshClean, [.other, .cleanCall], true, false),
  -- the_move_out_shape_still_refuses
  (.freshClean, [.nullTest, .pointerMemberRead, .cleanMemberStore, .cleanCall], true, false)
]

theorem fresh_vectors_hold :
    freshVectors.all (fun (s, ms, released, kept) => spares (clean s ms) released == kept) = true := by
  decide

/-- Each kept vector keeps a bound slot, each other poisons it. -/
theorem fresh_vectors_transfer :
    freshVectors.all (fun (s, ms, released, kept) =>
      transfer' [.local (clean s ms) released] (.bound 0) == (if kept then .bound 0 else .ambiguous))
      = true := by
  decide

end QCore.OutSlotCallWriteFresh
