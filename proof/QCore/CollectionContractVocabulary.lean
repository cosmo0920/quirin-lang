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
# Collection contract vocabulary boundary (card `W43-COLLECTION-CONTRACT-VOCABULARY`)

Formalizes the fail-closed conformance boundary for
`W43-COLLECTION-CONTRACT-VOCABULARY`: resource contract vocabulary v1
(`resource_contract_v1`) expresses flat single-resource ownership
(`resource_return_owned`), flat single-resource release (`resource_released`),
and flat single-resource borrow (`resource_borrowed`), and has **no** contract
or summary clause for "an owned array of owned elements" (neither returning a
filled collection nor releasing a caller's array and its elements).

Consequently, every cross-boundary collection operation fails closed:
1. **Destroy helpers over a caller's array (`void **items`):**
   * A helper that frees each `items[i]` in a loop and then frees `items`
     itself fails the `formal_unrebound_and_unreleased` premise of
     `AG1-FORMAL-ARRAY-ELEMENTS-RELEASED` and has an unbound formal base for
     `W43-INDEXED-RESOURCE-COLLECTIONS`, so the helper stays `Unknown` and
     publishes no summary; any caller invoking it stays `Unknown` (never `Safe`).
   * A helper that frees only `items[i]` in a loop without freeing `items`
     explicitly withholds plain summary publication
     (`FormalArrayElementReleases::withholds_summary`), so any caller invoking
     it sees no summary and stays `Unknown` (never `Safe`).
   * An external uncontracted destroy helper stays `Unknown` (never `Safe`).
2. **Builders returning a filled collection:**
   * A helper returning a heap array that still owes live elements is observed
     as `ReturnedValue::Ambiguous` (`carries_collection`), so no one-identity
     `Owned` summary is published; a caller invoking it stays `Unknown`
     (never `Safe`), preventing the caller from freeing the outer array while
     leaking its elements.
3. **Freeing the outer array while elements remain live:**
   * A body that acquires `void **items`, stores owned allocations into
     `items[i]`, and frees only `items` via flat `resource_released` leaks the
     stored elements and yields `Unsafe` (never `Safe`).
4. **Positive controls (flat single-resource lifecycle):**
   * Acquiring a flat single owned pointer via contracted `q_alloc` and
     releasing it via contracted `q_free` (or a flat single-resource release
     wrapper) stays within vocabulary v1 and certifies `Safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_summary.rs` (`formal_array_element_release::summary_withheld`,
  `ReturnedValue::Ambiguous` blocking summary publication)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`carries_collection`,
  `report_collection_exit`)
* `crates/qcore-c-gateway/src/formal_array_element_release.rs` (`Premises`,
  `admitted`, `summary_withheld`)
* `crates/qcore-c-gateway/tests/collection_contract_vocabulary.rs`
-/

namespace QCore.CollectionContractVocabulary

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

theorem joinStatus_safe_unknown :
    joinStatus .safe .unknown = .unknown := rfl

theorem joinStatus_safe_unsafe :
    joinStatus .safe .unsafe_ = .unsafe_ := rfl

/-! ## 2. Resource contract vocabulary v1 vs. collection custody -/

/-- Clauses expressible by `resource_contract_v1` for a single flat pointer
    identity. Note that no clause states an owned array of owned elements or
    releasing a caller's array together with its elements. -/
inductive VocabV1Clause where
  | returnOwnedFlat
  | releaseFlat
  | borrowFlat
  deriving DecidableEq, Repr

/-- Custody shape of a helper body whose summary publication is audited by
    `legacy_summary.rs` and `legacy_transfer.rs`. -/
inductive HelperBodyKind where
  /-- Acquires and returns one flat owned pointer (`void *`) with no owned
      element custody. -/
  | flatSingleAllocator
  /-- Releases one flat pointer parameter (`void *p`) via a contracted
      `resource_released` callee. -/
  | flatSingleReleaseWrapper
  /-- Acquires `void **items`, fills elements with owned allocations, and
      returns `items`. `carries_collection` degrades the return observation to
      `ReturnedValue::Ambiguous`. -/
  | filledCollectionBuilder
  /-- Releases elements `items[i]` of a formal `void **items` in a counted loop
      without freeing `items`. `formal_array_element_release::summary_withheld`
      blocks plain summary publication. -/
  | formalElementOnlyDestroyer
  /-- Releases elements `items[i]` of a formal `void **items` in a loop and
      also frees `items`. The helper itself stays `Unknown` (fails
      `formal_unrebound_and_unreleased`) and publishes no summary. -/
  | formalElementAndArrayDestroyer
  /-- External uncontracted helper with no body and no v1 contract. -/
  | externalUncontractedDestroyer
  deriving DecidableEq, Repr

