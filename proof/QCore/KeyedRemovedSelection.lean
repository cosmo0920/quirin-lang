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

import Init.Data.List.Lemmas
import QCore.DetachSameItem
import QCore.RemovedSelection

/-!
# Checked string-keyed removed-selection composition (gateway rule 33)

Abstract model of the string-keyed extension of `rule-33-removed-selection`
and `legacy_selection.rs` (`cJSON_DetachItemFromObject`,
`cJSON_DetachItemFromObjectCaseSensitive`, `cJSON_DeleteItemFromObject`,
`cJSON_DeleteItemFromObjectCaseSensitive`).

A checked keyed lookup (`get_object_item` wrapped by `cJSON_GetObjectItem` /
`cJSON_GetObjectItemCaseSensitive`) traverses `object->child` along `->next`
links and returns either `NULL` or a child node reached on that chain.
Composing that selection with same-item `Removed` (`cJSON_DetachItemViaPointer`)
preserves the ownership identity inventory, and composing with one nullable
release (`cJSON_Delete`) releases exactly the selected child.

Callers of keyed frames never expand (`callerExpand .keyed = false`) until
string-key membership is independently tracked; membership is never derived
from borrowed-from provenance or the detach representation premise. Source
extraction and Rust/Lean correspondence remain maintained boundary-28 premises;
`frameVectors` and `selectionVectors` bind the Rust decision tables.
-/
namespace QCore.KeyedRemovedSelection

open QCore.DetachSameItem (State Outcome restore nullOutcome)
open QCore.RemovedSelection (releaseResult)

/-- One child node in the parent's `child`/`next` chain, with its optional key. -/
structure KeyedEntry where
  child : Nat
  key : Option String
deriving DecidableEq, Repr

/-- ASCII lowercase of a character (matches `u8::to_ascii_lowercase`). -/
def asciiLowerNat (n : Nat) : Nat :=
  if 65 ≤ n && n ≤ 90 then n + 32 else n

/-- ASCII case-insensitive equality on character lists. -/
def asciiEqIgnoreCaseList : List Char → List Char → Bool
  | [], [] => true
  | a :: as, b :: bs => asciiLowerNat a.toNat == asciiLowerNat b.toNat && asciiEqIgnoreCaseList as bs
  | _, _ => false

/-- ASCII case-sensitive or case-insensitive key match. -/
def keyMatch (caseSensitive : Bool) (a b : String) : Bool :=
  if caseSensitive then a == b else asciiEqIgnoreCaseList a.toList b.toList

/-- Recursive `child`/`next` scan helper for [`keyedLookup`]. -/
def scanKeyed (t : String) (caseSensitive : Bool) : List KeyedEntry → Option Nat
  | [] => none
  | e :: rest =>
    match e.key with
    | none => if caseSensitive then none else scanKeyed t caseSensitive rest
    | some k => if keyMatch caseSensitive k t then some e.child else scanKeyed t caseSensitive rest

/-- Finite model of `get_object_item`'s `child`/`next` scan.
When `caseSensitive` is true, a node with `string == NULL` stops the loop
(`current_element->string != NULL`) and the post-loop check returns `NULL`.
When `caseSensitive` is false, a `NULL` key does not match a non-NULL target
and the loop advances. -/
def keyedLookup (entries : List KeyedEntry) (target : Option String) (caseSensitive : Bool) :
    Option Nat :=
  match target with
  | none => none
  | some t => scanKeyed t caseSensitive entries

theorem null_key_selects_nothing (entries : List KeyedEntry) (cs : Bool) :
    keyedLookup entries none cs = none := by
  rfl

private theorem scan_is_member (t : String) (cs : Bool) :
    ∀ (entries : List KeyedEntry) (c : Nat),
      scanKeyed t cs entries = some c → c ∈ entries.map (·.child)
  | [], _, h => by simp [scanKeyed] at h
  | e :: rest, c, h => by
    unfold scanKeyed at h
    cases hk : e.key with
    | none =>
      simp only [hk] at h
      cases cs with
      | true => simp at h
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte] at h
        exact List.mem_cons_of_mem _ (scan_is_member t false rest c h)
    | some k =>
      simp only [hk] at h
      by_cases hm : keyMatch cs k t = true
      · simp only [hm, ↓reduceIte, Option.some.injEq] at h
        subst h
        exact List.mem_cons_self
      · simp only [hm] at h
        exact List.mem_cons_of_mem _ (scan_is_member t cs rest c h)

