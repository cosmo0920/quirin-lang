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

import QCore.DisjointFootprint
import QCore.CrossObjectPathPairs

/-!
# Footprint consumer boundary (card CG18-FOOTPRINT-CONSUMERS)

Formal Lean 4 parity model for the conformance boundary of card
**CG18-FOOTPRINT-CONSUMERS** (`crates/qcore-core/src/disjoint_footprint.rs`,
`crates/qcore-core/src/footprint_mutex.rs`,
`crates/qcore-c-gateway/src/footprint_connection.rs`, and
`crates/qcore-c-gateway/src/may_alias.rs`):

1. **Core footprint disjointness stays fail-closed.**
   * Two distinct allocations (e.g., two formal pointers `p` and `q`) without
     `P-DISTINCT-ALLOCATIONS-DISJOINT` (`fresh = false`) are refused as
     `.refused .crossAllocation` (never `.disjoint`).
   * Overlapping byte ranges on the same allocation are refused as
     `.overlapping` (never `.disjoint`), regardless of `fresh`.
   * Two bit-fields sharing a storage unit are refused as
     `.refused .sharedBitfieldUnit` (never `.disjoint`).
2. **Unconsumed core footprint premises stay fail-closed.**
   The four CG18-FOOTPRINT-CONSUMERS items — M22 (`DeriveView` /
   `P-EFFECTIVE-TYPE`), M26 (`ByteCopy` / `ByteFill` / `P-BYTE-REPRESENTATION`),
   W08 (`compose_footprints_with_mutex_invariant`), and M20 (rule 11a flow
   generations) — have no optimistic gateway fallback:
   * A missing gateway consumer yields `.unknown` (never `.safe`).
   * Punned views (`M22`) are refused regardless of base footprint.
   * Overlapping `memcpy` and unpremised cross-allocation `memcpy` (`M26`) are
     refused.
   * Underived footprints and unpremised cross-resource pairs fail mutex
     composition (`W08`).
   * The older summary generation (`M20`) yields no core identity (`none`).
3. **Gateway custody alias boundary.**
   * Possibly-aliasing formal pointers (`mayAlias`) keep potential double-free
     (`q_free(p); q_free(q);`) and post-release borrow (`q_free(p); q_observe(q);`)
     non-`Safe` (`.unknown`).
   * Positive controls: distinct local objects, distinct struct members on the
     same object, proved-distinct formals (`p != q`), and distinct fresh
     allocations (`q_alloc(); q_alloc();`) certify `.safe`.

Pinned by `crates/qcore-c-gateway/tests/footprint_consumer_boundary.rs`.
-/

namespace QCore.FootprintConsumerBoundary

open QCore.DisjointFootprint
open QCore.CrossObjectPathPairs

-- ---------------------------------------------------------------------------
-- 1. Consumer boundary model (M22, M26, W08, M20)
-- ---------------------------------------------------------------------------

/-- The four core footprint consumers tracked by `CG18-FOOTPRINT-CONSUMERS`. -/
inductive ConsumerKind where
  /-- M22: post-cast type view (`DeriveView` / `P-EFFECTIVE-TYPE`). -/
  | typeViewM22
  /-- M26: byte-level safety (`ByteCopy`, `ByteFill` / `P-BYTE-REPRESENTATION`). -/
  | byteSafetyM26
  /-- W08: C mutex-invariant trace (`compose_footprints_with_mutex_invariant`). -/
  | mutexInvariantW08
  /-- M20: custody flow generations published to core footprints. -/
  | flowGenerationsM20
  deriving DecidableEq, Repr

/-- Whether a gateway consumer exists and supplies core footprint evidence
with its named premise. -/
inductive ConsumerEvidence where
  | absent
  | present (coreAdmitted : Bool)
  deriving DecidableEq, Repr

/-- Fail-closed verdict for a footprint consumer boundary check. -/
inductive BoundaryVerdict where
  | safe
  | unknown
  | violated
  deriving DecidableEq, Repr

/-- Evaluate a core footprint consumer boundary. When the gateway consumer is
`absent`, the boundary MUST return `.unknown` (never `.safe`). Even when a
consumer is `present`, it certifies `.safe` only if the core checker admitted
the trace (`coreAdmitted = true`). -/
def evaluateConsumer (_kind : ConsumerKind) (evidence : ConsumerEvidence) : BoundaryVerdict :=
  match evidence with
  | .absent => .unknown
  | .present true => .safe
  | .present false => .unknown

