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
# Fail-closed keyed-slot retention boundary (`CTX-C1-KEYED-SLOT-RETENTION`)

Formalizes the fail-closed conformance boundary for card
**CTX-C1-KEYED-SLOT-RETENTION** (keyed-slot retention for `pthread_key_t` /
`pthread_setspecific` / `pthread_getspecific`):

1. **Four-value verdict lattice (§L21.2)**:
   `safe < pending < unknown < unsafe_`, with monotone join `joinVerdict`.
   Once any non-`safe` condition arises, no subsequent step can certify `safe`.
2. **Key eligibility (`KeyOrigin`)**:
   External-linkage keys, pointer-reached keys (e.g. `node->thread_key`),
   and `__thread` objects are never eligible for keyed-slot retention.
   Without a validated unit-level slot protocol and destructor premise, even
   an internal-linkage key stays fail-closed (`Holder::Global` / undecided).
3. **Fail-closed `pthread_setspecific` on owned allocations**:
   * Uncontracted `pthread_setspecific(key, p)` refuses fail-closed (`unknown`,
     never `safe`).
   * Plain `resource_borrowed(pointer)` `pthread_setspecific(key, p)` keeps
     ownership of `p` in the caller: exiting without freeing `p` diagnoses a
     leak (`unsafe_`, never `safe`).
   * `libc/threads.qv`'s `resource_retained_by(pointer, global)` on an
     untracked key (`externalLinkage`, `pointerReached`, `threadLocalObject`,
     or unmodeled `internalLinkage`) emits `retention-undecided` (`pending`),
     never `safe`.
   * A non-NULL destructor (`unvalidatedDestructor`) is withdrawn by
     `resource_literal_argument(destructor, 0)` and stays uncontracted
     (`unknown`), never `safe`.
   * Overwriting a slot with a second owned allocation without freeing the
     first, or failing `pthread_setspecific` without freeing the allocation,
     never hides a leak (`unsafe_`, never `safe`).
   * Freeing an owned allocation while a tracked automatic key still holds it
     refuses fail-closed (`retention-released-while-held`, `unknown`), never
     `safe`.
   * Attempting to free or dereference `pthread_getspecific(key)` without a
     validated slot protocol / NULL guard refuses fail-closed (`unknown`),
     never `safe`.
4. **Positive controls**:
   * Direct `q_alloc` + `q_free` certifies `Verdict.safe`.
   * On a tracked automatic key created with NULL destructor, `pthread_setspecific`
     followed by `pthread_key_delete` (ending key retention) and then `free`
     certifies `Verdict.safe`.

Corresponds to:
* `providers/quirin-provider-libc/contracts/libc/threads.qv`
* `crates/qcore-c-gateway/src/legacy_retained_by.rs`
* `crates/qcore-c-gateway/src/legacy_in_place_custody.rs`
* `crates/qcore-c-gateway/tests/ctx_keyed_slot_retention.rs`
-/

namespace QCore.CtxKeyedSlotRetention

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

/-! ## 2. Key origins, protocols, and stored values -/

/-- Provenance of a `pthread_key_t` argument. -/
inductive KeyOrigin where
  /-- File-scope `static pthread_key_t` (internal linkage, no unit pass yet). -/
  | internalLinkage
  /-- External-linkage `pthread_key_t` (never eligible for unit-closed slot). -/
  | externalLinkage
  /-- Key reached through a pointer (e.g. `node->thread_key`; never eligible). -/
  | pointerReached
  /-- `__thread` thread-local object (never eligible). -/
  | threadLocalObject
  /-- Automatic `pthread_key_t k` tracked by `pthread_key_create(&k, 0)`. -/
  | trackedAutomatic
  deriving DecidableEq, Repr

/-- Whether a key origin is refused by C1's eligibility boundary. -/
def keyRefusedByC1 : KeyOrigin → Bool
  | .externalLinkage => true
  | .pointerReached => true
  | .threadLocalObject => true
  | .internalLinkage => false
  | .trackedAutomatic => false

/-- Contract / protocol regime governing a `pthread_setspecific` call. -/
inductive SetterProtocol where
  /-- `pthread_setspecific` has no contract. -/
  | uncontracted
  /-- Plain `resource_borrowed(pointer)` without retention or slot protocol. -/
  | borrowedOnly
  /-- `libc/threads.qv`: `resource_borrowed(pointer)` + `resource_retained_by(pointer, global)`. -/
  | globalRetention
  /-- Key created with a non-NULL destructor (withdrawn by `resource_literal_argument(destructor, 0)`). -/
  | unvalidatedDestructor
  deriving DecidableEq, Repr

