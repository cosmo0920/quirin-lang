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
# Fail-closed callback member closure for `void *` setter formals (`MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL`)

Formalizes the fail-closed conformance boundary for card
**MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL** (gateway rule 12n,
`cio_set_log_callback`-shaped setters):

1. **Callback member writes (`MemberWriteSource`)**:
   * A direct known function-constant write (`ctx->log_cb = quiet_log`) or null
     constant write (`ctx->log_cb = NULL`) contributes a closed candidate set.
   * A setter storing `ctx->log_cb = (log_cb_t)cb` via an explicit cast from a
     `void *` formal (`voidPtrFormalCast`) always opens the member closure
     (`opened`), because `callback_member_closure::flows` does not strip
     `CStyleCastExpr`.
   * A setter storing `ctx->options.log_cb = log_cb` directly from a `void *`
     formal (`voidPtrFormalImplicit`, `Flow::ErasedFormal`) stays open whenever
     the setter's address is taken, the formal is written in the setter body, or
     any call hands an unresolved actual (caller formal, variable, non-function-
     pointer data member, call result, integer cast, or an open function-pointer
     member read). It closes only when every recorded actual is resolved
     (function designator, null, or closed function-pointer member read), and
     over-approximates every candidate handed to it.
2. **Invocation-site verdict (`memberInvocationVerdict`)**:
   * Absent run member facts (`runFactsPresent = false`) or an open member
     closure (`MemberClosure.opened`) always produces `Verdict.unknown`
     (`callback-member-open`), never `Verdict.safe`.
   * A closed member closure certifies `Verdict.safe` only when every candidate
     in the closed set is contracted and benign; any uncontracted or effectful
     candidate refuses fail-closed (`Verdict.unknown`, never `Verdict.safe`).
3. **Direct contracted call positive control (`directContractedCallVerdict`)**:
   * A direct call to a contracted benign logger certifies `Verdict.safe`
     independently of any open callback member closure.

Corresponds to:
* `crates/qcore-c-gateway/src/member_erased_formal.rs`
* `crates/qcore-c-gateway/src/callback_member_closure.rs` (`Flow::ErasedFormal`,
  `closure_prepared`)
* `crates/qcore-c-gateway/src/legacy_callback_route.rs` (`MEMBER_OPEN`)
* `crates/qcore-c-gateway/tests/member_closure_void_ptr_setter.rs`
-/

namespace QCore.MemberClosureVoidPtrSetter

/-! ## 1. Closure domain and verdicts -/

/-- Closed world candidate set of a callback member, or `opened` (fail-closed). -/
inductive MemberClosure where
  | closed (candidates : List String)
  | opened
  deriving DecidableEq, Repr

/-- Four-value-compatible analysis verdict for a call site. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Join of two member closure contributions: closed iff both are closed. -/
def joinClosure : MemberClosure → MemberClosure → MemberClosure
  | .closed a, .closed b => .closed (a ++ b)
  | _, _ => .opened

theorem joinClosure_opened_left (y : MemberClosure) :
    joinClosure .opened y = .opened := rfl

theorem joinClosure_opened_right (x : MemberClosure) :
    joinClosure x .opened = .opened := by
  cases x <;> rfl

theorem joinClosure_closed_iff {x y : MemberClosure} {ns : List String} :
    joinClosure x y = .closed ns ↔
      ∃ a b, x = .closed a ∧ y = .closed b ∧ ns = a ++ b := by
  constructor
  · intro h
    cases x with
    | opened => simp [joinClosure] at h
    | closed a =>
      cases y with
      | opened => simp [joinClosure] at h
      | closed b =>
        simp [joinClosure] at h
        exact ⟨a, b, rfl, rfl, h.symm⟩
  · rintro ⟨a, b, rfl, rfl, rfl⟩
    rfl

/-! ## 2. Actuals handed to a `void *` setter formal -/

/-- Classification of an actual argument at a `void *` setter position,
    mirroring `member_erased_formal::actual_flows`. -/
inductive VoidPtrActual where
  /-- Directly named function designator (including `(void *) fn`). -/
  | designator (name : String)
  /-- Null pointer constant (`NULL` / `(void *)0`). -/
  | null
  /-- Read of a function-pointer struct member with its own closure. -/
  | fpMember (closure : MemberClosure)
  /-- Caller's own formal parameter. -/
  | callerFormal
  /-- Local or global variable. -/
  | variable
  /-- Struct member whose type is not a function pointer (e.g. `void *`). -/
  | dataMember
  /-- Result of a function call expression. -/
  | callResult
  /-- Cast from an integer expression (`(void *) n`). -/
  | intCast
  deriving DecidableEq, Repr

