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
# Untyped field dispatch site fallback in the thread-entry census (card `W47-LOOP-OWNER-UNTYPED-SITES`)

Formalizes the fail-closed soundness invariants for card
`W47-LOOP-OWNER-UNTYPED-SITES` (gateway rule `10p`, thread-entry census and
typed dispatch census):

1. **Four-value verdict lattice (`§L21.2`).** `Safe < Pending < Unknown < Unsafe`
   with monotone `joinStatus`; `Unknown` never collapses to `Safe`.

2. **Untyped and empty-set fallback (`typed_dispatch_census.rs`,
   `thread_entry_census.rs`).**
   * When Clang's typed reading does not observe a field dispatch site (e.g. a
     file outside the production build, an unreachable header line, or a unit
     whose Clang parse fails on missing generated headers), or when a
     deserialized `TypedFacts` entry holds an empty record set,
     `resolveDispatchTyping` falls back to `DispatchTyping.untyped`.
   * An untyped dispatch (`DispatchTyping.untyped`) keeps the field-keyed
     reading (`vtableReaches = true` for every registrant of the field),
     so it is always a sound over-approximation of any typed reading and never
     narrows away a real cross-thread caller.
   * An untyped registration (`resolveStoreKeys none = [StoreKey.any]`, or an
     empty/unmatched store fact) is keyed by `StoreKey.any`, so every dispatch
     of that field — typed or untyped — reaches it (e.g. an unbuilt plugin's
     `.cb_collect` registration is still reached by a typed `cb_collect`
     dispatch on another struct).
   * Only when **both** the dispatch site and the registration site carry
     non-empty matched `TypedRecord.record` facts with disjoint record IDs is
     the cross-struct edge excluded.
   * An unmatched dispatch (`TypedRecord.unmatched` present) resolves to
     `DispatchTyping.unmatched`, marking every registrant of the field
     unresolved so it can never discharge.
   * Absent or empty `field_values` facts for a field-read-as-value poison site
     fall back to escaping every registrant of the field (`fieldValueEscapes = true`).

3. **Loop-owner decision and gateway confinement (`loop_owner.rs`,
   `sync_run_facts.rs`).**
   * A cross-thread caller reaching a registrant via an untyped dispatch site
     or an untyped store key forces `SiteDecision.refused`, which keeps the
     gateway verdict `AnalysisStatus.unknown` (never `Safe`).
   * An unmatched dispatch forces `SiteDecision.unresolved`, which also keeps
     the gateway verdict `AnalysisStatus.unknown` (never `Safe`).
   * Only when every cross-thread dispatch is typed with a disjoint record from
     the registrant's typed store keys (and no unmatched dispatch or unresolved
     reason applies) can the remaining same-owner context discharge to
     `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/typed_dispatch_census.rs`
  (`TypedRecord`, `TypedFacts`, `read_unit`, `read_units`)
* `crates/qcore-c-gateway/src/thread_entry_census.rs`
  (`dispatch_typing`, `store_keys`, `read_program_typed`, `instance_reach`)
* `crates/qcore-c-gateway/tests/w47_loop_owner_untyped_sites.rs`
-/

namespace QCore.W47LoopOwnerUntypedSites

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / four-value verdict lattice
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

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unknown_left_never_safe (b : AnalysisStatus) :
    joinStatus .unknown b ≠ .safe := by
  cases b <;> decide

/-! ## 2. Typed facts, untyped fallback, and dispatch reachability -/

/-- Mirror of `typed_dispatch_census::TypedRecord`. Records are indexed by
    `Nat` (avoiding `String.lt` definitional-equality dependencies). -/
inductive TypedRecord where
  | record (r : Nat)
  | unmatched
  deriving DecidableEq, Repr

/-- Mirror of `thread_entry_census::Typing`. -/
inductive DispatchTyping where
  /-- No typed fact (or empty record set): field-keyed over-approximation. -/
  | untyped
  /-- Matched record types at this dispatch site. -/
  | records (rs : List Nat)
  /-- Cast, union, or anonymous record: marks every registrant unresolved. -/
  | unmatched
  deriving DecidableEq, Repr

/-- Mirror of `thread_entry_census::Keyed`. -/
inductive StoreKey where
  /-- Untyped or unmatched store: reached by every dispatch of the field. -/
  | any
  /-- Typed store into a specific record type. -/
  | record (r : Nat)
  deriving DecidableEq, Repr

def isUnmatched : TypedRecord → Bool
  | .unmatched => true
  | .record _ => false