/-- Value passed as the second argument to `pthread_setspecific(key, val)`. -/
inductive StoredValue where
  /-- Heap allocation owned by the current frame (e.g. `q_alloc(8)`). -/
  | ownedAlloc (site : Nat)
  /-- Null pointer constant (`0` / `(void *)0`). -/
  | nullConst
  /-- Static storage (string literal / static object). -/
  | staticStorage
  /-- Untracked caller formal parameter. -/
  | callerFormal
  deriving DecidableEq, Repr

/-! ## 3. Abstract state and transfer function -/

/-- Abstract resource & retention state for keyed-slot analysis. -/
structure SlotState where
  /-- Owned heap allocation sites currently live (unfreed). -/
  ownedLive : List Nat
  /-- Owned heap sites currently retained by the frame's tracked automatic key. -/
  heldByAutoKey : List Nat
  /-- Whether the frame's tracked automatic key is currently live (un-deleted). -/
  autoKeyLive : Bool
  /-- Accumulated verdict from diagnostics along the path. -/
  status : Verdict
  deriving DecidableEq, Repr

/-- Initial empty state at function entry. -/
def initState : SlotState :=
  { ownedLive := [], heldByAutoKey := [], autoKeyLive := false, status := .safe }

/-- Single abstract step in a function body. -/
inductive SlotStep where
  /-- `p = q_alloc(n)` (succeeding non-null owned allocation at `site`). -/
  | allocOwned (site : Nat)
  /-- `q_free(p)` releasing `site`. -/
  | freeOwned (site : Nat)
  /-- `pthread_key_create(&k, 0)` succeeding on the frame's automatic key. -/
  | createAutoKeyNullDtor
  /-- `pthread_key_create(&k, dtor)` with non-NULL destructor (withdrawn). -/
  | createKeyNonNullDtor
  /-- `pthread_key_delete(k)` on the frame's automatic key. -/
  | deleteAutoKey
  /-- `pthread_setspecific(key, val)` under `proto`. -/
  | setSpecific (key : KeyOrigin) (proto : SetterProtocol) (val : StoredValue)
  /-- `pthread_setspecific(key, val)` failing (returns non-zero) — ownership unchanged. -/
  | setSpecificFail (key : KeyOrigin) (proto : SetterProtocol) (val : StoredValue)
  /-- `free(pthread_getspecific(key))` — freeing a `return_none` pointer. -/
  | freeGetSpecific (key : KeyOrigin)
  /-- Dereferencing `pthread_getspecific(key)` without a NULL guard. -/
  | uncheckedGetSpecific (key : KeyOrigin)
  deriving DecidableEq, Repr

/-- Remove all occurrences of `site` from a list of sites. -/
def removeSite (xs : List Nat) (site : Nat) : List Nat :=
  xs.filter (fun x => decide (x ≠ site))

/-- Record a diagnostic verdict into `s` via monotone join. -/
def withVerdict (s : SlotState) (v : Verdict) : SlotState :=
  { s with status := joinVerdict s.status v }

/-- Transfer function for a `pthread_setspecific` call. -/
def stepSetSpecific (s : SlotState) (key : KeyOrigin) (proto : SetterProtocol)
    (val : StoredValue) : SlotState :=
  match proto with
  | .uncontracted =>
      withVerdict s .unknown
  | .unvalidatedDestructor =>
      withVerdict s .unknown
  | .borrowedOnly =>
      -- Ownership of `val` stays with the caller; no retention is discharged.
      s
  | .globalRetention =>
      match key with
      | .trackedAutomatic =>
          if !s.autoKeyLive then
            -- Use of uncertified or deleted automatic key.
            withVerdict s .unknown
          else
            match val with
            | .nullConst | .staticStorage | .callerFormal => s
            | .ownedAlloc site =>
                if site ∈ s.ownedLive then
                  { s with heldByAutoKey := site :: s.heldByAutoKey }
                else
                  withVerdict s .unknown
      | .internalLinkage | .externalLinkage | .pointerReached | .threadLocalObject =>
          -- Untracked key keeps `Holder::Global`: only null and static storage
          -- outlive `global`; any owned allocation or caller formal is
          -- `retention-undecided` (`pending`), never `safe`.
          match val with
          | .nullConst | .staticStorage => s
          | .ownedAlloc _ | .callerFormal => withVerdict s .pending

