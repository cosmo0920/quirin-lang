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

import QCore.MemberPathUnitHelpers

/-!
# Member-path body verification across indirect and external calls (card MEMBER-PATH-STATES-THROUGH-INDIRECT-AND-EXTERNAL-CALLS)

Extends `QCore.MemberPathUnitHelpers` with explicit call classification
(`CallKind`: unit `static` helper, indirect call, external call, non-`static`
unit call), view reachability (`View`: whole formal, subobject address, or
non-reaching member value), and body-proof standing (`Standing`: `validated`
vs `assumption`) matching `crates/qcore-c-gateway/src/member_path_reading.rs`,
`member_path_check.rs`, and `legacy_callback_route.rs`.

* **Soundness (`aexec_sound`).** Every concrete execution's final member
  reading is admitted by the abstract reading for every fuel bound. Hence
  validated `#released`/`#moved` paths read null, validated `{V, #kept}` paths
  read untouched or null, and validated `#stale`/`#kept` paths remain
  untouched on every concrete run.
* **Fail-closed refusal for unfollowed indirect and external calls.**
  An indirect call (`cbs->parse(op)`, `cbs->partial_response(fanout, op)`),
  an external call (`rd_list_move(&dst, &op->args)`), or a non-`static` call
  that receives a view reaching a stated member path is never followed: it
  havocs the path (`other := true`), establishes no member-path state, keeps
  standing at `Standing.assumption`, and refuses body-proof promotion — even
  when preceded by a null store or invoked inside a followed `static` helper.
  For `#stale`/`#kept` states, even a subsequent null test cannot heal the
  havoc (`indirect_or_external_call_followed_by_null_test_refuses_stale`).
