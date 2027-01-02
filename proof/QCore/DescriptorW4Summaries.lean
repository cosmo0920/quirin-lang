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

/-!
# Descriptor W4 summary inference boundary (card `W43-DESCRIPTOR-W4-SUMMARIES`)

Formalizes the fail-closed boundary for `W43-DESCRIPTOR-W4-SUMMARIES`:
1. W4 summary inference stays heap-only: `proposeResult` declines non-heap
   returned sites, `outMode` declines non-heap out-slot deliveries,
   `proposeReallocated` declines non-heap replacement sites, and probing a
   formal as heap against a non-heap release (`descriptor`, `stream`,
   `dynamicLibrary`) triggers a kind mismatch and publishes no `Released`
   summary.
2. Result and out-slot validation (`resultMatches`, `outSlotMatches`) require
   exact kind equality against the declared contract kind, preventing a
   kinded descriptor from ever publishing or matching a pointer-only (heap)
   summary.
3. Companion call-site rule: a tracked descriptor passed to any callee covered
   only by an inferred W4 summary (not in `declared_callees`, where an integer
   formal may have earned `Borrowed` without retention tracking) or to an
   uncontracted local wrapper (for which W4 declined to publish a summary) is
   refused fail-closed (`Verdict.unknown`, never `Verdict.safe`).