/-- Every non-NULL keyed selection is a member of the parent's child chain. -/
theorem keyed_selected_is_a_member (entries : List KeyedEntry) (target : Option String)
    (cs : Bool) (c : Nat) (h : keyedLookup entries target cs = some c) :
    c ∈ entries.map (·.child) := by
  cases target with
  | none => simp [keyedLookup] at h
  | some t =>
    exact scan_is_member t cs entries c h

/-- Keyed `F`: detach the keyed selection and return it. -/
def detachFromObject (s : State) (entries : List KeyedEntry) (target : Option String)
    (cs : Bool) : Outcome :=
  match keyedLookup entries target cs with
  | none => nullOutcome s
  | some c => restore s c

theorem detach_result_is_keyed_selection (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) :
    (detachFromObject s entries target cs).result = keyedLookup entries target cs := by
  unfold detachFromObject
  cases keyedLookup entries target cs <;> simp [nullOutcome, restore]

theorem no_keyed_selection_moves_nothing (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) (h : keyedLookup entries target cs = none) :
    (detachFromObject s entries target cs).state = s := by
  simp [detachFromObject, h, nullOutcome]

theorem keyed_selected_child_leaves_parent_custody (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) (c : Nat)
    (h : keyedLookup entries target cs = some c) :
    c ∉ (detachFromObject s entries target cs).state.children ∧
    c ∈ (detachFromObject s entries target cs).state.direct := by
  simp [detachFromObject, h, restore]

theorem keyed_detach_preserves_other_children (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) (c other : Nat)
    (h : keyedLookup entries target cs = some c) (distinct : other ≠ c) :
    other ∈ (detachFromObject s entries target cs).state.children ↔ other ∈ s.children := by
  simp [detachFromObject, h, restore, distinct]

theorem keyed_detach_does_not_allocate_or_release (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) :
    (detachFromObject s entries target cs).state.live = s.live ∧
    (detachFromObject s entries target cs).state.parent = s.parent := by
  unfold detachFromObject
  cases keyedLookup entries target cs <;> simp [nullOutcome, restore]

/-- The ownership partition changes and its identity inventory does not,
provided `entries` lists the parent's represented children. -/
theorem keyed_detach_inventory_is_preserved (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) (object : Nat)
    (hchain : entries.map (·.child) = s.children) :
    (object ∈ (detachFromObject s entries target cs).state.children ∨
      object ∈ (detachFromObject s entries target cs).state.direct) ↔
    (object ∈ s.children ∨ object ∈ s.direct) := by
  cases h : keyedLookup entries target cs with
  | none => simp [detachFromObject, h, nullOutcome]
  | some c =>
    have member : c ∈ s.children := hchain ▸ keyed_selected_is_a_member entries target cs c h
    simpa [detachFromObject, h] using
      QCore.DetachSameItem.custody_identity_inventory_is_preserved s c object member

/-- Keyed `G`: detach the keyed selection, then release the result. -/
def deleteFromObject (s : State) (entries : List KeyedEntry) (target : Option String)
    (cs : Bool) : State × Option Nat :=
  releaseResult (detachFromObject s entries target cs)

theorem keyed_delete_releases_exactly_the_selection (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) :
    (deleteFromObject s entries target cs).2 = keyedLookup entries target cs := by
  unfold deleteFromObject detachFromObject
  cases keyedLookup entries target cs <;> simp [releaseResult, nullOutcome, restore]

theorem keyed_delete_without_selection_changes_nothing (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) (h : keyedLookup entries target cs = none) :
    (deleteFromObject s entries target cs).1 = s := by
  simp [deleteFromObject, detachFromObject, h, nullOutcome, releaseResult]

theorem keyed_delete_leaves_no_obligation_for_the_child (s : State) (entries : List KeyedEntry)
    (target : Option String) (cs : Bool) (c : Nat)
    (h : keyedLookup entries target cs = some c) :
    c ∉ (deleteFromObject s entries target cs).1.children ∧
    c ∉ (deleteFromObject s entries target cs).1.direct ∧
    c ∉ (deleteFromObject s entries target cs).1.live := by
  simp [deleteFromObject, detachFromObject, h, restore, releaseResult]