/-- Missing gateway consumer evidence always yields `.unknown` and never `.safe`. -/
theorem missing_consumer_is_fail_closed (kind : ConsumerKind) :
    evaluateConsumer kind .absent = .unknown ∧ evaluateConsumer kind .absent ≠ .safe := by
  simp [evaluateConsumer]

/-- A present consumer whose core check refused stays `.unknown` and never `.safe`. -/
theorem refused_core_evidence_is_fail_closed (kind : ConsumerKind) :
    evaluateConsumer kind (.present false) = .unknown ∧
      evaluateConsumer kind (.present false) ≠ .safe := by
  simp [evaluateConsumer]

/-- A consumer boundary certifies `.safe` only when evidence is present and
admitted by the core checker. -/
theorem safe_consumer_requires_present_admitted {kind : ConsumerKind}
    {evidence : ConsumerEvidence}
    (hsafe : evaluateConsumer kind evidence = .safe) :
    evidence = .present true := by
  cases evidence with
  | absent => simp [evaluateConsumer] at hsafe
  | present ok =>
      cases ok
      · simp [evaluateConsumer] at hsafe
      · rfl

-- ---------------------------------------------------------------------------
-- 2. Core footprint disjointness fail-closed boundary
-- ---------------------------------------------------------------------------

/-- Map a core `DisjointFootprint.Decision` to a fail-closed `BoundaryVerdict`. -/
def decisionVerdict : Decision → BoundaryVerdict
  | .disjoint => .safe
  | .overlapping => .unknown
  | .refused _ => .unknown

/-- Two distinct allocations (e.g., two formal pointers `p` and `q`) without
`P-DISTINCT-ALLOCATIONS-DISJOINT` (`fresh = false`) stay `.unknown` (never `.safe`). -/
theorem unpremised_distinct_formals_never_safe
    {allocP allocQ genP genQ : Nat} {bytesP bytesQ : Interval} {unitP unitQ : Option Nat}
    (distinct : allocP ≠ allocQ) :
    decisionVerdict (decideDisjointWith false
        (.memory allocP genP bytesP unitP)
        (.memory allocQ genQ bytesQ unitQ)) = .unknown := by
  simp [decisionVerdict, decideDisjointWith, decideMemoryWith, distinct]

/-- Overlapping byte ranges on the same live allocation stay `.unknown`
regardless of whether `fresh` is `true` or `false`. -/
theorem overlapping_ranges_never_safe (fresh : Bool)
    {alloc gen : Nat} {bytesL bytesR : Interval}
    (overlap : bytesL.disjoint bytesR = false) :
    decisionVerdict (decideDisjointWith fresh
        (.memory alloc gen bytesL none)
        (.memory alloc gen bytesR none)) = .unknown := by
  simp [decisionVerdict, decideDisjointWith, decideMemoryWith, decideMemory, sharedUnit, overlap]

/-- Shared bit-field storage unit on the same allocation stays `.unknown`
regardless of `fresh`. -/
theorem shared_bitfield_unit_never_safe (fresh : Bool)
    {alloc gen unit : Nat} {bytesL bytesR : Interval} :
    decisionVerdict (decideDisjointWith fresh
        (.memory alloc gen bytesL (some unit))
        (.memory alloc gen bytesR (some unit))) = .unknown := by
  simp [decisionVerdict, the_premise_never_admits_a_shared_unit]

/-- Positive control: two disjoint byte ranges on the same allocation (not
sharing a bit-field unit) certify `.safe` even without `P-DISTINCT-ALLOCATIONS-DISJOINT`. -/
theorem same_alloc_disjoint_ranges_safe
    {alloc gen : Nat} {bytesL bytesR : Interval}
    (disjoint : bytesL.disjoint bytesR = true) :
    decisionVerdict (decideDisjointWith false
        (.memory alloc gen bytesL none)
        (.memory alloc gen bytesR none)) = .safe := by
  simp [decisionVerdict, decideDisjointWith, decideMemoryWith, decideMemory, sharedUnit, disjoint]

