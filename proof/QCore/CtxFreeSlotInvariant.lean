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
# Fail-closed free-slot invariant boundary (`CTX-C6-FREE-SLOT-INVARIANT`)

Formalizes the fail-closed conformance boundary for card
**CTX-C6-FREE-SLOT-INVARIANT** (the cross-field free-slot invariant
`fd == -1 -> ssl == NULL` and caller premise `P-FD-NONNEG`):

1. **Four-value verdict lattice (§L21.2)**:
   `safe < pending < unknown < unsafe_`, with monotone join `joinVerdict`.
   Once any non-`safe` condition arises, no subsequent step can certify `safe`.
2. **Free-slot invariant (`freeSlotInvariant`)**:
   A slot `(fd, ssl)` satisfies `fd = closedOrSentinel -> ssl = nullPtr`.
   * A zeroed fresh slot `(closedOrSentinel, nullPtr)` satisfies the invariant.
   * Properly unsetting a slot (releasing `ssl`, clearing `ssl = NULL`, and
     closing/resetting `fd = -1`) preserves the invariant.
   * Closing or resetting `fd = -1` while `ssl` still holds an owned allocation
     violates the invariant.
   * A caller violating `P-FD-NONNEG` by supplying `fd = -1` while storing an
     owned `ssl` violates the invariant (making an occupied slot look free).
3. **Fail-closed refusal of unproved cross-field guards**:
   * Closing `fd` (`if (fd >= 0) k_close(fd)`) never discharges an owned `ssl`:
     exiting without freeing `ssl` diagnoses a leak (`unsafe_`, never `safe`).
   * Overwriting `ssl` guarded only by `fd == -1` (`if (fd == -1) ssl = q_alloc(...)`)
     without checking `ssl == NULL` or freeing the previous `ssl` never silently
     discharges the previous `ssl` (stays `unsafe_` leak on a live slot, or
     `unknown` on an untracked formal `s->ssl`, never `safe`).
   * Closing `s->fd` or overwriting `s->ssl` on an untracked formal `struct slot *s`
     refuses fail-closed (`unknown`, never `safe`).
   * A C6 reuse discharge requires **both** the unit body census
     (`censusHolds = true`) **and** the caller premise (`pFdNonNeg = true`),
     and still refuses if the slot actually holds a live or unknown `ssl`.
     Omitting either premise refuses fail-closed (`unknown`, never `safe`).
4. **Positive controls**:
   * Explicit independent single-field guards (`if (fd >= 0) k_close(fd);` and
     `if (ssl) q_free(ssl);`) certify `Verdict.safe`.
   * Explicitly freeing `ssl` before overwriting it (`if (ssl) q_free(ssl);
     ssl = q_alloc(...);`) followed by explicit release certifies `Verdict.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/correlated_guard.rs`
* `crates/qcore-c-gateway/src/aggregate_store.rs`
* `crates/qcore-c-gateway/src/legacy_sub_object_store.rs`
* `crates/qcore-c-gateway/tests/ctx_free_slot_invariant.rs`
-/

namespace QCore.CtxFreeSlotInvariant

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

/-! ## 2. Slot field states and the free-slot invariant -/

/-- Abstract descriptor state for a slot's `fd` field. -/
inductive DescriptorState where
  /-- Sentinel / closed descriptor (`fd == -1`). -/
  | closedOrSentinel
  /-- Open non-negative descriptor acquired at `site` (`fd >= 0`). -/
  | openFd (site : Nat)
  /-- Untracked descriptor (e.g., member of a caller formal `s->fd`). -/
  | unknownFd
  deriving DecidableEq, Repr

/-- Abstract pointer state for a slot's `ssl` field. -/
inductive SslState where
  /-- Explicit null pointer (`ssl == NULL`). -/
  | nullPtr
  /-- Owned heap allocation at `site`. -/
  | ownedSsl (site : Nat)
  /-- Untracked pointer (e.g., member of a caller formal `s->ssl`). -/
  | unknownSsl
  deriving DecidableEq, Repr

