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
# Intrusive list head initialization (Card U10, `INTRUSIVE-LIST-HEAD-INIT`)

Formalizes `mk_list_init(&obj->head)` — self-initialising an embedded
`struct mk_list` head (`head->prev = head; head->next = head;`) with zero
custody transfer — over the abstract target domain:

```
ListHeadTarget :=
  | embeddedMember (objState : ObjState) (headState : HeadState)
  | localHead
  | arbitraryPtr
```

Matching `crates/qcore-c-gateway/src/intrusive_list_init.rs` (`ObjState`,
`HeadState`, `ListHeadTarget`, `InitDecision`, `Verdict`,
`decide_list_head_init`, `decision_verdict`); the vectors Rust reads are
single-source in `intrusive_list_head_init.vectors.json`, generated as
`QCore.Vectors.IntrusiveListHeadInitVectors`.

## Semantics

* **Admitted (`InitDecision.admitSelfInit`, `Verdict.safe`):**
  - `localHead` (`mk_list_init(&local_head)`),
  - `embeddedMember .live .uninit` (first-time init on a live parent object),
  - `embeddedMember .live .empty` (idempotent re-init of an already-empty head).
  Each admitted initialization establishes `headState = .empty` with **zero
  custody transfer** (the heap custody ledger is identically unchanged).
* **Safety violation (`Verdict.unsafe_`):**
  - `embeddedMember .live .nonEmpty` -> `InitDecision.refuseUnsafeOrphanLeak`
    (re-initializing a non-empty intrusive list head orphans linked elements),
  - `embeddedMember .released _` -> `InitDecision.refuseUnsafeUseAfterRelease`
    (initializing an embedded field of an already-released object is
    use-after-release).
* **Fail-closed refusal (`InitDecision.refuseUnknown`, `Verdict.unknown`):**
  - `embeddedMember .unknown _`,
  - `embeddedMember .live .unknown`,
  - `arbitraryPtr`.
  Never downgraded to `Verdict.safe` under any continuation, and never drops
  or mutates any heap obligation.
-/

namespace QCore.IntrusiveListHeadInit

/-- Lifecycle state of the containing object `obj` in `&obj->head`. -/
inductive ObjState where
  | live
  | released
  | unknown
  deriving DecidableEq, Repr

/-- Abstract occupancy state of the embedded `struct mk_list` head prior to
`mk_list_init(&obj->head)`. -/
inductive HeadState where
  | uninit
  | empty
  | nonEmpty
  | unknown
  deriving DecidableEq, Repr

/-- Abstract target passed to `mk_list_init(...)`. -/
inductive ListHeadTarget where
  | embeddedMember (objState : ObjState) (headState : HeadState)
  | localHead
  | arbitraryPtr
  deriving DecidableEq, Repr

/-- Gateway decision for a `mk_list_init` call site. -/
inductive InitDecision where
  | admitSelfInit
  | refuseUnsafeOrphanLeak
  | refuseUnsafeUseAfterRelease
  | refuseUnknown
  deriving DecidableEq, Repr