/-- Whether a helper body involves element custody over a collection
    (owned array of owned elements). -/
def isCollectionHelper : HelperBodyKind → Bool
  | .flatSingleAllocator => false
  | .flatSingleReleaseWrapper => false
  | .filledCollectionBuilder => true
  | .formalElementOnlyDestroyer => true
  | .formalElementAndArrayDestroyer => true
  | .externalUncontractedDestroyer => true

/-- Plain v1 summary published for a helper body (`legacy_summary.rs`).
    Only flat single-resource helpers publish a v1 summary; every collection
    helper publishes `none` (fail-closed). -/
def publishedSummary : HelperBodyKind → Option VocabV1Clause
  | .flatSingleAllocator => some .returnOwnedFlat
  | .flatSingleReleaseWrapper => some .releaseFlat
  | .filledCollectionBuilder => none
  | .formalElementOnlyDestroyer => none
  | .formalElementAndArrayDestroyer => none
  | .externalUncontractedDestroyer => none

theorem collection_helper_publishes_no_summary (h : HelperBodyKind)
    (hc : isCollectionHelper h = true) :
    publishedSummary h = none := by
  cases h <;> simp [isCollectionHelper, publishedSummary] at hc ⊢

theorem flatSingleAllocator_publishes_returnOwnedFlat :
    publishedSummary .flatSingleAllocator = some .returnOwnedFlat := rfl

theorem flatSingleReleaseWrapper_publishes_releaseFlat :
    publishedSummary .flatSingleReleaseWrapper = some .releaseFlat := rfl

theorem filledCollectionBuilder_publishes_no_summary :
    publishedSummary .filledCollectionBuilder = none := rfl

theorem formalElementOnlyDestroyer_publishes_no_summary :
    publishedSummary .formalElementOnlyDestroyer = none := rfl

theorem formalElementAndArrayDestroyer_publishes_no_summary :
    publishedSummary .formalElementAndArrayDestroyer = none := rfl

theorem externalUncontractedDestroyer_publishes_no_summary :
    publishedSummary .externalUncontractedDestroyer = none := rfl

/-! ## 3. Caller and subject shapes under vocabulary v1 -/

/-- Element custody state of an owned array at the point the outer array is
    released by a flat `resource_released` call. -/
inductive ArrayElementState where
  | noLiveElements
  | hasLiveElements
  | unknownRanges
  deriving DecidableEq, Repr

/-- Subject scenarios audited by `W43-COLLECTION-CONTRACT-VOCABULARY`. -/
inductive SubjectScenario where
  /-- Positive control: flat single owned pointer acquired via contracted
      `q_alloc` and released via contracted `q_free`. -/
  | flatSingleDirectLifecycle
  /-- Positive control: flat single owned pointer acquired via contracted
      `q_alloc` and released via a same-TU flat release wrapper. -/
  | flatSingleViaReleaseWrapper
  /-- Negative control: caller calls a collection helper (`HelperBodyKind`)
      for which vocabulary v1 publishes no summary. -/
  | callerInvokesHelper (helper : HelperBodyKind)
  /-- Negative control: subject directly destroys a formal `void **items`
      parameter by freeing each `items[i]` in a loop and then freeing `items`. -/
  | formalArrayDirectDestroyLoop
  /-- Negative control: subject allocates `void **items`, fills owned
      elements, and frees only the outer array via flat `q_free(items)`. -/
  | outerArrayFreedWithElements (elems : ArrayElementState)
  deriving DecidableEq, Repr

/-- Verdict produced by releasing an outer array via a flat `resource_released`
    callee (`report_collection_exit` in `legacy_transfer.rs`). -/
def verdictOfFlatOuterRelease : ArrayElementState → AnalysisStatus
  | .noLiveElements => .safe
  | .hasLiveElements => .unsafe_
  | .unknownRanges => .unknown

/-- Verdict of a caller invoking a helper under vocabulary v1.
    If no summary is published (`none`), the call is uncontracted and fails
    closed as `.unknown`. -/
def verdictOfHelperCall (helper : HelperBodyKind) : AnalysisStatus :=
  match publishedSummary helper with
  | some _ => .safe
  | none => .unknown

/-- Whole-function verdict for a `SubjectScenario`. -/
def evaluateScenario : SubjectScenario → AnalysisStatus
  | .flatSingleDirectLifecycle => .safe
  | .flatSingleViaReleaseWrapper => verdictOfHelperCall .flatSingleReleaseWrapper
  | .callerInvokesHelper h => verdictOfHelperCall h
  | .formalArrayDirectDestroyLoop => .unknown
  | .outerArrayFreedWithElements elems => verdictOfFlatOuterRelease elems

