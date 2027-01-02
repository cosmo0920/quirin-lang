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

/-!
# Members set back to NULL on an existing object without object-identity discharge
(card `NULL-MEMBER-EXIT-STORE-OBJECT-IDENTITY`)

Formalizes the fail-closed conformance boundary for
`NULL-MEMBER-EXIT-STORE-OBJECT-IDENTITY` beside `QCore.NullMemberScope`
(`crates/qcore-core/src/null_member_scope.rs`,
`crates/qcore-c-gateway/src/null_deref/walk.rs`,
`crates/qcore-c-gateway/src/legacy_pointer_store.rs`,
`crates/qcore-audit/src/null_member_scope_fold.rs`).

When a program resets a pointer member to `NULL` on an existing object
(`s->ptr = 0`, an exit store such as `rd_kafka_buf_s.rkbuf_rkb` reset after
reading a response header or `mk_list.next` / `cfl_list.next` unlinked on
deletion):

1. **Object-identity boundary (`exit_store_to_distinct_object_preserves`,
   `unproved_exit_store_may_nullify_target`):**
   An exit store `.exit o'` preserves object `o`'s non-null member ONLY when
   object-identity disjointness `o' ≠ o` is established. Without a checked
   disjointness proof, `o' = o` is reachable and the exit store sets `o`'s
   member to `NULL`, breaking `readsSeeNonNull`.
2. **Stability withdrawal and persistence failure
   (`exit_store_withdraws_stable_declaration`,
   `persist_after_unproved_exit_is_none`):**
   A single unproved / NULL exit store to an existing object withdraws any
   `nonnull_member(..., ...) where quant #scope [[stable]]` declaration
   (`stableStanding examined failed = "withdrawn"`), and without stability in
   force `persist f false = none`, so a non-null fact on `s->ptr` is never
   kept across an intervening call or memory write.
3. **Custody discharge on member reset (`evalExitStoreCustody`):**
   Overwriting a member holding a live owned allocation (`s->ptr = 0`)
   without freeing or transferring custody, or overwriting a slot with
   unknown custody, MUST remain fail-closed (non-`Safe`: `Unknown` or
   `Unsafe`). Freeing the allocation before resetting (`q_free(p); p = 0`)
   or resetting an empty slot certifies `Safe`.
4. **Null-guard discipline on member dereference (`evalMemberDeref`):**
   Dereferencing `s->ptr` directly after a reset (`knownNull`), after a
   potential reset / intervening call without stability (`maybeNull` or
   `interveningCall = true, stableInForce = false`), without an explicit null
   guard, MUST remain fail-closed (non-`Safe`). Guarding the dereference with
   an explicit null check (`if (s->ptr != 0)`) certifies `Safe`.
-/

namespace QCore.NullMemberExitStoreObjId

open QCore.NullMemberScope

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / `Safe < Pending < Unknown < Unsafe`. -/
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

/-- Monotone join on the four-value verdict lattice. -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

/-! ## 2. Object-identity boundary on exit stores -/

/-- Whether an exit store's target object is proved disjoint from the scoped
use's object. -/
inductive ObjIdEvidence where
  /-- A checked proof that the exit store targets a distinct object (`o' ≠ o`). -/
  | provedDisjoint
  /-- No checked object-identity proof (target may alias `o`). -/
  | unproved
  deriving DecidableEq, Repr

