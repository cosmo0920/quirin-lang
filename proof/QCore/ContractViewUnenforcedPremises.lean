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

import QCore.ContractViewProjection

namespace QCore.ContractViewUnenforcedPremises

open QCore.ContractViewProjection

/-! Card `CONTRACT-VIEW-UNENFORCED-PREMISES`: formalization of premise-parameterized
view entailment and fail-closed premise accounting for resource-v1 projections
(`qcore_contract::contract_views::check_projection` and
`qcore_contract::contract_views::check_relation_with_declarations`).

A detailed observation or lifecycle contract has the form
`requires P₁; ...; requires Pₖ; ensures normal Q;`, meaning its postconditions
`Q` are guaranteed only when every premise `Pᵢ` holds. The resource-v1 checker
establishes only a view custody premise `V` (plus any bridge domain invariant
`D`). Any detailed premise `Pᵢ` not entailed by `D ∧ V` (including every typed
`quant condition entry` clause, which the legacy equality entailer never
discharges) is an **unenforced premise** classified as `Profile`, `Environment`,
or `Coverage`.

This module establishes:
1. **General parameterized entailment & fail-closed accounting.**
   - Under `D ∧ V ∧ (∀ p ∈ unenforced, p s)`, the guarded detailed contract
     entails the view obligation whenever `D ∧ V ∧ detailedPost → viewObligation`.
   - Dropping any unenforced premise `p` allows a state satisfying `D ∧ V` and
     every *other* premise while violating `p` and the view obligation, so
     entailment fails.
   - `partitionPremises` places every premise not discharged by `viewDischarges`
     into `assumed`; `premiseGuardAccepts` refuses any pin mismatch and refuses
     any `Coverage` premise lacking a registered finding.
2. **Fluent Bit allocators (`fluent_bit/memory.qv` → `fluent_bit/resource_memory.qv`).**
   - `flb_malloc`, `flb_calloc`, `flb_free` entail their resource-v1 views under
     `ordinary_allocator_profile == 1` (`Profile`), and each fails when that
     premise is dropped.
   - `flb_realloc` / `flb_realloc_z` entail `resource_return_reallocated(ptr, nullable)`
     and `resource_owned(ptr, nullable)` under `ordinary_allocator_profile == 1`
     (`Profile`) and `size > 0` (`Environment`), and fail when either is dropped.
3. **ChunkIO language destructor (`chunkio/chunk_destructor.qv` → `chunkio/resource_open_close.qv`).**
   - Entails `resource_released(chunk, nonnull)` under all three `quant condition entry`
     premises (`#r024`, `#r025`, `#r023`), and fails when any single one is dropped.
4. **ChunkIO memory close (`chunkio/memory_close.qv` → `chunkio/resource_open_close.qv`).**
   - Entails `resource_released(chunk, nonnull)` under all ten unenforced premises
     (`MEMORY_CLOSE_ASSUMED`: 1 `Coverage`, 7 `Environment`, 2 `Profile`), and
     dropping ANY single one of the ten breaks entailment (proved universally
     over the 10-constructor index type `MemoryCloseUnenforcedPremise`).
5. **Cascading destructors (`cio_destroy`, `cio_stream_destroy`, `cfl_arena_destroy`).**
   - Each entails its resource-v1 release obligation under its pinned
     `quant condition entry` premises (`#r060`/`#r192`, `#r177`, `#r004`), and
     fails when any single premise is dropped. -/

/-! ### 1. General premise-parameterized entailment and accounting guard -/

/-- Mirrors `qcore_contract::contract_views::PremiseClass`. -/
inductive PremiseClass where
  | profile
  | environment
  | coverage
  deriving DecidableEq, Repr

/-- A detailed contract whose postconditions `post` are guarded by both its
view-discharged premises `discharged` and its unenforced premises `unenforced`. -/
structure GuardedDetailedContract (σ : Type) where
  discharged : List (σ → Prop)
  unenforced : List (σ → Prop)
  post : σ → Prop

/-- All premises of a guarded detailed contract hold at state `s`. -/
def GuardedDetailedContract.allPremises {σ : Type} (c : GuardedDetailedContract σ) (s : σ) : Prop :=
  (∀ p ∈ c.discharged, p s) ∧ (∀ p ∈ c.unenforced, p s)

