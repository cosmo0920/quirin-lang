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
# OR-6 element identity, member destroyer actual, and mutually recursive flush component refusal (card `W45-FB-OR6-ELEMENT-IDENTITY`)

Formalizes the fail-closed conformance boundary for `W45-FB-OR6-ELEMENT-IDENTITY`
(`flb_output_task_queue_flush_one` / `flb_output_task_singleplex_flush_next`):

1. **Foreign element unlink identity (gateway rules 10f and 46 (2)):**
   An element recovered from a published intrusive list via `container_of` /
   `mk_list_entry_first` carries its bound link members (`bindings`). A plain
   unlink (`mk_list_del(&e->M)`) or element destroyer (`resource_unpublished(p, M)`)
   admits the foreign element only when the unlink names a link member `M` and
   every `container_of` binding of the element names `M`. After a foreign unlink
   the element is a tracked identity; once re-published into another list (e.g.
   `queue->in_progress`), any subsequent read/use through the published element
   fails closed (`AnalysisStatus.unknown`).

2. **Member destroyer actual vs carried formal link obligation (gateway rules 46 (3) and 91):**
   An element destroyer (`resource_unpublished(p, M)` + `resource_released(p)`)
   admits a held object only when the body itself initialised `M`'s links without
   intervening writes (rule 46 (3)) or when the actual is a bound formal carrying
   an unspent link obligation for `M` (rule 91). Rule 91 does not reach a member
   field of an element (such as `queued_task->retry`), which always fails closed
   (`AnalysisStatus.unknown`).

