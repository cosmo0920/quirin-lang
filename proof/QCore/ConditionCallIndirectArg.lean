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

import QCore.ConditionCallDesugar

/-! # Indirect `Borrowed` call actuals in controlling expressions (card W44-CONDITION-CALL-INDIRECT-ARGUMENT)

This module is the abstract Lean companion to card
`W44-CONDITION-CALL-INDIRECT-ARGUMENT`: composing the condition-call desugaring
(`legacy_condition_desugar.rs` / `legacy_call_instantiation.rs`) with
`call_argument_access` (`legacy_call_argument_access.rs`) so that a controlling
expression calling a contracted (non-held, non-withdrawn, non-recursive-local)
callee with indirect `Borrowed` arguments (`p->x`, `&p->field`, `p->arr[i]`,
`a->name`) lowers the argument-read obligations onto the evaluated condition
edge immediately before the `ContractCall`.

Faithful C token/type extraction and the Rust-to-Lean correspondence remain
explicit review premises (standing constraint 28); this module proves
properties of the composed rule:

1. **Fail-closed admission:** uncontracted callees, held/withdrawn callees,
   recursive-local callees, custody-returning callees, custody-taking formal
   positions (`Owned`, `Released`, `Out`), and unsupported actual shapes are
   all refused (`lowerCall c = none`).
2. **Obligation ordering:** every admitted indirect call lowers to its
   argument-read base obligations (`checkBase`) strictly before `contractCall`.
3. **Base soundness:** any `maybeNull`, `knownNull`, or `released` base on the
   evaluated edge makes the lowered edge trace fail its obligation check
   (`traceSafe = false`); only `liveNonNull` bases discharge (`traceSafe = true`).
4. **Short-circuit edge preservation:** composing `lowerCall` with
   `QCore.ConditionCallDesugar.desugar` preserves exact C short-circuit
   evaluation (`run v (desugar cond) = eval v cond`), so RHS argument reads are
   checked if and only if C evaluates the RHS edge (`if (p && f(p->x) == 0)`
   checks `p` on the `p != NULL` edge; `if (!p && f(p->x) == 0)` checks `p` on
   the `p == NULL` edge and fails).
-/

namespace QCore.ConditionCallIndirectArg

open QCore.ConditionCallDesugar

/-- Resource parameter custody mode at a call's formal position. -/
inductive ParamMode where
  | borrowed
  | owned
  | released
  | out
  deriving DecidableEq, Repr

/-- Standing of the callee's contract in force. -/
inductive CalleeStanding where
  | contracted
  | uncontracted
  | heldOrWithdrawn
  | recursiveLocal
  deriving DecidableEq, Repr

/-- Shape of an indirect actual expression. -/
inductive IndirectArgKind where
  | memberRead
  | memberAddress
  | memberSubscript
  | unsupported
  deriving DecidableEq, Repr

/-- Abstract pointer state of the dereferenced base on the evaluated edge. -/
inductive BaseState where
  | liveNonNull
  | maybeNull
  | knownNull
  | released
  deriving DecidableEq, Repr

/-- One indirect actual passed at a call site inside a controlling expression. -/
structure IndirectActual where
  mode : ParamMode
  kind : IndirectArgKind
  base : BaseState
  deriving DecidableEq, Repr

/-- A call site inside a controlling expression whose actuals require
`call_argument_access`. -/
structure CondCallSite where
  standing : CalleeStanding
  resultFree : Bool
  actuals : List IndirectActual
  deriving DecidableEq, Repr

/-- Events emitted onto a condition leaf's evaluated edge. -/
inductive EdgeEvent where
  | checkBase : BaseState → EdgeEvent
  | contractCall : EdgeEvent
  deriving DecidableEq, Repr

/-- Admission of a single indirect actual: strictly `Borrowed` and a supported
indirect read/address/subscript form. -/
def admitsActual (a : IndirectActual) : Bool :=
  a.mode == .borrowed && a.kind != .unsupported

/-- Admission of a condition call site with indirect actuals: contracted
(non-held, non-withdrawn, non-recursive) callee, resource-free result, and
every indirect actual admitted. -/
def admitsCall (c : CondCallSite) : Bool :=
  c.standing == .contracted && c.resultFree && c.actuals.all admitsActual

/-- Lower a condition call site into its argument-read obligations followed by
the `ContractCall`, or `none` if any admission premise fails. -/
def lowerCall (c : CondCallSite) : Option (List EdgeEvent) :=
  if admitsCall c then
    some (c.actuals.map (fun a => EdgeEvent.checkBase a.base) ++ [EdgeEvent.contractCall])
  else
    none

/-- Whether one lowered edge event satisfies its pointer-liveness and
non-nullness obligation. -/
def edgeEventSafe : EdgeEvent → Bool
  | .checkBase .liveNonNull => true
  | .checkBase _ => false
  | .contractCall => true

/-- Whether every event executed along a condition path satisfies its
obligations. -/
def traceSafe (evs : List EdgeEvent) : Bool :=
  evs.all edgeEventSafe

