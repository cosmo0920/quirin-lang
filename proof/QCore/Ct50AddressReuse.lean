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

import QCore.Ct50LifetimeIdentity

/-! CT50 numeric address reuse over disjoint generation lifetimes (card
`PR-NATIVE`, partially discharging `CT50-PROOF-ADDRESS-REUSE-UNPROVED`).

`QCore.Ct50LifetimeIdentity` proves over the F02 generation alphabet that CT50's
two lifetimes (`stale = 1`, `fresh = 2`) are disjoint, that no fact of any
admitted rendering uses `stale`, and that the sole read names `fresh` carrying
`42`. It does not modify `QCore.TaskTraceRelation` or any F02 digest.

This module adds a conservative address-and-capability layer beside F02:

* **Numeric address equality cannot confuse custody.** A capability pairs a
  generation with a numeric address, and authorization checks both. Whenever two
  generations are distinct (`g1 ≠ g2`), a capability for `(g1, a)` never
  authorizes an access to `(g2, a)` for **any** numeric address `a`
  (`distinct_generations_never_confuse_custody_at_same_address`,
  `same_address_does_not_authorize_new_generation`).
* **Combined with CT50's disjoint-lifetime proof.** For any trace satisfying
  `dischargesLifetimeIdentity` — and therefore for every F02-admitted rendering
  of CT50's `referenceRun` — and any numeric address `a` shared by `stale` and
  `fresh`, the first lifetime closes before the second opens, no fact uses
  `stale`, the sole read names `fresh`, and no capability of the first lifetime
  authorizes an access in the second, whatever `a` is
  (`disjoint_lifetimes_with_reused_address_forbid_stale_access`,
  `ct50_admitted_renderings_preserve_custody_under_address_reuse`).
* **Observation-to-model binding for `REUSED_ADDRESS`.** `TranscriptEvent` and
  `transcriptWitnessesDisjointReuse` model CT50's pinned Linux native stderr
  transcript (`MAP 1 / UNMAP 1 / MAP 2 / REUSED_ADDRESS / UNMAP 2 / RUN_CLEAN 2`),
  cross-checked by `compiler/tests/ct50_proof_leg.rs` via
  `ct50_address_reuse_fingerprint`.

**Trust-boundary premise (constraint 28).** That the OS kernel's
`mmap(MAP_FIXED_NOREPLACE)` actually places the second native allocation at the
first allocation's numeric address, and that the emitted C + `reused_mapping.h`
faithfully implement this generation-checked model, remain a Linux native
observation (`run_native_task_scenarios`) and trust-boundary premise — not a
proof about the OS allocator or C compilation. -/
namespace QCore.Ct50AddressReuse

open QCore.TaskTraceRelation
open QCore.Ct50LifetimeIdentity

/-- An abstract numeric address (modeled as `Nat`). -/
abbrev Address := Nat

/-- An assignment of numeric addresses to buffer generations. -/
abbrev AddrMap := Nat → Option Address

/-- A capability carrying both its generation identity and its numeric address. -/
structure Capability where
  generation : Nat
  address : Address
  deriving DecidableEq, Repr

/-- Custody authorization checks generation identity alongside numeric address. -/
def authorizes (cap : Capability) (targetGen : Nat) (targetAddr : Address) : Bool :=
  (cap.generation == targetGen) && (cap.address == targetAddr)

/-- Observed premise: both generations occupy the same numeric address `a`. -/
def SameNumericAddress (addrMap : AddrMap) (a : Address) : Prop :=
  addrMap stale = some a ∧ addrMap fresh = some a

/-- **General non-confusion theorem.** For any two distinct generations `g1 ≠ g2`
and any numeric address `a`, a capability for `(g1, a)` never authorizes an
access to `(g2, a)`. -/
theorem distinct_generations_never_confuse_custody_at_same_address
    (g1 g2 : Nat) (a : Address) (hne : g1 ≠ g2) :
    authorizes ⟨g1, a⟩ g2 a = false := by
  unfold authorizes
  have hbeq : (g1 == g2) = false := beq_false_of_ne hne
  simp [hbeq]

/-- **CT50 specialization.** For any numeric address `a`, a capability of the
first lifetime `(stale, a)` never authorizes an access in the second lifetime
`(fresh, a)`. -/
theorem same_address_does_not_authorize_new_generation (a : Address) :
    authorizes ⟨stale, a⟩ fresh a = false :=
  distinct_generations_never_confuse_custody_at_same_address stale fresh a (by decide)

/-- Positive control: a capability with the matching generation and address
does authorize access. -/
theorem same_generation_and_address_authorizes (g : Nat) (a : Address) :
    authorizes ⟨g, a⟩ g a = true := by
  simp [authorizes]

/-- **Disjoint lifetimes + numeric address equality cannot confuse custody.**
For any trace accepted by `dischargesLifetimeIdentity`, any address assignment
`addrMap`, and any numeric address `a` shared by `stale` and `fresh`:
1. the old lifetime closes strictly before the new one opens;
2. no fact of the trace uses the old generation (and it is never read);
3. the sole read names the fresh generation with payload `42`;
4. no capability of the first lifetime `(stale, a)` authorizes the access in
   the second lifetime `(fresh, a)`, whatever `a` is. -/
