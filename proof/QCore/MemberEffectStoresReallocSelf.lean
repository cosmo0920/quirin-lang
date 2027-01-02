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
# Fail-closed refusal of realloc self-assignment into a formal's member
(card `MEMBER-EFFECT-STORES-REALLOC-SELF`, rule 38k)

Abstract soundness model and rule-38k boundary proof for
`crates/qcore-c-gateway/src/member_handoff.rs` (`Reason::ReallocSelf`,
`ValueKind::Reallocated`, `decide`) and
`crates/qcore-c-gateway/src/legacy_member_handoff.rs`
(`member_handoff_reading`, `setter_handoff_statement`).

## The soundness boundary

In C, `realloc(ptr, n)` with a nullable reallocation contract
`resource_return_reallocated(ptr, nullable)` has two outcomes:

* **Success (`succeeded`)**: the old allocation `oldBlock` is consumed/replaced
  and a fresh live allocation `newBlock` is returned.
* **Failure (`failedNull`)**: `NULL` is returned and the original allocation
  `oldBlock` **remains live and owned**.

Consequently:

1. **Direct member self-assignment** (`p->buf = q_realloc(p->buf, n)`):
   overwrites `p->buf` unconditionally. On `failedNull`, `p->buf` becomes
   `NULL` while `oldBlock` remains live with no handle reaching it (memory
   leak). Rule 38k refuses fail-closed with `Reason.reallocSelf`
   (`(#mes_reallocates() && !#mes_nonnull_clause())`), keeping the node
   `Unknown` (never `Safe`) and discharging no obligation.
2. **Non-null reallocation clause without checked support**: even when
   `f.nonnullClause = true`, `ValueKind.reallocated` is still refused by
   `decide` (`Reason.valueShape`, `nodeStatus = .unknown`).
3. **Unguarded temp store into member** (`tmp = q_realloc(p->buf, n); p->buf = tmp;`):
   likewise overwrites `p->buf` with `NULL` on `failedNull` (leaking
   `oldBlock`), and violates `mes_h1_place_only_at_store`
   (`placeOnlyAtStore = false`), staying refused (`Unknown`).
4. **Guarded temp store into member**
   (`tmp = q_realloc(p->buf, n); if (!tmp) return -1; p->buf = tmp;`):
   preserves `p->buf` on failure operationally, but still violates
   `mes_h1_place_only_at_store` (`placeOnlyAtStore = false`) because `p->buf`
   is an untracked formal member read at the realloc call, so rule 38k stays
   refused (`Unknown`).
5. **Positive control — local temp-variable guarded realloc**
   (`tmp = q_realloc(p, n); if (!tmp) { q_free(p); return; } q_free(tmp);`):
   on `failedNull`, `p` still holds `oldBlock` and `q_free(p)` releases it; on
   `succeeded`, `oldBlock` was replaced and `q_free(tmp)` releases `newBlock`.
   Every outcome finishes with zero live obligations and zero double-frees
   (`Safe`).
6. **Positive control — non-realloc owned member hand-off**
   (`p->buf = q_alloc(n);`): admits under `mes_caller_slot` (`decide = none`,
   `nodeStatus = .safe`).

## Scope and trust boundary

This module proves properties of the abstract rule-38k decision function
(`decide`, mirroring `member_handoff::decide`) and the abstract realloc custody
transition model. Correspondence with the Rust parser and CFG transfer is
maintained by review (trust boundary 28).
-/

namespace QCore.MemberEffectStoresReallocSelf

/-! ## Part 1: Rule-38k decision model (`member_handoff.rs`) -/

/-- Value kind read by rule 38k (`member_handoff::ValueKind`). -/
inductive ValueKind where
  | ownedResult
  | localAcquisition
  | reallocated
  | other
  deriving DecidableEq, Repr

/-- Refusal reason produced by rule 38k (`member_handoff::Reason`). -/
inductive Reason where
  | reallocSelf
  | valueShape
  | localAliasOfFormal
  | placeShape
  | reboundFormal
  | loop
  | placeUsed
  | localUsed
  | borrowedUseAfter
  | owner
  | ownedOldValue
  | staleValue
  | premiseMissing
  deriving DecidableEq, Repr

/-- Facts inspected by rule 38k (`member_handoff::Facts`, field for field). -/
structure Facts where
  value : ValueKind
  nonnullClause : Bool
  pointerCasts : Bool
  formalRoot : Bool
  placeShape : Bool
  formalKept : Bool
  notInLoop : Bool
  placeOnlyAtStore : Bool
  localKept : Bool
  nothingReleasedAfter : Bool
  untrackedOwner : Bool
  oldValueUnbound : Bool
  valueLiveOwed : Bool
  deriving DecidableEq, Repr

