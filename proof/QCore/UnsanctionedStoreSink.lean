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

import QCore.RefusedHandOnCustody

/-!
# CB-1: a refused out-slot store withholds what it stored (gateway rule 74q)

`*out = v;` through a slot no out-parameter contract or validated summary
sanctions is refused (`store through `*out` without an out-parameter
contract`): the store may have handed `v`'s identity to the caller, so this
projection no longer decides its custody. The refused hand-on rule
(`QCore.RefusedHandOnCustody`) withdraws the identities a refused statement
hands on, but it reads only a binding's **targets**. The state join widens a
binding past eight sites to `unknown` with its targets cleared, so a refused
store of a widened binding withdrew nothing, and the next exit accused every
live site the value may have been (Fluent Bit's `cm_utils_variant_convert` at
26af7778: a provisional `Unsafe` resting on the refused store's undecided
effect).

The card withholds, at the refused store, every live identity the stored
binding may be: its live targets when it is known, and every live identity of
the state when it is `unknown` (`stored_sites`).

## What is proved

* **Only live identities**, and for a known binding **only its targets**
  (`stored_sites_are_live`, `a_known_binding_withholds_only_its_targets`).
* **Only withdraws**: a leak reported after the store was reported before
  (`the_rule_only_withdraws`); a site the store did not hand on keeps its
  report (`an_unstored_site_keeps_its_report`); status and exemptions are
  unchanged (`the_rule_changes_no_status`).
* **The repair**: after a refused store of an `unknown` binding, no live
  identity is reported at the store's state (`a_widened_store_withholds_every_live_site`),
  and the W44 reading withheld nothing there (`the_old_reading_withholds_nothing`,
  `the_old_reading_accuses`).
* **Agreement with W44** on a known binding: the sites are its live targets,
  exactly the W44 rule's for the stored place (`agrees_with_the_hand_on_rule`).
* **Never `Safe`**: the rule fires only beside the store's refusal, so a row it
  withdraws is at least `Unknown` (`a_withheld_row_is_never_safe`).
* **Vectors**: `sinkVectors` are `SINK_VECTORS` of
  `crates/qcore-c-gateway/src/legacy_unsanctioned_store_sink.rs`, row for row
  (`sink_vectors_hold`, `sink_vector_count`).

## What this is not

A proof about the Rust (trust boundary 28), or that the importer names the
store's value side faithfully. The collateral is stated: an `unknown` binding
may be any live identity, so an unstored live identity that reaches the store
is withheld too (`the_unknown_collateral`); it costs a leaf, never a `Safe`.
Every remaining leak is a provisional candidate, never a validated upstream
defect.
-/

namespace QCore.UnsanctionedStoreSink

open QCore.RefusedHandOnCustody (Site State reported Verdict classify
  a_withdrawal_by_the_rule_is_never_safe)

/-- The stored value's binding: unbound, known (its targets), or `unknown`
    (the join widened it and cleared its targets). -/
inductive Binding where
  | unbound
  | known (targets : List Site)
  | unknown
  deriving DecidableEq, Repr

/-- The state the rule reads: the sites with a status, and which are live. -/
structure Resources where
  sites : List Site
  live : Site → Bool

/-- `stored_sites`: the identities a refused store of `b` may have handed on. -/
def storedSites (r : Resources) : Binding → List Site
  | .unbound => []
  | .known targets => targets.filter r.live
  | .unknown => r.sites.filter r.live

/-- The W44 reading of the same store: a binding's targets only, so an
    `unknown` binding, whose targets the join cleared, hands on nothing. -/
def handOnSites (r : Resources) : Binding → List Site
  | .unbound => []
  | .known targets => targets.filter r.live
  | .unknown => []

/-- The leak-reading state over `r`, with `u` already unresolved. -/
def stateOf (r : Resources) (u : Site → Bool) : State :=
  ⟨r.live, u, fun _ => false⟩

/-- `withhold`: the stored sites carry an unresolved effect. -/
def withhold (s : State) (stored : List Site) : State :=
  { s with unresolved := fun x => s.unresolved x || stored.contains x }