/-- Contribution of one actual handed to a `void *` setter formal. -/
def actualClosure : VoidPtrActual → MemberClosure
  | .designator name => .closed [name]
  | .null => .closed []
  | .fpMember c => c
  | .callerFormal => .opened
  | .variable => .opened
  | .dataMember => .opened
  | .callResult => .opened
  | .intCast => .opened

/-- Joined contribution of all recorded actuals at a `void *` formal position. -/
def actualsClosure (actuals : List VoidPtrActual) : MemberClosure :=
  actuals.foldr (fun a acc => joinClosure (actualClosure a) acc) (.closed [])

theorem actualsClosure_opened_of_mem {actuals : List VoidPtrActual} {a : VoidPtrActual}
    (hm : a ∈ actuals) (ho : actualClosure a = .opened) :
    actualsClosure actuals = .opened := by
  induction actuals with
  | nil => cases hm
  | cons x rest ih =>
    simp only [actualsClosure, List.foldr_cons] at *
    rcases List.mem_cons.mp hm with rfl | hr
    · rw [ho]; rfl
    · rw [ih hr, joinClosure_opened_right]

theorem actualsClosure_closed_contains {actuals : List VoidPtrActual} {ns : List String}
    (h : actualsClosure actuals = .closed ns) :
    ∀ a ∈ actuals, ∃ cs, actualClosure a = .closed cs ∧ ∀ n ∈ cs, n ∈ ns := by
  induction actuals generalizing ns with
  | nil => intro a ha; cases ha
  | cons x rest ih =>
    simp only [actualsClosure, List.foldr_cons] at h
    obtain ⟨a, b, hx, hr, rfl⟩ := joinClosure_closed_iff.mp h
    intro y hy
    rcases List.mem_cons.mp hy with rfl | hr'
    · exact ⟨a, hx, fun n hn => List.mem_append_left b hn⟩
    · obtain ⟨cs, hcs, hin⟩ := ih hr y hr'
      exact ⟨cs, hcs, fun n hn => List.mem_append_right a (hin n hn)⟩

/-! ## 3. Member write sources and whole-member closure -/

/-- Source of a store into a callback member (`ctx->log_cb = ...`). -/
inductive MemberWriteSource where
  /-- Direct store of a known function constant (`ctx->log_cb = quiet_log`). -/
  | knownFnConst (name : String)
  /-- Direct store of a null pointer constant (`ctx->log_cb = NULL`). -/
  | nullConst
  /-- Setter storing `ctx->log_cb = (log_cb_t)cb` from a `void *` formal via an
      explicit cast (`CStyleCastExpr`, always open). -/
  | voidPtrFormalCast
  /-- Setter storing `ctx->options.log_cb = log_cb` from a `void *` formal
      (`Flow::ErasedFormal`), parameterized by whether the setter's address is
      taken, whether the formal is written in the setter body, and all recorded
      actuals across callers. -/
  | voidPtrFormalImplicit (addressTaken : Bool) (written : Bool)
      (actuals : List VoidPtrActual)
  /-- Any other unresolved or opaque write (variable, call, address taken). -/
  | otherUnresolved
  deriving DecidableEq, Repr

/-- Closure contribution of a single store into a callback member. -/
def writeClosure : MemberWriteSource → MemberClosure
  | .knownFnConst name => .closed [name]
  | .nullConst => .closed []
  | .voidPtrFormalCast => .opened
  | .voidPtrFormalImplicit addressTaken written actuals =>
      if addressTaken || written then .opened else actualsClosure actuals
  | .otherUnresolved => .opened

/-- Whole-member closure across all stores observed in the run. -/
def memberClosure (writes : List MemberWriteSource) : MemberClosure :=
  writes.foldr (fun w acc => joinClosure (writeClosure w) acc) (.closed [])