/-- `rule_33_removed_selection::SelectionKind`. -/
inductive SelectionKind where
  | indexed
  | keyed
deriving DecidableEq, Repr

/-- Whether caller statements of a checked frame may expand. Only indexed
frames expand at decimal-constant call sites; keyed frames stay unexpanded
until caller string-key membership is tracked. -/
def callerExpand : SelectionKind → Bool
  | .indexed => true
  | .keyed => false

theorem caller_expand_iff_indexed (k : SelectionKind) :
    callerExpand k = true ↔ k = .indexed := by
  cases k <;> simp [callerExpand]

/-- `rule_33_removed_selection::KeyedFrameFacts`. -/
structure KeyedFrameFacts where
  completeRecord : Bool
  childNextFields : Bool
  stringField : Bool
  readonlyLookupBody : Bool
  comparatorsReadonly : Bool
  borrowedLookupContracts : Bool
  lookupWrapperBody : Bool
  detachContract : Bool
  runsThisBody : Bool
deriving DecidableEq, Repr

/-- `rule_33_removed_selection::accept_keyed_frame`. -/
def acceptKeyedFrame (f : KeyedFrameFacts) : Bool :=
  f.completeRecord && f.childNextFields && f.stringField && f.readonlyLookupBody &&
    f.comparatorsReadonly && f.borrowedLookupContracts && f.lookupWrapperBody &&
    f.detachContract && f.runsThisBody

theorem accept_keyed_frame_needs_every_fact (f : KeyedFrameFacts) :
    acceptKeyedFrame f = true ↔
      f.completeRecord = true ∧ f.childNextFields = true ∧ f.stringField = true ∧
      f.readonlyLookupBody = true ∧ f.comparatorsReadonly = true ∧
      f.borrowedLookupContracts = true ∧ f.lookupWrapperBody = true ∧
      f.detachContract = true ∧ f.runsThisBody = true := by
  cases f
  simp [acceptKeyedFrame, Bool.and_eq_true, and_assoc]

/-- Shared with `rule_33_removed_selection::KEYED_FRAME_VECTORS`. -/
def frameVectors : List (KeyedFrameFacts × Bool) := [
  (⟨true, true, true, true, true, true, true, true, true⟩, true),
  (⟨false, true, true, true, true, true, true, true, true⟩, false),
  (⟨true, false, true, true, true, true, true, true, true⟩, false),
  (⟨true, true, false, true, true, true, true, true, true⟩, false),
  (⟨true, true, true, false, true, true, true, true, true⟩, false),
  (⟨true, true, true, true, false, true, true, true, true⟩, false),
  (⟨true, true, true, true, true, false, true, true, true⟩, false),
  (⟨true, true, true, true, true, true, false, true, true⟩, false),
  (⟨true, true, true, true, true, true, true, false, true⟩, false),
  (⟨true, true, true, true, true, true, true, true, false⟩, false)
]

theorem frame_vectors_hold :
    frameVectors.all (fun (f, expected) => acceptKeyedFrame f == expected) = true := by
  decide

/-- Concrete selection vectors shared with `rule_33_removed_selection::keyed_selection`. -/
def selectionVectors : List (List KeyedEntry × Option String × Bool × Option Nat) := [
  ([⟨10, some "alpha"⟩, ⟨20, some "Beta"⟩], none, true, none),
  ([⟨10, some "alpha"⟩, ⟨20, some "Beta"⟩], some "alpha", true, some 10),
  ([⟨10, some "alpha"⟩, ⟨20, some "Beta"⟩], some "beta", true, none),
  ([⟨10, some "alpha"⟩, ⟨20, some "Beta"⟩], some "beta", false, some 20),
  ([⟨10, none⟩, ⟨20, some "beta"⟩], some "beta", true, none),
  ([⟨10, none⟩, ⟨20, some "beta"⟩], some "beta", false, some 20),
  ([], some "alpha", false, none)
]

theorem selection_vectors_hold :
    selectionVectors.all (fun (es, k, cs, expected) => keyedLookup es k cs == expected) = true := by
  decide

end QCore.KeyedRemovedSelection