theorem disjoint_lifetimes_with_reused_address_forbid_stale_access
    {t : List Event} (h : dischargesLifetimeIdentity t = true)
    (addrMap : AddrMap) (a : Address) (_hreuse : SameNumericAddress addrMap a) :
    List.Sublist [staleAllocation, staleRelease, freshAllocation] t
      ∧ t.countP isStaleUse = 0
      ∧ t.countP (isReadOf stale) = 0
      ∧ freshRead ∈ t
      ∧ authorizes ⟨stale, a⟩ fresh a = false :=
  ⟨discharged_the_old_lifetime_closes_before_the_new_one_opens h,
   discharged_no_fact_uses_the_old_capability h,
   discharged_the_old_generation_is_never_read h,
   (discharged_the_one_read_names_the_new_generation h).2.2,
   same_address_does_not_authorize_new_generation a⟩

/-- **Closure over every F02-admitted rendering of CT50.** Every admitted
rendering of CT50's `referenceRun` preserves custody under arbitrary numeric
address reuse. -/
theorem ct50_admitted_renderings_preserve_custody_under_address_reuse
    {t : List Event} (hrel : relate referenceRun t = 0)
    (addrMap : AddrMap) (a : Address) (hreuse : SameNumericAddress addrMap a) :
    List.Sublist [staleAllocation, staleRelease, freshAllocation] t
      ∧ t.countP isStaleUse = 0
      ∧ t.countP (isReadOf stale) = 0
      ∧ freshRead ∈ t
      ∧ authorizes ⟨stale, a⟩ fresh a = false :=
  disjoint_lifetimes_with_reused_address_forbid_stale_access
    (every_admitted_rendering_discharges_the_lifetime_identity t hrel)
    addrMap a hreuse

/-! ## Observation-to-model binding for CT50's native `REUSED_ADDRESS` transcript -/

/-- The events of CT50's pinned Linux `reused_mapping.h` stderr transcript. -/
inductive TranscriptEvent where
  | map (gen : Nat)
  | unmap (gen : Nat)
  | reusedAddress
  | runClean (count : Nat)
  deriving DecidableEq, Repr

/-- CT50's pinned native stderr transcript (`expected.json::native_stderr`). -/
def ct50NativeTranscript : List TranscriptEvent :=
  [.map stale, .unmap stale, .map fresh, .reusedAddress, .unmap fresh, .runClean 2]

/-- Total decision procedure checking that a native transcript witnesses
disjoint mapping lifetimes with numeric address reuse on the second mapping
and clean release of both generations. -/
def transcriptWitnessesDisjointReuse (tr : List TranscriptEvent) : Bool :=
  decide (tr.length = 6)
    && decide (List.Sublist [.map stale, .unmap stale, .map fresh] tr)
    && decide (List.Sublist [.map fresh, .reusedAddress, .unmap fresh, .runClean 2] tr)

/-- CT50's pinned native transcript satisfies `transcriptWitnessesDisjointReuse`. -/
theorem ct50_transcript_witnesses_disjoint_reuse :
    transcriptWitnessesDisjointReuse ct50NativeTranscript = true := by
  decide

/-- Meaning theorem for `transcriptWitnessesDisjointReuse`. -/
theorem transcript_implies_disjoint_address_reuse {tr : List TranscriptEvent}
    (h : transcriptWitnessesDisjointReuse tr = true) :
    tr.length = 6
      ∧ List.Sublist [.map stale, .unmap stale, .map fresh] tr
      ∧ List.Sublist [.map fresh, .reusedAddress, .unmap fresh, .runClean 2] tr := by
  unfold transcriptWitnessesDisjointReuse at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  exact ⟨h.1.1, h.1.2, h.2⟩

/-- Fingerprint fold for the native transcript, cross-checked by
`compiler/tests/ct50_proof_leg.rs`. -/
def encodeTranscriptEvent : TranscriptEvent → Nat
  | .map g => 1 + 4 * g
  | .unmap g => 2 + 4 * g
  | .reusedAddress => 3
  | .runClean n => 4 + 4 * n

def transcriptFingerprint (tr : List TranscriptEvent) : Nat :=
  (tr.map encodeTranscriptEvent).foldl
    (fun acc x => (acc * 1000003 + x + 1) % (2 ^ 64))
    1469598103934665603

/-- Kernel-checked fingerprint of CT50's pinned native transcript. -/
theorem ct50_address_reuse_fingerprint :
    transcriptFingerprint ct50NativeTranscript = 14332671715939105172 := by
  decide

/-! ## Negative controls (refusals) -/

/-- Control: a transcript missing `REUSED_ADDRESS` is refused. -/
theorem transcript_without_reused_address_is_refused :
    transcriptWitnessesDisjointReuse
      [.map stale, .unmap stale, .map fresh, .unmap fresh, .runClean 2] = false := by
  decide

/-- Control: overlapping mappings (`MAP 1 / MAP 2 / UNMAP 1 ...`) are refused. -/
theorem transcript_with_overlapping_maps_is_refused :
    transcriptWitnessesDisjointReuse
      [.map stale, .map fresh, .unmap stale, .reusedAddress, .unmap fresh, .runClean 2] = false := by
  decide

/-- Control: a transcript closing with only one generation released is refused. -/
theorem transcript_with_wrong_clean_count_is_refused :
    transcriptWitnessesDisjointReuse
      [.map stale, .unmap stale, .map fresh, .reusedAddress, .unmap fresh, .runClean 1] = false := by
  decide

end QCore.Ct50AddressReuse