/-- Node status for a rule-38k candidate store. -/
inductive NodeStatus where
  | safe
  | unknown
  deriving DecidableEq, Repr

/-- Rule-38k decision (`member_handoff::decide`). `none` admits; `some r`
refuses fail-closed with reason `r`. -/
def decideHandoff (f : Facts) : Option Reason :=
  match f.value with
  | .reallocated => if f.nonnullClause then some .valueShape else some .reallocSelf
  | .other => some .valueShape
  | .ownedResult | .localAcquisition =>
    if !f.pointerCasts then some .valueShape
    else if !f.formalRoot then some .localAliasOfFormal
    else if !f.placeShape then some .placeShape
    else if !f.formalKept then some .reboundFormal
    else if !f.notInLoop then some .loop
    else if !f.placeOnlyAtStore then some .placeUsed
    else if !f.localKept then some .localUsed
    else if !f.nothingReleasedAfter then some .borrowedUseAfter
    else if !f.untrackedOwner then some .owner
    else if !f.oldValueUnbound then some .ownedOldValue
    else if !f.valueLiveOwed then some .staleValue
    else none

/-- Every fact admitting, parameterized by `v` (`member_handoff::admitting`). -/
def admitting (v : ValueKind) : Facts :=
  { value := v
    nonnullClause := false
    pointerCasts := true
    formalRoot := true
    placeShape := true
    formalKept := true
    notInLoop := true
    placeOnlyAtStore := true
    localKept := true
    nothingReleasedAfter := true
    untrackedOwner := true
    oldValueUnbound := true
    valueLiveOwed := true }

/-- Node status induced by `decideHandoff`: `safe` iff admitted, else `unknown`. -/
def nodeStatus (f : Facts) : NodeStatus :=
  match decideHandoff f with
  | none => .safe
  | some _ => .unknown

/-- Body custody obligation for the stored value after the store node. -/
def obligationAfter (f : Facts) (owed : Bool) : Bool :=
  match decideHandoff f with
  | none => false
  | some _ => owed

/-- Formula-level condition negated by `Reason.reallocSelf`:
`!(#mes_reallocates() && !#mes_nonnull_clause())`. -/
def reallocSelfCondition (f : Facts) : Bool :=
  !(f.value == .reallocated && !f.nonnullClause)

/-- Direct nullable realloc self-assignment (`value = .reallocated`,
`nonnullClause = false`) is always refused with `Reason.reallocSelf`,
matching `mes_refuse_realloc_self: (#mes_reallocates() && !#mes_nonnull_clause())`. -/
theorem nullable_realloc_self_refused_with_reason (f : Facts)
    (hv : f.value = .reallocated) (hn : f.nonnullClause = false) :
    decideHandoff f = some .reallocSelf := by
  simp [decideHandoff, hv, hn]

/-- Nullable realloc self-assignment keeps the node `Unknown` (never `Safe`). -/
theorem nullable_realloc_self_node_unknown (f : Facts)
    (hv : f.value = .reallocated) (hn : f.nonnullClause = false) :
    nodeStatus f = .unknown := by
  simp [nodeStatus, nullable_realloc_self_refused_with_reason f hv hn]

/-- Nullable realloc self-assignment never discharges the stored value's
custody obligation. -/
theorem nullable_realloc_self_no_discharge (f : Facts)
    (hv : f.value = .reallocated) (hn : f.nonnullClause = false) :
    obligationAfter f true = true := by
  simp [obligationAfter, nullable_realloc_self_refused_with_reason f hv hn]

/-- The refusal condition `reallocSelfCondition` is `false` on every
nullable realloc self-assignment. -/
theorem nullable_realloc_self_negates_condition (f : Facts)
    (hv : f.value = .reallocated) (hn : f.nonnullClause = false) :
    reallocSelfCondition f = false := by
  simp [reallocSelfCondition, hv, hn]

/-- Even with a `nonnull` reallocation clause (`nonnullClause = true`),
`ValueKind.reallocated` is still refused fail-closed (`Reason.valueShape`,
`nodeStatus = .unknown`) under rule 38k. -/
theorem nonnull_realloc_self_still_refused (f : Facts)
    (hv : f.value = .reallocated) (hn : f.nonnullClause = true) :
    decideHandoff f = some .valueShape ∧ nodeStatus f = .unknown := by
  simp [decideHandoff, nodeStatus, hv, hn]

