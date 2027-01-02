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
# Fail-closed TLS teardown premise boundary (`CTX-C7-TLS-TEARDOWN-PREMISE`)

Formalizes the fail-closed conformance boundary for card
**CTX-C7-TLS-TEARDOWN-PREMISE** (the rule-level premise `P-TLS-TEARDOWN`:
that a unit's TLS teardown runs after every thread reading the slot has
stopped, and process exit before teardown is not a leak):

1. **Four-value verdict lattice (§L21.2)**:
   `safe < pending < unknown < unsafe_`, with monotone join `joinVerdict`.
   Once any non-`safe` condition arises, no subsequent step can certify `safe`.
2. **TLS storage targets (`TlsSlotKind`) and teardown premise (`TeardownPremise`)**:
   `_Thread_local` / `__thread` objects (file-scope external, file-scope
   `static`, block-scope `static`, GNU `__thread`, and `_Thread_local` record
   fields) outlive the calling frame. Without a proven `P-TLS-TEARDOWN`
   premise (`absent` or `unprovenClaim`), storing a frame-owned allocation into
   any TLS slot is an unmodeled publication and must refuse fail-closed
   (`unknown`, never `safe`).
3. **Fail-closed negative controls**:
   * Storing an owned allocation into a `_Thread_local` slot without a proven
     teardown premise stays non-`safe` (`unknown`), never `safe`.
   * Storing an owned allocation into a `_Thread_local` slot and then freeing
     the local pointer still refuses fail-closed (`unknown`, never `safe`),
     matching two-direction publication withdrawal (preventing a dangling TLS
     pointer from certifying `safe`).
   * Overwriting a `_Thread_local` slot holding a prior owned allocation with a
     new allocation without freeing the prior allocation stays non-`safe`
     (`unsafe_` or `unknown`, never `safe`), even if a teardown premise were
     claimed, because the overwritten allocation is lost before teardown.
   * Freeing a value read from a `_Thread_local` slot without a proven teardown
     premise refuses fail-closed (`unknown`, never `safe`).
4. **Positive controls**:
   * Local scoped acquire/release (`allocLocal` + `freeLocal`) certifies
     `Verdict.safe`.
   * A pure custody-free read of a `_Thread_local` pointer (`readTlsCustodyFree`,
     gateway rule 54) certifies `Verdict.safe`.
   * Storing a null constant (`nullConst`) into a `_Thread_local` slot without
     any owned resource publishes no identity and certifies `Verdict.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/publication.rs`
* `crates/qcore-c-gateway/src/legacy_transfer.rs`
* `crates/qcore-c-gateway/src/storage_duration.rs`
* `crates/qcore-c-gateway/src/thread_local_read.rs`
* `crates/qcore-c-gateway/tests/ctx_tls_teardown_premise.rs`
-/

namespace QCore.CtxTlsTeardownPremise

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

/-! ## 2. TLS storage targets, teardown premise, and stored values -/

/-- Classification of a thread-local storage slot destination. -/
inductive TlsSlotKind where
  /-- File-scope `_Thread_local void *tls_slot;`. -/
  | fileScopeExternal
  /-- File-scope `static _Thread_local void *tls_slot;`. -/
  | fileScopeStatic
  /-- Block-scope `static _Thread_local void *tls_slot = 0;`. -/
  | blockScopeStatic
  /-- File-scope GNU `__thread void *tls_slot;`. -/
  | gnuThread
  /-- Field of a `_Thread_local` record (`tls_ctx.slot`). -/
  | tlsStructField
  deriving DecidableEq, Repr

/-- Standing of the whole-program `P-TLS-TEARDOWN` premise. -/
inductive TeardownPremise where
  /-- No `P-TLS-TEARDOWN` premise is in force (current fail-closed default). -/
  | absent
  /-- Unverified/unproven teardown claim (not derivable from a single body). -/
  | unprovenClaim
  /-- Explicitly discharged rule-level `P-TLS-TEARDOWN` premise. -/
  | provenAllThreadsJoined
  deriving DecidableEq, Repr

/-- Whether the teardown premise is discharged. -/
def premiseDischarged : TeardownPremise → Bool
  | .absent => false
  | .unprovenClaim => false
  | .provenAllThreadsJoined => true

/-- Value written into a `_Thread_local` slot. -/
inductive StoredValue where
  /-- Frame-owned heap allocation site (e.g. `q_alloc(8)`). -/
  | ownedAlloc (site : Nat)
  /-- Null pointer constant (`0` / `(void *)0`). -/
  | nullConst
  /-- Untracked custody-free value. -/
  | custodyFree
  deriving DecidableEq, Repr

