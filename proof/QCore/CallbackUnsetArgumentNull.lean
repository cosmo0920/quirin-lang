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

import QCore.CallbackSuppliedNull

/-!
# Callback arguments that are NULL when unset
(card `CALLBACK-UNSET-ARGUMENT-NULL`)

Formalizes the fail-closed conformance boundary for
`CALLBACK-UNSET-ARGUMENT-NULL` beside `QCore.CallbackSuppliedNull`
(`crates/qcore-c-gateway/src/callback_contracts.rs`, `classify` and `decide`,
and `crates/qcore-c-gateway/src/called_function_pointer_formal.rs`).

Library callback setters retain a user-argument pointer (e.g., OpenSSL
`cert_cb`/`msg_callback`/`ct_validation_callback` `arg`, librdkafka
`rk_conf` `opaque`, or optional peer data like `scts`) that is `NULL` when
no setter registration supplied a non-null value.

This module models:
1. **Closed-set argument nullability derivation (`deriveArgActual`):**
   A retained callback argument is `.supplied` (non-null) ONLY when the run's
   closed set of setter registrations is non-empty and every registration
   passes a non-null value. An unset argument (`[]`), any nullable
   registration (`.mayBeNull`), or an open registration set (`.open_`)
   yields `.suppliedNullable`.
2. **Fail-closed refusal against non-null requirements:**
   Composing `deriveArgActual` with `QCore.CallbackSuppliedNull.classify` and
   `QCore.CallbackSuppliedNull.decide`, any candidate requiring
   `resource_owned(nonnull)` at an unset/nullable argument position is
   refused (`RequiresNonNullSupplied` / `Decision.refused`, never `Safe`).
   Candidates declaring `resource_borrowed` or `resource_owned(nullable)` at
   that position are admitted (`Identity`).
3. **Call-site null-guard discipline (`evalDirectCallbackCall`):**
   Invoking a callback slot without checking that the callback pointer is
   non-null, or passing `NULL` / an unguarded nullable pointer to a non-null
   argument requirement, stays fail-closed (`AnalysisStatus.unknown`, never
   `Safe`). Guarding both the callback and any non-null argument (or using a
   nullable/borrowed contract) certifies `Safe`.
-/

namespace QCore.CallbackUnsetArgumentNull

open QCore.CallbackSuppliedNull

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

/-! ## 2. Closed-set setter argument nullability derivation -/

/-- What one setter registration in the run supplies for a retained callback
user-argument slot. -/
inductive ArgRegistration where
  | nonNull
  | mayBeNull
  | open_
  deriving DecidableEq, Repr

/-- Derive the callback actual nullability for a retained user argument from
the run's set of setter registrations:
* Empty set (unset: no registration ever set the argument) → `.suppliedNullable`.
* Any registration that may pass `NULL` or is open → `.suppliedNullable`.
* Non-empty closed set where every registration is `.nonNull` → `.supplied`. -/
def deriveArgActual (regs : List ArgRegistration) : Actual :=
  if !regs.isEmpty && regs.all (· == .nonNull) then
    .supplied
  else
    .suppliedNullable

/-- An unset argument (no setter registrations) is always `supplied_nullable`. -/
theorem unset_arg_is_suppliedNullable :
    deriveArgActual [] = .suppliedNullable := by
  rfl

/-- Any registration that may pass `NULL` forces `supplied_nullable`. -/
theorem any_nullable_reg_is_suppliedNullable (regs : List ArgRegistration)
    (h : ArgRegistration.mayBeNull ∈ regs) :
    deriveArgActual regs = .suppliedNullable := by
  unfold deriveArgActual
  have hnotall : regs.all (· == .nonNull) = false := by
    cases hall : regs.all (· == .nonNull)
    · rfl
    · have := List.all_eq_true.mp hall _ h
      cases this
  simp [hnotall]

