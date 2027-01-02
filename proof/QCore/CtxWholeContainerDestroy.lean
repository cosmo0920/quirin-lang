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
# Fail-closed whole-container destroy boundary (`CTX-C3-WHOLE-CONTAINER-DESTROY`)

Formalizes the fail-closed conformance boundary for card
**CTX-C3-WHOLE-CONTAINER-DESTROY** (whole-container destroy loops that release
every element in an intrusive list without unlinking before releasing the
container itself, e.g. Monkey's `mk_tls_exit` walking `server_context->threads`
with `mk_list_foreach_safe` + `mk_list_entry` and freeing each element without
`mk_list_del`, then freeing `server_context`):

1. **Four-value verdict lattice (§L21.2)**:
   `safe < pending < unknown < unsafe_`, with monotone join `joinVerdict`.
   Once any non-`safe` condition arises, no subsequent step can certify `safe`.
2. **Container root eligibility (`ContainerRoot`)**:
   * `callerFormal`: unrebound caller formal (`&c->items`) not released in the
     same body.
   * `staticObject`: static-storage object (`&G.items`, P-CRR-STATIC).
   * `callerFormalReleased`: caller formal also handed to a non-`Borrowed`
     release in the same body (`PUBLICATION-ROOT-RELEASED`, refused as `Other`).
   * `staticPointer`: static pointer to a heap object (`&server_context->items`,
     refused by P-CRR-STATIC as `Other`).
   * `localOwned`: locally allocated container (`c = q_alloc(...)`, `&c->items`,
     refused as `Other` because it does not outlive the body).
3. **Fail-closed whole-container destroy refusals**:
   * Iterating a container (`mk_list_foreach_safe` or `mk_list_foreach`) and
     freeing each `mk_list_entry` element without unlinking (`noUnlink`) never
     establishes element ownership and refuses fail-closed (`unknown`, never
     `safe`), whether or not the container itself is freed afterwards.
   * Freeing elements after a `resource_borrowed`-only unlink (`borrowedUnlinkOnly`)
     without `resource_unpublished` refuses fail-closed (`unknown`, never `safe`).
   * Plain `mk_list_foreach` (without saving the successor) freeing or unlinking
     the current element refuses fail-closed (`unknown`, rule 5l(4) `PLAIN_REFUSAL`).
   * Walking `&server_context->items` (`staticPointer`, the `mk_tls_exit` root)
     and freeing elements — with or without `mk_list_del` — refuses fail-closed
     (`unknown`, never `safe`).
   * Freeing a local container or a released formal container after publishing
     elements into it without draining them refuses fail-closed (`unknown`, never
     `safe`).
   * Freeing a published element directly without unlinking first diagnoses
     `ReleaseAfterEscape` (`unsafe_`, never `safe`).
   * Unlinking a foreign element in a `mk_list_foreach_safe` loop without freeing
     it diagnoses a leak (`unsafe_`, never `safe`).
4. **Positive controls**:
   * Direct single-object container allocation and release (`q_alloc` + `q_free`)
     with no unmodeled element destroy certifies `Verdict.safe`.
   * Draining an admitted `callerFormal` container via `mk_list_foreach_safe` +
     `mk_list_del` (`resource_unpublished`) + `q_free(elem)` certifies `Verdict.safe`.
   * Publishing an element into a `callerFormal` container, unlinking it via
     `mk_list_del`, and freeing it certifies `Verdict.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_list_iteration.rs`
* `crates/qcore-c-gateway/src/legacy_container_publication.rs`
* `crates/qcore-c-gateway/tests/ctx_whole_container_destroy.rs`
-/