* **Positive controls.** A call passing a non-reaching view (a disjoint
  subobject address or a member's value) preserves the path's abstract state,
  and a `static` unit helper with fuel left that clears the path validates
  and promotes.
-/

namespace QCore.MemberPathIndirectExternal

open QCore.MemberPathUnitHelpers

/-- Classification of a call site in rule 30's body reading. -/
inductive CallKind where
  | staticHelper (f : Nat)
  | indirect
  | external
  | nonStatic
  deriving DecidableEq, Repr

/-- Whether a call kind is followed at the given frame fuel. -/
def isFollowed : CallKind → Nat → Bool
  | .staticHelper _, _ + 1 => true
  | _, _ => false

/-- The view of the formal passed in a call argument. -/
inductive View where
  | whole
  | subobject (reaches : Bool)
  | memberValue
  deriving DecidableEq, Repr

/-- Whether a passed view may reach the stated member path
(Rust `Reader::reached` / `related`). -/
def View.reachesPath : View → Bool
  | .whole => true
  | .subobject r => r
  | .memberValue => false

/-- Statements of rule 30's path reading with explicit call kinds and views. -/
inductive Stmt where
  | skip
  | storeNull
  | storeOther
  | testNull
  | testNonNull
  | seq (a b : Stmt)
  | choice (a b : Stmt)
  | call (kind : CallKind) (view : View)
  deriving Repr

/-- Concrete big-step semantics over one stated member path. -/
inductive Exec (body : Nat → Stmt) : Stmt → Conc → Conc → Prop where
  | skip (c : Conc) : Exec body .skip c c
  | storeNull (c : Conc) : Exec body .storeNull c (.written true)
  | storeOther (c : Conc) (b : Bool) : Exec body .storeOther c (.written b)
  | testNullUntouched : Exec body .testNull (.untouched true) (.untouched true)
  | testNullWritten : Exec body .testNull (.written true) (.written true)
  | testNonNullUntouched : Exec body .testNonNull (.untouched false) (.untouched false)
  | testNonNullWritten : Exec body .testNonNull (.written false) (.written false)
  | seq {a b : Stmt} {c c' c'' : Conc} :
      Exec body a c c' → Exec body b c' c'' → Exec body (.seq a b) c c''
  | choiceLeft {a b : Stmt} {c c' : Conc} : Exec body a c c' → Exec body (.choice a b) c c'
  | choiceRight {a b : Stmt} {c c' : Conc} : Exec body b c c' → Exec body (.choice a b) c c'
  | callDisjoint {k : CallKind} {view : View} (h : view.reachesPath = false) (c : Conc) :
      Exec body (.call k view) c c
  | callStatic {f : Nat} {view : View} (h : view.reachesPath = true) {c c' : Conc} :
      Exec body (body f) c c' → Exec body (.call (.staticHelper f) view) c c'
  | callUnfollowedKeeps {k : CallKind} {view : View}
      (hk : ∀ f, k ≠ .staticHelper f) (hr : view.reachesPath = true) (c : Conc) :
      Exec body (.call k view) c c
  | callUnfollowedWrites {k : CallKind} {view : View}
      (hk : ∀ f, k ≠ .staticHelper f) (hr : view.reachesPath = true) (c : Conc) (b : Bool) :
      Exec body (.call k view) c (.written b)

/-- Abstract execution (Rust `Reader::call` + `Reader::followed`). -/
def aexec (body : Nat → Stmt) : Nat → Stmt → Vals → Vals
  | _, .skip, v => v
  | _, .storeNull, _ => ⟨false, false, true, false⟩
  | _, .storeOther, v => havoc v
  | _, .testNull, v => refineNull v
  | _, .testNonNull, v => refineNonNull v
  | fuel, .seq a b, v => aexec body fuel b (aexec body fuel a v)
  | fuel, .choice a b, v => (aexec body fuel a v).join (aexec body fuel b v)
  | fuel, .call kind view, v =>
      if view.reachesPath then
        match kind, fuel with
        | .staticHelper f, n + 1 => aexec body n (body f) v
        | _, _ => havoc v
      else
        v
termination_by fuel s => (fuel, sizeOf s)

/-- A run that ends untouched started from the same untouched reading. -/
theorem untouched_end_is_entry (body : Nat → Stmt) {s : Stmt} {c c' : Conc}
    (h : Exec body s c c') : ∀ n, c' = .untouched n → c = .untouched n := by
  induction h with
  | skip => intro n h; exact h
  | storeNull => intro n h; cases h
  | storeOther => intro n h; cases h
  | testNullUntouched => intro n h; exact h
  | testNullWritten => intro n h; exact h
  | testNonNullUntouched => intro n h; exact h
  | testNonNullWritten => intro n h; exact h
  | seq _ _ iha ihb => intro n h; exact iha n (ihb n h)
  | choiceLeft _ ih => intro n h; exact ih n h
  | choiceRight _ ih => intro n h; exact ih n h
  | callDisjoint => intro n h; exact h
  | callStatic _ _ ih => intro n h; exact ih n h
  | callUnfollowedKeeps => intro n h; exact h
  | callUnfollowedWrites => intro n h; cases h

/-- **Soundness**: every concrete run's final reading is admitted by the
abstract reading, for every fuel bound. -/
theorem aexec_sound (body : Nat → Stmt) {s : Stmt} {c c' : Conc}
    (h : Exec body s c c') : ∀ (fuel : Nat) (v : Vals), admits v c = true →
      admits (aexec body fuel s v) c' = true := by
  induction h with
  | skip c => intro fuel v hv; simpa [aexec] using hv
  | storeNull c => intro fuel v _; simp [aexec, admits]
  | storeOther c b => intro fuel v _; simpa [aexec] using admits_havoc_written v b
  | testNullUntouched => intro fuel v hv; simp_all [aexec, admits, refineNull]
  | testNullWritten => intro fuel v hv; simp_all [aexec, admits, refineNull]
  | testNonNullUntouched => intro fuel v hv; simp_all [aexec, admits, refineNonNull]
  | testNonNullWritten => intro fuel v hv; simp_all [aexec, admits, refineNonNull]
  | seq _ _ iha ihb => intro fuel v hv; simpa [aexec] using ihb fuel _ (iha fuel v hv)
  | choiceLeft _ ih =>
      intro fuel v hv; simpa [aexec] using admits_join_left _ _ _ (ih fuel v hv)
  | choiceRight _ ih =>
      intro fuel v hv; simpa [aexec] using admits_join_right _ _ _ (ih fuel v hv)
  | callDisjoint hd c =>
      intro fuel v hv; unfold aexec; simp [hd, hv]
  | @callStatic f view hr c c' hb ih =>
      intro fuel v hv
      cases fuel with
      | zero =>
          cases c' with
          | untouched n =>
              have hc := untouched_end_is_entry body hb n rfl
              subst hc
              simpa [aexec, hr] using admits_havoc_keeps v _ hv
          | written n => simpa [aexec, hr] using admits_havoc_written v n
      | succ n => simpa [aexec, hr] using ih n v hv
  | @callUnfollowedKeeps k view hk hr c =>
      intro fuel v hv
      cases k with
      | staticHelper f => exact absurd rfl (hk f)
      | indirect => simpa [aexec, hr] using admits_havoc_keeps v c hv
      | external => simpa [aexec, hr] using admits_havoc_keeps v c hv
      | nonStatic => simpa [aexec, hr] using admits_havoc_keeps v c hv
  | @callUnfollowedWrites k view hk hr c b =>
      intro fuel v _
      cases k with
      | staticHelper f => exact absurd rfl (hk f)
      | indirect => simpa [aexec, hr] using admits_havoc_written v b
      | external => simpa [aexec, hr] using admits_havoc_written v b
      | nonStatic => simpa [aexec, hr] using admits_havoc_written v b

/-- The three member-path state classes checked by `establishes`. -/
inductive PathStateKind where
  | must   -- `#released` or `#moved` (non-maybe)
  | set    -- `{#released, #kept}` or `{#moved, #kept}`
  | stale  -- `#stale` or `#kept`
  deriving DecidableEq, Repr

/-- Rust `member_path_reading::establishes`. -/
def establishesState (kind : PathStateKind) (v : Vals) (stored : Bool) : Bool :=
  match kind with
  | .must => establishesMust v
  | .set => establishesSet v && stored
  | .stale => establishesStale v

/-- Rust `member_path_check::Standing`. -/
inductive Standing where
  | validated
  | assumption
  deriving DecidableEq, Repr

/-- Body-check standing for one stated path at an exit. -/
def standingOf (kind : PathStateKind) (v : Vals) (stored : Bool) : Standing :=
  if establishesState kind v stored then .validated else .assumption

/-- Rust `legacy_callback_route`: rule 30 body proof is promoted only when
standing is `Standing.validated`. -/
def promotesBodyProof : Standing → Bool
  | .validated => true
  | .assumption => false

/-- A validated must path reads null on every concrete run. -/
theorem validated_must_reads_null (body : Nat → Stmt) (s : Stmt) (fuel : Nat)
    (v : Vals) (stored : Bool) (c c' : Conc) (hrun : Exec body s c c')
    (hv : admits v c = true)
    (hval : standingOf .must (aexec body fuel s v) stored = .validated) :
    readsNull c' = true := by
  have hest : establishesMust (aexec body fuel s v) = true := by
    unfold standingOf establishesState at hval
    split at hval <;> simp_all
  have ha := aexec_sound body hrun fuel v hv
  generalize aexec body fuel s v = w at ha hest
  cases c' with
  | untouched n => cases n <;> simp_all [admits, establishesMust, readsNull]
  | written n => cases n <;> simp_all [admits, establishesMust, readsNull]

/-- A validated set path is untouched or null on every concrete run. -/
theorem validated_set_is_kept_or_null (body : Nat → Stmt) (s : Stmt) (fuel : Nat)
    (v : Vals) (stored : Bool) (c c' : Conc) (hrun : Exec body s c c')
    (hv : admits v c = true)
    (hval : standingOf .set (aexec body fuel s v) stored = .validated) :
    keptOrNull c' = true := by
  have hest : establishesSet (aexec body fuel s v) = true := by
    unfold standingOf establishesState at hval
    split at hval <;> simp_all
  have ha := aexec_sound body hrun fuel v hv
  generalize aexec body fuel s v = w at ha hest
  cases c' with
  | untouched n => cases n <;> simp_all [admits, establishesSet, keptOrNull]
  | written n => cases n <;> simp_all [admits, establishesSet, keptOrNull]

/-- A validated stale/kept path is untouched on every concrete run. -/
theorem validated_stale_is_untouched (body : Nat → Stmt) (s : Stmt) (fuel : Nat)
    (v : Vals) (stored : Bool) (c c' : Conc) (hrun : Exec body s c c')
    (hv : admits v c = true)
    (hval : standingOf .stale (aexec body fuel s v) stored = .validated) :
    isUntouched c' = true := by
  have hest : establishesStale (aexec body fuel s v) = true := by
    unfold standingOf establishesState at hval
    split at hval <;> simp_all
  have ha := aexec_sound body hrun fuel v hv
  generalize aexec body fuel s v = w at ha hest
  cases c' with
  | untouched n => rfl
  | written n => cases n <;> simp_all [admits, establishesStale]

/-- An indirect call reaching a stated path is never followed and havocs it. -/
theorem indirect_call_reaching_path_havocs (body : Nat → Stmt) (fuel : Nat)
    (view : View) (hr : view.reachesPath = true) (v : Vals) :
    aexec body fuel (.call .indirect view) v = havoc v := by
  simp [aexec, hr]

/-- An external call reaching a stated path is never followed and havocs it. -/
theorem external_call_reaching_path_havocs (body : Nat → Stmt) (fuel : Nat)
    (view : View) (hr : view.reachesPath = true) (v : Vals) :
    aexec body fuel (.call .external view) v = havoc v := by
  simp [aexec, hr]

/-- A non-`static` call reaching a stated path is never followed and havocs it. -/
theorem nonstatic_call_reaching_path_havocs (body : Nat → Stmt) (fuel : Nat)
    (view : View) (hr : view.reachesPath = true) (v : Vals) :
    aexec body fuel (.call .nonStatic view) v = havoc v := by
  simp [aexec, hr]

/-- No state is established after `havoc`, so standing stays `assumption` and
body-proof promotion is refused. -/
theorem havoc_refuses_promotion (kind : PathStateKind) (v : Vals) (stored : Bool) :
    standingOf kind (havoc v) stored = .assumption ∧
      promotesBodyProof (standingOf kind (havoc v) stored) = false := by
  cases kind <;> simp [standingOf, establishesState, establishesMust, establishesSet,
    establishesStale, havoc, promotesBodyProof]

/-- **Fail-closed indirect call**: an unfollowed indirect call reaching a
stated path leaves standing as a declared assumption and refuses promotion. -/
theorem indirect_call_refuses_promotion (body : Nat → Stmt) (fuel : Nat)
    (kind : PathStateKind) (view : View) (hr : view.reachesPath = true)
    (v : Vals) (stored : Bool) :
    standingOf kind (aexec body fuel (.call .indirect view) v) stored = .assumption ∧
      promotesBodyProof (standingOf kind (aexec body fuel (.call .indirect view) v) stored) = false := by
  rw [indirect_call_reaching_path_havocs body fuel view hr v]
  exact havoc_refuses_promotion kind v stored

/-- **Fail-closed external call**: an unfollowed external call reaching a
stated path leaves standing as a declared assumption and refuses promotion. -/
theorem external_call_refuses_promotion (body : Nat → Stmt) (fuel : Nat)
    (kind : PathStateKind) (view : View) (hr : view.reachesPath = true)
    (v : Vals) (stored : Bool) :
    standingOf kind (aexec body fuel (.call .external view) v) stored = .assumption ∧
      promotesBodyProof (standingOf kind (aexec body fuel (.call .external view) v) stored) = false := by
  rw [external_call_reaching_path_havocs body fuel view hr v]
  exact havoc_refuses_promotion kind v stored

/-- Even after clearing the member to null, an indirect call reaching the
path refuses promotion (models `rd_kafka_admin_fanout_worker` passing the op
to `cbs->partial_response` after clearing `fanout_parent`). -/
theorem indirect_call_after_null_store_refuses_promotion (body : Nat → Stmt) (fuel : Nat)
    (kind : PathStateKind) (view : View) (hr : view.reachesPath = true)
    (v : Vals) (stored : Bool) :
    standingOf kind (aexec body fuel (.seq .storeNull (.call .indirect view)) v) stored = .assumption ∧
      promotesBodyProof
        (standingOf kind (aexec body fuel (.seq .storeNull (.call .indirect view)) v) stored) = false := by
  simp only [aexec, hr]
  exact havoc_refuses_promotion kind ⟨false, false, true, false⟩ stored

/-- A followed `static` helper that delegates a reaching view to an external
call refuses promotion (models `rd_kafka_admin_worker` calling a static helper
that passes `&rko->args` to external `rd_list_move`). -/
theorem external_call_in_static_helper_refuses_promotion (body : Nat → Stmt)
    (f : Nat) (hbody : body f = .call .external .whole) (fuel : Nat)
    (kind : PathStateKind) (view : View) (hr : view.reachesPath = true)
    (v : Vals) (stored : Bool) :
    standingOf kind (aexec body fuel (.call (.staticHelper f) view) v) stored = .assumption ∧
      promotesBodyProof
        (standingOf kind (aexec body fuel (.call (.staticHelper f) view) v) stored) = false := by
  cases fuel with
  | zero =>
      simp only [aexec, hr]
      exact havoc_refuses_promotion kind v stored
  | succ n =>
      unfold aexec
      simp only [hr, ite_true, hbody]
      unfold aexec
      simp only [View.reachesPath, ite_true]
      exact havoc_refuses_promotion kind v stored

/-- For `#stale`/`#kept`, even a null test after an unfollowed indirect or
external call does not validate (the `other` bit maps to `null` under
`refineNull`, never back to `orig`). -/
theorem indirect_or_external_call_followed_by_null_test_refuses_stale
    (body : Nat → Stmt) (fuel : Nat) (k : CallKind)
    (hk : k = .indirect ∨ k = .external) (view : View) (hr : view.reachesPath = true)
    (v : Vals) (stored : Bool) :
    standingOf .stale (aexec body fuel (.seq (.call k view) .testNull) v) stored = .assumption := by
  rcases hk with rfl | rfl <;>
    simp [aexec, hr, havoc, refineNull, standingOf, establishesState, establishesStale]

/-- Positive control: a call passing a non-reaching view (a disjoint subobject
or a member's value) preserves the path's state and validation. -/
theorem disjoint_call_preserves_state (body : Nat → Stmt) (fuel : Nat)
    (k : CallKind) (view : View) (hd : view.reachesPath = false) (v : Vals) :
    aexec body fuel (.call k view) v = v := by
  unfold aexec; simp [hd]

/-- Positive control: a `static` unit helper with fuel left that clears the
stated path validates and promotes `#released`/`#moved`. -/
theorem static_helper_clearing_validates (body : Nat → Stmt) (f : Nat)
    (hbody : body f = .storeNull) (fuel : Nat) (view : View) (hr : view.reachesPath = true)
    (v : Vals) (stored : Bool) :
    standingOf .must (aexec body (fuel + 1) (.call (.staticHelper f) view) v) stored = .validated ∧
      promotesBodyProof
        (standingOf .must (aexec body (fuel + 1) (.call (.staticHelper f) view) v) stored) = true := by
  simp [aexec, hr, hbody, standingOf, establishesState, establishesMust, promotesBodyProof]

end QCore.MemberPathIndirectExternal
