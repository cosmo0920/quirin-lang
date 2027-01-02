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

import QCore.NullMemberScope
import QCore.NullMemberWholeObject
import QCore.NullMemberPremise

/-!
# Stable-member census fail-closed admission (card NULL-MEMBER-STABLE-CENSUS)

Conformance parity model for gateway rules 14x–14z across
`crates/qcore-c-gateway/src/null_deref/scope.rs` (`declared_stable_and_scopes`,
`persistable_key`, `member_fact_premises`),
`crates/qcore-c-gateway/src/null_deref/walk.rs` (`stable_member_of_key`,
`stable_member`, `memory_written`, `store`),
`crates/qcore-core/src/null_member_scope.rs` (`persist`, `stable_standing`),
and `crates/qcore-audit/src/null_member_scope_fold.rs` (`store_counts`,
`withdrawals`).

## What is modelled

1. **Explicit `(tag, field)` stable registry** (`MemberId`, `StableDecl`,
   `mergeDecl`, `lookupDecl`, `isStableInForce`):
   - A memory-field member `(tag, field)` is in force iff an explicit
     `nonnull_member(TAG, FIELD) where quant #scope [[stable]]` declaration
     names that exact `(tag, field)` pair and is not held (`held = false`).
   - When two hosts declare the same `(tag, field)`, a hold on either host
     holds the merged declaration (fail-closed, mirroring
     `scope::declared_stable_and_scopes`).
   - Undeclared members — including the 13 census candidate field names
     (`elems`, `partitions`, `map`, `cluster`, `topics`, `rk_cgrp`,
     `tqh_last`, `rkcg_group_id`, `rkgm_assignment`, `msetr_rkb`, `broker`,
     `tqe_prev`, `rk`) when only `rd_kafka_broker_s.rkb_rk` is declared —
     are never in force.
   - Matching is exact on both `tag` and `field`: declaring `TAG1.FIELD`
     never admits `TAG2.FIELD` or `TAG1.OTHER`.
2. **Persistable key gate & call persistence** (`PathKey`, `isPersistableKey`,
   `persistAcrossCall`):
   - Only a single dereference of a tracked local/formal (`t:ID^.FIELD`)
     carries a `NonNull` fact across an intervening call or memory write,
     and only when `isStableInForce` holds for `(tag, field)`.
   - Non-persistable paths (global/memory base, nested dereference, value
     member) and non-`NonNull` facts (`null`, `maybe`) are always forgotten.
3. **End-to-end verdict with premises and store checks** (`Verdict`,
   `evaluateMemberCallDeref`):
   - Discharges a post-call dereference of `V->FIELD` to `Verdict.safe` ONLY
     when: (a) the path key is persistable, (b) `(tag, field)` is explicitly
     declared stable and unheld, (c) every named premise on the declaration
     holds, (d) the store check records zero failed stores for the member
     (no unproved assignment, exit store, or whole-object write), and (e) the
     fact is `nonNull` both before the call and after any post-call mutation.
   - Otherwise fails closed to `Verdict.unknown` (or `Verdict.unsafe` on a
     direct null mutation before dereference), never `Verdict.safe`.

## What is proved

* `undeclared_member_not_in_force`, `held_member_not_in_force`;
* `mergeDecl_held_left_is_held`, `mergeDecl_held_right_is_held`;
* `different_tag_not_admitted`, `different_field_not_admitted`;
* `non_persistable_key_never_persists`,
  `undeclared_member_never_persists_across_call`,
  `held_member_never_persists_across_call`;
* `undeclared_member_never_safe`, `held_member_never_safe`,
  `unheld_premise_failure_never_safe`,
  `exit_or_unproved_store_withdraws_and_never_safe`,
  `whole_object_write_withdraws_and_never_safe`,
  `direct_mutation_before_deref_never_safe`;
* `safe_implies_declared_unheld_premises_and_no_failed_stores`;
* `rkb_rk_only_census_rejects_all_undeclared_candidates` (concrete witness
  over all 13 census candidate fields when only `rd_kafka_broker_s.rkb_rk`
  is declared).
-/

namespace QCore.NullMemberStableCensus

open QCore.NullMemberScope
open QCore.NullMemberWholeObject

/-! ## Member identity and explicit stable-member registry -/