namespace QCore.CtxWholeContainerDestroy

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value verdict: `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Rank in the §L21.2 verdict order. -/
def verdictRank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Join of two verdicts: `Safe < Pending < Unknown < Unsafe`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_safe_left (v : Verdict) : joinVerdict .safe v = v := by
  cases v <;> rfl

theorem joinVerdict_safe_right (v : Verdict) : joinVerdict v .safe = v := by
  cases v <;> rfl

theorem joinVerdict_eq_safe_iff {a b : Verdict} :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> simp [joinVerdict, verdictRank]

theorem joinVerdict_ne_safe_left {a b : Verdict} (h : a ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro heq
  exact h (joinVerdict_eq_safe_iff.mp heq).1

theorem joinVerdict_ne_safe_right {a b : Verdict} (h : b ≠ .safe) :
    joinVerdict a b ≠ .safe := by
  intro heq
  exact h (joinVerdict_eq_safe_iff.mp heq).2

/-! ## 2. Container roots, iteration kinds, and unlink protocols -/

/-- Provenance of the intrusive list container head `&root->items` / `&root.items`. -/
inductive ContainerRoot where
  /-- Unrebound caller formal parameter not released in this body. -/
  | callerFormal
  /-- Static-storage object (`&G.items`, admitted by P-CRR-STATIC). -/
  | staticObject
  /-- Caller formal also released whole in this body (`PUBLICATION-ROOT-RELEASED`). -/
  | callerFormalReleased
  /-- Static pointer to a heap object (`&server_context->items`, refused by P-CRR-STATIC). -/
  | staticPointer
  /-- Locally allocated container (`c = q_alloc(...)`, does not outlive the body). -/
  | localOwned
  deriving DecidableEq, Repr

/-- Whether a container root is admitted for publication and foreign-unlink custody. -/
def rootAdmitted : ContainerRoot → Bool
  | .callerFormal => true
  | .staticObject => true
  | .callerFormalReleased => false
  | .staticPointer => false
  | .localOwned => false

/-- Intrusive-list loop header kind (rule 5l). -/
inductive IterKind where
  /-- `mk_list_foreach`: does not save successor (`C = C->next`). -/
  | plain
  /-- `mk_list_foreach_safe`: saves successor (`N = C->next`). -/
  | safe
  deriving DecidableEq, Repr

/-- Element unlink / ownership protocol inside a container destroy loop. -/
inductive UnlinkProtocol where
  /-- No unlink call before freeing the element (whole-container destroy without unlinking). -/
  | noUnlink
  /-- Only a `resource_borrowed` unlink (`q_unlink`), without `resource_unpublished`. -/
  | borrowedUnlinkOnly
  /-- Explicit `resource_unpublished` foreign unlink (`mk_list_del(&e->_head)`). -/
  | foreignUnlink
  deriving DecidableEq, Repr

/-! ## 3. Abstract state and transfer function -/

/-- Abstract custody state for container and element lifetime analysis. -/
structure DestroyState where
  /-- Owned heap allocation sites currently live (unfreed). -/
  ownedLive : List Nat
  /-- Allocation sites currently published into an admitted container (`ESCAPED`). -/
  publishedSites : List Nat
  /-- Accumulated §L21.2 verdict. -/
  status : Verdict
  deriving DecidableEq, Repr

/-- Clean initial state at function entry. -/
def initState : DestroyState :=
  { ownedLive := [], publishedSites := [], status := .safe }

/-- Join a verdict into a state's accumulated status. -/
def withVerdict (s : DestroyState) (v : Verdict) : DestroyState :=
  { s with status := joinVerdict s.status v }

/-- Remove a site from a list of site identifiers. -/
def removeSite (site : Nat) (xs : List Nat) : List Nat :=
  xs.filter (· != site)

/-- Abstract steps of container allocation, publication, loop teardown, and release. -/
inductive DestroyStep where
  /-- Allocate a container object (`c = q_alloc(...)`). -/
  | allocContainer (site : Nat)
  /-- Allocate an element object (`e = q_alloc(...)`). -/
  | allocElement (site : Nat)
  /-- Publish `elemSite` into `root` (`mk_list_add(&e->_head, &root->items)`). -/
  | publishElement (elemSite : Nat) (root : ContainerRoot)
  /-- Unlink a site published in this body (`mk_list_del(&e->_head)`). -/
  | unlinkPublished (elemSite : Nat)
  /-- Execute one container-destroy loop body over `root` under `iter` and `unlink`,
      optionally freeing the element (`releasesElem`). -/
  | destroyElementInLoop (iter : IterKind) (root : ContainerRoot)
      (unlink : UnlinkProtocol) (releasesElem : Bool)
  /-- Free a tracked site (`q_free(p)`). -/
  | freeOwned (site : Nat)
  /-- Free an untracked container pointer (formal or static pointer, e.g. `q_free(server_context)`). -/
  | freeUntrackedContainer
  deriving DecidableEq, Repr

/-- Single-step abstract transfer function matching the gateway's fail-closed rules. -/
def step (s : DestroyState) : DestroyStep → DestroyState
  | .allocContainer site =>
      { s with ownedLive := site :: s.ownedLive }
  | .allocElement site =>
      { s with ownedLive := site :: s.ownedLive }
  | .publishElement elemSite root =>
      if s.ownedLive.contains elemSite then
        if rootAdmitted root then
          { s with
            ownedLive := removeSite elemSite s.ownedLive
            publishedSites := elemSite :: s.publishedSites }
        else
          -- Publication into `localOwned`, `callerFormalReleased`, or `staticPointer`
          -- refuses fail-closed (`Container::Other`).
          withVerdict s .unknown
      else
        withVerdict s .unknown
  | .unlinkPublished elemSite =>
      if s.publishedSites.contains elemSite then
        { s with
          publishedSites := removeSite elemSite s.publishedSites
          ownedLive := elemSite :: s.ownedLive }
      else
        withVerdict s .unknown
  | .destroyElementInLoop iter root unlink releasesElem =>
      match iter with
      | .plain =>
          -- Rule 5l(4) `PLAIN_REFUSAL`: releasing or unlinking the current
          -- element of a plain `mk_list_foreach` refuses fail-closed.
          withVerdict s .unknown
      | .safe =>
          match unlink with
          | .noUnlink =>
              -- Whole-container destroy without unlinking: `e` from `mk_list_entry`
              -- has no ownership binding, so `q_free(e)` refuses (`UnknownAlias`).
              if releasesElem then withVerdict s .unknown else s
          | .borrowedUnlinkOnly =>
              -- Borrowed-only unlink establishes no custody site; `q_free(e)` refuses.
              if releasesElem then withVerdict s .unknown else s
          | .foreignUnlink =>
              -- Rule 6 (`settle_foreign_unlinks`): only `callerFormal` and `staticObject`
              -- roots admit foreign-unlink custody.
              if rootAdmitted root then
                if releasesElem then
                  -- Fresh site acquired by `mk_list_del` and immediately released by `q_free`.
                  s
                else
                  -- Fresh site acquired by `mk_list_del` is never released (leak).
                  withVerdict s .unsafe_
              else
                withVerdict s .unknown
  | .freeOwned site =>
      if s.publishedSites.contains site then
        -- Rule 3: freeing a published identity without unlinking diagnoses `ReleaseAfterEscape`.
        withVerdict s .unsafe_
      else if s.ownedLive.contains site then
        { s with ownedLive := removeSite site s.ownedLive }
      else
        withVerdict s .unknown
  | .freeUntrackedContainer =>
      -- Freeing a formal or static-pointer container without an ownership binding refuses.
      withVerdict s .unknown

/-- Execute a sequence of steps from a starting state. -/
def runSteps (s : DestroyState) : List DestroyStep → DestroyState
  | [] => s
  | st :: rest => runSteps (step s st) rest

/-- Final verdict at function exit: any unfreed owned allocation joins `Verdict.unsafe_` (leak). -/
def finalize (s : DestroyState) : Verdict :=
  if s.ownedLive.isEmpty then s.status else joinVerdict s.status .unsafe_

/-- End-to-end verdict of a program starting from `initState`. -/
def evalProgram (prog : List DestroyStep) : Verdict :=
  finalize (runSteps initState prog)

/-! ## 4. Monotonicity and soundness theorems -/

/-- `step` never turns a non-`safe` status back into `safe`. -/
theorem step_preserves_non_safe (s : DestroyState) (st : DestroyStep)
    (h : s.status ≠ .safe) : (step s st).status ≠ .safe := by
  cases st with
  | allocContainer _ => exact h
  | allocElement _ => exact h
  | publishElement elemSite root =>
    simp only [step]
    split
    · split
      · exact h
      · exact joinVerdict_ne_safe_left h
    · exact joinVerdict_ne_safe_left h
  | unlinkPublished elemSite =>
    simp only [step]
    split
    · exact h
    · exact joinVerdict_ne_safe_left h
  | destroyElementInLoop iter root unlink releasesElem =>
    cases iter with
    | plain => exact joinVerdict_ne_safe_left h
    | safe =>
      cases unlink with
      | noUnlink =>
        cases releasesElem
        · exact h
        · exact joinVerdict_ne_safe_left h
      | borrowedUnlinkOnly =>
        cases releasesElem
        · exact h
        · exact joinVerdict_ne_safe_left h
      | foreignUnlink =>
        simp only [step]
        split
        · cases releasesElem
          · exact joinVerdict_ne_safe_left h
          · exact h
        · exact joinVerdict_ne_safe_left h
  | freeOwned site =>
    simp only [step]
    split
    · exact joinVerdict_ne_safe_left h
    · split
      · exact h
      · exact joinVerdict_ne_safe_left h
  | freeUntrackedContainer =>
    exact joinVerdict_ne_safe_left h

/-- `runSteps` never turns a non-`safe` status back into `safe`. -/
theorem runSteps_preserves_non_safe (s : DestroyState) (prog : List DestroyStep)
    (h : s.status ≠ .safe) : (runSteps s prog).status ≠ .safe := by
  induction prog generalizing s with
  | nil => exact h
  | cons st rest ih =>
    exact ih (step s st) (step_preserves_non_safe s st h)

/-- `finalize` never turns a non-`safe` status back into `safe`. -/
theorem finalize_ne_safe_of_status (s : DestroyState) (h : s.status ≠ .safe) :
    finalize s ≠ .safe := by
  simp only [finalize]
  split
  · exact h
  · exact joinVerdict_ne_safe_left h

/-- `finalize` is never `safe` if any owned allocation remains live. -/
theorem finalize_ne_safe_of_live_owned (s : DestroyState) (h : s.ownedLive ≠ []) :
    finalize s ≠ .safe := by
  have hempty : s.ownedLive.isEmpty = false := by
    cases hlist : s.ownedLive with
    | nil => exact absurd hlist h
    | cons _ _ => rfl
  simp only [finalize, hempty, Bool.false_eq_true, ↓reduceIte]
  exact joinVerdict_ne_safe_right (by decide)

/-! ## 5. Fail-closed negative-control theorems (`CTX-C3-WHOLE-CONTAINER-DESTROY`) -/

/-- Negative control 1: iterating a container (`plain` or `safe`) and freeing
    elements without unlinking (`noUnlink`) never certifies `safe`, for any
    container root and any subsequent steps (including freeing the container). -/
theorem whole_container_destroy_without_unlink_never_safe
    (s : DestroyState) (iter : IterKind) (root : ContainerRoot) (tail : List DestroyStep) :
    finalize (runSteps s (.destroyElementInLoop iter root .noUnlink true :: tail)) ≠ .safe := by
  apply finalize_ne_safe_of_status
  simp only [runSteps]
  apply runSteps_preserves_non_safe
  cases iter <;> simp only [step, withVerdict, ↓reduceIte] <;>
    exact joinVerdict_ne_safe_right (by decide)

/-- Negative control 2: iterating a container and freeing elements with only a
    `resource_borrowed` unlink (`borrowedUnlinkOnly`) never certifies `safe`. -/
theorem whole_container_destroy_borrowed_unlink_never_safe
    (s : DestroyState) (iter : IterKind) (root : ContainerRoot) (tail : List DestroyStep) :
    finalize (runSteps s (.destroyElementInLoop iter root .borrowedUnlinkOnly true :: tail)) ≠ .safe := by
  apply finalize_ne_safe_of_status
  simp only [runSteps]
  apply runSteps_preserves_non_safe
  cases iter <;> simp only [step, withVerdict, ↓reduceIte] <;>
    exact joinVerdict_ne_safe_right (by decide)

/-- Negative control 3: plain `mk_list_foreach` freeing or unlinking its current
    element never certifies `safe`, even with a `foreignUnlink` protocol. -/
theorem plain_foreach_destroy_never_safe
    (s : DestroyState) (root : ContainerRoot) (unlink : UnlinkProtocol)
    (releasesElem : Bool) (tail : List DestroyStep) :
    finalize (runSteps s (.destroyElementInLoop .plain root unlink releasesElem :: tail)) ≠ .safe := by
  apply finalize_ne_safe_of_status
  simp only [runSteps]
  apply runSteps_preserves_non_safe
  simp only [step, withVerdict]
  exact joinVerdict_ne_safe_right (by decide)

/-- Negative control 4: the `mk_tls_exit` pattern on `&server_context->items`
    (`staticPointer`) never certifies `safe`, whether elements are unlinked or
    not, and followed by freeing `server_context`. -/
theorem static_pointer_container_destroy_never_safe
    (unlink : UnlinkProtocol) (releasesElem : Bool) :
    evalProgram
      [ .destroyElementInLoop .safe .staticPointer unlink releasesElem
      , .freeUntrackedContainer ] ≠ .safe := by
  cases unlink <;> cases releasesElem <;> decide

/-- Negative control 5: allocating a local container and an element, publishing
    the element into the local container, and freeing the container without
    draining never certifies `safe`. -/
theorem free_local_container_with_published_element_without_drain_never_safe
    (cSite eSite : Nat) :
    evalProgram
      [ .allocContainer cSite
      , .allocElement eSite
      , .publishElement eSite .localOwned
      , .freeOwned cSite ] ≠ .safe := by
  have hstep :
      (step (runSteps initState [.allocContainer cSite, .allocElement eSite])
        (.publishElement eSite .localOwned)).status ≠ .safe := by
    simp [runSteps, initState, step, rootAdmitted, withVerdict, joinVerdict, verdictRank]
  apply finalize_ne_safe_of_status
  exact runSteps_preserves_non_safe _ [.freeOwned cSite] hstep

/-- Negative control 6: publishing an element into a caller formal container
    that is also freed whole in the same body (`callerFormalReleased`,
    `PUBLICATION-ROOT-RELEASED`) without draining never certifies `safe`. -/
theorem free_formal_container_with_published_element_without_drain_never_safe
    (eSite : Nat) :
    evalProgram
      [ .allocElement eSite
      , .publishElement eSite .callerFormalReleased
      , .freeUntrackedContainer ] ≠ .safe := by
  have hstep :
      (step (runSteps initState [.allocElement eSite])
        (.publishElement eSite .callerFormalReleased)).status ≠ .safe := by
    simp [runSteps, initState, step, rootAdmitted, withVerdict, joinVerdict, verdictRank]
  apply finalize_ne_safe_of_status
  exact runSteps_preserves_non_safe _ [.freeUntrackedContainer] hstep

/-- Negative control 7: publishing an element into an admitted `callerFormal`
    container and freeing the element directly without unlinking first diagnoses
    `Verdict.unsafe_` (`ReleaseAfterEscape`), never `safe`. -/
theorem free_published_element_without_unlink_is_unsafe (eSite : Nat) :
    evalProgram
      [ .allocElement eSite
      , .publishElement eSite .callerFormal
      , .freeOwned eSite ] = .unsafe_ := by
  simp [evalProgram, runSteps, initState, step, rootAdmitted, removeSite,
        withVerdict, finalize, joinVerdict, verdictRank]

/-- Negative control 8: unlinking a foreign element in a `mk_list_foreach_safe`
    loop over a `callerFormal` container without freeing it diagnoses a leak
    (`Verdict.unsafe_`), never `safe`. -/
theorem foreign_unlink_without_free_leaks_never_safe :
    evalProgram [.destroyElementInLoop .safe .callerFormal .foreignUnlink false] = .unsafe_ := by
  decide

/-! ## 6. Positive-control theorems -/

/-- Positive control 1: allocating and freeing a single container object with
    no unmodeled element destroy certifies `Verdict.safe`. -/
theorem direct_single_container_alloc_free_certifies_safe (cSite : Nat) :
    evalProgram [.allocContainer cSite, .freeOwned cSite] = .safe := by
  simp [evalProgram, runSteps, initState, step, removeSite, finalize]

/-- Positive control 2: draining an admitted `callerFormal` container with
    `mk_list_foreach_safe` + `mk_list_del` (`foreignUnlink`) + `q_free(elem)`
    certifies `Verdict.safe`. -/
theorem safe_foreach_foreign_unlink_and_free_certifies_safe :
    evalProgram [.destroyElementInLoop .safe .callerFormal .foreignUnlink true] = .safe := by
  decide

/-- Positive control 3: publishing a locally allocated element into an admitted
    `callerFormal` container, unlinking it with `mk_list_del`, and freeing it
    certifies `Verdict.safe`. -/
theorem publish_unlink_and_free_element_certifies_safe (eSite : Nat) :
    evalProgram
      [ .allocElement eSite
      , .publishElement eSite .callerFormal
      , .unlinkPublished eSite
      , .freeOwned eSite ] = .safe := by
  simp [evalProgram, runSteps, initState, step, rootAdmitted, removeSite, finalize]

end QCore.CtxWholeContainerDestroy