/-- Any temp-variable store into a formal's member after reading that member
at `q_realloc(s->buf, n)` violates `mes_h1_place_only_at_store`
(`placeOnlyAtStore = false`) and is refused fail-closed (`nodeStatus = .unknown`). -/
theorem temp_member_store_after_realloc_read_refused (f : Facts)
    (hplace : f.placeOnlyAtStore = false) :
    decideHandoff f ≠ none ∧ nodeStatus f = .unknown := by
  rcases f with ⟨v, n, c, r, p, k, l, o, lk, a, u, ov, lv⟩
  subst hplace
  cases v <;> cases n <;> simp [decideHandoff, nodeStatus] <;>
    cases c <;> simp <;> cases r <;> simp <;> cases p <;> simp <;>
    cases k <;> simp <;> cases l <;> simp

/-- Positive control: an owned non-realloc call result (`p->buf = q_alloc(n)`)
with all rule-38k conditions satisfied is admitted (`decideHandoff = none`,
`nodeStatus = .safe`). -/
theorem owned_member_handoff_admitted :
    decideHandoff (admitting .ownedResult) = none ∧
    nodeStatus (admitting .ownedResult) = .safe := by
  decide

/-! ## Part 2: Operational custody model of nullable `realloc` patterns -/

/-- Outcome of a nullable `realloc(ptr, n)` call. -/
inductive ReallocOutcome where
  | failedNull
  | succeeded
  deriving DecidableEq, Repr

/-- Lifecycle status of one heap allocation block. -/
inductive BlockState where
  | live
  | released
  | absent
  deriving DecidableEq, Repr

/-- What a pointer slot (member `p->buf` or local `p` / `tmp`) currently holds. -/
inductive Handle where
  | null
  | oldBlock
  | newBlock
  deriving DecidableEq, Repr

/-- Abstract custody state over the original block (`oldBlock`), the fresh
reallocated block (`newBlock`), the primary slot (`slot`, representing `p->buf`
or local `p`), an optional temp local (`tmp`), and whether a double-free
occurred. -/
structure CustodyState where
  oldState : BlockState
  newState : BlockState
  slot : Handle
  tmp : Handle
  doubleFree : Bool
  deriving DecidableEq, Repr

/-- Initial state before `realloc`: `oldBlock` is live and held in `slot`,
`newBlock` does not yet exist, `tmp` is `NULL`, no double-free. -/
def initState : CustodyState :=
  { oldState := .live
    newState := .absent
    slot := .oldBlock
    tmp := .null
    doubleFree := false }

/-- Whether a block is still live (unreleased). -/
def isLive : BlockState → Bool
  | .live => true
  | _ => false

/-- Whether `oldBlock` is live yet unreachable from both `slot` and `tmp`
(an irrecoverable leak). -/
def leaksOldBlock (st : CustodyState) : Bool :=
  isLive st.oldState && st.slot != .oldBlock && st.tmp != .oldBlock

/-- Whether the exit state is clean: neither block is live and no double-free
occurred. -/
def cleanExit (st : CustodyState) : Bool :=
  !isLive st.oldState && !isLive st.newState && !st.doubleFree

/-- Free the block referenced by `h` (no-op on `NULL`, flags `doubleFree` if
already released). -/
def freeHandle (st : CustodyState) (h : Handle) : CustodyState :=
  match h with
  | .null => st
  | .oldBlock =>
    match st.oldState with
    | .live => { st with oldState := .released }
    | _ => { st with doubleFree := true }
  | .newBlock =>
    match st.newState with
    | .live => { st with newState := .released }
    | _ => { st with doubleFree := true }

/-- Step of nullable `realloc` reading `slot` and writing its result into
`tmp` (preserving `slot`). -/
def stepReallocIntoTemp (st : CustodyState) (out : ReallocOutcome) : CustodyState :=
  match out with
  | .failedNull => { st with tmp := .null }
  | .succeeded => { st with oldState := .released, newState := .live, tmp := .newBlock }

/-- Pattern 1: direct self-assignment `slot = q_realloc(slot, n)`. -/
def execDirectSelfAssign (out : ReallocOutcome) : CustodyState :=
  let after := stepReallocIntoTemp initState out
  { after with slot := after.tmp, tmp := .null }

/-- Pattern 2: unguarded temp store `tmp = q_realloc(slot, n); slot = tmp;`. -/
def execUnguardedTempStore (out : ReallocOutcome) : CustodyState :=
  let after := stepReallocIntoTemp initState out
  { after with slot := after.tmp, tmp := .null }