/-- The C6 free-slot invariant: `fd == -1 -> ssl == NULL`. -/
def freeSlotInvariant (fd : DescriptorState) (ssl : SslState) : Prop :=
  fd = .closedOrSentinel → ssl = .nullPtr

theorem zeroed_slot_satisfies_invariant :
    freeSlotInvariant .closedOrSentinel .nullPtr := by
  intro _
  rfl

theorem open_slot_satisfies_invariant (fdSite sslSite : Nat) :
    freeSlotInvariant (.openFd fdSite) (.ownedSsl sslSite) := by
  intro h
  cases h

theorem unset_preserves_invariant :
    freeSlotInvariant .closedOrSentinel .nullPtr :=
  zeroed_slot_satisfies_invariant

theorem close_fd_without_free_ssl_violates_invariant (sslSite : Nat) :
    ¬ freeSlotInvariant .closedOrSentinel (.ownedSsl sslSite) := by
  intro h
  have hEq := h rfl
  cases hEq

theorem caller_fd_neg1_violates_invariant (sslSite : Nat) :
    ¬ freeSlotInvariant .closedOrSentinel (.ownedSsl sslSite) :=
  close_fd_without_free_ssl_violates_invariant sslSite

/-! ## 3. Abstract state and transfer function -/

/-- Abstract resource state for free-slot invariant analysis. -/
structure SlotState where
  /-- Owned `ssl` allocation sites currently live (unfreed). -/
  ownedLive : List Nat
  /-- Open `fd` descriptor sites currently live (unclosed). -/
  openFds : List Nat
  /-- Current state of the tracked slot's `fd` field. -/
  slotFd : DescriptorState
  /-- Current state of the tracked slot's `ssl` field. -/
  slotSsl : SslState
  /-- Accumulated verdict from diagnostics along the path. -/
  status : Verdict
  deriving DecidableEq, Repr

/-- Initial zeroed slot state at function entry (`fd == -1`, `ssl == NULL`). -/
def initZeroedState : SlotState :=
  { ownedLive := []
    openFds := []
    slotFd := .closedOrSentinel
    slotSsl := .nullPtr
    status := .safe }

/-- Initial state for a caller-supplied formal `struct slot *s` (untracked fields). -/
def initFormalSlotState : SlotState :=
  { ownedLive := []
    openFds := []
    slotFd := .unknownFd
    slotSsl := .unknownSsl
    status := .safe }

/-- Remove all occurrences of `site` from a list of sites. -/
def removeSite (xs : List Nat) (site : Nat) : List Nat :=
  xs.filter (fun x => decide (x ≠ site))

/-- Record a diagnostic verdict into `s` via monotone join. -/
def withVerdict (s : SlotState) (v : Verdict) : SlotState :=
  { s with status := joinVerdict s.status v }

/-- Single abstract step in a function body. -/
inductive SlotStep where
  /-- `fd = k_open(path)` succeeding with a valid non-negative descriptor at `site`. -/
  | openFd (site : Nat)
  /-- `fd = k_open(path)` failing and returning sentinel `-1`. -/
  | openFdFail
  /-- Explicit single-field guard: `if (fd >= 0) { k_close(fd); fd = -1; }`. -/
  | closeFdExplicit (site : Nat)
  /-- Closing `s->fd` on an untracked formal `struct slot *s`. -/
  | closeFormalFd
  /-- `ssl = q_alloc(8)` succeeding with a non-null owned allocation at `site`. -/
  | allocSsl (site : Nat)
  /-- Explicit single-field guard: `if (ssl) { q_free(ssl); ssl = NULL; }`. -/
  | freeSslExplicit (site : Nat)
  /-- Unproved cross-field overwrite: `if (fd == -1) { ssl = q_alloc(8); }`
      without checking `ssl == NULL` or freeing old `ssl`. -/
  | overwriteSslUnderCrossFieldGuard (newSite : Nat)
  /-- Unproved cross-field overwrite on an untracked formal:
      `if (s->fd == -1) { s->ssl = q_alloc(8); }`. -/
  | overwriteFormalSslUnderCrossFieldGuard (newSite : Nat)
  /-- Safe explicit free-before-overwrite:
      `if (ssl) { q_free(ssl); } ssl = q_alloc(8);`. -/
  | overwriteSslAfterExplicitFree (oldSite newSite : Nat)
  /-- C6 reuse discharge gated by both unit body census and caller premise `P-FD-NONNEG`. -/
  | reuseSlotWithC6Discharge (censusHolds pFdNonNeg : Bool) (newSite : Nat)
  deriving DecidableEq, Repr