/-- A struct member identified by its record tag and field name. -/
structure MemberId where
  tag : String
  field : String
  deriving DecidableEq, Repr

/-- A declared stable member (`nonnull_member(TAG, FIELD) where quant #scope [[stable]]`). -/
structure StableDecl where
  member : MemberId
  held : Bool
  premises : List String
  deriving DecidableEq, Repr

/-- Merge two host declarations for the same `(tag, field)`: held when either
host is held, and premises are unioned (`scope::declared_stable_and_scopes` +
`member_fact_premises`). -/
def mergeDecl (a b : StableDecl) : StableDecl :=
  { member := a.member
    held := a.held || b.held
    premises := a.premises ++ b.premises }

theorem mergeDecl_held_left_is_held (a b : StableDecl) (h : a.held = true) :
    (mergeDecl a b).held = true := by
  simp [mergeDecl, h]

theorem mergeDecl_held_right_is_held (a b : StableDecl) (h : b.held = true) :
    (mergeDecl a b).held = true := by
  simp [mergeDecl, h]

/-- Fold all declarations in `env` matching `m` by `mergeDecl`.
Returns `none` when `m` is undeclared. -/
def lookupDecl (env : List StableDecl) (m : MemberId) : Option StableDecl :=
  env.foldl
    (fun acc d =>
      if d.member == m then
        match acc with
        | none => some d
        | some existing => some (mergeDecl existing d)
      else acc)
    none

/-- A member is in force iff it is declared in `env` and no host holds it. -/
def isStableInForce (env : List StableDecl) (m : MemberId) : Bool :=
  match lookupDecl env m with
  | some d => !d.held
  | none => false

private theorem foldl_lookupDecl_none (env : List StableDecl) (m : MemberId)
    (h : ∀ d ∈ env, d.member ≠ m) :
    env.foldl
      (fun acc d =>
        if d.member == m then
          match acc with
          | none => some d
          | some existing => some (mergeDecl existing d)
        else acc)
      none = none := by
  induction env with
  | nil => rfl
  | cons d rest ih =>
      have hne : d.member ≠ m := h d (List.mem_cons_self ..)
      have hbeq : (d.member == m) = false := beq_false_of_ne hne
      simp only [List.foldl_cons, hbeq, Bool.false_eq_true, ↓reduceIte]
      exact ih (fun x hx => h x (List.mem_cons_of_mem d hx))

private theorem foldl_lookupDecl_preserves_held (env : List StableDecl) (m : MemberId)
    (acc : StableDecl) (hheld : acc.held = true) :
    ∃ res,
      env.foldl
        (fun acc d =>
          if d.member == m then
            match acc with
            | none => some d
            | some existing => some (mergeDecl existing d)
          else acc)
        (some acc) = some res ∧ res.held = true := by
  induction env generalizing acc with
  | nil => exact ⟨acc, rfl, hheld⟩
  | cons d rest ih =>
      simp only [List.foldl_cons]
      by_cases hEq : (d.member == m) = true
      · simp only [hEq, ↓reduceIte]
        exact ih (mergeDecl acc d) (mergeDecl_held_left_is_held acc d hheld)
      · simp only [hEq, Bool.false_eq_true, ↓reduceIte]
        exact ih acc hheld

private theorem foldl_lookupDecl_held_mem (env : List StableDecl) (m : MemberId)
    (acc : Option StableDecl) (d : StableDecl)
    (hd : d ∈ env) (hm : d.member = m) (hheld : d.held = true) :
    ∃ res,
      env.foldl
        (fun acc d =>
          if d.member == m then
            match acc with
            | none => some d
            | some existing => some (mergeDecl existing d)
          else acc)
        acc = some res ∧ res.held = true := by
  induction env generalizing acc with
  | nil => cases hd
  | cons x rest ih =>
      simp only [List.foldl_cons]
      rcases List.mem_cons.mp hd with rfl | hrest
      · have hbeq : (d.member == m) = true := beq_iff_eq.mpr hm
        simp only [hbeq, ↓reduceIte]
        cases acc with
        | none => exact foldl_lookupDecl_preserves_held rest m d hheld
        | some existing =>
            exact foldl_lookupDecl_preserves_held rest m (mergeDecl existing d)
              (mergeDecl_held_right_is_held existing d hheld)
      · split
        · exact ih _ hrest
        · exact ih _ hrest