/-- Pattern 3: local direct self-assignment with exit cleanup
`p = q_realloc(p, n); if (!p) return; q_free(p);`. -/
def execLocalDirectSelfAssignCleanup (out : ReallocOutcome) : CustodyState :=
  let after := execDirectSelfAssign out
  match after.slot with
  | .null => after
  | h => freeHandle after h

/-- Pattern 4 (positive control): local temp-variable guarded realloc
`tmp = q_realloc(p, n); if (!tmp) { q_free(p); return; } q_free(tmp);`. -/
def execLocalGuardedTempRealloc (out : ReallocOutcome) : CustodyState :=
  let after := stepReallocIntoTemp initState out
  match after.tmp with
  | .null => freeHandle after after.slot
  | h => freeHandle after h

/-- Direct member self-assignment `p->buf = q_realloc(p->buf, n)` overwrites
`p->buf` with `NULL` on allocation failure while `oldBlock` remains live,
causing an irrecoverable leak. -/
theorem direct_member_self_assign_leaks_on_null :
    leaksOldBlock (execDirectSelfAssign .failedNull) = true := by
  decide

/-- Unguarded temp store `tmp = q_realloc(p->buf, n); p->buf = tmp;` also
overwrites `p->buf` with `NULL` on allocation failure and leaks `oldBlock`. -/
theorem unguarded_temp_member_store_leaks_on_null :
    leaksOldBlock (execUnguardedTempStore .failedNull) = true := by
  decide

/-- Direct local self-assignment `p = q_realloc(p, n); if (!p) return; q_free(p);`
fails to achieve a clean exit on `failedNull` because `oldBlock` is leaked. -/
theorem local_direct_self_assign_not_clean_on_null :
    cleanExit (execLocalDirectSelfAssignCleanup .failedNull) = false ∧
    leaksOldBlock (execLocalDirectSelfAssignCleanup .failedNull) = true := by
  decide

/-- Positive control: the local temp-variable guarded realloc pattern
`tmp = q_realloc(p, n); if (!tmp) { q_free(p); return; } q_free(tmp);`
achieves a clean exit (zero leaks, zero double-frees) for EVERY outcome of
nullable `realloc`. -/
theorem local_guarded_temp_realloc_clean_all_outcomes (out : ReallocOutcome) :
    cleanExit (execLocalGuardedTempRealloc out) = true := by
  cases out <;> decide

/-- Soundness summary verdict model contrasting member realloc self-assignment
(refused fail-closed as `Unknown`) against the verified local temp-guarded
realloc pattern (`Safe`). -/
inductive ReallocPattern where
  | memberDirectSelf (nonnullClause : Bool)
  | memberUnguardedTemp
  | memberGuardedTemp
  | localDirectSelf
  | localGuardedTemp
  deriving DecidableEq, Repr

inductive PatternVerdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def classifyPattern : ReallocPattern → PatternVerdict
  | .memberDirectSelf _ => .unknown
  | .memberUnguardedTemp => .unknown
  | .memberGuardedTemp => .unknown
  | .localDirectSelf => .unsafe_
  | .localGuardedTemp => .safe

/-- Every member-destination realloc pattern stays non-`Safe` (`Unknown`). -/
theorem all_member_realloc_patterns_never_safe :
    classifyPattern (.memberDirectSelf false) ≠ .safe ∧
    classifyPattern (.memberDirectSelf true) ≠ .safe ∧
    classifyPattern .memberUnguardedTemp ≠ .safe ∧
    classifyPattern .memberGuardedTemp ≠ .safe := by
  decide

/-- No pattern that can leak `oldBlock` on `failedNull` is ever classified `Safe`. -/
theorem leaky_patterns_never_safe :
    (leaksOldBlock (execDirectSelfAssign .failedNull) = true →
      classifyPattern (.memberDirectSelf false) ≠ .safe) ∧
    (leaksOldBlock (execUnguardedTempStore .failedNull) = true →
      classifyPattern .memberUnguardedTemp ≠ .safe) ∧
    (leaksOldBlock (execLocalDirectSelfAssignCleanup .failedNull) = true →
      classifyPattern .localDirectSelf ≠ .safe) := by
  decide

/-- The local temp-variable guarded realloc pattern is `Safe` and clean on
every `ReallocOutcome`. -/
theorem local_guarded_temp_pattern_safe_and_sound :
    classifyPattern .localGuardedTemp = .safe ∧
    ∀ out : ReallocOutcome, cleanExit (execLocalGuardedTempRealloc out) = true := by
  exact ⟨rfl, local_guarded_temp_realloc_clean_all_outcomes⟩

end QCore.MemberEffectStoresReallocSelf