/-- The semantic meaning of a guarded detailed contract at state `s`:
if every premise holds, the postconditions hold. -/
def GuardedDetailedContract.holds {σ : Type} (c : GuardedDetailedContract σ) (s : σ) : Prop :=
  c.allPremises s → c.post s

/-- **Parameterized entailment theorem.** If the view premise `V` discharges
every premise in `c.discharged` and `V ∧ c.post → goal`, then `c.holds` entails
`goal` at every state satisfying `V` **and** every unenforced premise in
`c.unenforced`. -/
theorem guarded_entailment_holds_under_unenforced_premises
    {σ : Type} (c : GuardedDetailedContract σ) (viewPremise goal : σ → Prop)
    (hdisch : ∀ s, viewPremise s → ∀ p ∈ c.discharged, p s)
    (hbridge : ∀ s, viewPremise s → c.post s → goal s)
    (s : σ)
    (hview : viewPremise s)
    (hunenf : ∀ p ∈ c.unenforced, p s)
    (hcontract : c.holds s) :
    goal s := by
  have hall : c.allPremises s := ⟨hdisch s hview, hunenf⟩
  exact hbridge s hview (hcontract hall)

/-- **General drop-premise counterexample schema.** If a state `s` satisfies
`viewPremise` and fails both some unenforced premise `p ∈ c.unenforced` and
`goal`, then `c.holds s` is vacuously satisfied while `goal s` fails — so
dropping `p` from the required assumptions breaks entailment. -/
theorem dropping_unenforced_premise_breaks_entailment
    {σ : Type} (c : GuardedDetailedContract σ) (viewPremise goal : σ → Prop)
    (p : σ → Prop) (hp : p ∈ c.unenforced)
    (s : σ) (hview : viewPremise s) (hnotp : ¬ p s) (hnotgoal : ¬ goal s) :
    c.holds s ∧ viewPremise s ∧ ¬ goal s := by
  refine ⟨fun hall => absurd (hall.2 p hp) hnotp, hview, hnotgoal⟩

/-- Partition detailed requirements into `(discharged, assumed)` using the
entailment decision `viewDischarges`, mirroring `check_projection`. -/
def partitionPremises (viewDischarges : String → Bool) (reqs : List String) :
    List String × List String :=
  (reqs.filter viewDischarges, reqs.filter (fun r => !viewDischarges r))

/-- No unenforced premise (`viewDischarges r = false`) is ever silently
discharged: it is always placed in the computed `assumed` list. -/
theorem no_unenforced_premise_is_silently_discharged
    (viewDischarges : String → Bool) (reqs : List String) (r : String)
    (hmem : r ∈ reqs) (hunenf : viewDischarges r = false) :
    r ∈ (partitionPremises viewDischarges reqs).2 ∧
    r ∉ (partitionPremises viewDischarges reqs).1 := by
  simp [partitionPremises, hmem, hunenf]

/-- Fail-closed pinning guard mirroring `check_relation_with_declarations`:
computed assumed premises must equal the pinned list (including typed entry
conditions), and any `coverage` premise requires a registered `finding`. -/
def premiseGuardAccepts
    (computedAssumed : List String)
    (pinned : List (String × PremiseClass))
    (finding : Option String) : Bool :=
  (computedAssumed == pinned.map Prod.fst) &&
    (!(pinned.any (fun p => p.2 == PremiseClass.coverage)) || finding.isSome)

theorem pin_mismatch_is_refused
    (computedAssumed : List String) (pinned : List (String × PremiseClass))
    (finding : Option String)
    (hne : computedAssumed ≠ pinned.map Prod.fst) :
    premiseGuardAccepts computedAssumed pinned finding = false := by
  simp [premiseGuardAccepts, hne]

theorem coverage_premise_without_finding_is_refused
    (computedAssumed : List String) (pinned : List (String × PremiseClass))
    (p : String) (hmem : (p, PremiseClass.coverage) ∈ pinned) :
    premiseGuardAccepts computedAssumed pinned none = false := by
  have hany : pinned.any (fun x => x.2 == PremiseClass.coverage) = true :=
    List.any_eq_true.mpr ⟨(p, PremiseClass.coverage), hmem, rfl⟩
  simp [premiseGuardAccepts, hany]