/-- Transfer function for one step. -/
def step (s : SlotState) : SlotStep → SlotState
  | .allocOwned site =>
      { s with ownedLive := site :: s.ownedLive }
  | .freeOwned site =>
      if site ∈ s.heldByAutoKey then
        -- `retention-released-while-held`: freeing an allocation while the
        -- automatic key still holds it refuses fail-closed (`unknown`).
        withVerdict s .unknown
      else if site ∈ s.ownedLive then
        { s with ownedLive := removeSite s.ownedLive site }
      else
        -- Freeing a non-live / unknown site refuses fail-closed.
        withVerdict s .unknown
  | .createAutoKeyNullDtor =>
      { s with autoKeyLive := true }
  | .createKeyNonNullDtor =>
      -- `pthread_key_create(&k, dtor)` with non-NULL destructor is withdrawn
      -- by `resource_literal_argument(destructor, 0)`.
      withVerdict s .unknown
  | .deleteAutoKey =>
      if s.autoKeyLive then
        -- Ending the automatic key clears retentions held by it.
        { s with autoKeyLive := false, heldByAutoKey := [] }
      else
        withVerdict s .unknown
  | .setSpecific key proto val =>
      stepSetSpecific s key proto val
  | .setSpecificFail key proto val =>
      -- Even when `pthread_setspecific` returns non-zero (failure), it never
      -- discharges caller ownership of `val`.
      stepSetSpecific s key proto val
  | .freeGetSpecific _ =>
      -- `pthread_getspecific` has `resource_return_none()`; freeing it is refused.
      withVerdict s .unknown
  | .uncheckedGetSpecific _ =>
      -- Without a validated unit-level slot protocol and NULL guard, reading
      -- `pthread_getspecific` as a live non-NULL object is refused.
      withVerdict s .unknown

/-- Execute a sequence of steps from a starting state. -/
def runSteps (s : SlotState) : List SlotStep → SlotState
  | [] => s
  | st :: rest => runSteps (step s st) rest

/-- Final verdict at function exit: any unfreed owned allocation or un-deleted
    automatic key joins `Verdict.unsafe_` (leak). -/
def finalize (s : SlotState) : Verdict :=
  let withOwnedLeak := if s.ownedLive.isEmpty then s.status else joinVerdict s.status .unsafe_
  if s.autoKeyLive then joinVerdict withOwnedLeak .unsafe_ else withOwnedLeak

/-- End-to-end verdict of a program starting from `initState`. -/
def evalProgram (prog : List SlotStep) : Verdict :=
  finalize (runSteps initState prog)

/-! ## 4. Monotonicity and soundness theorems -/

/-- `step` never turns a non-`safe` status back into `safe`. -/
theorem step_preserves_non_safe (s : SlotState) (st : SlotStep)
    (h : s.status ≠ .safe) : (step s st).status ≠ .safe := by
  cases st with
  | allocOwned _ => exact h
  | freeOwned site =>
    simp only [step]
    split
    · exact joinVerdict_ne_safe_left h
    · split
      · exact h
      · exact joinVerdict_ne_safe_left h
  | createAutoKeyNullDtor => exact h
  | createKeyNonNullDtor => exact joinVerdict_ne_safe_left h
  | deleteAutoKey =>
    simp only [step]
    split
    · exact h
    · exact joinVerdict_ne_safe_left h
  | setSpecific key proto val =>
    cases proto with
    | uncontracted => exact joinVerdict_ne_safe_left h
    | unvalidatedDestructor => exact joinVerdict_ne_safe_left h
    | borrowedOnly => exact h
    | globalRetention =>
      cases key <;> cases val <;> simp only [step, stepSetSpecific]
      all_goals first
        | exact h
        | exact joinVerdict_ne_safe_left h
        | (split
           · exact joinVerdict_ne_safe_left h
           · first
             | exact h
             | (split
                · exact h
                · exact joinVerdict_ne_safe_left h))
  | setSpecificFail key proto val =>
    cases proto with
    | uncontracted => exact joinVerdict_ne_safe_left h
    | unvalidatedDestructor => exact joinVerdict_ne_safe_left h
    | borrowedOnly => exact h
    | globalRetention =>
      cases key <;> cases val <;> simp only [step, stepSetSpecific]
      all_goals first
        | exact h
        | exact joinVerdict_ne_safe_left h
        | (split
           · exact joinVerdict_ne_safe_left h
           · first
             | exact h
             | (split
                · exact h
                · exact joinVerdict_ne_safe_left h))
  | freeGetSpecific _ => exact joinVerdict_ne_safe_left h
  | uncheckedGetSpecific _ => exact joinVerdict_ne_safe_left h