3. **Mutually recursive `ElementsReleased` component refusal (gateway rule 43):**
   A non-recursive body whose every element custody is rooted at its formals
   publishes `ElementsReleased` at those formal positions (and withholds the
   summary if any root is unnamed). In a mutually recursive component such as
   `flb_output_task_queue_flush_one` ↔ `flb_output_task_singleplex_flush_next`,
   neither member is `Safe` on its own before the other publishes, and recursive
   component routes never attach `ElementsReleased`, so the component withholds
   its summary and both members fail closed (`AnalysisStatus.unknown`, never
   `AnalysisStatus.safe`).

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_container_publication.rs` (rule 10f)
* `crates/qcore-c-gateway/src/legacy_link_member.rs` (rule 46)
* `crates/qcore-c-gateway/src/legacy_carried_link.rs` (rule 91)
* `crates/qcore-c-gateway/src/legacy_element_release.rs` (rule 43)
* `crates/qcore-c-gateway/src/legacy_summary.rs` (recursive component summary gate)
* `crates/qcore-c-gateway/tests/w45_fb_or6_element_identity.rs`
-/

namespace QCore.W45FbOr6ElementIdentity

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

/-! ## 2. Rule 10f & Rule 46 (2): Foreign element identity and container unlink tracking -/

/-- Intrusive list link member identifier (e.g. `_head`, `_rotate_head`). -/
inductive MemberId where
  | head
  | rotateHead
  | other
  deriving DecidableEq, Repr

/-- Root of the container from which a foreign element was obtained. -/
inductive ContainerRoot where
  | formal (pos : Nat)
  | unnamed
  deriving DecidableEq, Repr

/-- Tracked state of a foreign element recovered via `container_of` / `mk_list_entry*`. -/
structure ForeignElement where
  bindings : List MemberId
  roots : List ContainerRoot
  unlinked : Bool
  republished : Bool
  deriving DecidableEq, Repr

/-- Mirror of `legacy_link_member::unlink_link`:
    for an element destroyer, its declared `resource_unpublished(p, M)`;
    for a plain unlink (`mk_list_del(&e->M)`), the spelled member `M`. -/
def unlinkLink (destroyer : Bool) (declared spelled : Option MemberId) : Option MemberId :=
  if destroyer then declared else spelled

/-- Mirror of `legacy_link_member::foreign_admits` (P-LERI-LINK-MEMBER / P-CRR-MEMBER):
    a foreign element is admitted only when the unlink names a link member `m`,
    the element has at least one `container_of` binding, and every binding names `m`. -/
def foreignMemberAdmits (link : Option MemberId) (bindings : List MemberId) : Bool :=
  match link with
  | none => false
  | some m => !bindings.isEmpty && bindings.all (fun b => b == m)

/-- Result of a foreign element unlink step (rule 10f(2) + rule 46(2)). -/
def evaluateForeignUnlink
    (destroyer : Bool)
    (declared spelled : Option MemberId)
    (elem : ForeignElement) : AnalysisStatus × ForeignElement :=
  let link := unlinkLink destroyer declared spelled
  if foreignMemberAdmits link elem.bindings then
    (.safe, { elem with unlinked := true, republished := false })
  else
    (.unknown, elem)

/-- Re-publishing an unlinked tracked element into another container
    (e.g. `mk_list_add(&queued_task->_head, &queue->in_progress)`). -/
def republishElement (elem : ForeignElement) : ForeignElement :=
  if elem.unlinked then { elem with republished := true } else elem

/-- Reading or using a member of a tracked element after re-publication
    (`flb_output.c:339`, `queued_task->retry`) fails closed (`Unknown`). -/
def evaluateElementRead (elem : ForeignElement) : AnalysisStatus :=
  if elem.unlinked && !elem.republished then .safe else .unknown

theorem foreignMemberAdmits_none_false (bindings : List MemberId) :
    foreignMemberAdmits none bindings = false := rfl

theorem foreignMemberAdmits_empty_false (link : Option MemberId) :
    foreignMemberAdmits link [] = false := by
  cases link <;> rfl

theorem foreignMemberAdmits_mismatch_false :
    foreignMemberAdmits (some .head) [.rotateHead] = false := rfl

theorem foreignMemberAdmits_matching_singleton_true (m : MemberId) :
    foreignMemberAdmits (some m) [m] = true := by
  cases m <;> rfl

theorem foreign_unlink_missing_member_fails_closed
    (destroyer : Bool) (declared spelled : Option MemberId) (elem : ForeignElement)
    (h : unlinkLink destroyer declared spelled = none) :
    (evaluateForeignUnlink destroyer declared spelled elem).1 = .unknown := by
  simp [evaluateForeignUnlink, h, foreignMemberAdmits]

theorem foreign_unlink_mismatch_fails_closed
    (destroyer : Bool) (declared spelled : Option MemberId) (elem : ForeignElement)
    (h : foreignMemberAdmits (unlinkLink destroyer declared spelled) elem.bindings = false) :
    (evaluateForeignUnlink destroyer declared spelled elem).1 = .unknown := by
  simp [evaluateForeignUnlink, h]

theorem foreign_unlink_admitted_tracks_identity
    (destroyer : Bool) (declared spelled : Option MemberId) (elem : ForeignElement)
    (h : foreignMemberAdmits (unlinkLink destroyer declared spelled) elem.bindings = true) :
    (evaluateForeignUnlink destroyer declared spelled elem).1 = .safe ∧
    (evaluateForeignUnlink destroyer declared spelled elem).2.unlinked = true ∧
    (evaluateForeignUnlink destroyer declared spelled elem).2.republished = false := by
  simp [evaluateForeignUnlink, h]

theorem republished_element_read_fails_closed (elem : ForeignElement) :
    evaluateElementRead (republishElement elem) = .unknown := by
  cases h : elem.unlinked <;> simp [republishElement, evaluateElementRead, h]

theorem unlinked_not_republished_read_safe (elem : ForeignElement)
    (hu : elem.unlinked = true) (hr : elem.republished = false) :
    evaluateElementRead elem = .safe := by
  simp [evaluateElementRead, hu, hr]

/-! ## 3. Rule 46 (3) & Rule 91: Member destroyer actual vs carried formal -/

/-- Classification of the actual passed to an element destroyer
    (`resource_unpublished(p, M)` + `resource_released(p)`). -/
inductive DestroyerActualKind where
  | publishedObject
  | foreignElement (bindings : List MemberId)
  | heldInitialised (initMember : Option MemberId) (linkKilled : Bool)
  | carriedFormal (carriedMember : Option MemberId) (spent : Bool)
  | memberFieldOfElement
  deriving DecidableEq, Repr

/-- Mirror of rules 10d, 10f(2), 43, 46(2)-(3), and 91 at an element destroyer call. -/
def evaluateElementDestroyer
    (declaredMember : Option MemberId)
    (actual : DestroyerActualKind) : AnalysisStatus :=
  match actual with
  | .publishedObject => .safe
  | .foreignElement bindings =>
      if foreignMemberAdmits declaredMember bindings then .safe else .unknown
  | .heldInitialised (some m) false =>
      if declaredMember == some m then .safe else .unknown
  | .heldInitialised _ _ => .unknown
  | .carriedFormal (some m) false =>
      if declaredMember == some m then .safe else .unknown
  | .carriedFormal _ _ => .unknown
  | .memberFieldOfElement => .unknown

theorem member_destroyer_actual_always_fails_closed (declared : Option MemberId) :
    evaluateElementDestroyer declared .memberFieldOfElement = .unknown := rfl

theorem uninitialised_held_destroyer_fails_closed
    (declared : Option MemberId) (killed : Bool) :
    evaluateElementDestroyer declared (.heldInitialised none killed) = .unknown := rfl

theorem killed_held_destroyer_fails_closed
    (declared : Option MemberId) (initMember : Option MemberId) :
    evaluateElementDestroyer declared (.heldInitialised initMember true) = .unknown := by
  cases initMember <;> rfl

theorem spent_carried_formal_fails_closed
    (declared : Option MemberId) (carriedMember : Option MemberId) :
    evaluateElementDestroyer declared (.carriedFormal carriedMember true) = .unknown := by
  cases carriedMember <;> rfl

theorem matching_carried_formal_admits (m : MemberId) :
    evaluateElementDestroyer (some m) (.carriedFormal (some m) false) = .safe := by
  cases m <;> rfl

theorem matching_held_initialised_admits (m : MemberId) :
    evaluateElementDestroyer (some m) (.heldInitialised (some m) false) = .safe := by
  cases m <;> rfl

theorem member_destroyer_actual_never_safe (declared : Option MemberId) :
    evaluateElementDestroyer declared .memberFieldOfElement ≠ .safe := by
  simp [evaluateElementDestroyer]

/-! ## 4. Rule 43 & Mutually Recursive `ElementsReleased` Component Refusal -/

/-- Mirror of `legacy_element_release::required`: extracts formal parameter
    positions for all element-custody roots, returning `none` (summary withheld)
    if any root is unnamed (static object, local, or callee container). -/
def requiredFormalRoots : List ContainerRoot → Option (List Nat)
  | [] => some []
  | .formal pos :: rest =>
      match requiredFormalRoots rest with
      | some positions => some (pos :: positions)
      | none => none
  | .unnamed :: _ => none

/-- State of a call-graph component with respect to `ElementsReleased`
    summary publication (`legacy_summary.rs` + `legacy_element_release.rs`). -/
structure RecursiveComponentState where
  isMutuallyRecursive : Bool
  hasElementRelease : Bool
  allMembersSafeAlone : Bool
  hasDeclaredContract : Bool
  summaryRoots : List ContainerRoot
  deriving DecidableEq, Repr

/-- Whether the summary derivation publishes `ElementsReleased` clauses for the
    component. Mutually recursive components where neither member is `Safe` on
    its own never publish `ElementsReleased` (neither ordinary inference nor
    ranked/neutral recursive routes attach the clause). -/
def publishElementsReleasedSummary (c : RecursiveComponentState) : Option (List Nat) :=
  if c.isMutuallyRecursive && !c.allMembersSafeAlone then
    none
  else if !c.hasElementRelease then
    some []
  else
    requiredFormalRoots c.summaryRoots

/-- Resulting status for a mutually recursive flush component (OR-6 pair)
    without an explicit declared contract. -/
def evaluateFlushComponent (c : RecursiveComponentState) : AnalysisStatus :=
  if c.hasDeclaredContract then
    .safe
  else
    match publishElementsReleasedSummary c with
    | some _ => .safe
    | none => .unknown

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

theorem mutually_recursive_elements_released_withholds
    (c : RecursiveComponentState)
    (hrec : c.isMutuallyRecursive = true)
    (hnotSafe : c.allMembersSafeAlone = false) :
    publishElementsReleasedSummary c = none := by
  simp [publishElementsReleasedSummary, hrec, hnotSafe]

theorem mutually_recursive_flush_pair_fails_closed
    (c : RecursiveComponentState)
    (hrec : c.isMutuallyRecursive = true)
    (hnotSafe : c.allMembersSafeAlone = false)
    (hnoDecl : c.hasDeclaredContract = false) :
    evaluateFlushComponent c = .unknown ∧ evaluateFlushComponent c ≠ .safe := by
  have hpub := mutually_recursive_elements_released_withholds c hrec hnotSafe
  simp [evaluateFlushComponent, hnoDecl, hpub]

theorem non_recursive_formal_rooted_publishes (pos : Nat) :
    publishElementsReleasedSummary
      { isMutuallyRecursive := false
      , hasElementRelease := true
      , allMembersSafeAlone := true
      , hasDeclaredContract := false
      , summaryRoots := [.formal pos] } = some [pos] := rfl

theorem non_recursive_unnamed_root_withholds :
    publishElementsReleasedSummary
      { isMutuallyRecursive := false
      , hasElementRelease := true
      , allMembersSafeAlone := true
      , hasDeclaredContract := false
      , summaryRoots := [.unnamed] } = none := rfl

/-! ## 5. Concrete conformance witness matching `w45_fb_or6_element_identity.rs` -/

/-- Concrete OR-6 foreign element (`queued_task` bound through `_head` from formal `queue` #0). -/
def or6QueuedTask : ForeignElement :=
  { bindings := [.head]
  , roots := [.formal 0]
  , unlinked := false
  , republished := false }

/-- Concrete OR-6 mutually recursive flush pair (`flush_one` ↔ `flush_next`). -/
def or6FlushPair : RecursiveComponentState :=
  { isMutuallyRecursive := true
  , hasElementRelease := true
  , allMembersSafeAlone := false
  , hasDeclaredContract := false
  , summaryRoots := [.formal 0] }

theorem concrete_w45_fb_or6_element_identity_witness :
    -- 1. Matching foreign unlink tracks identity and allows read before re-publication.
    (evaluateForeignUnlink false none (some .head) or6QueuedTask).1 = .safe ∧
    evaluateElementRead (evaluateForeignUnlink false none (some .head) or6QueuedTask).2 = .safe ∧
    -- 2. Re-publishing into `in_progress` causes subsequent read (`queued_task->retry`) to fail closed.
    evaluateElementRead
      (republishElement (evaluateForeignUnlink false none (some .head) or6QueuedTask).2) = .unknown ∧
    -- 3. Member mismatch (`_head` vs `_rotate_head`) at destroyer fails closed.
    evaluateElementDestroyer (some .head) (.foreignElement [.rotateHead]) = .unknown ∧
    -- 4. Member destroyer actual (`queued_task->retry`) fails closed; carried formal admits.
    evaluateElementDestroyer (some .head) .memberFieldOfElement = .unknown ∧
    evaluateElementDestroyer (some .head) (.carriedFormal (some .head) false) = .safe ∧
    -- 5. Mutually recursive OR-6 flush pair withholds `ElementsReleased` and fails closed.
    publishElementsReleasedSummary or6FlushPair = none ∧
    evaluateFlushComponent or6FlushPair = .unknown := by
  decide

end QCore.W45FbOr6ElementIdentity