theorem exact_pin_without_coverage_is_accepted
    (pinned : List (String × PremiseClass)) (finding : Option String)
    (hnocov : ∀ x ∈ pinned, x.2 ≠ PremiseClass.coverage) :
    premiseGuardAccepts (pinned.map Prod.fst) pinned finding = true := by
  have hany : pinned.any (fun x => x.2 == PremiseClass.coverage) = false := by
    rw [List.any_eq_false]
    intro x hx
    simp [hnocov x hx]
  simp [premiseGuardAccepts, hany]

theorem exact_pin_with_finding_is_accepted
    (pinned : List (String × PremiseClass)) (f : String) :
    premiseGuardAccepts (pinned.map Prod.fst) pinned (some f) = true := by
  simp [premiseGuardAccepts]

/-! ### 2. Fluent Bit allocators (`fluent_bit/memory.qv` → `fluent_bit/resource_memory.qv`) -/

/-- Extended allocator ghost state including the detailed `requires` variables:
`ordinaryAllocatorProfile`, `validInputExtent`, and `inputLive` (for `flb_realloc`). -/
structure AllocPremiseGhost where
  base : AllocGhost
  ordinaryAllocatorProfile : Int
  validInputExtent : Int
  inputLive : Int
  prefixPreserved : Int
  deriving Repr

/-- `flb_realloc`'s six `ensures normal` clauses from `fluent_bit/memory.qv`. -/
def reallocEnsures (g : AllocPremiseGhost) : Prop :=
  g.base.backendCalls = 1 ∧
  g.base.forwardedSize = g.base.size ∧
  g.base.forwardedInput = 1 ∧
  g.base.resultIsBackend = 1 ∧
  (g.base.resultNull = 0 ∨ g.base.liveAfter = g.inputLive) ∧
  (g.base.resultNull = 1 ∨ g.base.liveAfter = 1) ∧
  g.prefixPreserved = 1

/-- `resource_return_reallocated(ptr, nullable)` in `ALLOCATOR_OBSERVATION_BRIDGE`. -/
def reallocatedNullable (g : AllocPremiseGhost) : Prop :=
  (g.base.resultNull = 1 ∧ g.base.liveAfter = g.inputLive) ∨
  (g.base.resultNull = 0 ∧ g.base.liveAfter = 1 ∧ g.base.resultIsBackend = 1)

/-- `resource_owned(ptr, nullable)` obligation in `ALLOCATOR_OBSERVATION_BRIDGE`. -/
def ownedInputForwarded (g : AllocPremiseGhost) : Prop :=
  g.base.forwardedInput = 1

/-- Guarded detailed contracts from `fluent_bit/memory.qv`. -/
def mallocDetailedContract (g : AllocPremiseGhost) : Prop :=
  g.ordinaryAllocatorProfile = 1 → mallocEnsures g.base

def callocDetailedContract (g : AllocPremiseGhost) : Prop :=
  g.ordinaryAllocatorProfile = 1 → callocEnsures g.base

def freeDetailedContract (g : AllocPremiseGhost) : Prop :=
  g.ordinaryAllocatorProfile = 1 → g.validInputExtent = 1 → freeEnsures g.base

def reallocDetailedContract (g : AllocPremiseGhost) : Prop :=
  g.ordinaryAllocatorProfile = 1 → g.base.size > 0 → g.validInputExtent = 1 →
    reallocEnsures g

/-- Positive parameterized entailments for Fluent Bit allocators. -/
theorem malloc_detailed_entails_owned_nullable_under_profile
    (g : AllocPremiseGhost)
    (hdomain : resultNullDomain g.base)
    (hprofile : g.ordinaryAllocatorProfile = 1)
    (hcontract : mallocDetailedContract g) :
    ownedNullable g.base :=
  malloc_entails_owned_nullable g.base hdomain (hcontract hprofile)

theorem calloc_detailed_entails_owned_nullable_under_profile
    (g : AllocPremiseGhost)
    (hdomain : resultNullDomain g.base)
    (hprofile : g.ordinaryAllocatorProfile = 1)
    (hcontract : callocDetailedContract g) :
    ownedNullable g.base :=
  calloc_entails_owned_nullable g.base hdomain (hcontract hprofile)