theorem lowerCall_some_iff (c : CondCallSite) :
    (∃ evs, lowerCall c = some evs) ↔ admitsCall c = true := by
  unfold lowerCall
  cases h : admitsCall c with
  | false => simp
  | true => simp

theorem uncontracted_callee_refused (c : CondCallSite)
    (h : c.standing = .uncontracted) : lowerCall c = none := by
  simp [lowerCall, admitsCall, h]

theorem held_or_withdrawn_callee_refused (c : CondCallSite)
    (h : c.standing = .heldOrWithdrawn) : lowerCall c = none := by
  simp [lowerCall, admitsCall, h]

theorem recursive_local_callee_refused (c : CondCallSite)
    (h : c.standing = .recursiveLocal) : lowerCall c = none := by
  simp [lowerCall, admitsCall, h]

theorem custody_result_refused (c : CondCallSite)
    (h : c.resultFree = false) : lowerCall c = none := by
  simp [lowerCall, admitsCall, h]

private theorem any_refused_actual_refuses_call (c : CondCallSite) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (href : admitsActual a = false) :
    lowerCall c = none := by
  have hall : c.actuals.all admitsActual = false := by
    cases h : c.actuals.all admitsActual with
    | false => rfl
    | true =>
      have := List.all_eq_true.mp h a hmem
      rw [href] at this
      cases this
  simp [lowerCall, admitsCall, hall]

theorem owned_actual_refused (c : CondCallSite) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hmode : a.mode = .owned) :
    lowerCall c = none :=
  any_refused_actual_refuses_call c a hmem (by simp [admitsActual, hmode])

theorem released_actual_refused (c : CondCallSite) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hmode : a.mode = .released) :
    lowerCall c = none :=
  any_refused_actual_refuses_call c a hmem (by simp [admitsActual, hmode])

theorem out_actual_refused (c : CondCallSite) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hmode : a.mode = .out) :
    lowerCall c = none :=
  any_refused_actual_refuses_call c a hmem (by simp [admitsActual, hmode])

theorem unsupported_actual_refused (c : CondCallSite) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hkind : a.kind = .unsupported) :
    lowerCall c = none :=
  any_refused_actual_refuses_call c a hmem (by simp [admitsActual, hkind])

theorem admitted_actual_is_borrowed (c : CondCallSite) (evs : List EdgeEvent)
    (hlow : lowerCall c = some evs) (a : IndirectActual) (hmem : a ∈ c.actuals) :
    a.mode = .borrowed := by
  have hadm : admitsCall c = true := (lowerCall_some_iff c).mp ⟨evs, hlow⟩
  simp only [admitsCall, Bool.and_eq_true] at hadm
  have ha : admitsActual a = true := List.all_eq_true.mp hadm.2 a hmem
  simp only [admitsActual, Bool.and_eq_true, beq_iff_eq] at ha
  exact ha.1

theorem lowered_reads_precede_call (c : CondCallSite) (evs : List EdgeEvent)
    (hlow : lowerCall c = some evs) :
    evs = c.actuals.map (fun a => EdgeEvent.checkBase a.base) ++ [EdgeEvent.contractCall] ∧
    evs.getLast? = some .contractCall := by
  unfold lowerCall at hlow
  cases h : admitsCall c with
  | false => rw [h] at hlow; simp at hlow
  | true =>
    rw [h] at hlow
    simp only [↓reduceIte, Option.some.injEq] at hlow
    subst hlow
    constructor
    · rfl
    · simp

private theorem bad_base_makes_trace_unsafe (c : CondCallSite) (evs : List EdgeEvent)
    (hlow : lowerCall c = some evs) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hbad : edgeEventSafe (.checkBase a.base) = false) :
    traceSafe evs = false := by
  obtain ⟨heqs, _⟩ := lowered_reads_precede_call c evs hlow
  subst heqs
  have hmemEv : EdgeEvent.checkBase a.base ∈
      c.actuals.map (fun x => EdgeEvent.checkBase x.base) ++ [EdgeEvent.contractCall] :=
    List.mem_append_left _ (List.mem_map_of_mem hmem)
  cases h : traceSafe (c.actuals.map (fun x => EdgeEvent.checkBase x.base) ++ [EdgeEvent.contractCall]) with
  | false => rfl
  | true =>
    have := List.all_eq_true.mp h _ hmemEv
    rw [hbad] at this
    cases this

theorem unguarded_null_base_not_safe (c : CondCallSite) (evs : List EdgeEvent)
    (hlow : lowerCall c = some evs) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hbase : a.base = .maybeNull) :
    traceSafe evs = false :=
  bad_base_makes_trace_unsafe c evs hlow a hmem (by simp [edgeEventSafe, hbase])

theorem known_null_base_not_safe (c : CondCallSite) (evs : List EdgeEvent)
    (hlow : lowerCall c = some evs) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hbase : a.base = .knownNull) :
    traceSafe evs = false :=
  bad_base_makes_trace_unsafe c evs hlow a hmem (by simp [edgeEventSafe, hbase])