/-- Any open/unresolvable setter registration forces `supplied_nullable`. -/
theorem any_open_reg_is_suppliedNullable (regs : List ArgRegistration)
    (h : ArgRegistration.open_ ∈ regs) :
    deriveArgActual regs = .suppliedNullable := by
  unfold deriveArgActual
  have hnotall : regs.all (· == .nonNull) = false := by
    cases hall : regs.all (· == .nonNull)
    · rfl
    · have := List.all_eq_true.mp hall _ h
      cases this
  simp [hnotall]

/-- A non-empty closed set where every registration supplies a non-null pointer
derives `.supplied`. -/
theorem all_nonnull_nonempty_is_supplied (regs : List ArgRegistration)
    (hne : regs ≠ [])
    (hall : ∀ r ∈ regs, r = .nonNull) :
    deriveArgActual regs = .supplied := by
  unfold deriveArgActual
  have hne' : regs.isEmpty = false := by
    cases regs with
    | nil => exact absurd rfl hne
    | cons _ _ => rfl
  have hall' : regs.all (· == .nonNull) = true :=
    List.all_eq_true.mpr (fun r hr => by rw [hall r hr]; rfl)
  simp [hne', hall']

/-- Adding a nullable or open registration to any set always yields
`supplied_nullable` (never strengthens nullability). -/
theorem adding_nullable_never_strengthens (regs : List ArgRegistration) :
    deriveArgActual (.mayBeNull :: regs) = .suppliedNullable :=
  any_nullable_reg_is_suppliedNullable (.mayBeNull :: regs) (List.mem_cons_self ..)

theorem adding_open_never_strengthens (regs : List ArgRegistration) :
    deriveArgActual (.open_ :: regs) = .suppliedNullable :=
  any_open_reg_is_suppliedNullable (.open_ :: regs) (List.mem_cons_self ..)

/-! ## 3. Composition with `QCore.CallbackSuppliedNull` -/

/-- Lift a `QCore.CallbackContracts.Decision` to `AnalysisStatus`. -/
def decisionToStatus : QCore.CallbackContracts.Decision → AnalysisStatus
  | .identity => .safe
  | .releasesElements => .safe
  | .refused => .unknown

/-- A candidate requiring `resource_owned(nonnull)` at an unset argument is
never admitted by `classify`. -/
theorem unset_arg_refuses_nonnull_candidate
    (prefix_ suffix_ : List (Mode × Actual)) :
    let ms := prefix_ ++ [(.ownedNonnull, deriveArgActual [])] ++ suffix_
    classify ms = .effectful ∨ classify ms = .requiresNonNull := by
  intro ms
  have hmem : (Mode.ownedNonnull, Actual.suppliedNullable) ∈ ms := by
    simp [ms, unset_arg_is_suppliedNullable]
  exact a_nonnull_requirement_at_a_nullable_actual_is_not_admitted ms hmem

/-- Any candidate requiring `resource_owned(nonnull)` at an argument with a
nullable registration is refused by `decide` (never `Safe`). -/
theorem nullable_reg_nonnull_candidate_never_safe
    (regs : List ArgRegistration)
    (hnull : ArgRegistration.mayBeNull ∈ regs)
    (o e : Bool) (before after : List Class) :
    let cls := classify [(.borrowed, .parameter 0), (.ownedNonnull, deriveArgActual regs)]
    decisionToStatus (decide o (before ++ [cls] ++ after) e) = .unknown := by
  intro cls
  have hact : deriveArgActual regs = .suppliedNullable :=
    any_nullable_reg_is_suppliedNullable regs hnull
  have hcls : cls = .requiresNonNull := by
    simp [cls, hact, classify, admitted, nonnullAtNullable]
  have hmem : Class.requiresNonNull ∈ before ++ [cls] ++ after := by
    simp [hcls]
  have href : decide o (before ++ [cls] ++ after) e = .refused :=
    decide_refuses_a_nonnull_requirement o (before ++ [cls] ++ after) e hmem
  rw [href]
  rfl