theorem free_detailed_entails_released_nullable_under_profile
    (g : AllocPremiseGhost)
    (hprofile : g.ordinaryAllocatorProfile = 1)
    (hvalid : g.validInputExtent = 1)
    (hcontract : freeDetailedContract g) :
    releasedNullable g.base :=
  free_entails_released_nullable g.base (hcontract hprofile hvalid)

theorem realloc_detailed_entails_views_under_premises
    (g : AllocPremiseGhost)
    (hdomain : resultNullDomain g.base)
    (hprofile : g.ordinaryAllocatorProfile = 1)
    (hsize : g.base.size > 0)
    (hvalid : g.validInputExtent = 1)
    (hcontract : reallocDetailedContract g) :
    ownedInputForwarded g ∧ reallocatedNullable g := by
  obtain ⟨-, -, hfwd, hbackend, hnull0, hnull1, -⟩ := hcontract hprofile hsize hvalid
  refine ⟨hfwd, ?_⟩
  rcases hdomain with h0 | h1
  · right
    refine ⟨h0, ?_, hbackend⟩
    rcases hnull1 with h1' | hlive
    · omega
    · exact hlive
  · left
    refine ⟨h1, ?_⟩
    rcases hnull0 with h0' | hlive
    · omega
    · exact hlive

/-- Non-vacuity: `flb_realloc` has both a live-reallocation model and a
null-failure model where all premises hold. -/
theorem realloc_detailed_contract_is_nonvacuous :
    (∃ g, resultNullDomain g.base ∧ g.ordinaryAllocatorProfile = 1 ∧
      g.base.size > 0 ∧ g.validInputExtent = 1 ∧ reallocEnsures g) ∧
    (∃ g, resultNullDomain g.base ∧ g.ordinaryAllocatorProfile = 1 ∧
      g.base.size > 0 ∧ g.validInputExtent = 1 ∧ g.base.resultNull = 1 ∧ reallocEnsures g) := by
  constructor
  · exact ⟨⟨⟨16, 0, 0, 1, 1, 1, 16, 0, 1, 0⟩, 1, 1, 1, 1⟩,
      Or.inl rfl, rfl, by decide, rfl, by simp [reallocEnsures]⟩
  · exact ⟨⟨⟨16, 0, 1, 1, 1, 1, 16, 0, 1, 0⟩, 1, 1, 1, 1⟩,
      Or.inr rfl, rfl, by decide, rfl, rfl, by simp [reallocEnsures]⟩

/-- Counterexample: dropping `ordinary_allocator_profile == 1` breaks `flb_malloc` entailment. -/
theorem malloc_entailment_fails_without_ordinary_profile :
    ∃ g : AllocPremiseGhost,
      resultNullDomain g.base ∧ g.ordinaryAllocatorProfile = 0 ∧
      mallocDetailedContract g ∧ ¬ ownedNullable g.base :=
  ⟨⟨⟨16, 0, 0, 0, 0, 0, 0, 0, 0, 0⟩, 0, 0, 0, 0⟩,
    Or.inl rfl, rfl, fun h => absurd h (by decide), by simp [ownedNullable]⟩

/-- Counterexample: dropping `ordinary_allocator_profile == 1` breaks `flb_calloc` entailment. -/
theorem calloc_entailment_fails_without_ordinary_profile :
    ∃ g : AllocPremiseGhost,
      resultNullDomain g.base ∧ g.ordinaryAllocatorProfile = 0 ∧
      callocDetailedContract g ∧ ¬ ownedNullable g.base :=
  ⟨⟨⟨16, 2, 0, 0, 0, 0, 0, 0, 0, 0⟩, 0, 0, 0, 0⟩,
    Or.inl rfl, rfl, fun h => absurd h (by decide), by simp [ownedNullable]⟩

