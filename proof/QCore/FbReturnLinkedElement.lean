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
# Return of a container-linked element (card `FB-RETURN-LINKED-ELEMENT`)

Formalizes the fail-closed custody boundary when a function allocates an object,
links it into an intrusive container reachable from a formal (e.g.
`mk_list_add(&timer->_head, &sched->timers)` in `flb_sched_timer_create`), and
returns a pointer to that object:

1. **Result-mode vocabulary boundary under `resource_contract_v1`**:
   - `resource_return_owned` loses the published container link (and gateway
     rule 43's held arm requires self-initialised links).
   - `resource_return_borrowed_from` forbids releasing the returned pointer in
     callers.
   - No `resource_contract_v1` result mode simultaneously preserves the
     published formal-container link and permits caller release/destruction.
2. **Fail-closed enforcement in the container-publication & summary rules**:
   - Returning an object after publishing it into a formal-reachable container
     refuses (`refuse_escape_of_published` → `AnalysisStatus.unknown`) and
     never certifies `AnalysisStatus.safe` or infers `resource_return_owned`.
   - Returning an object that was published on only some incoming paths
     (`published_may`) likewise refuses (`AnalysisStatus.unknown`) and never
     infers `resource_return_owned`.
   - Releasing a published object without first unlinking it reports a
     violation (`ReleaseAfterEscape` → `AnalysisStatus.unsafe_`).
   - Callers of an undeclared creator that returns a linked element fail closed
     to `AnalysisStatus.unknown` (never `AnalysisStatus.safe`).
3. **Positive controls**:
   - Publishing then unlinking then releasing restores direct custody and
     certifies `AnalysisStatus.safe`.
   - Publishing then unlinking then returning restores direct custody,
     certifies `AnalysisStatus.safe`, and validly infers
     `resource_return_owned`.
   - Returning an unlinked newly-allocated object certifies
     `AnalysisStatus.safe` and validly infers `resource_return_owned`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_container_publication.rs`
  (`refuse_escape_of_published`, rule 3)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`published` / `published_may`
  escape refusal and `ReleaseAfterEscape` on direct release)
* `crates/qcore-c-gateway/src/legacy_summary.rs` (`propose_result`,
  `result_matches`)
* `crates/qcore-c-gateway/tests/fb_return_linked_element.rs`
-/

namespace QCore.FbReturnLinkedElement

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. Contract result-mode vocabulary boundary -/

/-- Return-mode candidates for a creator that links an allocated element into a
    container reachable from a formal and returns a pointer to it. -/
inductive ResultMode where
  /-- `resource_return_none()` -/
  | none
  /-- `resource_return_owned(nullable | nonnull)` -/
  | owned (nullable : Bool)
  /-- `resource_return_borrowed_from(formal, ...)` -/
  | borrowedFrom (nullable : Bool)
  /-- Prospective mode: owned result already published into a formal-reachable
      container (not present in `resource_contract_v1`). -/
  | returnedLinkedInFormalContainer
  deriving DecidableEq, Repr

/-- Whether `resource_contract_v1` admits the result mode. -/
def v1ResultModeAdmitted : ResultMode → Bool
  | .none => true
  | .owned _ => true
  | .borrowedFrom _ => true
  | .returnedLinkedInFormalContainer => false

/-- Whether the result mode preserves the fact that the returned object is
    already linked into a formal-reachable container. -/
def modePreservesPublishedLink : ResultMode → Bool
  | .none => false
  | .owned _ => false
  | .borrowedFrom _ => false
  | .returnedLinkedInFormalContainer => true

/-- Whether the result mode permits the caller to release / destroy the
    returned object. -/
def modePermitsCallerRelease : ResultMode → Bool
  | .none => false
  | .owned _ => true
  | .borrowedFrom _ => false
  | .returnedLinkedInFormalContainer => true

theorem returned_linked_mode_not_in_v1 :
    v1ResultModeAdmitted .returnedLinkedInFormalContainer = false := rfl

theorem owned_mode_loses_published_link (nullable : Bool) :
    modePreservesPublishedLink (.owned nullable) = false := rfl

theorem borrowed_from_forbids_caller_release (nullable : Bool) :
    modePermitsCallerRelease (.borrowedFrom nullable) = false := rfl

theorem no_v1_mode_both_preserves_link_and_permits_release (m : ResultMode)
    (h : v1ResultModeAdmitted m = true) :
    (modePreservesPublishedLink m && modePermitsCallerRelease m) = false := by
  cases m with
  | none => rfl
  | owned _ => rfl
  | borrowedFrom _ => rfl
  | returnedLinkedInFormalContainer => cases h

/-! ## 3. Abstract element publication, return, and release transition model -/

/-- Custody state of one newly allocated element along a function body. -/
inductive ElementState where
  /-- Held directly by the body (live, unlinked). -/
  | live
  /-- Published into a container reached from an unrebound formal on all paths. -/
  | publishedFormal
  /-- Published on some arriving path and live on another (`LIVE | ESCAPED`
      with `published_may` set and `published` cleared by intersection). -/
  | mayPublished
  /-- Released cleanly while live. -/
  | released
  /-- Transferred cleanly as an unlinked owned return value. -/
  | escapedOwned
  /-- Refused fail-closed (`Unsupported`, `state.unmodeled = true`). -/
  | refused
  /-- Validated custody violation (`ReleaseAfterEscape`, `DoubleRelease`,
      `CustodyConflict`). -/
  | violation
  deriving DecidableEq, Repr

/-- Operations on the tracked element. -/
inductive Op where
  /-- `mk_list_add(&elem->_head, &formal->list)` -/
  | publishFormal
  /-- `mk_list_add(&elem->_head, &local_list)` -/
  | publishOther
  /-- `mk_list_del(&elem->_head)` -/
  | unpublish
  /-- `free(elem)` -/
  | release
  /-- `return elem;` -/
  | ret
  /-- CFG join with a path that did not publish `elem`. -/
  | joinWithLive
  deriving DecidableEq, Repr

/-- Single-step transfer mirroring `legacy_container_publication.rs` and
    `legacy_transfer.rs`. -/
def step : ElementState → Op → ElementState
  | .live, .publishFormal => .publishedFormal
  | .live, .publishOther => .refused
  | .live, .unpublish => .refused
  | .live, .release => .released
  | .live, .ret => .escapedOwned
  | .live, .joinWithLive => .live
  | .publishedFormal, .publishFormal => .refused
  | .publishedFormal, .publishOther => .refused
  | .publishedFormal, .unpublish => .live
  | .publishedFormal, .release => .violation
  | .publishedFormal, .ret => .refused
  | .publishedFormal, .joinWithLive => .mayPublished
  | .mayPublished, .publishFormal => .refused
  | .mayPublished, .publishOther => .refused
  | .mayPublished, .unpublish => .refused
  | .mayPublished, .release => .violation
  | .mayPublished, .ret => .refused
  | .mayPublished, .joinWithLive => .mayPublished
  | .released, .publishFormal => .refused
  | .released, .publishOther => .refused
  | .released, .unpublish => .refused
  | .released, .release => .violation
  | .released, .ret => .violation
  | .released, .joinWithLive => .violation
  | .escapedOwned, .publishFormal => .refused
  | .escapedOwned, .publishOther => .refused
  | .escapedOwned, .unpublish => .refused
  | .escapedOwned, .release => .violation
  | .escapedOwned, .ret => .violation
  | .escapedOwned, .joinWithLive => .violation
  | .refused, _ => .refused
  | .violation, _ => .violation

/-- Multi-step execution of a sequence of operations. -/
def run : ElementState → List Op → ElementState
  | st, [] => st
  | st, op :: ops => run (step st op) ops

/-- Exit verdict of a function body ending in `ElementState`. -/
def exitVerdict : ElementState → AnalysisStatus
  | .live => .unsafe_
  | .publishedFormal => .safe
  | .mayPublished => .unsafe_
  | .released => .safe
  | .escapedOwned => .safe
  | .refused => .unknown
  | .violation => .unsafe_

/-- Whether `legacy_summary.rs` infers `resource_return_owned` from the body.
    Only a clean, unrefused, violation-free `escapedOwned` exit can infer it. -/
def inferReturnOwned : ElementState → Bool
  | .escapedOwned => true
  | _ => false

/-- Caller verdict when calling a callee whose summary inference returned
    `inferredOwned`, given the caller's own rest-of-body verdict. -/
def callerVerdict (inferredOwned : Bool) (callerBody : AnalysisStatus) : AnalysisStatus :=
  if inferredOwned then callerBody else joinStatus callerBody .unknown

/-! ## 4. Soundness & fail-closed theorems -/

theorem refused_absorbing (ops : List Op) :
    run .refused ops = .refused := by
  induction ops with
  | nil => rfl
  | cons op ops ih => exact ih

theorem violation_absorbing (ops : List Op) :
    run .violation ops = .violation := by
  induction ops with
  | nil => rfl
  | cons op ops ih => exact ih

theorem publish_then_return_refused :
    run .live [.publishFormal, .ret] = .refused := rfl

theorem publish_then_return_verdict_unknown :
    exitVerdict (run .live [.publishFormal, .ret]) = .unknown := rfl

theorem publish_then_return_never_infers_owned :
    inferReturnOwned (run .live [.publishFormal, .ret]) = false := rfl

theorem publish_then_return_never_safe_for_any_continuation (ops : List Op) :
    exitVerdict (run .live (.publishFormal :: .ret :: ops)) ≠ .safe := by
  change exitVerdict (run .refused ops) ≠ .safe
  rw [refused_absorbing]
  decide

theorem partial_publish_then_return_refused :
    run .live [.publishFormal, .joinWithLive, .ret] = .refused := rfl

theorem partial_publish_then_return_verdict_unknown :
    exitVerdict (run .live [.publishFormal, .joinWithLive, .ret]) = .unknown := rfl

theorem partial_publish_then_return_never_infers_owned :
    inferReturnOwned (run .live [.publishFormal, .joinWithLive, .ret]) = false := rfl

theorem publish_then_free_without_unlink_unsafe :
    exitVerdict (run .live [.publishFormal, .release]) = .unsafe_ := rfl

theorem partial_publish_then_free_without_unlink_unsafe :
    exitVerdict (run .live [.publishFormal, .joinWithLive, .release]) = .unsafe_ := rfl

theorem publish_then_unlink_then_free_safe :
    exitVerdict (run .live [.publishFormal, .unpublish, .release]) = .safe := rfl

theorem publish_then_unlink_then_return_safe :
    exitVerdict (run .live [.publishFormal, .unpublish, .ret]) = .safe := rfl

theorem publish_then_unlink_then_return_infers_owned :
    inferReturnOwned (run .live [.publishFormal, .unpublish, .ret]) = true := rfl

theorem unlinked_return_safe :
    exitVerdict (run .live [.ret]) = .safe := rfl

theorem unlinked_return_infers_owned :
    inferReturnOwned (run .live [.ret]) = true := rfl

theorem caller_of_published_return_creator_never_safe (callerBody : AnalysisStatus) :
    callerVerdict (inferReturnOwned (run .live [.publishFormal, .ret])) callerBody ≠ .safe := by
  simp [callerVerdict, inferReturnOwned, run, step]
  exact joinStatus_unknown_never_safe callerBody

theorem caller_of_unlinked_creator_can_be_safe :
    callerVerdict (inferReturnOwned (run .live [.ret])) .safe = .safe := rfl

/-! ## 5. Concrete conformance witness -/

/-- End-to-end witness tying the vocabulary boundary, fail-closed refusal of
    returning a linked element, `Unsafe` release-without-unlink, and positive
    controls together. -/
theorem concrete_fb_return_linked_element_witness :
    v1ResultModeAdmitted .returnedLinkedInFormalContainer = false ∧
    exitVerdict (run .live [.publishFormal, .ret]) = .unknown ∧
    inferReturnOwned (run .live [.publishFormal, .ret]) = false ∧
    exitVerdict (run .live [.publishFormal, .joinWithLive, .ret]) = .unknown ∧
    exitVerdict (run .live [.publishFormal, .release]) = .unsafe_ ∧
    exitVerdict (run .live [.publishFormal, .unpublish, .release]) = .safe ∧
    exitVerdict (run .live [.publishFormal, .unpublish, .ret]) = .safe ∧
    inferReturnOwned (run .live [.publishFormal, .unpublish, .ret]) = true ∧
    exitVerdict (run .live [.ret]) = .safe ∧
    inferReturnOwned (run .live [.ret]) = true := by
  decide

end QCore.FbReturnLinkedElement