/-- **Undeclared members are never in force.** -/
theorem undeclared_member_not_in_force (env : List StableDecl) (m : MemberId)
    (h : ∀ d ∈ env, d.member ≠ m) :
    isStableInForce env m = false := by
  unfold isStableInForce lookupDecl
  rw [foldl_lookupDecl_none env m h]

/-- **Any held declaration for `m` prevents `m` from being in force**
(even if another host declares `m` unheld). -/
theorem held_member_not_in_force (env : List StableDecl) (m : MemberId) (d : StableDecl)
    (hd : d ∈ env) (hm : d.member = m) (hheld : d.held = true) :
    isStableInForce env m = false := by
  unfold isStableInForce lookupDecl
  obtain ⟨res, hres, hresHeld⟩ := foldl_lookupDecl_held_mem env m none d hd hm hheld
  rw [hres]
  simp [hresHeld]

/-- Declaring `(tagA, field)` never admits `(tagB, field)` for `tagA ≠ tagB`. -/
theorem different_tag_not_admitted (tagA tagB field : String) (held : Bool)
    (premises : List String) (hne : tagA ≠ tagB) :
    isStableInForce [⟨⟨tagA, field⟩, held, premises⟩] ⟨tagB, field⟩ = false := by
  apply undeclared_member_not_in_force
  intro d hd
  rcases List.mem_singleton.mp hd with rfl
  intro heq
  exact hne (congrArg MemberId.tag heq)

/-- Declaring `(tag, fieldA)` never admits `(tag, fieldB)` for `fieldA ≠ fieldB`. -/
theorem different_field_not_admitted (tag fieldA fieldB : String) (held : Bool)
    (premises : List String) (hne : fieldA ≠ fieldB) :
    isStableInForce [⟨⟨tag, fieldA⟩, held, premises⟩] ⟨tag, fieldB⟩ = false := by
  apply undeclared_member_not_in_force
  intro d hd
  rcases List.mem_singleton.mp hd with rfl
  intro heq
  exact hne (congrArg MemberId.field heq)

/-! ## Persistable path keys and persistence across calls -/

/-- Path key shapes mirroring `scope::persistable_key`. -/
inductive PathKey where
  /-- `t:ID^.FIELD`: one dereference of a tracked local or formal. -/
  | trackedSingleDeref (varId : String) (member : MemberId)
  /-- `g:ID^.FIELD`: dereference of an untracked / global / address-taken variable. -/
  | untrackedBase (varId : String) (member : MemberId)
  /-- `t:ID^.A^.B`: nested pointer dereference. -/
  | nestedDeref (varId : String) (outer : MemberId) (inner : MemberId)
  /-- `t:ID.FIELD` or `t:ID^`: not a single-arrow member access. -/
  | nonArrow
  deriving DecidableEq, Repr

/-- `scope::persistable_key`: only `trackedSingleDeref` may persist. -/
def persistableMember : PathKey → Option MemberId
  | .trackedSingleDeref _ m => some m
  | .untrackedBase _ _ => none
  | .nestedDeref _ _ _ => none
  | .nonArrow => none

/-- `walk::memory_written` + `walk::stable_member_of_key` + `null_member_scope::persist`. -/
def persistAcrossCall (env : List StableDecl) (key : PathKey) (f : Fact) : Option Fact :=
  match persistableMember key with
  | some m => persist f (isStableInForce env m)
  | none => none

/-- Non-persistable path keys never retain facts across a call. -/
theorem non_persistable_key_never_persists (env : List StableDecl) (key : PathKey) (f : Fact)
    (h : persistableMember key = none) :
    persistAcrossCall env key f = none := by
  simp [persistAcrossCall, h]

/-- Undeclared members never persist across a call. -/
theorem undeclared_member_never_persists_across_call (env : List StableDecl)
    (varId : String) (m : MemberId) (f : Fact)
    (h : ∀ d ∈ env, d.member ≠ m) :
    persistAcrossCall env (.trackedSingleDeref varId m) f = none := by
  simp [persistAcrossCall, persistableMember, undeclared_member_not_in_force env m h,
    nothing_is_kept_without_stability]