/-- Counterexample: dropping `ordinary_allocator_profile == 1` breaks `flb_free` entailment
even when the view-discharged `valid_input_extent == 1` holds. -/
theorem free_entailment_fails_without_ordinary_profile :
    ∃ g : AllocPremiseGhost,
      g.validInputExtent = 1 ∧ g.ordinaryAllocatorProfile = 0 ∧
      freeDetailedContract g ∧ ¬ releasedNullable g.base :=
  ⟨⟨⟨0, 0, 0, 1, 0, 0, 0, 0, 0, 0⟩, 0, 1, 0, 0⟩,
    rfl, rfl, fun h _ => absurd h (by decide), by simp [releasedNullable]⟩

/-- Counterexample: dropping `ordinary_allocator_profile == 1` breaks `flb_realloc` entailment
even when `size > 0` and `valid_input_extent == 1` hold. -/
theorem realloc_entailment_fails_without_ordinary_profile :
    ∃ g : AllocPremiseGhost,
      resultNullDomain g.base ∧ g.base.size > 0 ∧ g.validInputExtent = 1 ∧
      g.ordinaryAllocatorProfile = 0 ∧
      reallocDetailedContract g ∧ ¬ reallocatedNullable g :=
  ⟨⟨⟨16, 0, 0, 0, 0, 0, 0, 0, 0, 0⟩, 0, 1, 1, 0⟩,
    Or.inl rfl, by decide, rfl, rfl, fun h _ _ => absurd h (by decide),
    by simp [reallocatedNullable]⟩

/-- Counterexample: dropping `size > 0` breaks `flb_realloc` entailment
even when `ordinary_allocator_profile == 1` and `valid_input_extent == 1` hold. -/
theorem realloc_entailment_fails_without_positive_size :
    ∃ g : AllocPremiseGhost,
      resultNullDomain g.base ∧ g.ordinaryAllocatorProfile = 1 ∧ g.validInputExtent = 1 ∧
      g.base.size = 0 ∧
      reallocDetailedContract g ∧ ¬ reallocatedNullable g :=
  ⟨⟨⟨0, 0, 0, 0, 0, 0, 0, 0, 0, 0⟩, 1, 1, 1, 0⟩,
    Or.inl rfl, rfl, rfl, rfl, fun _ hs _ => absurd hs (by decide),
    by simp [reallocatedNullable]⟩

/-! ### 3. ChunkIO language destructor (`chunkio/chunk_destructor.qv` → `chunkio/resource_open_close.qv`) -/

/-- State for `chunkio/chunk_destructor.qv` parameterized by its three pinned
`quant condition entry` premises (`#r024`, `#r025`, `#r023`). -/
structure ChunkDestructorState where
  r024ChunkIsLive : Bool
  r025ChunkIsNotBusy : Bool
  r023NoTaskOrRouteCustody : Bool
  chunkNameAndObjectReleased : Bool
  deriving Repr, DecidableEq

def chunkDestructorDetailedContract (s : ChunkDestructorState) : Prop :=
  s.r024ChunkIsLive = true →
  s.r025ChunkIsNotBusy = true →
  s.r023NoTaskOrRouteCustody = true →
    s.chunkNameAndObjectReleased = true

theorem chunk_destructor_entails_released_under_all_entry_premises
    (s : ChunkDestructorState)
    (h24 : s.r024ChunkIsLive = true)
    (h25 : s.r025ChunkIsNotBusy = true)
    (h23 : s.r023NoTaskOrRouteCustody = true)
    (hcontract : chunkDestructorDetailedContract s) :
    s.chunkNameAndObjectReleased = true :=
  hcontract h24 h25 h23

theorem chunk_destructor_fails_without_r024_live :
    ∃ s : ChunkDestructorState,
      chunkDestructorDetailedContract s ∧
      s.r024ChunkIsLive = false ∧
      s.r025ChunkIsNotBusy = true ∧
      s.r023NoTaskOrRouteCustody = true ∧
      s.chunkNameAndObjectReleased = false :=
  ⟨⟨false, true, true, false⟩, fun h _ _ => absurd h (by decide), rfl, rfl, rfl, rfl⟩

theorem chunk_destructor_fails_without_r025_not_busy :
    ∃ s : ChunkDestructorState,
      chunkDestructorDetailedContract s ∧
      s.r024ChunkIsLive = true ∧
      s.r025ChunkIsNotBusy = false ∧
      s.r023NoTaskOrRouteCustody = true ∧
      s.chunkNameAndObjectReleased = false :=
  ⟨⟨true, false, true, false⟩, fun _ h _ => absurd h (by decide), rfl, rfl, rfl, rfl⟩