/-- A candidate requiring `resource_owned(nonnull)` at an unset argument is
refused by `decide` (never `Safe`). -/
theorem unset_arg_nonnull_candidate_never_safe
    (o e : Bool) (before after : List Class) :
    let cls := classify [(.borrowed, .parameter 0), (.ownedNonnull, deriveArgActual [])]
    decisionToStatus (decide o (before ++ [cls] ++ after) e) = .unknown := by
  intro cls
  have hcls : cls = .requiresNonNull := by
    simp [cls, unset_arg_is_suppliedNullable, classify, admitted, nonnullAtNullable]
  have hmem : Class.requiresNonNull ∈ before ++ [cls] ++ after := by
    simp [hcls]
  have href : decide o (before ++ [cls] ++ after) e = .refused :=
    decide_refuses_a_nonnull_requirement o (before ++ [cls] ++ after) e hmem
  rw [href]
  rfl

/-- Positive control: a candidate accepting NULL (`resource_owned(nullable)`)
at an unset or nullable argument classifies as `identity` and decides `safe`. -/
theorem nullable_accepting_candidate_at_unset_arg_is_safe
    (regs : List ArgRegistration) :
    let cls := classify [(.borrowed, .parameter 0), (.ownedNullable, deriveArgActual regs)]
    cls = .identity ∧ decisionToStatus (decide false [cls] false) = .safe := by
  intro cls
  cases hact : deriveArgActual regs <;>
    simp [cls, hact, classify, admitted, nonnullAtNullable, releases,
    QCore.CallbackSuppliedNull.decide, decisionToStatus]

/-- Positive control: a candidate with `resource_borrowed` at an unset or
nullable argument classifies as `identity` and decides `safe`. -/
theorem borrowed_candidate_at_unset_arg_is_safe
    (regs : List ArgRegistration) :
    let cls := classify [(.borrowed, .parameter 0), (.borrowed, deriveArgActual regs)]
    cls = .identity ∧ decisionToStatus (decide false [cls] false) = .safe := by
  intro cls
  cases hact : deriveArgActual regs <;>
    simp [cls, hact, classify, admitted, nonnullAtNullable, releases,
    QCore.CallbackSuppliedNull.decide, decisionToStatus]

/-- Positive control: when every setter registration in a non-empty closed set
supplies a non-null pointer, a candidate requiring `resource_owned(nonnull)`
classifies as `identity` and decides `safe`. -/
theorem all_nonnull_regs_admit_nonnull_candidate
    (regs : List ArgRegistration)
    (hne : regs ≠ [])
    (hall : ∀ r ∈ regs, r = .nonNull) :
    let cls := classify [(.borrowed, .parameter 0), (.ownedNonnull, deriveArgActual regs)]
    cls = .identity ∧ decisionToStatus (decide false [cls] false) = .safe := by
  intro cls
  have hact : deriveArgActual regs = .supplied :=
    all_nonnull_nonempty_is_supplied regs hne hall
  simp [cls, hact, classify, admitted, nonnullAtNullable, releases,
    QCore.CallbackSuppliedNull.decide, decisionToStatus]

/-- Monotonicity: demoting any `_` actual to `supplied_nullable` (e.g. when
an unset user argument is marked nullable) never admits a previously refused
candidate. -/
theorem unset_marking_never_admits_more (ms : List (Mode × Actual)) :
    classify (markAll ms) = classify ms ∨ classify (markAll ms) = .requiresNonNull :=
  marking_never_admits_more ms

/-! ## 4. Call-site null-guard discipline for callback & optional argument -/

/-- Flow-sensitive nullability state of the callback pointer itself at the
invocation site. -/
inductive CallbackSlotState where
  | guardedNonNull
  | unguardedNullable
  | nullConst
  deriving DecidableEq, Repr

/-- Flow-sensitive nullability state of an optional user argument passed at the
invocation site. -/
inductive ArgNullState where
  | provenNonNull
  | unguardedNullable
  | nullConst
  deriving DecidableEq, Repr