/-- Positive control: two distinct allocations declared fresh (`fresh = true`)
certify `.safe` under `P-DISTINCT-ALLOCATIONS-DISJOINT`. -/
theorem fresh_allocations_disjoint_safe
    {allocP allocQ genP genQ : Nat} {bytesP bytesQ : Interval} {unitP unitQ : Option Nat}
    (distinct : allocP ≠ allocQ) :
    decisionVerdict (decideDisjointWith true
        (.memory allocP genP bytesP unitP)
        (.memory allocQ genQ bytesQ unitQ)) = .safe := by
  simp [decisionVerdict, decideDisjointWith, decideMemoryWith, distinct]

-- ---------------------------------------------------------------------------
-- 3. Core consumer-specific fail-closed properties (M22, M26, W08, M20)
-- ---------------------------------------------------------------------------

/-- M22: a punned view is refused and never certifies `.safe`. -/
theorem m22_punned_view_refused (base : Footprint) :
    decideView base .punned ≠ .admitted ∧ decideView base .punned ≠ .admittedUnderPremise :=
  a_punned_view_is_refused base

/-- M26: cross-allocation `memcpy` (`mayOverlap = false`) without
`P-DISTINCT-ALLOCATIONS-DISJOINT` (`fresh = false`) is refused when byte
counts are non-zero and in bounds. -/
theorem m26_cross_alloc_memcpy_without_premise_refused
    {allocD allocS bytes : Nat} {dst src : Interval}
    (nonzero : bytes ≠ 0)
    (inDst : dst.start + bytes ≤ dst.stop)
    (inSrc : src.start + bytes ≤ src.stop)
    (distinct : allocD ≠ allocS) :
    decideCopy false false allocD dst allocS src bytes = .refusedCross := by
  unfold decideCopy
  have hbounds : ¬(dst.start + bytes > dst.stop ∨ src.start + bytes > src.stop) := by omega
  simp [nonzero, hbounds, decideDisjointWith, decideMemoryWith, distinct]

/-- W08: mutex-invariant composition refuses whenever any named interval is
missing from the live derived exports. -/
theorem w08_underived_mutex_footprint_refused
    {exports named : List MutexFootprint} {fresh : Nat → Bool}
    {f : MutexFootprint} (named_f : f ∈ named) (not_exported : f ∉ exports) :
    composes exports fresh named = false := by
  cases hc : composes exports fresh named with
  | false => rfl
  | true => exact False.elim (not_exported (composition_binds_every_footprint hc named_f))

/-- M20: the older summary generation has no core allocation identity, so no
footprint can be derived from it. -/
theorem m20_summary_generation_has_no_footprint (current previous : Option Nat) :
    coreIdentity current previous .older = none :=
  the_summary_has_no_footprint current previous

-- ---------------------------------------------------------------------------
-- 4. Gateway custody alias boundary
-- ---------------------------------------------------------------------------

/-- Alias knowledge between two pointer names in the custody gateway. -/
inductive AliasKnowledge where
  /-- Two formal pointers of a compatible class with no distinctness proof. -/
  | mayAlias
  /-- Distinctness established by a pointer-inequality guard (`p != q`). -/
  | provedDistinct
  /-- Two distinct fresh local allocations (`q_alloc(); q_alloc();`). -/
  | freshAllocations
  deriving DecidableEq, Repr

/-- Custody operation pair evaluated at the gateway boundary. -/
inductive CustodyPair where
  /-- Potential double-free across two pointers (`q_free(p); q_free(q);`). -/
  | releaseBoth
  /-- Release followed by borrow across two pointers (`q_free(p); q_observe(q);`). -/
  | releaseThenBorrow
  /-- Independent operations on distinct local stack objects (`int a = 0; int b = 0;`). -/
  | distinctLocals
  deriving DecidableEq, Repr

/-- Gateway custody verdict for a pair of accesses under the available alias
knowledge. Fail-closed: `mayAlias` keeps `releaseBoth` and `releaseThenBorrow`
`.unknown` (never `.safe`). -/
def gatewayCustodyVerdict (op : CustodyPair) (alias : AliasKnowledge) : BoundaryVerdict :=
  match op, alias with
  | .distinctLocals, _ => .safe
  | .releaseBoth, .mayAlias => .unknown
  | .releaseThenBorrow, .mayAlias => .unknown
  | .releaseBoth, .provedDistinct => .safe
  | .releaseBoth, .freshAllocations => .safe
  | .releaseThenBorrow, .provedDistinct => .safe
  | .releaseThenBorrow, .freshAllocations => .safe