def isRecord : TypedRecord → Bool
  | .record _ => true
  | .unmatched => false

def recordOf : TypedRecord → Option Nat
  | .record r => some r
  | .unmatched => none

/-- Mirror of `thread_entry_census::dispatch_typing`: absent or empty typed
    facts fall back fail-closed to `DispatchTyping.untyped`; any unmatched
    record resolves to `DispatchTyping.unmatched`. -/
def resolveDispatchTyping (facts : Option (List TypedRecord)) : DispatchTyping :=
  match facts with
  | none => .untyped
  | some [] => .untyped
  | some rs =>
      if rs.any isUnmatched then
        .unmatched
      else
        .records (rs.filterMap recordOf)

/-- Mirror of `thread_entry_census::store_keys`: absent, empty, or unmatched
    store facts include `StoreKey.any` so every dispatch of the field reaches
    the registrant. -/
def resolveStoreKeys (facts : Option (List TypedRecord)) : List StoreKey :=
  match facts with
  | none => [.any]
  | some rs =>
      let keys := (rs.filterMap recordOf).map StoreKey.record
      let hasUnmatched := rs.any isUnmatched
      if keys.isEmpty || hasUnmatched then
        StoreKey.any :: keys
      else
        keys

/-- Mirror of `field_values` record resolution in `thread_entry_census::instance_reach`:
    absent, empty, or unmatched facts return `none` (untyped fallback). -/
def resolveFieldValueRecords (facts : Option (List TypedRecord)) : Option (List Nat) :=
  match facts with
  | none => none
  | some [] => none
  | some rs =>
      if rs.all isRecord then
        some (rs.filterMap recordOf)
      else
        none

/-- Mirror of `reached` in `thread_entry_census.rs`. For `.unmatched`,
    the census emits no edge and marks every registrant unresolved via
    `dispatchMarksUnresolved`. -/
def vtableReaches (typing : DispatchTyping) (storeKeys : List StoreKey) : Bool :=
  match typing with
  | .untyped => true
  | .unmatched => false
  | .records rs =>
      storeKeys.any (fun k =>
        match k with
        | .any => true
        | .record r => rs.contains r)

/-- Whether a dispatch site marks every registrant of its field unresolved. -/
def dispatchMarksUnresolved : DispatchTyping → Bool
  | .unmatched => true
  | .untyped | .records _ => false

/-- Mirror of `escapes` for `poison_sites` in `thread_entry_census::instance_reach`. -/
def fieldValueEscapes (records : Option (List Nat)) (storeKeys : List StoreKey) : Bool :=
  match records with
  | none => true
  | some rs =>
      storeKeys.any (fun k =>
        match k with
        | .any => true
        | .record r => rs.contains r)

theorem resolveDispatchTyping_none_untyped :
    resolveDispatchTyping none = .untyped := rfl

theorem resolveDispatchTyping_empty_untyped :
    resolveDispatchTyping (some []) = .untyped := rfl

theorem resolveDispatchTyping_unmatched_wins (r : TypedRecord) (rs : List TypedRecord)
    (hunm : TypedRecord.unmatched ∈ r :: rs) :
    resolveDispatchTyping (some (r :: rs)) = .unmatched := by
  have hany : (r :: rs).any isUnmatched = true := by
    rw [List.any_eq_true]
    exact ⟨TypedRecord.unmatched, hunm, rfl⟩
  simp [resolveDispatchTyping, hany]

theorem resolveStoreKeys_none_has_any :
    StoreKey.any ∈ resolveStoreKeys none := by
  simp [resolveStoreKeys]

theorem resolveStoreKeys_empty_has_any :
    StoreKey.any ∈ resolveStoreKeys (some []) := by
  simp [resolveStoreKeys]

theorem resolveStoreKeys_unmatched_has_any (rs : List TypedRecord)
    (hunm : TypedRecord.unmatched ∈ rs) :
    StoreKey.any ∈ resolveStoreKeys (some rs) := by
  have hany : rs.any isUnmatched = true := by
    rw [List.any_eq_true]
    exact ⟨TypedRecord.unmatched, hunm, rfl⟩
  simp [resolveStoreKeys, hany]

theorem vtableReaches_untyped_reaches_all (storeKeys : List StoreKey) :
    vtableReaches .untyped storeKeys = true := rfl

theorem vtableReaches_untyped_store_reached_by_any_typed_dispatch
    (rs : List Nat) (storeKeys : List StoreKey)
    (hany : StoreKey.any ∈ storeKeys) :
    vtableReaches (.records rs) storeKeys = true := by
  simp only [vtableReaches, List.any_eq_true]
  exact ⟨StoreKey.any, hany, rfl⟩