/-- Fail-closed call-site verdict for invoking a callback slot with an optional
argument whose candidate either requires non-null (`argRequiresNonNull = true`)
or accepts nullable/borrowed (`argRequiresNonNull = false`). -/
def evalDirectCallbackCall
    (slot : CallbackSlotState)
    (argState : ArgNullState)
    (argRequiresNonNull : Bool) : AnalysisStatus :=
  match slot with
  | .guardedNonNull =>
    if argRequiresNonNull then
      match argState with
      | .provenNonNull => .safe
      | .unguardedNullable | .nullConst => .unknown
    else
      .safe
  | .unguardedNullable | .nullConst => .unknown

theorem unguarded_callback_never_safe (argState : ArgNullState) (req : Bool) :
    evalDirectCallbackCall .unguardedNullable argState req = .unknown := by
  rfl

theorem null_callback_never_safe (argState : ArgNullState) (req : Bool) :
    evalDirectCallbackCall .nullConst argState req = .unknown := by
  rfl

theorem null_arg_to_nonnull_requirement_never_safe (slot : CallbackSlotState) :
    evalDirectCallbackCall slot .nullConst true = .unknown := by
  cases slot <;> rfl

theorem unguarded_nullable_arg_to_nonnull_requirement_never_safe (slot : CallbackSlotState) :
    evalDirectCallbackCall slot .unguardedNullable true = .unknown := by
  cases slot <;> rfl

theorem guarded_callback_and_guarded_arg_is_safe :
    evalDirectCallbackCall .guardedNonNull .provenNonNull true = .safe := by
  rfl

theorem guarded_callback_and_nullable_accepting_arg_is_safe (argState : ArgNullState) :
    evalDirectCallbackCall .guardedNonNull argState false = .safe := by
  rfl

/-! ## 5. Concrete conformance witness -/

/-- Executable witness verifying all negative and positive boundary scenarios
for `CALLBACK-UNSET-ARGUMENT-NULL`. -/
theorem concrete_callback_unset_argument_null_witness :
    -- 1. Unset argument derives `supplied_nullable` and refuses `ownedNonnull`.
    deriveArgActual [] = .suppliedNullable ∧
    classify [(.borrowed, .parameter 0), (.ownedNonnull, deriveArgActual [])] = .requiresNonNull ∧
    decisionToStatus
      (decide false [classify [(.borrowed, .parameter 0), (.ownedNonnull, deriveArgActual [])]] false)
      = .unknown ∧
    -- 2. Mixed registrations (nonNull + mayBeNull) derive `supplied_nullable` and refuse `ownedNonnull`.
    deriveArgActual [.nonNull, .mayBeNull] = .suppliedNullable ∧
    decisionToStatus
      (decide false
        [classify [(.borrowed, .parameter 0), (.ownedNonnull, deriveArgActual [.nonNull, .mayBeNull])]]
        false)
      = .unknown ∧
    -- 3. Unset argument admits `ownedNullable` and `borrowed`.
    classify [(.borrowed, .parameter 0), (.ownedNullable, deriveArgActual [])] = .identity ∧
    classify [(.borrowed, .parameter 0), (.borrowed, deriveArgActual [])] = .identity ∧
    -- 4. All-nonNull closed registrations derive `supplied` and admit `ownedNonnull`.
    deriveArgActual [.nonNull, .nonNull] = .supplied ∧
    classify [(.borrowed, .parameter 0), (.ownedNonnull, deriveArgActual [.nonNull, .nonNull])] = .identity ∧
    -- 5. Call-site null guards: unguarded/NULL callback or NULL arg to nonnull requirement stay Unknown;
    --    guarded callback + guarded arg (or nullable-accepting candidate) certify Safe.
    evalDirectCallbackCall .unguardedNullable .provenNonNull true = .unknown ∧
    evalDirectCallbackCall .nullConst .provenNonNull false = .unknown ∧
    evalDirectCallbackCall .guardedNonNull .nullConst true = .unknown ∧
    evalDirectCallbackCall .guardedNonNull .unguardedNullable true = .unknown ∧
    evalDirectCallbackCall .guardedNonNull .provenNonNull true = .safe ∧
    evalDirectCallbackCall .guardedNonNull .nullConst false = .safe := by
  decide

end QCore.CallbackUnsetArgumentNull