theorem chunk_destructor_fails_without_r023_no_task_or_route_custody :
    ∃ s : ChunkDestructorState,
      chunkDestructorDetailedContract s ∧
      s.r024ChunkIsLive = true ∧
      s.r025ChunkIsNotBusy = true ∧
      s.r023NoTaskOrRouteCustody = false ∧
      s.chunkNameAndObjectReleased = false :=
  ⟨⟨true, true, false, false⟩, fun _ _ h => absurd h (by decide), rfl, rfl, rfl, rfl⟩

/-! ### 4. ChunkIO memory close (`chunkio/memory_close.qv` → `chunkio/resource_open_close.qv`) -/

/-- The ten unenforced premises of `chunkio/memory_close.qv` (1-to-1 with
`MEMORY_CLOSE_ASSUMED` in `qcore_contract::contract_views`). -/
inductive MemoryCloseUnenforcedPremise where
  | nonnullChunkHasMemoryBackend
  | disjointOwnedProvenance
  | liveReciprocalMemberships
  | distinctStreamMemberships
  | contextAndStreamOutliveChunk
  | contextCounterCoversLiveChunk
  | noLockBusyTaskRouteOrTxObligations
  | exclusiveAccess
  | crossUnitSourceAndAbiBindings
  | freeResolvesToLibc
  deriving DecidableEq, Repr

def MemoryCloseUnenforcedPremise.premiseClass : MemoryCloseUnenforcedPremise → PremiseClass
  | .nonnullChunkHasMemoryBackend => .coverage
  | .disjointOwnedProvenance => .environment
  | .liveReciprocalMemberships => .environment
  | .distinctStreamMemberships => .environment
  | .contextAndStreamOutliveChunk => .environment
  | .contextCounterCoversLiveChunk => .environment
  | .noLockBusyTaskRouteOrTxObligations => .environment
  | .exclusiveAccess => .environment
  | .crossUnitSourceAndAbiBindings => .profile
  | .freeResolvesToLibc => .profile

/-- State for `chunkio/memory_close.qv`: view-discharged `nullableOwnedChunk`
and `chunkWasNonnull`, plus a Boolean assignment for all 10 unenforced premises
and the release postcondition `chunkReleased`. -/
structure MemoryCloseState where
  nullableOwnedChunk : Bool
  chunkWasNonnull : Bool
  unenforcedHolds : MemoryCloseUnenforcedPremise → Bool
  chunkReleased : Bool

def memoryCloseDetailedContract (s : MemoryCloseState) : Prop :=
  s.nullableOwnedChunk = true →
  (∀ p : MemoryCloseUnenforcedPremise, s.unenforcedHolds p = true) →
    (!s.chunkWasNonnull || s.chunkReleased) = true

theorem memory_close_entails_released_under_all_ten_premises
    (s : MemoryCloseState)
    (howned : s.nullableOwnedChunk = true)
    (hnonnull : s.chunkWasNonnull = true)
    (hall : ∀ p : MemoryCloseUnenforcedPremise, s.unenforcedHolds p = true)
    (hcontract : memoryCloseDetailedContract s) :
    s.chunkReleased = true := by
  have hrel := hcontract howned hall
  rw [hnonnull] at hrel
  simpa using hrel

/-- Universal drop-any-one counterexample: for EVERY single one of the ten
unenforced premises `p` in `MEMORY_CLOSE_ASSUMED`, there is a state where
`memoryCloseDetailedContract` holds, the view's custody premise
(`nullableOwnedChunk ∧ chunkWasNonnull`) holds, all 9 OTHER unenforced premises
hold, `p` fails, and `chunkReleased = false`. -/
theorem memory_close_fails_when_any_unenforced_premise_dropped
    (p : MemoryCloseUnenforcedPremise) :
    ∃ s : MemoryCloseState,
      memoryCloseDetailedContract s ∧
      s.nullableOwnedChunk = true ∧
      s.chunkWasNonnull = true ∧
      (∀ q : MemoryCloseUnenforcedPremise, q ≠ p → s.unenforcedHolds q = true) ∧
      s.unenforcedHolds p = false ∧
      s.chunkReleased = false := by
  refine ⟨⟨true, true, fun q => decide (q ≠ p), false⟩, ?_, rfl, rfl, ?_, ?_, rfl⟩
  · intro _ hall
    have hp := hall p
    simp at hp
  · intro q hne
    simp [hne]
  · simp