theorem vtableReaches_typed_same_record_reaches
    (rs : List Nat) (r : Nat) (storeKeys : List StoreKey)
    (hr : r ∈ rs) (hmem : StoreKey.record r ∈ storeKeys) :
    vtableReaches (.records rs) storeKeys = true := by
  simp only [vtableReaches, List.any_eq_true]
  refine ⟨StoreKey.record r, hmem, ?_⟩
  simp [hr]

theorem vtableReaches_typed_disjoint_record_excluded
    (rs : List Nat) (r : Nat) (hnot : r ∉ rs) :
    vtableReaches (.records rs) [StoreKey.record r] = false := by
  simp [vtableReaches, hnot]

/-- Sound over-approximation: untyped dispatch reaches at least every
    registrant reached by any typed dispatch. -/
theorem vtableReaches_typed_sub_untyped
    (rs : List Nat) (storeKeys : List StoreKey)
    (_h : vtableReaches (.records rs) storeKeys = true) :
    vtableReaches .untyped storeKeys = true := rfl

theorem resolveFieldValueRecords_none :
    resolveFieldValueRecords none = none := rfl

theorem resolveFieldValueRecords_empty :
    resolveFieldValueRecords (some []) = none := rfl

theorem fieldValueEscapes_none_all (storeKeys : List StoreKey) :
    fieldValueEscapes none storeKeys = true := rfl

theorem fieldValueEscapes_empty_all (storeKeys : List StoreKey) :
    fieldValueEscapes (resolveFieldValueRecords (some [])) storeKeys = true := rfl

/-! ## 3. Loop-owner site decision under typed vs untyped dispatch -/

/-- Mirror of `sync_run_facts::SiteDecision`. -/
inductive SiteDecision where
  | discharged
  | refused
  | unresolved
  deriving DecidableEq, Repr

/-- Evaluate a registrant site that has a valid same-owner caller, given a
    cross-thread field dispatch with `dispatchFacts` and the registrant's
    `storeFacts`.
    * If the dispatch is unmatched, every registrant is `unresolved`.
    * Otherwise, if the cross-thread dispatch reaches the registrant, the site
      is `refused` (cross-thread caller cannot be narrowed away).
    * Only when the dispatch is matched and does NOT reach the registrant does
      the same-owner caller allow `discharged`. -/
def evalRegistrantWithCrossThreadDispatch
    (dispatchFacts : Option (List TypedRecord))
    (storeFacts : Option (List TypedRecord)) : SiteDecision :=
  let typing := resolveDispatchTyping dispatchFacts
  if dispatchMarksUnresolved typing then
    .unresolved
  else if vtableReaches typing (resolveStoreKeys storeFacts) then
    .refused
  else
    .discharged

/-- An untyped dispatch site (e.g. uncompiled file, unreachable header, or
    failed Clang unit) NEVER drops a cross-thread caller. -/
theorem untyped_dispatch_preserves_cross_thread_refusal
    (storeFacts : Option (List TypedRecord)) :
    evalRegistrantWithCrossThreadDispatch none storeFacts = .refused := rfl

/-- An empty record list at a dispatch site falls back to untyped and NEVER
    drops a cross-thread caller. -/
theorem empty_dispatch_preserves_cross_thread_refusal
    (storeFacts : Option (List TypedRecord)) :
    evalRegistrantWithCrossThreadDispatch (some []) storeFacts = .refused := rfl

/-- An untyped registration (e.g. `in_unix_socket`'s `.cb_collect` in an
    unbuilt file) is still reached by any typed cross-thread dispatch of the
    same field and is NEVER discharged. -/
theorem untyped_store_preserves_cross_thread_refusal
    (dispatchFacts : Option (List TypedRecord)) :
    evalRegistrantWithCrossThreadDispatch dispatchFacts none ≠ .discharged := by
  unfold evalRegistrantWithCrossThreadDispatch
  cases dispatchFacts with
  | none => decide
  | some rs =>
      cases rs with
      | nil => decide
      | cons r rest =>
          simp only [resolveDispatchTyping, resolveStoreKeys]
          by_cases hu : (r :: rest).any isUnmatched = true
          · simp [hu, dispatchMarksUnresolved]
          · simp [hu, dispatchMarksUnresolved, vtableReaches]

/-- An unmatched dispatch site marks every registrant unresolved and NEVER
    discharges. -/