/-- Join-ordered verdict (`safe < unknown < unsafe_`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Fail-closed decision table matching `intrusive_list_init::decide_list_head_init`. -/
def decideListHeadInit : ListHeadTarget → InitDecision
  | .localHead => .admitSelfInit
  | .embeddedMember .live .uninit => .admitSelfInit
  | .embeddedMember .live .empty => .admitSelfInit
  | .embeddedMember .live .nonEmpty => .refuseUnsafeOrphanLeak
  | .embeddedMember .live .unknown => .refuseUnknown
  | .embeddedMember .released _ => .refuseUnsafeUseAfterRelease
  | .embeddedMember .unknown _ => .refuseUnknown
  | .arbitraryPtr => .refuseUnknown

/-- Verdict corresponding to a single `InitDecision`. -/
def decisionVerdict : InitDecision → Verdict
  | .admitSelfInit => .safe
  | .refuseUnsafeOrphanLeak => .unsafe_
  | .refuseUnsafeUseAfterRelease => .unsafe_
  | .refuseUnknown => .unknown

/-- Lifecycle status of a tracked heap allocation site in the custody ledger. -/
inductive SiteStatus where
  | live
  | released
  deriving DecidableEq, Repr

/-- Heap custody ledger mapping tracked site IDs to their lifecycle status. -/
abbrev Ledger := Nat → Option SiteStatus

/-- Abstract checker state tracking the heap custody ledger, head occupancy,
fail-closed refusal flag, and safety violation flag. -/
structure State where
  ledger : Ledger
  headState : HeadState
  refused : Bool
  violated : Bool

/-- Small-step transition for `mk_list_init` on `target`.
Never modifies the heap custody ledger (zero custody transfer). -/
def applyListHeadInit (s : State) (target : ListHeadTarget) : State :=
  match decideListHeadInit target with
  | .admitSelfInit => { s with headState := .empty }
  | .refuseUnsafeOrphanLeak => { s with violated := true }
  | .refuseUnsafeUseAfterRelease => { s with violated := true }
  | .refuseUnknown => { s with refused := true }

/-- Multi-step execution over a finite sequence of `mk_list_init` calls. -/
def run (s : State) (targets : List ListHeadTarget) : State :=
  targets.foldl applyListHeadInit s

/-- State verdict following join order `safe < unknown < unsafe_`. -/
def stateVerdict (s : State) : Verdict :=
  if s.violated then .unsafe_
  else if s.refused then .unknown
  else .safe

/-! ## Decision-table theorems -/

theorem local_head_admits_safe :
    decideListHeadInit .localHead = .admitSelfInit ∧
      decisionVerdict (decideListHeadInit .localHead) = .safe :=
  ⟨rfl, rfl⟩

theorem live_uninit_admits_safe :
    decideListHeadInit (.embeddedMember .live .uninit) = .admitSelfInit ∧
      decisionVerdict (decideListHeadInit (.embeddedMember .live .uninit)) = .safe :=
  ⟨rfl, rfl⟩

theorem live_empty_admits_safe :
    decideListHeadInit (.embeddedMember .live .empty) = .admitSelfInit ∧
      decisionVerdict (decideListHeadInit (.embeddedMember .live .empty)) = .safe :=
  ⟨rfl, rfl⟩

theorem live_nonempty_refuses_unsafe_orphan_leak :
    decideListHeadInit (.embeddedMember .live .nonEmpty) = .refuseUnsafeOrphanLeak ∧
      decisionVerdict (decideListHeadInit (.embeddedMember .live .nonEmpty)) = .unsafe_ :=
  ⟨rfl, rfl⟩

theorem released_obj_refuses_unsafe_use_after_release (hs : HeadState) :
    decideListHeadInit (.embeddedMember .released hs) = .refuseUnsafeUseAfterRelease ∧
      decisionVerdict (decideListHeadInit (.embeddedMember .released hs)) = .unsafe_ := by
  cases hs <;> exact ⟨rfl, rfl⟩

theorem unknown_obj_refuses_fail_closed (hs : HeadState) :
    decideListHeadInit (.embeddedMember .unknown hs) = .refuseUnknown ∧
      decisionVerdict (decideListHeadInit (.embeddedMember .unknown hs)) = .unknown := by
  cases hs <;> exact ⟨rfl, rfl⟩

theorem live_unknown_head_refuses_fail_closed :
    decideListHeadInit (.embeddedMember .live .unknown) = .refuseUnknown ∧
      decisionVerdict (decideListHeadInit (.embeddedMember .live .unknown)) = .unknown :=
  ⟨rfl, rfl⟩

theorem arbitrary_ptr_refuses_fail_closed :
    decideListHeadInit .arbitraryPtr = .refuseUnknown ∧
      decisionVerdict (decideListHeadInit .arbitraryPtr) = .unknown :=
  ⟨rfl, rfl⟩

/-- Every unknown or arbitrary target refuses fail-closed as `unknown` and is
never `safe`. -/
theorem fail_closed_targets_never_safe (t : ListHeadTarget)
    (h : (∃ hs, t = .embeddedMember .unknown hs) ∨
      t = .embeddedMember .live .unknown ∨
      t = .arbitraryPtr) :
    decisionVerdict (decideListHeadInit t) = .unknown ∧
      decisionVerdict (decideListHeadInit t) ≠ .safe := by
  rcases h with ⟨hs, rfl⟩ | rfl | rfl
  · cases hs <;> exact ⟨rfl, by decide⟩
  · exact ⟨rfl, by decide⟩
  · exact ⟨rfl, by decide⟩

/-- Exact characterization of admitted targets: only `localHead`,
`embeddedMember .live .uninit`, and `embeddedMember .live .empty` are
admitted. -/
theorem admit_iff_safe_target (t : ListHeadTarget) :
    decideListHeadInit t = .admitSelfInit ↔
      (t = .localHead ∨
        t = .embeddedMember .live .uninit ∨
        t = .embeddedMember .live .empty) := by
  cases t with
  | localHead => simp [decideListHeadInit]
  | arbitraryPtr => simp [decideListHeadInit]
  | embeddedMember os hs =>
      cases os <;> cases hs <;> simp [decideListHeadInit]

/-! ## Zero custody transfer (heap ledger invariance) and postcondition -/

/-- `mk_list_init` performs zero custody transfer: the heap ledger is
identically preserved for every target, whether admitted or refused. -/
theorem apply_preserves_ledger (s : State) (t : ListHeadTarget) :
    (applyListHeadInit s t).ledger = s.ledger := by
  unfold applyListHeadInit
  cases decideListHeadInit t <;> rfl

/-- Any finite sequence of `mk_list_init` calls preserves the heap ledger
identically. -/
theorem run_preserves_ledger (s : State) (ts : List ListHeadTarget) :
    (run s ts).ledger = s.ledger := by
  induction ts generalizing s with
  | nil => rfl
  | cons t rest ih =>
      exact (ih (applyListHeadInit s t)).trans (apply_preserves_ledger s t)

/-- Every admitted self-initialization leaves the head in the `.empty` state. -/
theorem admitted_init_establishes_empty_head (s : State) (t : ListHeadTarget)
    (h : decideListHeadInit t = .admitSelfInit) :
    (applyListHeadInit s t).headState = .empty := by
  simp [applyListHeadInit, h]

/-- From a clean state, an admitted `mk_list_init` yields `Verdict.safe` with
zero custody transfer. -/
theorem admitted_init_from_clean_state_is_safe (s : State) (t : ListHeadTarget)
    (hclean : s.refused = false ∧ s.violated = false)
    (hadmit : decideListHeadInit t = .admitSelfInit) :
    stateVerdict (applyListHeadInit s t) = .safe ∧
      (applyListHeadInit s t).ledger = s.ledger := by
  rcases hclean with ⟨href, hviol⟩
  simp [applyListHeadInit, hadmit, stateVerdict, href, hviol]

/-- Initializing an uninitialized live embedded head and then re-initializing
it while empty remains `safe`, ends `.empty`, and preserves the heap ledger. -/
theorem idempotent_reinit_of_empty_head (s : State)
    (hclean : s.refused = false ∧ s.violated = false) :
    stateVerdict (run s [.embeddedMember .live .uninit, .embeddedMember .live .empty]) = .safe ∧
      (run s [.embeddedMember .live .uninit, .embeddedMember .live .empty]).headState = .empty ∧
      (run s [.embeddedMember .live .uninit, .embeddedMember .live .empty]).ledger = s.ledger := by
  rcases hclean with ⟨href, hviol⟩
  simp [run, applyListHeadInit, decideListHeadInit, stateVerdict, href, hviol]

/-! ## Monotonicity of fail-closed refusal and safety violation -/

theorem apply_preserves_refused (s : State) (t : ListHeadTarget) (h : s.refused = true) :
    (applyListHeadInit s t).refused = true := by
  unfold applyListHeadInit
  cases decideListHeadInit t <;> simp [h]

theorem run_preserves_refused (s : State) (ts : List ListHeadTarget) (h : s.refused = true) :
    (run s ts).refused = true := by
  induction ts generalizing s with
  | nil => exact h
  | cons t rest ih => exact ih (applyListHeadInit s t) (apply_preserves_refused s t h)

theorem apply_preserves_violated (s : State) (t : ListHeadTarget) (h : s.violated = true) :
    (applyListHeadInit s t).violated = true := by
  unfold applyListHeadInit
  cases decideListHeadInit t <;> simp [h]

theorem run_preserves_violated (s : State) (ts : List ListHeadTarget) (h : s.violated = true) :
    (run s ts).violated = true := by
  induction ts generalizing s with
  | nil => exact h
  | cons t rest ih => exact ih (applyListHeadInit s t) (apply_preserves_violated s t h)

theorem refused_never_safe (s : State) (h : s.refused = true) :
    stateVerdict s ≠ .safe := by
  unfold stateVerdict
  cases s.violated <;> simp [h]

theorem violated_is_unsafe (s : State) (h : s.violated = true) :
    stateVerdict s = .unsafe_ := by
  simp [stateVerdict, h]

/-- Once a fail-closed refusal occurs, no continuation can downgrade the verdict
to `safe`. -/
theorem unknown_target_never_safe_under_continuation (s : State) (t : ListHeadTarget)
    (ts : List ListHeadTarget) (h : decideListHeadInit t = .refuseUnknown) :
    stateVerdict (run (applyListHeadInit s t) ts) ≠ .safe := by
  have href : (applyListHeadInit s t).refused = true := by
    simp [applyListHeadInit, h]
  exact refused_never_safe _ (run_preserves_refused _ ts href)

/-- Once an orphan-leak or use-after-release violation occurs, every
continuation remains `unsafe_`. -/
theorem unsafe_target_stays_unsafe_under_continuation (s : State) (t : ListHeadTarget)
    (ts : List ListHeadTarget)
    (h : decideListHeadInit t = .refuseUnsafeOrphanLeak ∨
      decideListHeadInit t = .refuseUnsafeUseAfterRelease) :
    stateVerdict (run (applyListHeadInit s t) ts) = .unsafe_ := by
  have hviol : (applyListHeadInit s t).violated = true := by
    rcases h with h | h <;> simp [applyListHeadInit, h]
  exact violated_is_unsafe _ (run_preserves_violated _ ts hviol)

/-! ## Exhaustive decision vectors (pinned with `crates/qcore-c-gateway/src/intrusive_list_init.rs`) -/

/-- Complete enumeration of all 14 inhabitants of `ListHeadTarget`. -/
def allTargets : List ListHeadTarget :=
  [ .localHead
  , .arbitraryPtr
  , .embeddedMember .live .uninit
  , .embeddedMember .live .empty
  , .embeddedMember .live .nonEmpty
  , .embeddedMember .live .unknown
  , .embeddedMember .released .uninit
  , .embeddedMember .released .empty
  , .embeddedMember .released .nonEmpty
  , .embeddedMember .released .unknown
  , .embeddedMember .unknown .uninit
  , .embeddedMember .unknown .empty
  , .embeddedMember .unknown .nonEmpty
  , .embeddedMember .unknown .unknown
  ]

theorem all_targets_complete (t : ListHeadTarget) : t ∈ allTargets := by
  cases t with
  | localHead => decide
  | arbitraryPtr => decide
  | embeddedMember os hs =>
      cases os <;> cases hs <;> decide

/-- Exhaustive 14-entry decision table over `allTargets`. -/
def decisionVectors : List (ListHeadTarget × InitDecision × Verdict) :=
  [ (.localHead, .admitSelfInit, .safe)
  , (.arbitraryPtr, .refuseUnknown, .unknown)
  , (.embeddedMember .live .uninit, .admitSelfInit, .safe)
  , (.embeddedMember .live .empty, .admitSelfInit, .safe)
  , (.embeddedMember .live .nonEmpty, .refuseUnsafeOrphanLeak, .unsafe_)
  , (.embeddedMember .live .unknown, .refuseUnknown, .unknown)
  , (.embeddedMember .released .uninit, .refuseUnsafeUseAfterRelease, .unsafe_)
  , (.embeddedMember .released .empty, .refuseUnsafeUseAfterRelease, .unsafe_)
  , (.embeddedMember .released .nonEmpty, .refuseUnsafeUseAfterRelease, .unsafe_)
  , (.embeddedMember .released .unknown, .refuseUnsafeUseAfterRelease, .unsafe_)
  , (.embeddedMember .unknown .uninit, .refuseUnknown, .unknown)
  , (.embeddedMember .unknown .empty, .refuseUnknown, .unknown)
  , (.embeddedMember .unknown .nonEmpty, .refuseUnknown, .unknown)
  , (.embeddedMember .unknown .unknown, .refuseUnknown, .unknown)
  ]

theorem decision_vectors_cover_all_targets :
    decisionVectors.map Prod.fst = allTargets := by
  decide

theorem decision_vectors_hold :
    decisionVectors.all (fun (target, expectedDecision, expectedVerdict) =>
      decideListHeadInit target == expectedDecision &&
        decisionVerdict (decideListHeadInit target) == expectedVerdict) = true := by
  decide

end QCore.IntrusiveListHeadInit