/-! ## 3. Abstract state and transfer function -/

/-- Abstract custody state for TLS teardown premise analysis. -/
structure TlsState where
  /-- Frame-owned heap allocation sites currently live (unfreed). -/
  ownedLive : List Nat
  /-- Owned allocation sites published into a TLS slot without discharged teardown. -/
  tlsUnproven : List Nat
  /-- Accumulated §L21.2 verdict from refusals and violations. -/
  status : Verdict
  deriving DecidableEq, Repr

/-- Initial clean state at function entry. -/
def TlsState.empty : TlsState :=
  { ownedLive := [], tlsUnproven := [], status := .safe }

/-- Remove all occurrences of `site` from a list of site identifiers. -/
def eraseSite (site : Nat) : List Nat → List Nat
  | [] => []
  | x :: xs => if x = site then eraseSite site xs else x :: eraseSite site xs

/-- Elementary operations modeled at the TLS teardown boundary. -/
inductive TlsAction where
  /-- Local owned allocation: `void *p = q_alloc(8);`. -/
  | allocLocal (site : Nat)
  /-- Local release of a frame-owned allocation: `q_free(p);`. -/
  | freeLocal (site : Nat)
  /-- Store a value into a `_Thread_local` slot under a teardown premise state. -/
  | storeToTls (slot : TlsSlotKind) (val : StoredValue) (premise : TeardownPremise)
  /-- Overwrite a `_Thread_local` slot holding `prevSite` with `newSite` without freeing `prevSite`. -/
  | overwriteTls (slot : TlsSlotKind) (prevSite newSite : Nat) (premise : TeardownPremise)
  /-- Pure custody-free read of a `_Thread_local` pointer (gateway rule 54). -/
  | readTlsCustodyFree (slot : TlsSlotKind)
  /-- Freeing a value read from a `_Thread_local` slot without proven teardown custody. -/
  | freeFromTlsRead (slot : TlsSlotKind)
  deriving DecidableEq, Repr

/-- Transfer function for a single `TlsAction`. -/
def step (st : TlsState) : TlsAction → TlsState
  | .allocLocal site =>
      { st with ownedLive := site :: st.ownedLive }
  | .freeLocal site =>
      if site ∈ st.ownedLive then
        { st with ownedLive := eraseSite site st.ownedLive }
      else
        -- Releasing an untracked / already-released site refuses fail-closed.
        { st with status := joinVerdict st.status .unknown }
  | .storeToTls _slot val premise =>
      match val with
      | .ownedAlloc site =>
          if premiseDischarged premise then
            -- Even with a discharged premise, releasing custody requires the site
            -- to be live; otherwise refuse fail-closed.
            if site ∈ st.ownedLive then
              { st with ownedLive := eraseSite site st.ownedLive }
            else
              { st with status := joinVerdict st.status .unknown }
          else
            -- Fail-closed publication refusal (`CTWIN-PUBLISH` / rule 11h):
            -- mark unresolved (`unknown`) and record unproven TLS custody.
            { ownedLive := eraseSite site st.ownedLive
              tlsUnproven := site :: st.tlsUnproven
              status := joinVerdict st.status .unknown }
      | .nullConst | .custodyFree =>
          -- Clearing a TLS slot to null or writing a custody-free value
          -- publishes no tracked resource identity.
          st
  | .overwriteTls _slot prevSite newSite premise =>
      if premiseDischarged premise then
        -- Overwriting `prevSite` without freeing it leaks `prevSite` before
        -- teardown can ever run (`unsafe_`), even under a teardown premise.
        { ownedLive := prevSite :: eraseSite newSite st.ownedLive
          tlsUnproven := st.tlsUnproven
          status := joinVerdict st.status .unsafe_ }
      else
        -- Without a teardown premise, publication into TLS refuses (`unknown`)
        -- and `prevSite` remains unaccounted for.
        { ownedLive := eraseSite newSite st.ownedLive
          tlsUnproven := prevSite :: newSite :: st.tlsUnproven
          status := joinVerdict st.status .unknown }
  | .readTlsCustodyFree _slot =>
      -- Gateway rule 54 (`THREAD-LOCAL-CUSTODY-FREE-READ`): pure read is neutral.
      st
  | .freeFromTlsRead _slot =>
      -- Releasing a value read from TLS without proven custody refuses (`unknown`).
      { st with status := joinVerdict st.status .unknown }