theorem released_base_not_safe (c : CondCallSite) (evs : List EdgeEvent)
    (hlow : lowerCall c = some evs) (a : IndirectActual)
    (hmem : a ∈ c.actuals) (hbase : a.base = .released) :
    traceSafe evs = false :=
  bad_base_makes_trace_unsafe c evs hlow a hmem (by simp [edgeEventSafe, hbase])

theorem all_live_nonnull_bases_safe (c : CondCallSite) (evs : List EdgeEvent)
    (hlow : lowerCall c = some evs)
    (hlive : ∀ a ∈ c.actuals, a.base = .liveNonNull) :
    traceSafe evs = true := by
  obtain ⟨heqs, _⟩ := lowered_reads_precede_call c evs hlow
  subst heqs
  unfold traceSafe
  rw [List.all_eq_true]
  intro ev hev
  rw [List.mem_append] at hev
  cases hev with
  | inl hmap =>
    rw [List.mem_map] at hmap
    obtain ⟨a, ha, rfl⟩ := hmap
    simp [edgeEventSafe, hlive a ha]
  | inr hcall =>
    simp only [List.mem_singleton] at hcall
    subst hcall
    rfl

/-- Composing lowered indirect-argument edge events with the condition-call
desugaring preserves exact C short-circuit evaluation for every leaf valuation. -/
theorem desugared_condition_preserves_c_evaluation
    (v : Nat → Bool) (cond : Cond EdgeEvent) :
    run v (desugar cond) = eval v cond :=
  the_desugaring_is_c_evaluation v cond

theorem short_circuit_and_skips_rhs_reads_when_lhs_false
    (v : Nat → Bool) (lhs rhs : Cond EdgeEvent)
    (hfalse : (eval v lhs).2 = false) :
    (run v (desugar (Cond.and lhs rhs))).1 = (eval v lhs).1 := by
  rw [desugared_condition_preserves_c_evaluation]
  simp [eval, hfalse]

theorem short_circuit_and_checks_rhs_reads_when_lhs_true
    (v : Nat → Bool) (lhs rhs : Cond EdgeEvent)
    (htrue : (eval v lhs).2 = true) :
    (run v (desugar (Cond.and lhs rhs))).1 = (eval v lhs).1 ++ (eval v rhs).1 := by
  rw [desugared_condition_preserves_c_evaluation]
  simp [eval, htrue]

theorem short_circuit_or_skips_rhs_reads_when_lhs_true
    (v : Nat → Bool) (lhs rhs : Cond EdgeEvent)
    (htrue : (eval v lhs).2 = true) :
    (run v (desugar (Cond.or lhs rhs))).1 = (eval v lhs).1 := by
  rw [desugared_condition_preserves_c_evaluation]
  simp [eval, htrue]

theorem short_circuit_or_checks_rhs_reads_when_lhs_false
    (v : Nat → Bool) (lhs rhs : Cond EdgeEvent)
    (hfalse : (eval v lhs).2 = false) :
    (run v (desugar (Cond.or lhs rhs))).1 = (eval v lhs).1 ++ (eval v rhs).1 := by
  rw [desugared_condition_preserves_c_evaluation]
  simp [eval, hfalse]

/-- Short-circuit `if (p && f(p->x) == 0)`: on the `p != NULL` edge, the RHS
argument read sees `BaseState.liveNonNull` and discharges safely. -/
theorem short_circuit_guarded_and_is_safe
    (v : Nat → Bool) (hguard : v 0 = true) :
    let call : CondCallSite := {
      standing := .contracted,
      resultFree := true,
      actuals := [{ mode := .borrowed, kind := .memberRead, base := .liveNonNull }]
    }
    ∃ evs, lowerCall call = some evs ∧
      traceSafe (run v (desugar (Cond.and (Cond.leaf 0 []) (Cond.leaf 1 evs)))).1 = true := by
  refine ⟨[.checkBase .liveNonNull, .contractCall], rfl, ?_⟩
  rw [desugared_condition_preserves_c_evaluation]
  simp [eval, hguard, traceSafe, edgeEventSafe]

/-- Inverted short-circuit `if (!p && f(p->x) == 0)`: on the `!p` true edge,
the RHS argument read sees `BaseState.knownNull` and fails its obligation. -/
theorem short_circuit_inverted_guard_is_unsafe
    (v : Nat → Bool) (hnull : v 0 = false) :
    let call : CondCallSite := {
      standing := .contracted,
      resultFree := true,
      actuals := [{ mode := .borrowed, kind := .memberRead, base := .knownNull }]
    }
    ∃ evs, lowerCall call = some evs ∧
      traceSafe (run v (desugar (Cond.and (Cond.not (Cond.leaf 0 [])) (Cond.leaf 1 evs)))).1 = false := by
  refine ⟨[.checkBase .knownNull, .contractCall], rfl, ?_⟩
  rw [desugared_condition_preserves_c_evaluation]
  simp [eval, hnull, traceSafe, edgeEventSafe]

end QCore.ConditionCallIndirectArg