/-- Held stable members never persist across a call. -/
theorem held_member_never_persists_across_call (env : List StableDecl)
    (varId : String) (m : MemberId) (f : Fact) (d : StableDecl)
    (hd : d ∈ env) (hm : d.member = m) (hheld : d.held = true) :
    persistAcrossCall env (.trackedSingleDeref varId m) f = none := by
  simp [persistAcrossCall, persistableMember,
    held_member_not_in_force env m d hd hm hheld,
    nothing_is_kept_without_stability]

/-! ## Store census, premises, mutation, and verdict soundness -/

/-- Four-value null-deref verdict (spec §L21.2). -/
inductive CensusVerdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Direct mutation of `V->FIELD` between the call and the dereference. -/
inductive PostCallMutation where
  | none
  | assignedNonNull
  | assignedNull
  | assignedMaybe
  deriving DecidableEq, Repr

/-- Whether all premises of a declaration hold under `premiseHolds`. -/
def allPremisesHold (premiseHolds : String → Bool) (d : StableDecl) : Bool :=
  d.premises.all premiseHolds

/-- End-to-end verdict of dereferencing `V->FIELD` after an intervening call
(when the member is checked under `env`, `premiseHolds`, and recorded `stores`).
- A direct post-call assignment of `NULL` yields `Verdict.unsafe`.
- A direct post-call assignment of a possibly-null value yields `Verdict.unknown`.
- A direct post-call assignment of a proved non-null value yields `Verdict.safe`
  without needing stability across the call.
- Otherwise (`PostCallMutation.none`), the fact survives the call and
  discharges to `Verdict.safe` ONLY when:
  1. `persistAcrossCall env key preCallFact = some .nonNull`,
  2. `lookupDecl env m = some d` with `allPremisesHold premiseHolds d = true`,
  3. The store check over `stores` has zero failed stores
     (`failedCount .stable stores = 0`, so `stableStanding` is not `"withdrawn"`).
  Otherwise it fails closed to `Verdict.unknown`. -/
def evaluateMemberCallDeref
    (env : List StableDecl)
    (premiseHolds : String → Bool)
    (key : PathKey)
    (preCallFact : Fact)
    (postMut : PostCallMutation)
    (stores : List (Kind × Outcome × Bool)) : CensusVerdict :=
  match postMut with
  | .assignedNull => .unsafeVerdict
  | .assignedMaybe => .unknown
  | .assignedNonNull => .safe
  | .none =>
      match persistableMember key with
      | none => .unknown
      | some m =>
          match persistAcrossCall env key preCallFact, lookupDecl env m with
          | some .nonNull, some d =>
              if allPremisesHold premiseHolds d && failedCount .stable stores == 0 then
                .safe
              else
                .unknown
          | _, _ => .unknown

/-- **Undeclared member never discharges to `Safe` across a call.** -/
theorem undeclared_member_never_safe
    (env : List StableDecl) (premiseHolds : String → Bool)
    (varId : String) (m : MemberId) (preCallFact : Fact)
    (stores : List (Kind × Outcome × Bool))
    (h : ∀ d ∈ env, d.member ≠ m) :
    evaluateMemberCallDeref env premiseHolds (.trackedSingleDeref varId m)
      preCallFact .none stores = .unknown := by
  simp [evaluateMemberCallDeref, persistableMember,
    undeclared_member_never_persists_across_call env varId m preCallFact h]

/-- **Held stable declaration never discharges to `Safe` across a call.** -/
theorem held_member_never_safe
    (env : List StableDecl) (premiseHolds : String → Bool)
    (varId : String) (m : MemberId) (preCallFact : Fact)
    (stores : List (Kind × Outcome × Bool))
    (d : StableDecl) (hd : d ∈ env) (hm : d.member = m) (hheld : d.held = true) :
    evaluateMemberCallDeref env premiseHolds (.trackedSingleDeref varId m)
      preCallFact .none stores = .unknown := by
  simp [evaluateMemberCallDeref, persistableMember,
    held_member_never_persists_across_call env varId m preCallFact d hd hm hheld]