4. Direct callers using explicitly declared descriptor contracts (`k_open`,
   `k_close`, `k_read`) with a sentinel validity guard (`>= 0` / `< 0`)
   certify `Verdict.safe`, while leaked or unguarded descriptors fail as
   `Verdict.unsafeVerdict`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_summary.rs` (`out_mode`, `propose_result`,
  `reallocation_exit`, `out_slots_match`, `result_matches`, `probe_contract`)
* `crates/qcore-c-gateway/src/legacy_classify.rs` (`declared_callees` guard
  refusing tracked descriptors passed to W4-only or uncontracted callees)
* `crates/qcore-c-gateway/src/legacy_descriptor_custody.rs` (`declared_callees`)
* `crates/qcore-c-gateway/tests/descriptor_w4_summaries.rs` (standalone
  LLP64-safe integration test suite)
-/

namespace QCore.DescriptorW4Summaries

/-! ## 1. Resource kinds and W4 heap-only summary inference -/

/-- Custody resource kinds tracked by the legacy C resource analyzer. -/
inductive ResourceKind where
  | heap
  | descriptor
  | stream
  | dynamicLibrary
  deriving DecidableEq, Repr

/-- Whether a resource kind is heap-allocated pointer custody. -/
def ResourceKind.isHeap : ResourceKind → Bool
  | .heap => true
  | .descriptor => false
  | .stream => false
  | .dynamicLibrary => false

theorem heap_isHeap : ResourceKind.heap.isHeap = true := rfl
theorem descriptor_not_isHeap : ResourceKind.descriptor.isHeap = false := rfl
theorem stream_not_isHeap : ResourceKind.stream.isHeap = false := rfl
theorem dynamicLibrary_not_isHeap : ResourceKind.dynamicLibrary.isHeap = false := rfl

/-- Provenance of a callee's resource contract at a call site. -/
inductive SummaryOrigin where
  /-- Explicitly declared in a retained trusted `.qv` contract file
      (`declared_callees`). -/
  | declared
  /-- Derived by W4 local summary inference from a C body (not in
      `declared_callees`). -/
  | inferredW4
  /-- No summary available (either uncontracted or declined by W4 inference). -/
  | absent
  deriving DecidableEq, Repr

/-- Summary mode that W4 inference may publish (always heap-kinded). -/
inductive W4PublishedMode where
  | ownedResult (nullable : Bool)
  | outSlot (nullable : Bool)
  | releasedFormal
  | reallocatedResult
  | borrowedFormal
  deriving DecidableEq, Repr

/-- Observed exit/formal behavior during a W4 summary probe run. -/
inductive W4Observation where
  /-- Body returns a fresh escaped site of `kind` (`propose_result`). -/
  | returnedSite (kind : ResourceKind) (nullable : Bool)
  /-- Body writes a live fresh site of `kind` into `*out` (`out_mode`). -/
  | outSlotSite (kind : ResourceKind) (nullable : Bool)
  /-- Body releases a probed formal (seeded with `probedKind`, always `.heap`
      by `probe_contract`) via a callee expecting `releaseKind`. -/
  | releasedFormal (probedKind : ResourceKind) (releaseKind : ResourceKind)
  /-- Body reallocates a formal into a fresh site of `kind`
      (`reallocation_exit`). -/
  | reallocatedSite (kind : ResourceKind)
  /-- Body never treats its integer formal as a tracked resource, so W4 can
      derive a `Borrowed` summary (covered only by `inferredW4`, never
      `declared`). -/
  | untrackedFormal
  deriving DecidableEq, Repr

/-- `propose_result` in `legacy_summary.rs`: declines any non-heap returned
    site rather than publishing a heap summary or guessing sentinel exits. -/
def proposeResult (kind : ResourceKind) (nullable : Bool) : Option W4PublishedMode :=
  if kind.isHeap then some (.ownedResult nullable) else none

/-- `out_mode` in `legacy_summary.rs`: declines any non-heap or nullable
    out-slot delivery. -/
def outMode (kind : ResourceKind) (nullable : Bool) : Option W4PublishedMode :=
  if kind.isHeap && !nullable then some (.outSlot false) else none

/-- Formal release probe in `legacy_summary.rs`: `probe_contract` seeds bound
    formals as `.heap`; releasing through a non-heap release callee raises a
    kind mismatch and validates no `Released` summary. -/
def probeFormalRelease (probedKind releaseKind : ResourceKind) : Option W4PublishedMode :=
  if probedKind.isHeap && probedKind == releaseKind then some .releasedFormal else none

/-- `reallocation_exit` in `legacy_summary.rs`: declines any non-heap
    replacement site. -/
def proposeReallocated (kind : ResourceKind) : Option W4PublishedMode :=
  if kind.isHeap then some .reallocatedResult else none

/-- Combined W4 summary inference rule. -/
def inferW4Summary : W4Observation → Option W4PublishedMode
  | .returnedSite kind nullable => proposeResult kind nullable
  | .outSlotSite kind nullable => outMode kind nullable
  | .releasedFormal probedKind releaseKind => probeFormalRelease probedKind releaseKind
  | .reallocatedSite kind => proposeReallocated kind
  | .untrackedFormal => some .borrowedFormal

/-- Origin produced by running W4 inference on an uncontracted local wrapper. -/
def originAfterW4 (obs : W4Observation) : SummaryOrigin :=
  match inferW4Summary obs with
  | some _ => .inferredW4
  | none => .absent

theorem proposeResult_nonHeap_refused (kind : ResourceKind) (nullable : Bool)
    (h : kind.isHeap = false) :
    proposeResult kind nullable = none := by
  simp [proposeResult, h]

theorem proposeResult_descriptor_refused (nullable : Bool) :
    proposeResult .descriptor nullable = none := rfl

theorem outMode_nonHeap_refused (kind : ResourceKind) (nullable : Bool)
    (h : kind.isHeap = false) :
    outMode kind nullable = none := by
  simp [outMode, h]

theorem outMode_descriptor_refused (nullable : Bool) :
    outMode .descriptor nullable = none := rfl

theorem probeFormalRelease_heapProbe_nonHeapRelease_refused (releaseKind : ResourceKind)
    (h : releaseKind.isHeap = false) :
    probeFormalRelease .heap releaseKind = none := by
  cases releaseKind <;> simp_all [ResourceKind.isHeap, probeFormalRelease]

theorem probeFormalRelease_descriptor_refused :
    probeFormalRelease .heap .descriptor = none := rfl

theorem probeFormalRelease_dynamicLibrary_refused :
    probeFormalRelease .heap .dynamicLibrary = none := rfl

theorem proposeReallocated_nonHeap_refused (kind : ResourceKind)
    (h : kind.isHeap = false) :
    proposeReallocated kind = none := by
  simp [proposeReallocated, h]

theorem proposeReallocated_descriptor_refused :
    proposeReallocated .descriptor = none := rfl

theorem w4_descriptor_return_publishes_absent (nullable : Bool) :
    originAfterW4 (.returnedSite .descriptor nullable) = .absent := rfl

theorem w4_descriptor_outSlot_publishes_absent (nullable : Bool) :
    originAfterW4 (.outSlotSite .descriptor nullable) = .absent := rfl

theorem w4_descriptor_release_publishes_absent :
    originAfterW4 (.releasedFormal .heap .descriptor) = .absent := rfl

theorem w4_untracked_formal_is_inferred_not_declared :
    originAfterW4 .untrackedFormal = .inferredW4 := rfl

/-! ## 2. Kind-exact summary validation (`result_matches` / `out_slots_match`) -/

/-- `result_matches` in `legacy_summary.rs`: an observed returned site matches
    a contract only when its kind equals the declared result kind. -/
def resultMatches (declaredKind observedKind : ResourceKind) : Bool :=
  declaredKind == observedKind

/-- `out_slots_match` in `legacy_summary.rs`: an observed out-slot site
    matches a contract only when its kind equals the declared parameter kind. -/
def outSlotMatches (declaredKind observedKind : ResourceKind) : Bool :=
  declaredKind == observedKind

theorem heap_contract_never_matches_nonHeap_result (observedKind : ResourceKind)
    (h : observedKind.isHeap = false) :
    resultMatches .heap observedKind = false := by
  cases observedKind <;> simp_all [ResourceKind.isHeap, resultMatches]

theorem heap_contract_never_matches_nonHeap_outSlot (observedKind : ResourceKind)
    (h : observedKind.isHeap = false) :
    outSlotMatches .heap observedKind = false := by
  cases observedKind <;> simp_all [ResourceKind.isHeap, outSlotMatches]

theorem descriptor_contract_matches_descriptor_result :
    resultMatches .descriptor .descriptor = true := rfl

theorem descriptor_contract_matches_descriptor_outSlot :
    outSlotMatches .descriptor .descriptor = true := rfl

/-! ## 3. Four-valued verdict lattice (§L21.2) -/

/-- Four-valued QCore verdict ordered `safe < pending < unknown < unsafe`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Lattice rank of a verdict. -/
def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafeVerdict => 3

/-- Composition of verdicts is the join in `safe < pending < unknown < unsafe`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if a.rank ≥ b.rank then a else b

theorem joinVerdict_safe_safe : joinVerdict .safe .safe = .safe := rfl

theorem joinVerdict_safe_left (v : Verdict) : joinVerdict .safe v = v := by
  cases v <;> rfl

theorem joinVerdict_safe_right (v : Verdict) : joinVerdict v .safe = v := by
  cases v <;> rfl

theorem joinVerdict_unknown_never_safe_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_never_safe_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unsafe_left (v : Verdict) :
    joinVerdict .unsafeVerdict v = .unsafeVerdict := by
  cases v <;> rfl

theorem joinVerdict_unsafe_right (v : Verdict) :
    joinVerdict v .unsafeVerdict = .unsafeVerdict := by
  cases v <;> rfl

/-! ## 4. Call-site admissibility for descriptor callees and wrappers -/

/-- A callee invoked at a descriptor call site. -/
structure DescriptorCallTarget where
  /-- Origin of the contract covering the callee. -/
  origin : SummaryOrigin
  /-- Resource kind stated by the contract (when `origin = .declared`). -/
  contractKind : ResourceKind
  deriving DecidableEq, Repr

/-- A descriptor call site is admitted (`safe`) ONLY when the callee has an
    explicit retained declaration (`origin = .declared`) whose kind is
    `.descriptor`. Both `inferredW4` (companion rule: `declared_callees`
    excludes W4 summaries because integer formals were untracked) and `absent`
    (uncontracted wrapper whose W4 inference was declined) fail closed as
    `unknown`. -/
def checkDescriptorCall (target : DescriptorCallTarget) : Verdict :=
  match target.origin, target.contractKind with
  | .declared, .descriptor => .safe
  | _, _ => .unknown

theorem declared_descriptor_call_is_safe :
    checkDescriptorCall { origin := .declared, contractKind := .descriptor } = .safe := rfl

theorem declared_heap_call_for_descriptor_is_unknown :
    checkDescriptorCall { origin := .declared, contractKind := .heap } = .unknown := rfl

theorem inferredW4_call_for_descriptor_is_unknown (kind : ResourceKind) :
    checkDescriptorCall { origin := .inferredW4, contractKind := kind } = .unknown := by
  cases kind <;> rfl

theorem absent_call_for_descriptor_is_unknown (kind : ResourceKind) :
    checkDescriptorCall { origin := .absent, contractKind := kind } = .unknown := by
  cases kind <;> rfl

/-- Any uncontracted local wrapper analyzed only by W4 inference (whether W4
    declined it as `.absent` or derived a `.inferredW4` `Borrowed` summary)
    is refused fail-closed (`unknown`, never `safe`) at a descriptor call site. -/
theorem w4_wrapper_never_safe_for_descriptor (obs : W4Observation) (kind : ResourceKind) :
    checkDescriptorCall { origin := originAfterW4 obs, contractKind := kind } = .unknown := by
  unfold originAfterW4
  cases inferW4Summary obs <;> cases kind <;> rfl

theorem w4_wrapper_never_safe (obs : W4Observation) (kind : ResourceKind) :
    checkDescriptorCall { origin := originAfterW4 obs, contractKind := kind } ≠ .safe := by
  rw [w4_wrapper_never_safe_for_descriptor obs kind]
  decide

/-! ## 5. Single-descriptor lifecycle and caller-level composition -/

/-- Direct single-descriptor lifecycle inside a caller body. -/
structure DescriptorLifecycle where
  /-- Whether the caller acquires a descriptor via declared `k_open`. -/
  acquired : Bool
  /-- Whether the caller checks `fd >= 0` / `fd < 0` before closing. -/
  sentinelGuarded : Bool
  /-- Whether the caller releases the descriptor via declared `k_close`. -/
  released : Bool
  deriving DecidableEq, Repr

/-- Verdict of the direct descriptor lifecycle without extra wrapper calls. -/
def evaluateLifecycle (lc : DescriptorLifecycle) : Verdict :=
  if !lc.acquired then
    .safe
  else if !lc.released then
    .unsafeVerdict
  else if !lc.sentinelGuarded then
    .unsafeVerdict
  else
    .safe

theorem guarded_open_close_is_safe :
    evaluateLifecycle { acquired := true, sentinelGuarded := true, released := true } = .safe := rfl

theorem leaked_descriptor_is_unsafe (guarded : Bool) :
    evaluateLifecycle { acquired := true, sentinelGuarded := guarded, released := false } =
      .unsafeVerdict := by
  cases guarded <;> rfl

theorem unguarded_close_is_unsafe :
    evaluateLifecycle { acquired := true, sentinelGuarded := false, released := true } =
      .unsafeVerdict := rfl

/-- Overall caller verdict composing the direct lifecycle with a descriptor
    callee site. -/
def callerVerdict (lc : DescriptorLifecycle) (target : DescriptorCallTarget) : Verdict :=
  joinVerdict (evaluateLifecycle lc) (checkDescriptorCall target)

theorem caller_with_w4_wrapper_never_safe
    (lc : DescriptorLifecycle) (obs : W4Observation) (kind : ResourceKind) :
    callerVerdict lc { origin := originAfterW4 obs, contractKind := kind } ≠ .safe := by
  unfold callerVerdict
  rw [w4_wrapper_never_safe_for_descriptor obs kind]
  exact joinVerdict_unknown_never_safe_right (evaluateLifecycle lc)

theorem guarded_caller_with_w4_wrapper_is_unknown
    (obs : W4Observation) (kind : ResourceKind) :
    callerVerdict { acquired := true, sentinelGuarded := true, released := true }
      { origin := originAfterW4 obs, contractKind := kind } = .unknown := by
  unfold callerVerdict
  rw [guarded_open_close_is_safe, w4_wrapper_never_safe_for_descriptor obs kind]
  rfl

theorem guarded_caller_with_declared_descriptor_is_safe :
    callerVerdict { acquired := true, sentinelGuarded := true, released := true }
      { origin := .declared, contractKind := .descriptor } = .safe := rfl

theorem leaked_caller_never_safe (guarded : Bool) (target : DescriptorCallTarget) :
    callerVerdict { acquired := true, sentinelGuarded := guarded, released := false } target ≠
      .safe := by
  unfold callerVerdict
  rw [leaked_descriptor_is_unsafe guarded, joinVerdict_unsafe_left]
  decide

/-! ## 6. Concrete conformance witness -/

/-- Concrete witness exercising W4 refusal of kinded descriptor results,
    out-slots, releases, and reallocations, the companion refusal of W4-only
    `Borrowed` helpers for tracked descriptors, leaked/unguarded negative
    controls, and the positive direct declared `k_open`/`k_close` control. -/
theorem concrete_descriptor_w4_summaries_witness :
    let validLc : DescriptorLifecycle :=
      { acquired := true, sentinelGuarded := true, released := true }
    let leakedLc : DescriptorLifecycle :=
      { acquired := true, sentinelGuarded := true, released := false }
    let unguardedLc : DescriptorLifecycle :=
      { acquired := true, sentinelGuarded := false, released := true }
    let declaredDesc : DescriptorCallTarget :=
      { origin := .declared, contractKind := .descriptor }
    -- W4 inference declines all kinded descriptor / non-heap summaries
    inferW4Summary (.returnedSite .descriptor false) = none ∧
    inferW4Summary (.returnedSite .descriptor true) = none ∧
    inferW4Summary (.outSlotSite .descriptor false) = none ∧
    inferW4Summary (.releasedFormal .heap .descriptor) = none ∧
    inferW4Summary (.releasedFormal .heap .dynamicLibrary) = none ∧
    inferW4Summary (.reallocatedSite .descriptor) = none ∧
    -- Heap summaries remain inferable on their own
    inferW4Summary (.returnedSite .heap false) = some (.ownedResult false) ∧
    inferW4Summary (.outSlotSite .heap false) = some (.outSlot false) ∧
    inferW4Summary (.releasedFormal .heap .heap) = some .releasedFormal ∧
    -- Kind-exact validation rejects heap contracts on descriptor observations
    resultMatches .heap .descriptor = false ∧
    outSlotMatches .heap .descriptor = false ∧
    -- Callers of uncontracted local descriptor wrappers or W4-only helpers stay Unknown
    callerVerdict validLc
      { origin := originAfterW4 (.returnedSite .descriptor false), contractKind := .heap } =
      .unknown ∧
    callerVerdict validLc
      { origin := originAfterW4 (.outSlotSite .descriptor false), contractKind := .heap } =
      .unknown ∧
    callerVerdict validLc
      { origin := originAfterW4 (.releasedFormal .heap .descriptor), contractKind := .heap } =
      .unknown ∧
    callerVerdict validLc
      { origin := originAfterW4 .untrackedFormal, contractKind := .heap } =
      .unknown ∧
    -- Leaked and unguarded lifecycles stay Unsafe
    callerVerdict leakedLc declaredDesc = .unsafeVerdict ∧
    callerVerdict unguardedLc declaredDesc = .unsafeVerdict ∧
    -- Direct caller with explicitly declared descriptor contracts certifies Safe
    callerVerdict validLc declaredDesc = .safe := by
  decide

end QCore.DescriptorW4Summaries