/-- Negative fail-closed control: `q_free(p); q_free(q);` across possibly-aliasing
formals stays `.unknown` (never `.safe`). -/
theorem may_alias_double_free_stays_non_safe :
    gatewayCustodyVerdict .releaseBoth .mayAlias = .unknown ∧
      gatewayCustodyVerdict .releaseBoth .mayAlias ≠ .safe := by
  simp [gatewayCustodyVerdict]

/-- Negative fail-closed control: `q_free(p); q_observe(q);` across
possibly-aliasing formals stays `.unknown` (never `.safe`). -/
theorem may_alias_release_then_borrow_stays_non_safe :
    gatewayCustodyVerdict .releaseThenBorrow .mayAlias = .unknown ∧
      gatewayCustodyVerdict .releaseThenBorrow .mayAlias ≠ .safe := by
  simp [gatewayCustodyVerdict]

/-- Positive control: distinct local objects (`int a = 0; int b = 0;`) certify `.safe`. -/
theorem distinct_local_objects_certify_safe (alias : AliasKnowledge) :
    gatewayCustodyVerdict .distinctLocals alias = .safe := by
  rfl

/-- Positive control: when distinctness is established (`p != q`) or two fresh
allocations are used (`q_alloc(); q_alloc();`), custody certifies `.safe`. -/
theorem proved_distinct_or_fresh_certifies_safe (op : CustodyPair) :
    gatewayCustodyVerdict op .provedDistinct = .safe ∧
      gatewayCustodyVerdict op .freshAllocations = .safe := by
  cases op <;> simp [gatewayCustodyVerdict]

-- ---------------------------------------------------------------------------
-- 5. Non-vacuity concrete witnesses
-- ---------------------------------------------------------------------------

theorem witness_four_absent_consumers_all_unknown :
    evaluateConsumer .typeViewM22 .absent = .unknown ∧
      evaluateConsumer .byteSafetyM26 .absent = .unknown ∧
      evaluateConsumer .mutexInvariantW08 .absent = .unknown ∧
      evaluateConsumer .flowGenerationsM20 .absent = .unknown := by
  decide

theorem witness_core_unpremised_cross_alloc_unknown :
    decisionVerdict (decideDisjointWith false
        (.memory 1 1 ⟨0, 8⟩ none)
        (.memory 2 1 ⟨0, 8⟩ none)) = .unknown := by
  decide

theorem witness_core_overlapping_same_alloc_unknown :
    decisionVerdict (decideDisjointWith true
        (.memory 1 1 ⟨0, 8⟩ none)
        (.memory 1 1 ⟨4, 12⟩ none)) = .unknown := by
  decide

theorem witness_core_disjoint_same_alloc_safe :
    decisionVerdict (decideDisjointWith false
        (.memory 1 1 ⟨0, 4⟩ none)
        (.memory 1 1 ⟨4, 8⟩ none)) = .safe := by
  decide

theorem witness_core_fresh_cross_alloc_safe :
    decisionVerdict (decideDisjointWith true
        (.memory 1 1 ⟨0, 8⟩ none)
        (.memory 2 1 ⟨0, 8⟩ none)) = .safe := by
  decide

theorem witness_m26_overlapping_memcpy_refused :
    decideCopy false false 1 ⟨0, 8⟩ 1 ⟨2, 10⟩ 4 = .refusedOverlap := by
  decide

theorem witness_w08_unpremised_two_resources_refused :
    composes [⟨1, ⟨0, 8⟩⟩, ⟨2, ⟨0, 8⟩⟩] (fun _ => false) [⟨1, ⟨0, 8⟩⟩, ⟨2, ⟨0, 8⟩⟩] = false := by
  decide

theorem witness_gateway_same_base_distinct_fields_safe :
    pairVerdict .unsequenced
      ⟨.write, ⟨1, 10, .structRec, 0, ⟨0, 4⟩, none⟩⟩
      ⟨.write, ⟨1, 10, .structRec, 1, ⟨4, 8⟩, none⟩⟩ = .safe := by
  decide

theorem witness_gateway_cross_object_formals_unknown :
    pairVerdict .unsequenced
      ⟨.write, ⟨1, 10, .structRec, 0, ⟨0, 4⟩, none⟩⟩
      ⟨.write, ⟨2, 10, .structRec, 1, ⟨4, 8⟩, none⟩⟩ = .unknown := by
  decide

end QCore.FootprintConsumerBoundary