/-- Run a sequence of actions from an initial state. -/
def runSteps : TlsState → List TlsAction → TlsState
  | st, [] => st
  | st, a :: rest => runSteps (step st a) rest

/-- Final function verdict at exit: any unfreed owned allocation is a leak
    (`unsafe_`), any unproven TLS publication refuses (`unknown`), joined with
    accumulated refusals. -/
def finalize (st : TlsState) : Verdict :=
  let withLeaks := if st.ownedLive.isEmpty then st.status else joinVerdict st.status .unsafe_
  if st.tlsUnproven.isEmpty then withLeaks else joinVerdict withLeaks .unknown

/-! ## 4. Monotonicity and fail-closed invariants -/

/-- No single step can turn a non-`safe` state back into `safe`. -/
theorem step_preserves_non_safe (st : TlsState) (act : TlsAction)
    (h : st.status ≠ .safe) : (step st act).status ≠ .safe := by
  cases act with
  | allocLocal site => exact h
  | freeLocal site =>
      simp only [step]
      split
      · exact h
      · exact joinVerdict_ne_safe_left h
  | storeToTls slot val premise =>
      cases val with
      | ownedAlloc site =>
          simp only [step]
          split
          · split
            · exact h
            · exact joinVerdict_ne_safe_left h
          · exact joinVerdict_ne_safe_left h
      | nullConst => exact h
      | custodyFree => exact h
  | overwriteTls slot prevSite newSite premise =>
      simp only [step]
      split
      · exact joinVerdict_ne_safe_left h
      · exact joinVerdict_ne_safe_left h
  | readTlsCustodyFree slot => exact h
  | freeFromTlsRead slot =>
      exact joinVerdict_ne_safe_left h

/-- No sequence of steps can turn a non-`safe` state back into `safe`. -/
theorem runSteps_preserves_non_safe (acts : List TlsAction) (st : TlsState)
    (h : st.status ≠ .safe) : (runSteps st acts).status ≠ .safe := by
  induction acts generalizing st with
  | nil => exact h
  | cons a rest ih =>
      exact ih (step st a) (step_preserves_non_safe st a h)

/-- Any state with non-`safe` status finalizes to a non-`safe` verdict. -/
theorem finalize_ne_safe_of_status (st : TlsState) (h : st.status ≠ .safe) :
    finalize st ≠ .safe := by
  simp only [finalize]
  have h1 : (if st.ownedLive.isEmpty then st.status else joinVerdict st.status .unsafe_) ≠ .safe := by
    split
    · exact h
    · exact joinVerdict_ne_safe_left h
  split
  · exact h1
  · exact joinVerdict_ne_safe_left h1

/-- Any state with a live unfreed owned allocation finalizes to non-`safe`. -/
theorem finalize_ne_safe_of_live_owned (st : TlsState) (site : Nat)
    (hmem : site ∈ st.ownedLive) : finalize st ≠ .safe := by
  have hne : st.ownedLive.isEmpty = false := by
    cases h : st.ownedLive with
    | nil => simp [h] at hmem
    | cons _ _ => rfl
  simp only [finalize, hne, Bool.false_eq_true, ↓reduceIte]
  have h1 : joinVerdict st.status .unsafe_ ≠ .safe :=
    joinVerdict_ne_safe_right (by decide)
  split
  · exact h1
  · exact joinVerdict_ne_safe_left h1

/-- Any state with an unproven TLS-held allocation finalizes to non-`safe`. -/
theorem finalize_ne_safe_of_tls_unproven (st : TlsState) (site : Nat)
    (hmem : site ∈ st.tlsUnproven) : finalize st ≠ .safe := by
  have hne : st.tlsUnproven.isEmpty = false := by
    cases h : st.tlsUnproven with
    | nil => simp [h] at hmem
    | cons _ _ => rfl
  simp only [finalize, hne, Bool.false_eq_true, ↓reduceIte]
  exact joinVerdict_ne_safe_right (by decide)

/-! ## 5. Conformance boundary theorems (`CTX-C7-TLS-TEARDOWN-PREMISE`) -/

/-- Negative control 1: storing an owned allocation into any `_Thread_local`
    slot when `P-TLS-TEARDOWN` is absent or unproven refuses fail-closed
    (never `safe`), regardless of any subsequent actions. -/