theorem memberClosure_opened_of_mem {writes : List MemberWriteSource} {w : MemberWriteSource}
    (hm : w ∈ writes) (ho : writeClosure w = .opened) :
    memberClosure writes = .opened := by
  induction writes with
  | nil => cases hm
  | cons x rest ih =>
    simp only [memberClosure, List.foldr_cons] at *
    rcases List.mem_cons.mp hm with rfl | hr
    · rw [ho]; rfl
    · rw [ih hr, joinClosure_opened_right]

theorem memberClosure_closed_contains {writes : List MemberWriteSource} {ns : List String}
    (h : memberClosure writes = .closed ns) :
    ∀ w ∈ writes, ∃ cs, writeClosure w = .closed cs ∧ ∀ n ∈ cs, n ∈ ns := by
  induction writes generalizing ns with
  | nil => intro w hw; cases hw
  | cons x rest ih =>
    simp only [memberClosure, List.foldr_cons] at h
    obtain ⟨a, b, hx, hr, rfl⟩ := joinClosure_closed_iff.mp h
    intro y hy
    rcases List.mem_cons.mp hy with rfl | hr'
    · exact ⟨a, hx, fun n hn => List.mem_append_left b hn⟩
    · obtain ⟨cs, hcs, hin⟩ := ih hr y hr'
      exact ⟨cs, hcs, fun n hn => List.mem_append_right a (hin n hn)⟩

/-! ## 4. Candidate standing and call-site verdicts -/

/-- Contract standing of a candidate function at a deciding unit. -/
inductive CandidateStanding where
  /-- Contracted (or in-unit summarized) as borrowed/benign. -/
  | contractedBenign
  /-- No contract in force in the deciding unit (including foreign static). -/
  | uncontracted
  /-- Contracted with an incompatible custody/release effect. -/
  | effectful
  deriving DecidableEq, Repr

/-- Verdict of invoking a callback member (`ctx->log_cb(...)` or
    `resource_callback_member_invoked`), given whether run member facts are
    present, the run's stores into that member, and the candidate standing
    lookup in the deciding unit. -/
def memberInvocationVerdict (runFactsPresent : Bool)
    (writes : List MemberWriteSource)
    (standing : String → CandidateStanding) : Verdict :=
  if !runFactsPresent then
    .unknown
  else
    match memberClosure writes with
    | .opened => .unknown
    | .closed cs =>
      if cs.all (fun c => standing c == .contractedBenign) then
        .safe
      else
        .unknown

/-- Verdict of a direct call to a named function (`quiet_log(...)`). -/
def directCallVerdict (standing : CandidateStanding) : Verdict :=
  match standing with
  | .contractedBenign => .safe
  | .uncontracted => .unknown
  | .effectful => .unknown

/-! ## 5. Fail-closed boundary theorems -/

/-- **Explicit cast from a `void *` formal (`ctx->log_cb = (log_cb_t)cb`)
    always opens the member closure.** -/
theorem void_ptr_formal_cast_opens_member {writes : List MemberWriteSource}
    (hm : MemberWriteSource.voidPtrFormalCast ∈ writes) :
    memberClosure writes = .opened :=
  memberClosure_opened_of_mem hm rfl

/-- **Any invocation of an open callback member yields `Unknown`.** -/
theorem open_member_invocation_is_unknown (runFactsPresent : Bool)
    {writes : List MemberWriteSource}
    (ho : memberClosure writes = .opened)
    (standing : String → CandidateStanding) :
    memberInvocationVerdict runFactsPresent writes standing = .unknown := by
  unfold memberInvocationVerdict
  cases runFactsPresent <;> simp [ho]

/-- **Any invocation of an open callback member is never `Safe`.** -/
theorem open_member_invocation_never_safe (runFactsPresent : Bool)
    {writes : List MemberWriteSource}
    (ho : memberClosure writes = .opened)
    (standing : String → CandidateStanding) :
    memberInvocationVerdict runFactsPresent writes standing ≠ .safe := by
  rw [open_member_invocation_is_unknown runFactsPresent ho standing]
  decide

/-- **A setter storing `ctx->log_cb = (log_cb_t)cb` from a `void *` formal
    keeps `ctx->log_cb(...)` strictly non-`Safe` (`Unknown`).** -/
theorem void_ptr_formal_cast_invocation_never_safe (runFactsPresent : Bool)
    {writes : List MemberWriteSource}
    (hm : MemberWriteSource.voidPtrFormalCast ∈ writes)
    (standing : String → CandidateStanding) :
    memberInvocationVerdict runFactsPresent writes standing ≠ .safe :=
  open_member_invocation_never_safe runFactsPresent
    (void_ptr_formal_cast_opens_member hm) standing

