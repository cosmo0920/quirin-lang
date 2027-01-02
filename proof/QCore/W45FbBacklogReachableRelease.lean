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
# Reachable-wrapper release soundness and v1 `Borrowed` refusal (card `W45-FB-BACKLOG-REACHABLE-RELEASE`)

Formalizes the fail-closed conformance boundary for
`W45-FB-BACKLOG-REACHABLE-RELEASE` (Backlog OB-6 / OB-7 / OB-10: callees such
as `sb_remove_chunk_from_segregated_backlogs`, `sb_destroy_backlog(s)`, and
`sb_release_output_queue_space` release wrappers or queues reachable from their
arguments, while v1 `Borrowed` states nothing about objects reached through a
borrowed formal under `P-B08-SHALLOW`):

1. **Verdict lattice (`§L21.2`):**
   `Safe < Pending < Unknown < Unsafe` with monotone join; any `Unknown`
   refusal prevents `Safe` certification.

2. **Reachable-wrapper release vs v1 `Borrowed` checked specification
   (`legacy_element_release::gate`, `legacy_checked_spec::settle`, `§C06.3`):**
   A body that takes element custody from a container reached through an
   argument (`hasElementRelease = true`) requires `ElementsReleased` clauses
   for every formal container root (and withholds any summary if any root is
   unnamed, such as a static global list). A plain v1 `Borrowed` specification
   states no `ElementsReleased` clauses (`stated = []`), so `elementReleaseGate`
   rejects it and `resource_body_checked` withdraws the specification
   (`Withdrawal.notEstablished`), leaving the defining function `Unknown`
   (never `Safe`).