/-! ### 5. Cascading destructors (`cio_destroy`, `cio_stream_destroy`, `cfl_arena_destroy`) -/

/-- `chunkio/context_destructor.qv` → `chunkio/resource_destructor.qv` (`#r060`, `#r192`). -/
structure ContextDestructorState where
  r060ContextIsLive : Bool
  r192WrapperObligationsDischarged : Bool
  contextIsDischarged : Bool
  deriving Repr, DecidableEq

def contextDestructorDetailedContract (s : ContextDestructorState) : Prop :=
  s.r060ContextIsLive = true →
  s.r192WrapperObligationsDischarged = true →
    s.contextIsDischarged = true

theorem context_destructor_entails_discharged_under_entry_premises
    (s : ContextDestructorState)
    (h60 : s.r060ContextIsLive = true)
    (h192 : s.r192WrapperObligationsDischarged = true)
    (hcontract : contextDestructorDetailedContract s) :
    s.contextIsDischarged = true :=
  hcontract h60 h192

theorem context_destructor_fails_without_r060_live :
    ∃ s : ContextDestructorState,
      contextDestructorDetailedContract s ∧
      s.r060ContextIsLive = false ∧
      s.r192WrapperObligationsDischarged = true ∧
      s.contextIsDischarged = false :=
  ⟨⟨false, true, false⟩, fun h _ => absurd h (by decide), rfl, rfl, rfl⟩

theorem context_destructor_fails_without_r192_obligations_discharged :
    ∃ s : ContextDestructorState,
      contextDestructorDetailedContract s ∧
      s.r060ContextIsLive = true ∧
      s.r192WrapperObligationsDischarged = false ∧
      s.contextIsDischarged = false :=
  ⟨⟨true, false, false⟩, fun _ h => absurd h (by decide), rfl, rfl, rfl⟩

/-- `chunkio/stream_destructor.qv` → `chunkio/resource_destructor.qv` (`#r177`). -/
structure StreamDestructorState where
  r177StreamIsLive : Bool
  streamIsDischarged : Bool
  deriving Repr, DecidableEq

def streamDestructorDetailedContract (s : StreamDestructorState) : Prop :=
  s.r177StreamIsLive = true → s.streamIsDischarged = true

theorem stream_destructor_entails_discharged_under_entry_premise
    (s : StreamDestructorState)
    (h177 : s.r177StreamIsLive = true)
    (hcontract : streamDestructorDetailedContract s) :
    s.streamIsDischarged = true :=
  hcontract h177

theorem stream_destructor_fails_without_r177_live :
    ∃ s : StreamDestructorState,
      streamDestructorDetailedContract s ∧
      s.r177StreamIsLive = false ∧
      s.streamIsDischarged = false :=
  ⟨⟨false, false⟩, fun h => absurd h (by decide), rfl, rfl⟩

/-- `cfl/lifetime/arena_lifetime.qv` → `cfl/resource_arena.qv` (`#r004`). -/
structure ArenaDestructorState where
  r004ArenaIsLive : Bool
  arenaIsDischarged : Bool
  deriving Repr, DecidableEq

def arenaDestructorDetailedContract (s : ArenaDestructorState) : Prop :=
  s.r004ArenaIsLive = true → s.arenaIsDischarged = true

theorem arena_destructor_entails_discharged_under_entry_premise
    (s : ArenaDestructorState)
    (h004 : s.r004ArenaIsLive = true)
    (hcontract : arenaDestructorDetailedContract s) :
    s.arenaIsDischarged = true :=
  hcontract h004

theorem arena_destructor_fails_without_r004_live :
    ∃ s : ArenaDestructorState,
      arenaDestructorDetailedContract s ∧
      s.r004ArenaIsLive = false ∧
      s.arenaIsDischarged = false :=
  ⟨⟨false, false⟩, fun h => absurd h (by decide), rfl, rfl⟩

end QCore.ContractViewUnenforcedPremises