/-- Transfer function for one step. -/
def step (s : SlotState) : SlotStep → SlotState
  | .openFd site =>
      { s with openFds := site :: s.openFds, slotFd := .openFd site }
  | .openFdFail =>
      { s with slotFd := .closedOrSentinel }
  | .closeFdExplicit site =>
      if site ∈ s.openFds then
        -- Explicit guard closes `fd` only; `ownedLive` and `slotSsl` are untouched.
        { s with
          openFds := removeSite s.openFds site
          slotFd := .closedOrSentinel }
      else
        withVerdict s .unknown
  | .closeFormalFd =>
      -- Releasing a descriptor through an untracked formal refuses fail-closed.
      withVerdict s .unknown
  | .allocSsl site =>
      { s with ownedLive := site :: s.ownedLive, slotSsl := .ownedSsl site }
  | .freeSslExplicit site =>
      if site ∈ s.ownedLive then
        { s with
          ownedLive := removeSite s.ownedLive site
          slotSsl := .nullPtr }
      else
        withVerdict s .unknown
  | .overwriteSslUnderCrossFieldGuard newSite =>
      -- Guarding only on `fd == -1` never discharges an existing `ssl`.
      match s.slotSsl with
      | .ownedSsl _ =>
          -- Previous `ssl` remains in `ownedLive` (leaked on exit); new site becomes live.
          { s with
            ownedLive := newSite :: s.ownedLive
            slotSsl := .ownedSsl newSite }
      | .unknownSsl =>
          -- Untracked `ssl` cannot be proved null from `fd == -1`: refuse fail-closed.
          withVerdict { s with ownedLive := newSite :: s.ownedLive } .unknown
      | .nullPtr =>
          -- Even if `slotSsl` happens to be null locally, unproved cross-field
          -- guard without a discharge premise refuses fail-closed.
          withVerdict { s with ownedLive := newSite :: s.ownedLive, slotSsl := .ownedSsl newSite } .unknown
  | .overwriteFormalSslUnderCrossFieldGuard newSite =>
      -- Storing an owned allocation into a formal's `s->ssl` refuses fail-closed.
      withVerdict { s with ownedLive := newSite :: s.ownedLive } .unknown
  | .overwriteSslAfterExplicitFree oldSite newSite =>
      if oldSite ∈ s.ownedLive then
        { s with
          ownedLive := newSite :: removeSite s.ownedLive oldSite
          slotSsl := .ownedSsl newSite }
      else
        withVerdict s .unknown
  | .reuseSlotWithC6Discharge censusHolds pFdNonNeg newSite =>
      if censusHolds && pFdNonNeg then
        match s.slotSsl with
        | .nullPtr =>
            { s with
              ownedLive := newSite :: s.ownedLive
              slotSsl := .ownedSsl newSite }
        | .ownedSsl _ =>
            -- Occupied slot refuses / retains live old allocation.
            withVerdict { s with ownedLive := newSite :: s.ownedLive, slotSsl := .ownedSsl newSite } .unknown
        | .unknownSsl =>
            withVerdict { s with ownedLive := newSite :: s.ownedLive } .unknown
      else
        -- Missing body census or missing `P-FD-NONNEG` refuses fail-closed.
        withVerdict { s with ownedLive := newSite :: s.ownedLive } .unknown