3. **Derived `ElementsReleased` publication and OB-6 / OB-7 / OB-10 caller
   soundness (`legacy_element_release::attach`, `forget_published`,
   `legacy_forget_marked_use`):**
   An undeclared formal-rooted draining helper attaches `ElementsReleased` at
   its formal root positions (never plain `Borrowed`), whereas an unnamed/static
   container root withholds the summary (`none`, uncontracted `Unknown` at
   callers). When a caller publishes a wrapper into the queue and invokes an
   `ElementsReleased` callee, `forget_published` clears `published` and marks
   the wrapper `forgetMarked`:
   * **OB-6:** any subsequent borrowed use, unlink, or raw release of the
     withdrawn wrapper fails closed (`AnalysisStatus.unknown`, never `Safe`).
   * **OB-7 / OB-10:** a caller that publishes a wrapper, drains the queue via
     the formal-rooted helper, and exits cleanly without touching the wrapper
     again certifies `AnalysisStatus.safe`.
   * **Nested / unlinked reachable release:** freeing an unlinked member reached
     through a wrapper (`w->chunk`) without a matching foreign unlink fails
     closed (`AnalysisStatus.unknown`, never `Safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_element_release.rs` (rule 43)
* `crates/qcore-c-gateway/src/legacy_container_publication.rs` (rules 10d, 10f)
* `crates/qcore-c-gateway/src/legacy_checked_spec.rs` (§C06.3 checked specs)
* `crates/qcore-c-gateway/src/legacy_forget_published.rs` (monotone forget)
* `crates/qcore-c-gateway/src/legacy_forget_marked_use.rs` (rule 43(4) use refusal)
* `crates/qcore-c-gateway/tests/w45_fb_backlog_reachable_release.rs`
-/

namespace QCore.W45FbBacklogReachableRelease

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

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

/-! ## 2. Container roots, `ElementsReleased` gate, and v1 `Borrowed` refusal -/

/-- Root of a container whose reachable wrappers a callee releases
    (`legacy_element_release::Root`). -/
inductive ContainerRoot where
  | formal (pos : Nat)
  | unnamed
  deriving DecidableEq, Repr

/-- Mirror of `legacy_element_release::required`: extracts formal parameter
    positions for all reachable-element custody roots, returning `none`
    (withheld) when any root is unnamed (static global, local, or callee
    container). -/
def requiredFormalRoots : List ContainerRoot → Option (List Nat)
  | [] => some []
  | .formal pos :: rest =>
      match requiredFormalRoots rest with
      | some positions => some (pos :: positions)
      | none => none
  | .unnamed :: _ => none

/-- Mirror of `legacy_element_release::gate`:
    * a body taking no element custody (`hasElementRelease = false`) must state
      no `ElementsReleased` clauses (`stated = []`);
    * a body taking element custody (`hasElementRelease = true`) passes only
      when `requiredFormalRoots roots = some req` and `req == stated`. -/
def elementReleaseGate
    (hasElementRelease : Bool)
    (roots : List ContainerRoot)
    (stated : List Nat) : Bool :=
  if hasElementRelease then
    match requiredFormalRoots roots with
    | some req => req == stated
    | none => false
  else
    stated.isEmpty

/-- Checked-specification settlement outcome (`legacy_checked_spec::Withdrawal`). -/
inductive CheckedSpecOutcome where
  | established
  | withdrawnNotEstablished
  deriving DecidableEq, Repr

/-- Mirror of `legacy_checked_spec::establishes` restricted to the
    reachable-release gate: a checked specification stands only when the body
    is intraprocedurally `Safe` and passes `elementReleaseGate`. -/
def settleCheckedSpec
    (bodySafe : Bool)
    (hasElementRelease : Bool)
    (roots : List ContainerRoot)
    (stated : List Nat) : CheckedSpecOutcome × AnalysisStatus :=
  if bodySafe && elementReleaseGate hasElementRelease roots stated then
    (.established, .safe)
  else
    (.withdrawnNotEstablished, .unknown)

theorem requiredFormalRoots_unnamed_withholds
    (roots : List ContainerRoot) (h : ContainerRoot.unnamed ∈ roots) :
    requiredFormalRoots roots = none := by
  induction roots with
  | nil => cases h
  | cons r rest ih =>
      cases h with
      | head => rfl
      | tail _ hmem =>
          cases r with
          | unnamed => rfl
          | formal pos =>
              simp [requiredFormalRoots, ih hmem]

theorem requiredFormalRoots_cons_nonempty (pos : Nat) (rest : List ContainerRoot)
    (req : List Nat) (h : requiredFormalRoots (.formal pos :: rest) = some req) :
    req ≠ [] := by
  simp only [requiredFormalRoots] at h
  cases hr : requiredFormalRoots rest with
  | none => simp [hr] at h
  | some ps =>
      simp [hr] at h
      subst h
      simp

/-- Plain v1 `Borrowed` (`stated = []`) never passes `elementReleaseGate` when
    the body releases wrappers reached through a formal container. -/
theorem plain_borrowed_refuses_formal_reachable_release
    (pos : Nat) (rest : List ContainerRoot) :
    elementReleaseGate true (.formal pos :: rest) [] = false := by
  simp only [elementReleaseGate, ite_true]
  cases hr : requiredFormalRoots (.formal pos :: rest) with
  | none => rfl
  | some req =>
      have hne := requiredFormalRoots_cons_nonempty pos rest req hr
      cases req with
      | nil => exact absurd rfl hne
      | cons _ _ => rfl

/-- Plain v1 `Borrowed` (`stated = []`) never passes `elementReleaseGate` when
    any drained container root is unnamed (e.g. a static global list). -/
theorem plain_borrowed_refuses_unnamed_reachable_release
    (roots : List ContainerRoot) (h : ContainerRoot.unnamed ∈ roots) :
    elementReleaseGate true roots [] = false := by
  simp [elementReleaseGate, requiredFormalRoots_unnamed_withholds roots h]

/-- Under `requires resource_body_checked;`, a plain v1 `Borrowed` specification
    (`stated = []`) on a queue-draining body is always withdrawn and leaves the
    defining function `Unknown` (never `Safe`). -/
theorem checked_borrowed_spec_withdrawn_on_formal_release
    (bodySafe : Bool) (pos : Nat) (rest : List ContainerRoot) :
    settleCheckedSpec bodySafe true (.formal pos :: rest) [] =
      (.withdrawnNotEstablished, .unknown) := by
  simp [settleCheckedSpec, plain_borrowed_refuses_formal_reachable_release]

theorem checked_borrowed_spec_withdrawn_on_unnamed_release
    (bodySafe : Bool) (roots : List ContainerRoot) (h : ContainerRoot.unnamed ∈ roots) :
    settleCheckedSpec bodySafe true roots [] =
      (.withdrawnNotEstablished, .unknown) := by
  simp [settleCheckedSpec, plain_borrowed_refuses_unnamed_reachable_release roots h]

/-- Positive control: a pure read-only queue inspector (`hasElementRelease = false`)
    whose body is `Safe` establishes a checked plain v1 `Borrowed` specification. -/
theorem checked_borrowed_spec_established_when_no_release :
    settleCheckedSpec true false [] [] = (.established, .safe) := rfl

/-! ## 3. Derived `ElementsReleased` attachment and OB-6 / OB-7 / OB-10 caller model -/

/-- Derived summary published for an undeclared internal helper
    (`legacy_element_release::attach`). -/
inductive DerivedCalleeSummary where
  | plainBorrowed
  | elementsReleased (positions : List Nat)
  | withheld
  deriving DecidableEq, Repr

/-- Mirror of `legacy_element_release::attach` for an undeclared body whose
    intraprocedural analysis succeeded (`bodySafe = true`). -/
def deriveCalleeSummary
    (bodySafe : Bool)
    (hasElementRelease : Bool)
    (roots : List ContainerRoot) : DerivedCalleeSummary :=
  if !bodySafe then
    .withheld
  else if !hasElementRelease then
    .plainBorrowed
  else
    match requiredFormalRoots roots with
    | some (p :: ps) => .elementsReleased (p :: ps)
    | some [] => .plainBorrowed
    | none => .withheld

/-- Abstract caller state for a single wrapper `w` tracked by the caller
    (`legacy_forget_published` + `legacy_forget_marked_use`). -/
structure WrapperState where
  live : Bool
  published : Bool
  forgetMarked : Bool
  deriving DecidableEq, Repr

/-- Post-call action the caller performs on `w` after invoking the callee. -/
inductive PostCallAction where
  | cleanExit
  | borrowedUse
  | unlinkOrRelease
  deriving DecidableEq, Repr

/-- Apply a derived callee summary to a caller's tracked wrapper state
    (`forget_published` + `forget_marked_use::mark`). -/
def applyCalleeToWrapper
    (summary : DerivedCalleeSummary)
    (w : WrapperState) : AnalysisStatus × WrapperState :=
  match summary with
  | .withheld => (.unknown, w)
  | .plainBorrowed => (.safe, w)
  | .elementsReleased _ =>
      if w.published then
        -- `forget_published` clears `published` and marks `w` as `forgetMarked`.
        (.safe, { live := false, published := false, forgetMarked := true })
      else
        (.safe, w)

/-- Evaluate a post-call action on `w` (OB-6 use/release check and OB-7/OB-10
    clean exit check). -/
def evaluatePostCallAction (action : PostCallAction) (w : WrapperState) : AnalysisStatus :=
  match action with
  | .cleanExit =>
      -- Clean exit: no live leaked wrapper remains.
      if w.live then .unsafe_ else .safe
  | .borrowedUse =>
      -- Rule 43(4) (`FORGET-MARK-BORROWED-USE`): borrowed use of a forget-marked
      -- wrapper fails closed (`Unknown`, never `Safe`).
      if w.forgetMarked then .unknown else .safe
  | .unlinkOrRelease =>
      -- Unlinking or releasing a withdrawn/forget-marked wrapper fails closed.
      if w.forgetMarked then .unknown
      else if w.published || w.live then .safe
      else .unknown

/-- Full caller verdict for publishing `w`, calling a callee with `summary`,
    and then performing `action`. -/
def evaluateCallerSequence
    (summary : DerivedCalleeSummary)
    (initial : WrapperState)
    (action : PostCallAction) : AnalysisStatus :=
  let (callStatus, afterCall) := applyCalleeToWrapper summary initial
  joinStatus callStatus (evaluatePostCallAction action afterCall)

theorem formal_drain_derives_elements_released (pos : Nat) :
    deriveCalleeSummary true true [.formal pos] = .elementsReleased [pos] := rfl

theorem unnamed_drain_withholds_summary
    (bodySafe : Bool) (roots : List ContainerRoot) (h : ContainerRoot.unnamed ∈ roots) :
    deriveCalleeSummary bodySafe true roots = .withheld := by
  cases bodySafe with
  | false => rfl
  | true =>
      simp [deriveCalleeSummary, requiredFormalRoots_unnamed_withholds roots h]

/-- Calling a helper whose summary was withheld (e.g. static queue drain)
    always fails closed as `Unknown` (never `Safe`). -/
theorem withheld_callee_fails_closed (w : WrapperState) (action : PostCallAction) :
    evaluateCallerSequence .withheld w action ≠ .safe := by
  simp only [evaluateCallerSequence, applyCalleeToWrapper]
  exact joinStatus_unknown_left_never_safe _

/-- **OB-6 soundness (borrowed use):** after a caller publishes wrapper `w` and
    calls an `ElementsReleased` callee, any borrowed use (`q_use(w)`) fails
    closed as `Unknown` (never `Safe`). -/
theorem ob6_borrowed_use_after_elements_released_fails_closed
    (positions : List Nat) (live : Bool) (fm : Bool) :
    evaluateCallerSequence
      (.elementsReleased positions)
      { live := live, published := true, forgetMarked := fm }
      .borrowedUse = .unknown := rfl

/-- **OB-6 soundness (unlink / release):** after a caller publishes wrapper `w`
    and calls an `ElementsReleased` callee, any subsequent unlink or release of
    `w` fails closed as `Unknown` (never `Safe`). -/
theorem ob6_release_after_elements_released_fails_closed
    (positions : List Nat) (live : Bool) (fm : Bool) :
    evaluateCallerSequence
      (.elementsReleased positions)
      { live := live, published := true, forgetMarked := fm }
      .unlinkOrRelease = .unknown := rfl

/-- **OB-7 / OB-10 positive control:** after a caller publishes wrapper `w` into
    the queue, calls a formal-rooted `ElementsReleased` draining helper, and
    exits cleanly without touching `w` again, the caller certifies `Safe`. -/
theorem ob7_ob10_clean_exit_after_elements_released_safe
    (positions : List Nat) :
    evaluateCallerSequence
      (.elementsReleased positions)
      { live := false, published := true, forgetMarked := false }
      .cleanExit = .safe := rfl

/-! ## 4. Unlinked / nested member release through a borrowed queue formal -/

/-- Classification of a release site inside a queue-draining body. -/
inductive ReachableReleaseKind where
  | matchingForeignUnlink (root : ContainerRoot)
  | unlinkedNestedMember
  deriving DecidableEq, Repr

/-- Intraprocedural status of releasing an object reached through a borrowed
    queue formal: only a matching foreign unlink yields tracked custody; an
    unlinked nested member (`q_free(w->chunk)`) fails closed as `Unknown`. -/
def evaluateReachableRelease : ReachableReleaseKind → AnalysisStatus
  | .matchingForeignUnlink _ => .safe
  | .unlinkedNestedMember => .unknown

theorem nested_member_release_fails_closed :
    evaluateReachableRelease .unlinkedNestedMember = .unknown ∧
    evaluateReachableRelease .unlinkedNestedMember ≠ .safe := by
  decide

/-! ## 5. Concrete conformance witness matching `w45_fb_backlog_reachable_release.rs` -/

/-- Published wrapper `w` in the caller before invoking `sb_drain_one(q)`. -/
def publishedWrapper : WrapperState :=
  { live := false, published := true, forgetMarked := false }

theorem concrete_w45_fb_backlog_reachable_release_witness :
    -- 1. Checked plain v1 `Borrowed` spec on a queue-wrapper drainer is withdrawn (`Unknown`).
    settleCheckedSpec true true [.formal 0] [] = (.withdrawnNotEstablished, .unknown) ∧
    -- 2. Checked plain v1 `Borrowed` spec on a read-only queue inspector stands (`Safe`).
    settleCheckedSpec true false [] [] = (.established, .safe) ∧
    -- 3. Undeclared formal-rooted drainer derives `ElementsReleased [0]`, never plain `Borrowed`.
    deriveCalleeSummary true true [.formal 0] = .elementsReleased [0] ∧
    -- 4. OB-6: borrowed use and release of a published wrapper after drain fail closed (`Unknown`).
    evaluateCallerSequence (.elementsReleased [0]) publishedWrapper .borrowedUse = .unknown ∧
    evaluateCallerSequence (.elementsReleased [0]) publishedWrapper .unlinkOrRelease = .unknown ∧
    -- 5. OB-7 / OB-10 positive control: clean exit after publish + drain certifies `Safe`.
    evaluateCallerSequence (.elementsReleased [0]) publishedWrapper .cleanExit = .safe ∧
    -- 6. Static/unnamed queue drain withholds summary and caller fails closed (`Unknown`).
    deriveCalleeSummary true true [.unnamed] = .withheld ∧
    evaluateCallerSequence .withheld publishedWrapper .cleanExit = .unknown ∧
    -- 7. Unlinked nested member release (`w->chunk`) fails closed (`Unknown`).
    evaluateReachableRelease .unlinkedNestedMember = .unknown := by
  decide

end QCore.W45FbBacklogReachableRelease