theorem unmatched_dispatch_never_discharged
    (r : TypedRecord) (rest : List TypedRecord)
    (hunm : TypedRecord.unmatched ∈ r :: rest)
    (storeFacts : Option (List TypedRecord)) :
    evalRegistrantWithCrossThreadDispatch (some (r :: rest)) storeFacts = .unresolved := by
  have htyp := resolveDispatchTyping_unmatched_wins r rest hunm
  simp [evalRegistrantWithCrossThreadDispatch, htyp, dispatchMarksUnresolved]

/-- Only when both the dispatch and the registration carry matched disjoint
    record types can the cross-thread dispatch be excluded so the same-owner
    context discharges. -/
theorem typed_disjoint_dispatch_discharges_same_owner
    (dispatchRec storeRec : Nat) (hne : storeRec ≠ dispatchRec) :
    evalRegistrantWithCrossThreadDispatch
      (some [.record dispatchRec])
      (some [.record storeRec]) = .discharged := by
  simp [evalRegistrantWithCrossThreadDispatch, resolveDispatchTyping,
    resolveStoreKeys, isUnmatched, recordOf, dispatchMarksUnresolved,
    vtableReaches, hne]

/-! ## 4. Gateway call-site confinement (`RunSyncFacts` → `AnalysisStatus`) -/

/-- Mirror of gateway `RunSyncFacts` confinement at a `resource_loop_owner`
    call site: only `some .discharged` allows `AnalysisStatus.safe`. -/
def siteStatus : Option SiteDecision → AnalysisStatus
  | some .discharged => .safe
  | some .refused => .unknown
  | some .unresolved => .unknown
  | none => .unknown

theorem absent_facts_never_safe :
    siteStatus none = .unknown := rfl

theorem refused_never_safe :
    siteStatus (some .refused) = .unknown := rfl

theorem unresolved_never_safe :
    siteStatus (some .unresolved) = .unknown := rfl

theorem discharged_safe :
    siteStatus (some .discharged) = .safe := rfl

theorem untyped_dispatch_gateway_never_safe
    (storeFacts : Option (List TypedRecord)) :
    siteStatus (some (evalRegistrantWithCrossThreadDispatch none storeFacts)) = .unknown := rfl

theorem untyped_store_gateway_never_safe
    (dispatchFacts : Option (List TypedRecord)) :
    siteStatus (some (evalRegistrantWithCrossThreadDispatch dispatchFacts none)) ≠ .safe := by
  have h := untyped_store_preserves_cross_thread_refusal dispatchFacts
  cases hdec : evalRegistrantWithCrossThreadDispatch dispatchFacts none with
  | discharged => exact absurd hdec h
  | refused => decide
  | unresolved => decide

/-! ## 5. Concrete conformance witness -/

/-- Concrete witness covering all five W47-LOOP-OWNER-UNTYPED-SITES scenarios:
    1. Untyped dispatch (`none`) reaches a typed registrant (`record 1`) → `refused` (`unknown`).
    2. Empty dispatch record set (`some []`) falls back to untyped → `refused` (`unknown`).
    3. Typed cross-struct dispatch (`record 2`) reaches an untyped registrant (`none`) → `refused` (`unknown`).
    4. Unmatched dispatch (`unmatched`) marks registrant `unresolved` (`unknown`).
    5. Typed disjoint dispatch (`record 2`) excludes typed registrant (`record 1`) → `discharged` (`safe`). -/
theorem concrete_w47_loop_owner_untyped_sites_witness :
    evalRegistrantWithCrossThreadDispatch none (some [.record 1]) = .refused ∧
    evalRegistrantWithCrossThreadDispatch (some []) (some [.record 1]) = .refused ∧
    evalRegistrantWithCrossThreadDispatch (some [.record 2]) none = .refused ∧
    evalRegistrantWithCrossThreadDispatch (some [.unmatched]) (some [.record 1]) = .unresolved ∧
    evalRegistrantWithCrossThreadDispatch (some [.record 2]) (some [.record 1]) = .discharged ∧
    siteStatus (some (evalRegistrantWithCrossThreadDispatch none (some [.record 1]))) = .unknown ∧
    siteStatus (some (evalRegistrantWithCrossThreadDispatch (some [.record 2]) none)) = .unknown ∧
    siteStatus (some (evalRegistrantWithCrossThreadDispatch (some [.record 2]) (some [.record 1]))) = .safe := by
  decide

end QCore.W47LoopOwnerUntypedSites