/-- Execute a sequence of steps. -/
def runSteps (s : SlotState) : List SlotStep → SlotState
  | [] => s
  | st :: rest => runSteps (step s st) rest

/-- Finalize verdict at function exit: any live owned `ssl` or open `fd` is a leak (`unsafe_`). -/
def finalize (s : SlotState) : Verdict :=
  if s.ownedLive.isEmpty && s.openFds.isEmpty then
    s.status
  else
    joinVerdict s.status .unsafe_

/-! ## 4. Monotonicity and fail-closed soundness theorems -/

theorem withVerdict_preserves_non_safe (s : SlotState) (v : Verdict) (h : s.status ≠ .safe) :
    (withVerdict s v).status ≠ .safe :=
  joinVerdict_ne_safe_left h

theorem step_preserves_non_safe (s : SlotState) (st : SlotStep) (h : s.status ≠ .safe) :
    (step s st).status ≠ .safe := by
  cases st with
  | openFd _ => exact h
  | openFdFail => exact h
  | closeFdExplicit site =>
      simp only [step]
      split
      · exact h
      · exact withVerdict_preserves_non_safe s .unknown h
  | closeFormalFd =>
      exact withVerdict_preserves_non_safe s .unknown h
  | allocSsl _ => exact h
  | freeSslExplicit site =>
      simp only [step]
      split
      · exact h
      · exact withVerdict_preserves_non_safe s .unknown h
  | overwriteSslUnderCrossFieldGuard newSite =>
      simp only [step]
      cases s.slotSsl <;> first | exact h | exact joinVerdict_ne_safe_left h
  | overwriteFormalSslUnderCrossFieldGuard newSite =>
      exact joinVerdict_ne_safe_left h
  | overwriteSslAfterExplicitFree oldSite newSite =>
      simp only [step]
      split
      · exact h
      · exact withVerdict_preserves_non_safe s .unknown h
  | reuseSlotWithC6Discharge censusHolds pFdNonNeg newSite =>
      simp only [step]
      split
      · cases s.slotSsl <;> first | exact h | exact joinVerdict_ne_safe_left h
      · exact joinVerdict_ne_safe_left h

theorem runSteps_preserves_non_safe (s : SlotState) (steps : List SlotStep)
    (h : s.status ≠ .safe) :
    (runSteps s steps).status ≠ .safe := by
  induction steps generalizing s with
  | nil => exact h
  | cons st rest ih =>
      exact ih (step s st) (step_preserves_non_safe s st h)

theorem finalize_ne_safe_of_status (s : SlotState) (h : s.status ≠ .safe) :
    finalize s ≠ .safe := by
  unfold finalize
  split
  · exact h
  · exact joinVerdict_ne_safe_left h

theorem finalize_ne_safe_of_live_ssl (s : SlotState) (site : Nat) (h : site ∈ s.ownedLive) :
    finalize s ≠ .safe := by
  unfold finalize
  have hne : s.ownedLive.isEmpty = false := by
    cases hlist : s.ownedLive with
    | nil => simp [hlist] at h
    | cons _ _ => rfl
  simp [hne]
  exact joinVerdict_ne_safe_right (by decide)

theorem finalize_ne_safe_of_open_fd (s : SlotState) (site : Nat) (h : site ∈ s.openFds) :
    finalize s ≠ .safe := by
  unfold finalize
  have hne : s.openFds.isEmpty = false := by
    cases hlist : s.openFds with
    | nil => simp [hlist] at h
    | cons _ _ => rfl
  simp [hne]
  exact joinVerdict_ne_safe_right (by decide)

/-! ## 5. Negative fail-closed control theorems -/

/-- Closing `fd` without freeing `ssl` leaves `ssl` live and diagnoses `unsafe_` (never `safe`). -/
theorem close_fd_without_free_ssl_leaks_and_never_safe (fdSite sslSite : Nat) :
    let final := runSteps initZeroedState
      [ .openFd fdSite,
        .allocSsl sslSite,
        .closeFdExplicit fdSite ]
    finalize final = .unsafe_ ∧ finalize final ≠ .safe := by
  simp [runSteps, step, initZeroedState, removeSite, finalize, joinVerdict, verdictRank]