/-- `runSteps` never turns a non-`safe` status back into `safe`. -/
theorem runSteps_preserves_non_safe (s : SlotState) (prog : List SlotStep)
    (h : s.status ≠ .safe) : (runSteps s prog).status ≠ .safe := by
  induction prog generalizing s with
  | nil => exact h
  | cons st rest ih =>
    exact ih (step s st) (step_preserves_non_safe s st h)

/-- `finalize` never turns a non-`safe` status back into `safe`. -/
theorem finalize_ne_safe_of_status (s : SlotState) (h : s.status ≠ .safe) :
    finalize s ≠ .safe := by
  simp only [finalize]
  split
  · split
    · exact joinVerdict_ne_safe_left h
    · exact joinVerdict_ne_safe_left (joinVerdict_ne_safe_left h)
  · split
    · exact h
    · exact joinVerdict_ne_safe_left h

/-- `finalize` is never `safe` if any owned allocation remains live. -/
theorem finalize_ne_safe_of_live_owned (s : SlotState) (h : s.ownedLive ≠ []) :
    finalize s ≠ .safe := by
  have hempty : s.ownedLive.isEmpty = false := by
    cases hlist : s.ownedLive with
    | nil => exact absurd hlist h
    | cons _ _ => rfl
  simp only [finalize, hempty, Bool.false_eq_true, ↓reduceIte]
  split
  · exact joinVerdict_ne_safe_right (by decide)
  · exact joinVerdict_ne_safe_right (by decide)

/-- `pthread_setspecific` never removes an owned allocation from `ownedLive`. -/
theorem stepSetSpecific_preserves_ownedLive (s : SlotState) (key : KeyOrigin)
    (proto : SetterProtocol) (val : StoredValue) :
    (stepSetSpecific s key proto val).ownedLive = s.ownedLive := by
  cases proto <;> cases key <;> cases val <;> simp only [stepSetSpecific, withVerdict]
  all_goals first
    | rfl
    | (split
       · rfl
       · first | rfl | (split <;> rfl))

/-! ## 5. Negative fail-closed boundary theorems -/

/-- External-linkage keys, pointer-reached keys, and `__thread` objects are
    refused by C1's eligibility boundary. -/
theorem c1_refuses_external_pointer_and_tls_keys :
    keyRefusedByC1 .externalLinkage = true ∧
    keyRefusedByC1 .pointerReached = true ∧
    keyRefusedByC1 .threadLocalObject = true := by
  decide

/-- Negative control 1: storing `q_alloc(site)` via uncontracted
    `pthread_setspecific(key, p)` is never `safe` (regardless of trailing steps). -/
theorem uncontracted_setspecific_owned_never_safe (key : KeyOrigin) (site : Nat)
    (tail : List SlotStep) :
    evalProgram (.allocOwned site :: .setSpecific key .uncontracted (.ownedAlloc site) :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, stepSetSpecific, withVerdict, joinVerdict, verdictRank]

/-- Negative control 2: storing `q_alloc(site)` via plain `resource_borrowed`
    `pthread_setspecific(key, p)` without freeing `p` leaks (`unsafe_`), never `safe`. -/
theorem borrowed_setspecific_without_free_is_unsafe (key : KeyOrigin) (site : Nat) :
    evalProgram [.allocOwned site, .setSpecific key .borrowedOnly (.ownedAlloc site)] = .unsafe_ := by
  cases key <;> rfl

theorem borrowed_setspecific_without_free_never_safe (key : KeyOrigin) (site : Nat) :
    evalProgram [.allocOwned site, .setSpecific key .borrowedOnly (.ownedAlloc site)] ≠ .safe := by
  rw [borrowed_setspecific_without_free_is_unsafe]
  decide

/-- Negative control 3: storing an owned allocation into any untracked key
    (`internalLinkage`, `externalLinkage`, `pointerReached`, `threadLocalObject`)
    under `libc/threads.qv`'s `globalRetention` emits `pending` (`retention-undecided`)
    and is never `safe`, even if `p` is freed afterwards. -/