/-- **Checked disjointness preserves the member:** an exit store targeting a
distinct object `o' ≠ o` leaves object `o`'s member unchanged. -/
theorem exit_store_to_distinct_object_preserves (oracle : Nat → Bool) (h : Heap)
    (o o' : Nat) (hne : o ≠ o') :
    step oracle h (.exit o') o = h o := by
  simp [step, hne]

/-- **Unproved object identity allows nullification:** when `o' = o` is not
ruled out, an exit store sets an existing non-null member of `o` to `NULL`
(`some true`). -/
theorem unproved_exit_store_may_nullify_target (oracle : Nat → Bool) (h : Heap)
    (o : Nat) (ho : h o = some false) :
    step oracle h (.exit o) o = some true := by
  simp [step, ho]

/-- **An exit store breaks a scoped read:** without object-identity
disjointness, an exit store followed by a read of `o` violates
`readsSeeNonNull`. -/
theorem exit_store_breaks_scoped_read (oracle : Nat → Bool) (h : Heap) (o : Nat)
    (ho : h o = some false) :
    ¬ readsSeeNonNull oracle o h [.exit o, .read o] := by
  simp [readsSeeNonNull, step, ho]

/-- **An exit store withdraws any stable declaration:** recording at least
one unproved / NULL exit store (`failed ≥ 1`) forces `stableStanding` to
`"withdrawn"`, never `"partly-validated"` or `"validated"`. -/
theorem exit_store_withdraws_stable_declaration (examined failed : Nat) (h : failed > 0) :
    stableStanding examined failed = "withdrawn" :=
  a_failed_store_withdraws_it examined failed h

/-- **No persistence after withdrawal:** once stability is not in force
(because an exit store withdrew or prevented the declaration), `persist`
forgets every fact across a call or memory write. -/
theorem persist_after_unproved_exit_is_none (f : Fact) :
    persist f false = none :=
  nothing_is_kept_without_stability f

/-- Whether a scoped read after an intervening potential exit store may keep
its non-null fact solely from object-identity evidence: ONLY when disjointness
is proved (`provedDisjoint`). Without a checked proof, the analysis fails
closed (`false`). -/
def canKeepAcrossExitStore : ObjIdEvidence → Bool
  | .provedDisjoint => true
  | .unproved => false

theorem unproved_obj_id_never_keeps_across_exit :
    canKeepAcrossExitStore .unproved = false :=
  rfl

/-! ## 3. Custody discharge when resetting a member to NULL -/

/-- Custody state of the pointer member `s->ptr` immediately before executing
an exit store `s->ptr = 0`. -/
inductive MemberCustody where
  /-- Slot holds no owned resource (NULL or untracked). -/
  | empty
  /-- Slot holds a live owned allocation. -/
  | liveOwned
  /-- Allocation previously held by the pointer was already freed. -/
  | freed
  /-- Custody state of the slot is unknown / unresolved. -/
  | unknownCustody
  deriving DecidableEq, Repr

/-- Verdict for resetting a pointer member to `NULL` (`s->ptr = 0`) given its
prior custody state and whether custody was discharged (e.g., freed or
transferred) before the reset. -/
def evalExitStoreCustody (custody : MemberCustody) (discharged : Bool) : AnalysisStatus :=
  match custody, discharged with
  | .empty, _ => .safe
  | .freed, true => .safe
  | .freed, false => .unknown
  | .liveOwned, true => .safe
  | .liveOwned, false => .unknown
  | .unknownCustody, _ => .unknown

/-- Resetting `s->ptr = 0` over a live owned allocation without discharging
custody is never `Safe`. -/
theorem exit_store_over_live_owned_never_safe :
    evalExitStoreCustody .liveOwned false ≠ .safe := by
  decide

/-- Resetting `s->ptr = 0` when prior custody is unknown is never `Safe`,
even if a local discharge flag is claimed. -/
theorem exit_store_over_unknown_custody_never_safe (d : Bool) :
    evalExitStoreCustody .unknownCustody d ≠ .safe := by
  cases d <;> decide

/-- Freeing a pointer before resetting it to `NULL` (`q_free(p); p = 0`)
certifies `Safe`. -/
theorem exit_store_after_free_is_safe :
    evalExitStoreCustody .freed true = .safe :=
  rfl

/-- Resetting an already-empty slot certifies `Safe`. -/
theorem exit_store_of_empty_slot_is_safe (d : Bool) :
    evalExitStoreCustody .empty d = .safe := by
  cases d <;> rfl

/-! ## 4. Null-guard discipline for dereferencing after potential exit store -/

/-- Nullness state of `s->ptr` prior to an optional intervening call and
optional null guard before dereferencing `s->ptr`. -/
inductive MemberNullState where
  | knownNonNull
  | knownNull
  | maybeNull
  deriving DecidableEq, Repr

/-- Verdict for dereferencing `s->ptr` given:
* `state`: nullness of `s->ptr` before the read;
* `guarded`: whether an explicit null check (`if (s->ptr != 0)`) immediately
  dominates the dereference with no intervening write/call;
* `stableInForce`: whether a checked `nonnull_member(..., ...) where quant
  #scope [[stable]]` declaration is in force (never true when an exit store
  exists without object-identity discharge);
* `interveningCall`: whether an intervening call or memory write occurred
  between the earlier non-null observation and the dereference. -/
def evalMemberDeref
    (state : MemberNullState)
    (guarded : Bool)
    (stableInForce : Bool)
    (interveningCall : Bool) : AnalysisStatus :=
  if guarded then
    .safe
  else
    match state with
    | .knownNull => .unsafe_
    | .maybeNull => .unknown
    | .knownNonNull =>
        if interveningCall then
          if stableInForce then .safe else .unknown
        else
          .safe

/-- Dereferencing `s->ptr` directly after `s->ptr = 0` without a guard is
never `Safe`. -/
theorem unguarded_deref_after_exit_store_never_safe
    (stableInForce interveningCall : Bool) :
    evalMemberDeref .knownNull false stableInForce interveningCall ≠ .safe := by
  cases stableInForce <;> cases interveningCall <;> decide

/-- Dereferencing `s->ptr` after an intervening call when no stable
declaration is in force (e.g., withdrawn by an exit store) without a fresh
null guard is never `Safe`. -/
theorem unguarded_deref_after_call_without_stability_never_safe
    (state : MemberNullState) :
    evalMemberDeref state false false true ≠ .safe := by
  cases state <;> decide

/-- Dereferencing a possibly-null member without a null guard is never
`Safe`. -/
theorem unguarded_deref_of_maybe_null_never_safe
    (stableInForce interveningCall : Bool) :
    evalMemberDeref .maybeNull false stableInForce interveningCall ≠ .safe := by
  cases stableInForce <;> cases interveningCall <;> decide

/-- Guarding the dereference with an explicit null check (`if (s->ptr != 0)`)
immediately before use certifies `Safe` regardless of prior potential resets. -/
theorem guarded_deref_after_potential_reset_is_safe
    (state : MemberNullState) (stableInForce interveningCall : Bool) :
    evalMemberDeref state true stableInForce interveningCall = .safe := by
  cases state <;> cases stableInForce <;> cases interveningCall <;> rfl

/-- Monotonicity: withdrawing stability (`true → false`) never turns a
non-`Safe` dereference verdict into `Safe` (it can only move `Safe` to
`Unknown`). -/
theorem removing_stability_never_admits_more
    (state : MemberNullState) (guarded interveningCall : Bool) :
    statusRank (evalMemberDeref state guarded true interveningCall) ≤
    statusRank (evalMemberDeref state guarded false interveningCall) := by
  cases state <;> cases guarded <;> cases interveningCall <;> decide

/-! ## 5. Combined exit-store + dereference conformance check -/

/-- Joint verdict combining an exit-store custody check and a subsequent
member dereference check via the four-value lattice join. -/
def evalCombined
    (custody : MemberCustody) (discharged : Bool)
    (state : MemberNullState) (guarded stableInForce interveningCall : Bool) :
    AnalysisStatus :=
  joinStatus
    (evalExitStoreCustody custody discharged)
    (evalMemberDeref state guarded stableInForce interveningCall)

/-- If either the exit-store custody check fails (undischarged live allocation)
or the member dereference is unguarded after a potential reset, the combined
verdict is never `Safe`. -/
theorem combined_undischarged_exit_never_safe
    (state : MemberNullState) (guarded stableInForce interveningCall : Bool) :
    evalCombined .liveOwned false state guarded stableInForce interveningCall ≠ .safe := by
  cases state <;> cases guarded <;> cases stableInForce <;> cases interveningCall <;> decide

/-- Concrete conformance witness exercising the negative fail-closed controls
and positive controls of `NULL-MEMBER-EXIT-STORE-OBJECT-IDENTITY`. -/
theorem concrete_null_member_exit_store_obj_id_witness :
    -- Negative controls:
    -- 1. Unproved object identity cannot keep across an exit store.
    canKeepAcrossExitStore .unproved = false ∧
    -- 2. An exit store withdraws a stable member declaration.
    stableStanding 2 1 = "withdrawn" ∧
    -- 3. Without stability, persistence forgets non-null facts.
    persist .nonNull false = none ∧
    -- 4. Resetting s->ptr = 0 over live owned allocation without freeing stays non-Safe.
    evalExitStoreCustody .liveOwned false = .unknown ∧
    -- 5. Unguarded deref directly after s->ptr = 0 stays non-Safe (Unsafe).
    evalMemberDeref .knownNull false false false = .unsafe_ ∧
    -- 6. Unguarded deref after intervening call without stability stays non-Safe (Unknown).
    evalMemberDeref .knownNonNull false false true = .unknown ∧
    -- Positive controls:
    -- 7. Freeing before reset (q_free(p); p = 0) certifies Safe.
    evalExitStoreCustody .freed true = .safe ∧
    -- 8. Explicit null guard before deref after potential reset certifies Safe.
    evalMemberDeref .maybeNull true false true = .safe ∧
    -- 9. Combined safe workflow (empty/freed + guarded deref) certifies Safe.
    evalCombined .freed true .maybeNull true false true = .safe := by
  decide

end QCore.NullMemberExitStoreObjId