/-- Overwriting `ssl` guarded only by `fd == -1` without freeing the old `ssl`
    keeps the old `ssl` live and diagnoses `unsafe_` (never `safe`), even if the
    new `ssl` is later freed. -/
theorem overwrite_ssl_under_fd_guard_without_free_leaks_and_never_safe :
    let final := runSteps initZeroedState
      [ .openFdFail,
        .allocSsl 1,
        .overwriteSslUnderCrossFieldGuard 2,
        .freeSslExplicit 2 ]
    finalize final = .unsafe_ ∧ finalize final ≠ .safe := by
  simp [runSteps, step, initZeroedState, removeSite, finalize, joinVerdict, verdictRank]

/-- Overwriting `s->ssl` on an untracked formal `struct slot *s` guarded only by
    `s->fd == -1` refuses fail-closed (never `safe`), even if the new allocation
    were freed afterward. -/
theorem overwrite_formal_ssl_under_fd_guard_never_safe (tail : List SlotStep) :
    finalize (runSteps initFormalSlotState
      (.overwriteFormalSslUnderCrossFieldGuard 1 :: tail)) ≠ .safe := by
  simp only [runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  decide

/-- Closing `s->fd` on an untracked formal `struct slot *s` refuses fail-closed (never `safe`). -/
theorem close_formal_fd_never_safe (tail : List SlotStep) :
    finalize (runSteps initFormalSlotState (.closeFormalFd :: tail)) ≠ .safe := by
  simp only [runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  decide

/-- C6 reuse without a unit body census (`censusHolds = false`) refuses fail-closed (never `safe`). -/
theorem reuse_without_census_never_safe (pFdNonNeg : Bool) (tail : List SlotStep) :
    finalize (runSteps initZeroedState
      (.reuseSlotWithC6Discharge false pFdNonNeg 1 :: tail)) ≠ .safe := by
  simp only [runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  cases pFdNonNeg <;> decide

/-- C6 reuse without caller premise `P-FD-NONNEG` (`pFdNonNeg = false`) refuses fail-closed (never `safe`). -/
theorem reuse_without_p_fd_nonneg_never_safe (censusHolds : Bool) (tail : List SlotStep) :
    finalize (runSteps initZeroedState
      (.reuseSlotWithC6Discharge censusHolds false 1 :: tail)) ≠ .safe := by
  simp only [runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  cases censusHolds <;> decide

/-- C6 reuse on a slot that actually holds a live `ssl` refuses fail-closed (never `safe`). -/
theorem reuse_with_occupied_slot_never_safe (tail : List SlotStep) :
    finalize (runSteps initZeroedState
      (.allocSsl 1 :: .reuseSlotWithC6Discharge true true 2 :: tail)) ≠ .safe := by
  simp only [runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  decide

/-! ## 6. Positive control theorems -/

/-- Explicit independent single-field guards (`if (fd >= 0) k_close(fd);` and
    `if (ssl) q_free(ssl);`) certify `Verdict.safe`. -/
theorem explicit_independent_guards_certify_safe :
    finalize (runSteps initZeroedState
      [ .openFd 1,
        .allocSsl 2,
        .closeFdExplicit 1,
        .freeSslExplicit 2 ]) = .safe := by
  rfl

/-- Explicitly freeing `ssl` before overwriting it, followed by explicit release,
    certifies `Verdict.safe`. -/
theorem explicit_free_before_overwrite_certifies_safe :
    finalize (runSteps initZeroedState
      [ .openFdFail,
        .allocSsl 1,
        .overwriteSslAfterExplicitFree 1 2,
        .freeSslExplicit 2 ]) = .safe := by
  rfl

end QCore.CtxFreeSlotInvariant