theorem store_owned_to_tls_without_premise_never_safe
    (slot : TlsSlotKind) (site : Nat) (premise : TeardownPremise)
    (hno : premiseDischarged premise = false) (tail : List TlsAction) :
    finalize
      (runSteps TlsState.empty
        ([.allocLocal site, .storeToTls slot (.ownedAlloc site) premise] ++ tail))
      ≠ .safe := by
  have hstep :
      (step (step TlsState.empty (.allocLocal site))
        (.storeToTls slot (.ownedAlloc site) premise)).status ≠ .safe := by
    simp [step, TlsState.empty, hno, joinVerdict, verdictRank]
  have hrun := runSteps_preserves_non_safe tail _ hstep
  simpa [runSteps] using finalize_ne_safe_of_status _ hrun

/-- Negative control 2: storing an owned allocation into a `_Thread_local` slot
    without a proven teardown premise and then freeing the local pointer still
    refuses fail-closed (never `safe`), preventing dangling TLS pointers. -/
theorem store_owned_to_tls_then_free_still_never_safe
    (slot : TlsSlotKind) (site : Nat) (premise : TeardownPremise)
    (hno : premiseDischarged premise = false) :
    finalize
      (runSteps TlsState.empty
        [.allocLocal site,
         .storeToTls slot (.ownedAlloc site) premise,
         .freeLocal site])
      ≠ .safe :=
  store_owned_to_tls_without_premise_never_safe slot site premise hno [.freeLocal site]

/-- Negative control 3: overwriting a `_Thread_local` slot holding `prevSite`
    with a second allocation `newSite` without freeing `prevSite` stays
    non-`safe` under every teardown premise regime (absent, unproven, or even
    discharged, since overwriting leaks `prevSite` before teardown). -/
theorem overwrite_tls_without_free_never_safe
    (slot : TlsSlotKind) (prevSite newSite : Nat) (premise : TeardownPremise)
    (tail : List TlsAction) :
    finalize
      (runSteps TlsState.empty
        ([.allocLocal prevSite,
          .storeToTls slot (.ownedAlloc prevSite) premise,
          .allocLocal newSite,
          .overwriteTls slot prevSite newSite premise] ++ tail))
      ≠ .safe := by
  have hstep :
      (step
        (step
          (step
            (step TlsState.empty (.allocLocal prevSite))
            (.storeToTls slot (.ownedAlloc prevSite) premise))
          (.allocLocal newSite))
        (.overwriteTls slot prevSite newSite premise)).status ≠ .safe := by
    cases premise <;>
      simp [step, TlsState.empty, premiseDischarged, eraseSite, joinVerdict, verdictRank]
  have hrun := runSteps_preserves_non_safe tail _ hstep
  simpa [runSteps] using finalize_ne_safe_of_status _ hrun

/-- Negative control 4: reading a `_Thread_local` slot and freeing the value
    without proven teardown custody refuses fail-closed (`unknown`, never `safe`). -/
theorem free_from_tls_read_without_premise_never_safe
    (slot : TlsSlotKind) (tail : List TlsAction) :
    finalize (runSteps TlsState.empty (.freeFromTlsRead slot :: tail)) ≠ .safe := by
  have hstep : (step TlsState.empty (.freeFromTlsRead slot)).status ≠ .safe := by
    simp [step, TlsState.empty, joinVerdict, verdictRank]
  have hrun := runSteps_preserves_non_safe tail _ hstep
  simpa [runSteps] using finalize_ne_safe_of_status _ hrun

/-- Positive control 1: local scoped `q_alloc` followed by `q_free` certifies
    `Verdict.safe`. -/
theorem direct_local_alloc_free_certifies_safe (site : Nat) :
    finalize (runSteps TlsState.empty [.allocLocal site, .freeLocal site]) = .safe := by
  simp [runSteps, step, TlsState.empty, eraseSite, finalize]

/-- Positive control 2: pure custody-free read of a `_Thread_local` pointer
    (gateway rule 54) certifies `Verdict.safe`. -/
theorem custody_free_tls_read_certifies_safe (slot : TlsSlotKind) :
    finalize (runSteps TlsState.empty [.readTlsCustodyFree slot]) = .safe := by
  simp [runSteps, step, TlsState.empty, finalize]

/-- Positive control 3: storing `nullConst` into a `_Thread_local` slot without
    publishing any owned resource certifies `Verdict.safe`. -/
theorem null_store_to_tls_certifies_safe (slot : TlsSlotKind) (premise : TeardownPremise) :
    finalize (runSteps TlsState.empty [.storeToTls slot .nullConst premise]) = .safe := by
  simp [runSteps, step, TlsState.empty, finalize]

end QCore.CtxTlsTeardownPremise