theorem untracked_key_global_retention_owned_never_safe (key : KeyOrigin) (site : Nat)
    (hkey : key ≠ .trackedAutomatic) (tail : List SlotStep) :
    evalProgram (.allocOwned site :: .setSpecific key .globalRetention (.ownedAlloc site) :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  cases key with
  | trackedAutomatic => exact absurd rfl hkey
  | internalLinkage | externalLinkage | pointerReached | threadLocalObject =>
    simp [initState, step, stepSetSpecific, withVerdict, joinVerdict, verdictRank]

/-- Negative control 4: creating a key with an unvalidated non-NULL destructor
    is withdrawn (`unknown`) and never `safe`. -/
theorem unvalidated_destructor_never_safe (tail : List SlotStep) :
    evalProgram (.createKeyNonNullDtor :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, withVerdict, joinVerdict, verdictRank]

/-- Negative control 5: overwriting a keyed slot with a second owned allocation
    without freeing the first never hides a leak (never `safe`), under any
    setter protocol and key origin. -/
theorem overwrite_without_free_never_safe (key : KeyOrigin) (proto : SetterProtocol)
    (s1 s2 : Nat) :
    evalProgram
      [ .allocOwned s1
      , .setSpecific key proto (.ownedAlloc s1)
      , .allocOwned s2
      , .setSpecific key proto (.ownedAlloc s2)
      ] ≠ .safe := by
  apply finalize_ne_safe_of_live_owned
  simp only [runSteps, step]
  rw [stepSetSpecific_preserves_ownedLive]
  simp

/-- Negative control 6: a failing `pthread_setspecific` call does not discharge
    the owned allocation, so exiting without freeing it is never `safe`. -/
theorem failed_setspecific_without_free_never_safe (key : KeyOrigin) (proto : SetterProtocol)
    (site : Nat) :
    evalProgram [.allocOwned site, .setSpecificFail key proto (.ownedAlloc site)] ≠ .safe := by
  apply finalize_ne_safe_of_live_owned
  simp only [runSteps, step]
  rw [stepSetSpecific_preserves_ownedLive]
  simp [initState]

/-- Negative control 7: freeing an owned allocation while a tracked automatic
    key still holds it emits `retention-released-while-held` (`unknown`) and is
    never `safe`. -/
theorem free_while_held_by_auto_key_never_safe (site : Nat) (tail : List SlotStep) :
    evalProgram
      ( .createAutoKeyNullDtor
      :: .allocOwned site
      :: .setSpecific .trackedAutomatic .globalRetention (.ownedAlloc site)
      :: .freeOwned site
      :: tail ) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, stepSetSpecific, withVerdict, joinVerdict, verdictRank]

/-- Negative control 8: freeing the `resource_return_none()` result of
    `pthread_getspecific(key)` is refused (`unknown`), never `safe`. -/
theorem free_getspecific_never_safe (key : KeyOrigin) (tail : List SlotStep) :
    evalProgram (.freeGetSpecific key :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, withVerdict, joinVerdict, verdictRank]

/-- Negative control 9: reading `pthread_getspecific(key)` without a NULL guard
    or validated slot protocol is refused (`unknown`), never `safe`. -/
theorem unchecked_getspecific_never_safe (key : KeyOrigin) (tail : List SlotStep) :
    evalProgram (.uncheckedGetSpecific key :: tail) ≠ .safe := by
  simp only [evalProgram, runSteps]
  apply finalize_ne_safe_of_status
  apply runSteps_preserves_non_safe
  simp [initState, step, withVerdict, joinVerdict, verdictRank]

/-! ## 6. Positive controls -/

/-- Positive control 1: direct `q_alloc(site)` followed by `q_free(site)`
    certifies `Verdict.safe`. -/
theorem direct_alloc_free_certifies_safe (site : Nat) :
    evalProgram [.allocOwned site, .freeOwned site] = .safe := by
  simp [evalProgram, runSteps, step, initState, removeSite, finalize]

/-- Positive control 2: tracked automatic key (NULL destructor) storing an
    owned allocation, deleted via `pthread_key_delete` before `free(p)`,
    certifies `Verdict.safe`. -/
theorem auto_key_delete_then_free_certifies_safe (site : Nat) :
    evalProgram
      [ .createAutoKeyNullDtor
      , .allocOwned site
      , .setSpecific .trackedAutomatic .globalRetention (.ownedAlloc site)
      , .deleteAutoKey
      , .freeOwned site
      ] = .safe := by
  simp [evalProgram, runSteps, step, stepSetSpecific, initState, removeSite, finalize]

end QCore.CtxKeyedSlotRetention