theorem stored_sites_are_live (r : Resources) (b : Binding) (x : Site)
    (h : x ∈ storedSites r b) : r.live x = true := by
  cases b <;> simp_all [storedSites, List.mem_filter]

theorem a_known_binding_withholds_only_its_targets (r : Resources) (ts : List Site) (x : Site)
    (h : x ∈ storedSites r (.known ts)) : x ∈ ts := by
  simp_all [storedSites, List.mem_filter]

theorem agrees_with_the_hand_on_rule (r : Resources) (ts : List Site) :
    storedSites r (.known ts) = handOnSites r (.known ts) := rfl

theorem the_rule_changes_no_status (s : State) (stored : List Site) :
    (withhold s stored).live = s.live ∧ (withhold s stored).exempt = s.exempt := by
  simp [withhold]

theorem the_rule_only_withdraws (s : State) (stored : List Site) (x : Site)
    (h : reported (withhold s stored) x = true) : reported s x = true := by
  simp only [reported, withhold, Bool.and_eq_true, Bool.not_eq_true', Bool.or_eq_false_iff] at h ⊢
  exact ⟨h.1, h.2.1⟩

theorem an_unstored_site_keeps_its_report (s : State) (stored : List Site) (x : Site)
    (hx : stored.contains x = false) : reported (withhold s stored) x = reported s x := by
  have hn : x ∉ stored := by simpa using hx
  simp [reported, withhold, hn]

/-- The repair: after a refused store of a widened binding, no identity live
    in the state is reported. -/
theorem a_widened_store_withholds_every_live_site (r : Resources) (u : Site → Bool) (x : Site)
    (hx : x ∈ r.sites) :
    reported (withhold (stateOf r u) (storedSites r .unknown)) x = false := by
  simp only [reported, withhold, stateOf, storedSites]
  cases hl : r.live x <;> simp [List.mem_filter, hx, hl]

/-- The defect: the W44 reading withheld nothing for a widened binding. -/
theorem the_old_reading_withholds_nothing (r : Resources) :
    handOnSites r .unknown = [] := rfl

/-- So a live identity the store may have handed on was accused. -/
theorem the_old_reading_accuses (r : Resources) (x : Site) (hl : r.live x = true) :
    reported (withhold (stateOf r (fun _ => false)) (handOnSites r .unknown)) x = true := by
  simp [reported, withhold, stateOf, handOnSites, hl]

/-- The stated collateral: an unknown binding withholds an unstored live
    identity too. -/
theorem the_unknown_collateral :
    ∃ r : Resources, ∃ x : Site,
      reported (stateOf r (fun _ => false)) x = true ∧
      reported (withhold (stateOf r (fun _ => false)) (storedSites r .unknown)) x = false := by
  refine ⟨⟨[0], fun _ => true⟩, 0, ?_, ?_⟩ <;> decide

/-- The rule fires only beside the store's own `Unsupported` refusal. -/
theorem a_withheld_row_is_never_safe (violation : Bool) : classify violation true ≠ .safe :=
  a_withdrawal_by_the_rule_is_never_safe violation

/-! ## The vectors (`SINK_VECTORS`) -/

/-- A vector's resources: `live` sites live, `released` sites not. -/
def resources (live released : List Site) : Resources :=
  ⟨live ++ released, fun x => live.contains x⟩

/-- `(label, live, released, binding, withheld)`. -/
def sinkVectors : List (String × List Site × List Site × Binding × List Site) :=
  [ ("widened", [1, 2, 3], [], .unknown, [1, 2, 3])
  , ("widened-beside-released", [1, 2], [3], .unknown, [1, 2])
  , ("known", [1, 2], [], .known [1], [1])
  , ("known-two", [1, 2, 3], [], .known [1, 2], [1, 2])
  , ("known-released", [2], [1], .known [1], [])
  , ("unbound", [1], [], .unbound, [])
  , ("empty", [], [], .unknown, []) ]

theorem sink_vectors_hold :
    sinkVectors.all (fun (_, live, released, b, withheld) =>
      storedSites (resources live released) b == withheld) = true := by
  decide

theorem sink_vector_count : sinkVectors.length = 7 := by decide

end QCore.UnsanctionedStoreSink