/-- Enclosing function verdict when composing a prefix verdict with a
    `SubjectScenario` via the four-valued lattice join (`§L21.2`). -/
def composedVerdict (prefixStatus : AnalysisStatus) (s : SubjectScenario) : AnalysisStatus :=
  joinStatus prefixStatus (evaluateScenario s)

/-! ## 4. Fail-closed negative control theorems -/

theorem collection_helper_call_is_unknown (h : HelperBodyKind)
    (hc : isCollectionHelper h = true) :
    evaluateScenario (.callerInvokesHelper h) = .unknown := by
  simp [evaluateScenario, verdictOfHelperCall, collection_helper_publishes_no_summary h hc]

theorem collection_helper_call_never_safe (prefixStatus : AnalysisStatus)
    (h : HelperBodyKind) (hc : isCollectionHelper h = true) :
    composedVerdict prefixStatus (.callerInvokesHelper h) ≠ .safe := by
  simp only [composedVerdict, collection_helper_call_is_unknown h hc]
  exact joinStatus_unknown_never_safe prefixStatus

theorem formal_array_direct_destroy_loop_is_unknown :
    evaluateScenario .formalArrayDirectDestroyLoop = .unknown := rfl

theorem formal_array_direct_destroy_loop_never_safe (prefixStatus : AnalysisStatus) :
    composedVerdict prefixStatus .formalArrayDirectDestroyLoop ≠ .safe :=
  joinStatus_unknown_never_safe prefixStatus

theorem outer_array_freed_with_live_elements_is_unsafe :
    evaluateScenario (.outerArrayFreedWithElements .hasLiveElements) = .unsafe_ := rfl

theorem outer_array_freed_with_live_elements_never_safe (prefixStatus : AnalysisStatus) :
    composedVerdict prefixStatus (.outerArrayFreedWithElements .hasLiveElements) ≠ .safe :=
  joinStatus_unsafe_never_safe prefixStatus

theorem outer_array_freed_with_unknown_ranges_is_unknown :
    evaluateScenario (.outerArrayFreedWithElements .unknownRanges) = .unknown := rfl

theorem outer_array_freed_with_unknown_ranges_never_safe (prefixStatus : AnalysisStatus) :
    composedVerdict prefixStatus (.outerArrayFreedWithElements .unknownRanges) ≠ .safe :=
  joinStatus_unknown_never_safe prefixStatus

/-! ## 5. Positive control theorems -/

theorem flat_single_direct_lifecycle_certifies_safe :
    evaluateScenario .flatSingleDirectLifecycle = .safe := rfl

theorem flat_single_via_release_wrapper_certifies_safe :
    evaluateScenario .flatSingleViaReleaseWrapper = .safe := rfl

theorem clean_prefix_flat_single_direct_certifies_safe :
    composedVerdict .safe .flatSingleDirectLifecycle = .safe := rfl

theorem clean_prefix_flat_single_wrapper_certifies_safe :
    composedVerdict .safe .flatSingleViaReleaseWrapper = .safe := rfl

/-! ## 6. Concrete conformance witness -/

/-- End-to-end witness matching `crates/qcore-c-gateway/tests/collection_contract_vocabulary.rs`:
    1. Direct destroy loop over formal `void **items` freeing `items[i]` then `items` -> `Unknown`.
    2. Caller invoking same-TU destroyer (`items[i]` + `items`) -> `Unknown`.
    3. Caller invoking same-TU element-only destroyer (`items[i]` only) -> `Unknown`.
    4. Caller invoking external uncontracted destroyer -> `Unknown`.
    5. Caller invoking same-TU builder returning filled collection -> `Unknown`.
    6. Caller freeing outer `void **items` with live owned elements -> `Unsafe`.
    7. Flat single owned pointer acquired via `q_alloc` and released via `q_free` -> `Safe`.
    8. Flat single owned pointer released via flat wrapper -> `Safe`. -/
theorem concrete_collection_contract_vocabulary_witness :
    evaluateScenario .formalArrayDirectDestroyLoop = .unknown ∧
    evaluateScenario (.callerInvokesHelper .formalElementAndArrayDestroyer) = .unknown ∧
    evaluateScenario (.callerInvokesHelper .formalElementOnlyDestroyer) = .unknown ∧
    evaluateScenario (.callerInvokesHelper .externalUncontractedDestroyer) = .unknown ∧
    evaluateScenario (.callerInvokesHelper .filledCollectionBuilder) = .unknown ∧
    evaluateScenario (.outerArrayFreedWithElements .hasLiveElements) = .unsafe_ ∧
    evaluateScenario .flatSingleDirectLifecycle = .safe ∧
    evaluateScenario .flatSingleViaReleaseWrapper = .safe := by
  exact ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

end QCore.CollectionContractVocabulary