/-- **An address-taken `void *` setter opens the member closure.** -/
theorem void_ptr_formal_address_taken_opens_member {writes : List MemberWriteSource}
    {written : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit true written actuals ∈ writes) :
    memberClosure writes = .opened :=
  memberClosure_opened_of_mem hm rfl

/-- **A `void *` setter whose formal is written in its body opens the member
    closure.** -/
theorem void_ptr_formal_written_opens_member {writes : List MemberWriteSource}
    {addressTaken : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit addressTaken true actuals ∈ writes) :
    memberClosure writes = .opened := by
  refine memberClosure_opened_of_mem hm ?_
  cases addressTaken <;> rfl

/-- Helper: any unresolved actual in an implicit `void *` setter opens the
    member closure. -/
theorem void_ptr_formal_unresolved_actual_opens {writes : List MemberWriteSource}
    {addressTaken written : Bool} {actuals : List VoidPtrActual} {a : VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit addressTaken written actuals ∈ writes)
    (ha : a ∈ actuals) (ho : actualClosure a = .opened) :
    memberClosure writes = .opened := by
  refine memberClosure_opened_of_mem hm ?_
  simp only [writeClosure]
  split
  · rfl
  · exact actualsClosure_opened_of_mem ha ho

/-- **Passing a caller's formal to a `void *` setter opens the member.** -/
theorem void_ptr_formal_caller_formal_actual_opens {writes : List MemberWriteSource}
    {t w : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit t w actuals ∈ writes)
    (ha : VoidPtrActual.callerFormal ∈ actuals) :
    memberClosure writes = .opened :=
  void_ptr_formal_unresolved_actual_opens hm ha rfl

/-- **Passing a variable to a `void *` setter opens the member.** -/
theorem void_ptr_formal_variable_actual_opens {writes : List MemberWriteSource}
    {t w : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit t w actuals ∈ writes)
    (ha : VoidPtrActual.variable ∈ actuals) :
    memberClosure writes = .opened :=
  void_ptr_formal_unresolved_actual_opens hm ha rfl

/-- **Passing a non-function-pointer data member to a `void *` setter opens the
    member.** -/
theorem void_ptr_formal_data_member_actual_opens {writes : List MemberWriteSource}
    {t w : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit t w actuals ∈ writes)
    (ha : VoidPtrActual.dataMember ∈ actuals) :
    memberClosure writes = .opened :=
  void_ptr_formal_unresolved_actual_opens hm ha rfl

/-- **Passing a call result to a `void *` setter opens the member.** -/
theorem void_ptr_formal_call_result_actual_opens {writes : List MemberWriteSource}
    {t w : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit t w actuals ∈ writes)
    (ha : VoidPtrActual.callResult ∈ actuals) :
    memberClosure writes = .opened :=
  void_ptr_formal_unresolved_actual_opens hm ha rfl

/-- **Passing an integer cast `(void *) n` to a `void *` setter opens the
    member.** -/
theorem void_ptr_formal_int_cast_actual_opens {writes : List MemberWriteSource}
    {t w : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit t w actuals ∈ writes)
    (ha : VoidPtrActual.intCast ∈ actuals) :
    memberClosure writes = .opened :=
  void_ptr_formal_unresolved_actual_opens hm ha rfl

/-- **Passing a function-pointer member whose own closure is open to a `void *`
    setter opens the target member.** -/
theorem void_ptr_formal_open_fp_member_actual_opens {writes : List MemberWriteSource}
    {t w : Bool} {actuals : List VoidPtrActual}
    (hm : MemberWriteSource.voidPtrFormalImplicit t w actuals ∈ writes)
    (ha : VoidPtrActual.fpMember .opened ∈ actuals) :
    memberClosure writes = .opened :=
  void_ptr_formal_unresolved_actual_opens hm ha rfl

/-- **Without run member facts, a callback member invocation is always
    `Unknown` and never `Safe`.** -/
theorem absent_run_facts_invocation_never_safe (writes : List MemberWriteSource)
    (standing : String → CandidateStanding) :
    memberInvocationVerdict false writes standing = .unknown ∧
      memberInvocationVerdict false writes standing ≠ .safe := by
  simp [memberInvocationVerdict]