/-- **A failing premise on the stable declaration never discharges to `Safe`.** -/
theorem unheld_premise_failure_never_safe
    (env : List StableDecl) (premiseHolds : String → Bool)
    (key : PathKey) (m : MemberId) (d : StableDecl) (preCallFact : Fact)
    (stores : List (Kind × Outcome × Bool))
    (hkey : persistableMember key = some m)
    (hlook : lookupDecl env m = some d)
    (p : String) (hp : p ∈ d.premises) (hfail : premiseHolds p = false) :
    evaluateMemberCallDeref env premiseHolds key preCallFact .none stores ≠ .safe := by
  have hall : allPremisesHold premiseHolds d = false := by
    unfold allPremisesHold
    cases h : d.premises.all premiseHolds with
    | false => rfl
    | true =>
        have := List.all_eq_true.mp h p hp
        rw [hfail] at this
        cases this
  unfold evaluateMemberCallDeref
  simp only [hkey, hlook]
  cases persistAcrossCall env key preCallFact with
  | none => simp
  | some f =>
      cases f with
      | nonNull => simp [hall]
      | null => simp
      | maybe => simp

/-- **An unproved or exit assignment store withdraws the stable member and
prevents `Safe`.** -/
theorem exit_or_unproved_store_withdraws_and_never_safe
    (env : List StableDecl) (premiseHolds : String → Bool)
    (key : PathKey) (preCallFact : Fact)
    (stores : List (Kind × Outcome × Bool))
    (o : Outcome) (r : Bool) (hnot : discharged o = false)
    (hmem : (Kind.assignment, o, r) ∈ stores) :
    evaluateMemberCallDeref env premiseHolds key preCallFact .none stores ≠ .safe := by
  have hcount : count .stable .assignment o r = .failed := by
    simp [count, hnot]
  have hpos : failedCount .stable stores > 0 := by
    induction stores with
    | nil => cases hmem
    | cons s rest ih =>
        rcases List.mem_cons.mp hmem with hhead | htail
        · subst hhead; simp only [failedCount, hcount, ite_true]; omega
        · have := ih htail; simp only [failedCount]; omega
  have hne0 : (failedCount .stable stores == 0) = false := by
    simp only [beq_eq_false_iff_ne]
    omega
  unfold evaluateMemberCallDeref
  cases persistableMember key with
  | none => simp
  | some m =>
      cases persistAcrossCall env key preCallFact with
      | none => simp
      | some f =>
          cases f with
          | null => simp
          | maybe => simp
          | nonNull =>
              cases hlook : lookupDecl env m with
              | none => simp [hlook]
              | some d => simp [hlook, hne0]

/-- **A whole-object write withdraws the stable member and prevents `Safe`.** -/
theorem whole_object_write_withdraws_and_never_safe
    (env : List StableDecl) (premiseHolds : String → Bool)
    (key : PathKey) (preCallFact : Fact)
    (stores : List (Kind × Outcome × Bool))
    (o : Outcome) (r : Bool)
    (hmem : (Kind.wholeObject, o, r) ∈ stores) :
    evaluateMemberCallDeref env premiseHolds key preCallFact .none stores ≠ .safe := by
  have hpos : failedCount .stable stores > 0 :=
    failed_count_pos_of_whole_object .stable stores o r hmem
  have hne0 : (failedCount .stable stores == 0) = false := by
    simp only [beq_eq_false_iff_ne]
    omega
  unfold evaluateMemberCallDeref
  cases persistableMember key with
  | none => simp
  | some m =>
      cases persistAcrossCall env key preCallFact with
      | none => simp
      | some f =>
          cases f with
          | null => simp
          | maybe => simp
          | nonNull =>
              cases hlook : lookupDecl env m with
              | none => simp [hlook]
              | some d => simp [hlook, hne0]

/-- **Direct mutation to NULL or maybe-null before dereference is never `Safe`.** -/
theorem direct_mutation_before_deref_never_safe
    (env : List StableDecl) (premiseHolds : String → Bool)
    (key : PathKey) (preCallFact : Fact)
    (stores : List (Kind × Outcome × Bool)) :
    evaluateMemberCallDeref env premiseHolds key preCallFact .assignedNull stores = .unsafeVerdict ∧
    evaluateMemberCallDeref env premiseHolds key preCallFact .assignedMaybe stores = .unknown := by
  constructor <;> rfl

