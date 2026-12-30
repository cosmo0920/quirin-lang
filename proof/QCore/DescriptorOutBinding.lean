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

import QCore.DescriptorNativeObservation
import QCore.KindedCustody
import QCore.RelationalPost

/-! # Binding recorded executions to out slots and exit classes
(card ADDRINFO-RESOURCE-KIND)

`qcore_contract::descriptor_contract_binding` checks recorded native calls
against loaded libc contracts. `QCore.DescriptorNativeObservation` states its
owned-result rule. This module states what `getaddrinfo`/`freeaddrinfo` add:

* **the kind table** (`observedKind`): which recorded identity a declared kind
  binds to. An `addrinfo` contract binds the recorder's `addrinfo` identity
  and nothing else; a kind the recorder has no single-owner identity for,
  the heap kind included, binds to none and the Rust binding errors;
* **the out slot** (`outSlotBound`): a nonnull out slot receives exactly one
  nonnull identity of the declared kind;
* **the exit class**: a declaration with return-code dispositions is read at
  the class of the recorded result, by `QCore.RelationalPost.select` on the
  relation `result == value`.

What this is not: a proof about the Rust binding (trust boundary 28; the kind
table and the out-slot decision are bound to it by the shared decision
vectors), nor evidence that a recorded run is complete. A recorded run that
binds is an observation, never a static certificate. -/

namespace QCore.DescriptorOutBinding

abbrev Declared := QCore.KindedCustody.Kind
abbrev Recorded := QCore.DescriptorNativeObservation.Kind

/-- `observed_kind`. -/
def observedKind : Declared → Option Recorded
  | .heap | .dynamicLibrary | .regex | .reference | .threadKey | .onigmoRegex | .onigmoRegion => none
  | .descriptor => some .fd
  | .stream => some .file
  | .directory => some .dir
  | .addrInfo => some .addrinfo

/-- A recorded identity has one declared kind: binding never merges two. -/
theorem observed_kind_is_injective (a b : Declared) (k : Recorded)
    (ha : observedKind a = some k) (hb : observedKind b = some k) : a = b := by
  cases a <;> cases b <;> first
    | rfl
    | (exfalso; simp [observedKind] at ha hb; done)
    | (simp only [observedKind, Option.some.injEq] at ha hb
       exact absurd (ha.trans hb.symm) (by decide))

/-- Only the `addrinfo` kind binds an `addrinfo` identity; in particular the
default heap kind does not. -/
theorem only_addrinfo_binds_an_address_list (a : Declared) :
    observedKind a = some .addrinfo ↔ a = .addrInfo := by
  cases a <;> simp [observedKind]

/-- `out_slot_bound`. -/
def outSlotBound (kind : Recorded) : List (Recorded × Int) → Bool
  | [(recorded, id)] => decide (recorded = kind) && decide (id ≠ 0)
  | _ => false

theorem a_bound_out_slot_received_one_identity (kind : Recorded)
    (acquired : List (Recorded × Int)) (h : outSlotBound kind acquired = true) :
    ∃ id, id ≠ 0 ∧ acquired = [(kind, id)] := by
  unfold outSlotBound at h
  split at h
  · rename_i recorded id
    simp only [Bool.and_eq_true, decide_eq_true_eq] at h
    exact ⟨id, h.2, by rw [h.1]⟩
  · cases h

theorem an_out_slot_of_another_kind_is_not_bound (kind recorded : Recorded) (id : Int)
    (other : recorded ≠ kind) : outSlotBound kind [(recorded, id)] = false := by
  simp [outSlotBound, other]

/-- What a class requires of the acquisitions: an out slot of a kind, or
nothing acquired. -/
def classBound : Option Recorded → List (Recorded × Int) → Bool
  | some kind, acquired => outSlotBound kind acquired
  | none, acquired => acquired.isEmpty

open QCore.RelationalPost in
/-- The disposition an execution returning `result` is checked against is the
one its own exit class states. -/
theorem the_recorded_result_selects_its_class
    (classes : List (Rel × Option Recorded)) (result : Int)
    (r : Rel) (stated chosen : Option Recorded) (member : (r, stated) ∈ classes)
    (inClass : r.sat result = true)
    (selected : select classes ⟨.eq, result⟩ = some chosen) : stated = chosen :=
  select_sound classes ⟨.eq, result⟩ chosen selected r stated member result inClass
    (by simp [Rel.sat, holds])

open QCore.RelationalPost in
/-- `getaddrinfo`: the list on `0`, nothing otherwise. -/
def lookupClasses : List (Rel × Option Recorded) :=
  [(⟨.eq, 0⟩, some .addrinfo), (⟨.ne, 0⟩, none)]

open QCore.RelationalPost in
/-- A failed lookup owns nothing: a bound failing execution acquired nothing. -/
theorem a_failed_lookup_owns_nothing (result : Int) (failed : result ≠ 0)
    (chosen : Option Recorded) (acquired : List (Recorded × Int))
    (selected : select lookupClasses ⟨.eq, result⟩ = some chosen)
    (bound : classBound chosen acquired = true) : acquired = [] := by
  have h := the_recorded_result_selects_its_class lookupClasses result ⟨.ne, 0⟩ none chosen
    (by simp [lookupClasses]) (by simp [Rel.sat, holds, failed]) selected
  subst h
  simpa [classBound] using bound

open QCore.RelationalPost in
/-- A successful lookup that binds delivered exactly one nonnull list. -/
theorem a_successful_lookup_delivers_one_list
    (chosen : Option Recorded) (acquired : List (Recorded × Int))
    (selected : select lookupClasses ⟨.eq, 0⟩ = some chosen)
    (bound : classBound chosen acquired = true) :
    ∃ id, id ≠ 0 ∧ acquired = [(.addrinfo, id)] := by
  have h := the_recorded_result_selects_its_class lookupClasses 0 ⟨.eq, 0⟩ (some .addrinfo)
    chosen (by simp [lookupClasses]) (by simp [Rel.sat, holds]) selected
  subst h
  exact a_bound_out_slot_received_one_identity _ _ bound

open QCore.DescriptorNativeObservation in
/-- The list a bound lookup delivers is live as an `addrinfo` identity, and the
lifecycle model rejects its release as any other kind. -/
theorem a_delivered_list_is_released_only_as_an_address_list
    {slot next : Slot} {k : Kind} {g h : Nat} (fresh : slot.live = false)
    (accepted : step slot (.acquire .addrinfo g) = some next) (other : k ≠ .addrinfo) :
    step next (.release k h) = none := by
  rcases step_acquire_some.mp accepted with ⟨hl, _⟩ | ⟨_, _, rfl⟩
  · rw [fresh] at hl
    cases hl
  · exact release_of_another_kind_is_rejected (Ne.symm other)

/-! ## Entry points of the shared decision vectors -/

/-- `count` acquisitions of one shape at an out slot of `kind`. -/
def outSlotRow (kind : Recorded) (count : Nat) (recorded : Recorded) (id : Int) : Bool :=
  outSlotBound kind (List.replicate count (recorded, id))

end QCore.DescriptorOutBinding