/-- **Any uncontracted or effectful candidate in a closed member set keeps the
    invocation `Unknown` (never `Safe`).** -/
theorem uncontracted_candidate_invocation_never_safe (runFactsPresent : Bool)
    {writes : List MemberWriteSource} {cs : List String} {bad : String}
    (hcl : memberClosure writes = .closed cs)
    (hmem : bad ∈ cs)
    (standing : String → CandidateStanding)
    (hbad : standing bad ≠ .contractedBenign) :
    memberInvocationVerdict runFactsPresent writes standing ≠ .safe := by
  unfold memberInvocationVerdict
  cases runFactsPresent with
  | false => simp
  | true =>
    simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte, hcl]
    have hall : cs.all (fun c => standing c == .contractedBenign) = false := by
      rw [List.all_eq_false]
      exact ⟨bad, hmem, by simpa using hbad⟩
    simp [hall]

/-! ## 6. Closed known-function-constant and direct-call positive controls -/

/-- **A closed member closure contains every known function constant written to
    the member.** -/
theorem closed_known_fn_consts_contain_all_written {writes : List MemberWriteSource}
    {cs : List String} {name : String}
    (hcl : memberClosure writes = .closed cs)
    (hm : MemberWriteSource.knownFnConst name ∈ writes) :
    name ∈ cs := by
  obtain ⟨s, hs, hin⟩ := memberClosure_closed_contains hcl _ hm
  simp [writeClosure] at hs
  exact hin name (by rw [← hs]; exact List.mem_singleton_self name)

/-- **A closed `void *` implicit setter store over-approximates every
    designator and every closed function-pointer member candidate handed to
    it.** -/
theorem closed_void_ptr_setter_resolved_actuals_overapproximate
    {writes : List MemberWriteSource} {t w : Bool} {actuals : List VoidPtrActual}
    {cs : List String}
    (hcl : memberClosure writes = .closed cs)
    (hm : MemberWriteSource.voidPtrFormalImplicit t w actuals ∈ writes) :
    t = false ∧ w = false ∧
      (∀ n, VoidPtrActual.designator n ∈ actuals → n ∈ cs) ∧
      (∀ ms n, VoidPtrActual.fpMember (.closed ms) ∈ actuals → n ∈ ms → n ∈ cs) := by
  obtain ⟨s, hs, hin⟩ := memberClosure_closed_contains hcl _ hm
  simp only [writeClosure] at hs
  split at hs
  · cases hs
  · rename_i htw
    simp only [Bool.or_eq_true, not_or, Bool.not_eq_true] at htw
    refine ⟨htw.1, htw.2, ?_, ?_⟩
    · intro n hn
      obtain ⟨as, has, hinas⟩ := actualsClosure_closed_contains hs _ hn
      simp [actualClosure] at has
      exact hin n (hinas n (by rw [← has]; exact List.mem_singleton_self n))
    · intro ms n hfp hn
      obtain ⟨as, has, hinas⟩ := actualsClosure_closed_contains hs _ hfp
      simp [actualClosure] at has
      exact hin n (hinas n (by rw [← has]; exact hn))

/-- **Known-function-constant member writes to contracted benign loggers close
    the member and certify `Safe` when run facts are present.** -/
theorem closed_known_fn_consts_contracted_certifies_safe
    (names : List String) (standing : String → CandidateStanding)
    (hbenign : ∀ n ∈ names, standing n = .contractedBenign) :
    memberInvocationVerdict true (names.map MemberWriteSource.knownFnConst) standing = .safe := by
  have hcl : memberClosure (names.map MemberWriteSource.knownFnConst) = .closed names := by
    clear hbenign standing
    induction names with
    | nil => rfl
    | cons x rest ih =>
      simp only [List.map_cons, memberClosure, List.foldr_cons] at *
      rw [ih]
      rfl
  unfold memberInvocationVerdict
  simp only [Bool.not_true, Bool.false_eq_true, ↓reduceIte, hcl]
  have hall : names.all (fun c => standing c == .contractedBenign) = true := by
    rw [List.all_eq_true]
    intro c hc
    simp [hbenign c hc]
  simp [hall]

/-- **Positive control: a direct call to a contracted benign logger certifies
    `Safe`.** -/
theorem direct_contracted_call_certifies_safe :
    directCallVerdict .contractedBenign = .safe := rfl

end QCore.MemberClosureVoidPtrSetter