/-- **Complete soundness characterization**: a post-call dereference (without
a direct non-null reassignment) evaluates to `Safe` ONLY if the path key is
persistable, the member is explicitly declared stable and unheld, the pre-call
fact was `nonNull`, every named premise holds, and zero stores failed. -/
theorem safe_implies_declared_unheld_premises_and_no_failed_stores
    (env : List StableDecl) (premiseHolds : String → Bool)
    (key : PathKey) (preCallFact : Fact)
    (stores : List (Kind × Outcome × Bool))
    (hsafe : evaluateMemberCallDeref env premiseHolds key preCallFact .none stores = .safe) :
    ∃ (m : MemberId) (d : StableDecl),
      persistableMember key = some m ∧
      lookupDecl env m = some d ∧
      d.held = false ∧
      preCallFact = .nonNull ∧
      allPremisesHold premiseHolds d = true ∧
      failedCount .stable stores = 0 := by
  unfold evaluateMemberCallDeref at hsafe
  cases hkey : persistableMember key with
  | none => simp [hkey] at hsafe
  | some m =>
      simp only [hkey] at hsafe
      cases hper : persistAcrossCall env key preCallFact with
      | none => simp [hper] at hsafe
      | some f =>
          cases f with
          | null => simp [hper] at hsafe
          | maybe => simp [hper] at hsafe
          | nonNull =>
              cases hlook : lookupDecl env m with
              | none => simp [hper, hlook] at hsafe
              | some d =>
                  simp only [hper, hlook] at hsafe
                  split at hsafe
                  · rename_i hcond
                    simp only [Bool.and_eq_true, beq_iff_eq] at hcond
                    have hper' : persist preCallFact (isStableInForce env m) = some .nonNull := by
                      simpa [persistAcrossCall, hkey] using hper
                    have ⟨hpre, hforce, _⟩ := a_kept_fact_is_non_null preCallFact .nonNull _ hper'
                    have hheld : d.held = false := by
                      unfold isStableInForce at hforce
                      rw [hlook] at hforce
                      cases hh : d.held <;> simp_all
                    exact ⟨m, d, rfl, hlook, hheld, hpre, hcond.1, hcond.2⟩
                  · cases hsafe

/-! ## Concrete census witness (`rkb_rk` declared; 13 census candidates undeclared) -/

/-- The single declared stable member on `rd_kafka_broker_s` in the baseline
census (`NULL-MEMBER-INVARIANT-SCOPE`). -/
def rkbRkOnlyEnv : List StableDecl :=
  [{ member := ⟨"rd_kafka_broker_s", "rkb_rk"⟩
     held := false
     premises := ["no_plugin"] }]

/-- The 13 memory-field candidate names from `NULL-MEMBER-STABLE-CENSUS`. -/
def undeclaredCensusCandidates : List MemberId :=
  [ ⟨"rd_kafka_broker_s", "elems"⟩
  , ⟨"rd_kafka_broker_s", "partitions"⟩
  , ⟨"rd_kafka_broker_s", "map"⟩
  , ⟨"rd_kafka_broker_s", "cluster"⟩
  , ⟨"rd_kafka_broker_s", "topics"⟩
  , ⟨"rd_kafka_broker_s", "rk_cgrp"⟩
  , ⟨"rd_kafka_broker_s", "tqh_last"⟩
  , ⟨"rd_kafka_broker_s", "rkcg_group_id"⟩
  , ⟨"rd_kafka_broker_s", "rkgm_assignment"⟩
  , ⟨"rd_kafka_broker_s", "msetr_rkb"⟩
  , ⟨"rd_kafka_broker_s", "broker"⟩
  , ⟨"rd_kafka_broker_s", "tqe_prev"⟩
  , ⟨"rd_kafka_broker_s", "rk"⟩
  , ⟨"other_broker_s", "rkb_rk"⟩
  ]

/-- When only `rd_kafka_broker_s.rkb_rk` is declared stable, it is in force
and discharges to `Safe` when its premise holds and no store fails, while all
13 undeclared census candidates and `other_broker_s.rkb_rk` fail closed to
`Unknown`. -/
theorem rkb_rk_only_census_rejects_all_undeclared_candidates :
    evaluateMemberCallDeref rkbRkOnlyEnv (fun _ => true)
      (.trackedSingleDeref "b" ⟨"rd_kafka_broker_s", "rkb_rk"⟩)
      .nonNull .none [(.assignment, .proved, false), (.initializer, .violation, false)] = .safe ∧
    undeclaredCensusCandidates.all (fun m =>
      evaluateMemberCallDeref rkbRkOnlyEnv (fun _ => true)
        (.trackedSingleDeref "b" m) .nonNull .none [] == .unknown) = true := by
  decide

end QCore.NullMemberStableCensus
