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

import QCore.UncontractedAccessAttribution

/-!
# Bottom-up callee summary cascade and fail-closed residual (card `W45-CALLEE-CASCADE-RESIDUAL`)

Formalizes the fail-closed callee-cascade invariant implemented by
`crates/qcore-c-gateway/src/legacy_summary.rs` (`derive_custody_summaries`) and
its interaction with gateway rule 12k
(`crates/qcore-c-gateway/src/legacy_uncontracted_access.rs`,
`QCore.UncontractedAccessAttribution`):

1. **Monotone fixpoint cascade**: starting from the declared contract
   environment `env₀`, `cascadeStep` installs a summary for a same-unit body
   only when the body is not an external non-`static` `inline` definition
   (`W44-CALLEE-EXTERNAL-INLINE-DEFINITION`), its own body validates `Safe`
   under W4 (`infer_validated_summary`), and every callee it invokes already
   has a contract or validated summary in force.
2. **Fail-closed blocking**:
   - An uncontracted external leaf (no declared contract and no in-unit body)
     never acquires a summary at any fixpoint iteration.
   - An unsummarizable body or an external `inline` body without a declared
     contract never acquires a summary at any fixpoint iteration.
   - Any caller whose callee set contains a permanently uncontracted callee is
     transitively blocked to `Unknown` (never `Safe`), with no optimistic
     fallback.
3. **Rule 12k re-attribution preserves `Unknown`**:
   When a caller's call to an uncontracted cascade leaf is initially refused by
   the lexical indirect-access gate, rule 12k (`reattribute`) rewrites only the
   refusal description to `call to uncontracted function`, keeping the writes,
   keeping the leaf verdict `Unknown`, and keeping the function's composed
   verdict non-`Safe`.
-/

namespace QCore.W45CalleeCascadeResidual

open QCore.UncontractedAccessAttribution

/-! ## Verdict lattice properties (§L21.2: Safe < Pending < Unknown < Unsafe) -/

theorem verdict_join_safe_iff (a b : Verdict) :
    Verdict.join a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

theorem verdict_join_unknown_never_safe_left (b : Verdict) :
    Verdict.join .unknown b ≠ .safe := by
  cases b <;> decide

theorem verdict_join_unknown_never_safe_right (a : Verdict) :
    Verdict.join a .unknown ≠ .safe := by
  cases a <;> decide

theorem verdict_join_comm (a b : Verdict) :
    Verdict.join a b = Verdict.join b a := by
  cases a <;> cases b <;> decide

theorem verdict_join_assoc (a b c : Verdict) :
    Verdict.join (Verdict.join a b) c = Verdict.join a (Verdict.join b c) := by
  cases a <;> cases b <;> cases c <;> decide

/-! ## Callee-summary cascade model (`derive_custody_summaries`) -/

/-- A summary environment records which functions currently have a declared
contract or a validated derived summary in force. -/
abbrev SummaryEnv := String → Bool

/-- Pointwise inclusion order on summary environments: `e₁ ⊆ e₂`. -/
def EnvLe (e₁ e₂ : SummaryEnv) : Prop :=
  ∀ f, e₁ f = true → e₂ f = true

theorem envLe_refl (e : SummaryEnv) : EnvLe e e :=
  fun _ h => h

theorem envLe_trans {e₁ e₂ e₃ : SummaryEnv} (h₁₂ : EnvLe e₁ e₂) (h₂₃ : EnvLe e₂ e₃) :
    EnvLe e₁ e₃ :=
  fun f hf => h₂₃ f (h₁₂ f hf)

/-- Abstract descriptor of a same-unit function body for the W4 cascade. -/
structure CalleeBody where
  /-- Direct and callback callees invoked by this body. -/
  callees : List String
  /-- Whether the body itself validates `Safe` under W4 once its callees are
  covered (`infer_validated_summary`). -/
  bodySummarizable : Bool
  /-- Whether the definition is a C99/C11 external non-`static` `inline`
  definition (`is_external_inline_definition`), which must never publish a
  derived summary. -/
  isExternalInline : Bool := false
  deriving DecidableEq, Repr

/-- A translation unit maps same-unit function names to their `CalleeBody`;
`none` represents an external declaration with no in-unit body. -/
abbrev Program := String → Option CalleeBody

/-- Predicate: every callee in `callees` is covered in `env`. -/
def allCovered (env : SummaryEnv) (callees : List String) : Bool :=
  callees.all env

theorem allCovered_iff (env : SummaryEnv) (callees : List String) :
    allCovered env callees = true ↔ ∀ c ∈ callees, env c = true := by
  simp [allCovered, List.all_eq_true]

theorem allCovered_mono {e₁ e₂ : SummaryEnv} (hle : EnvLe e₁ e₂) (callees : List String)
    (h : allCovered e₁ callees = true) : allCovered e₂ callees = true := by
  rw [allCovered_iff] at h ⊢
  intro c hc
  exact hle c (h c hc)

/-- One bottom-up cascade round (`derive_custody_summaries`): preserves all
existing contracts/summaries and installs a derived summary only when a
same-unit body is non-external-inline, validates `Safe`, and has every callee
already covered in `env`. -/
def cascadeStep (prog : Program) (env : SummaryEnv) (f : String) : Bool :=
  if env f then
    true
  else
    match prog f with
    | none => false
    | some b => !b.isExternalInline && b.bodySummarizable && allCovered env b.callees

/-- `n` iterations of the bottom-up cascade starting from declared contracts `env₀`. -/
def cascadeIter (prog : Program) : Nat → SummaryEnv → SummaryEnv
  | 0, env₀ => env₀
  | n + 1, env₀ => cascadeStep prog (cascadeIter prog n env₀)

/-! ## Fixpoint monotonicity and preservation -/

theorem cascadeStep_inflationary (prog : Program) (env : SummaryEnv) :
    EnvLe env (cascadeStep prog env) := by
  intro f hf
  simp [cascadeStep, hf]

theorem cascadeStep_monotone (prog : Program) {e₁ e₂ : SummaryEnv} (hle : EnvLe e₁ e₂) :
    EnvLe (cascadeStep prog e₁) (cascadeStep prog e₂) := by
  intro f hf
  unfold cascadeStep at hf ⊢
  cases h1 : e₁ f
  · simp [h1] at hf
    cases h2 : e₂ f
    · simp
      cases hp : prog f with
      | none => simp [hp] at hf
      | some b =>
          simp [hp] at hf ⊢
          rcases hf with ⟨⟨hni, hsum⟩, hall⟩
          exact ⟨⟨hni, hsum⟩, allCovered_mono hle b.callees hall⟩
    · simp
  · have h2 : e₂ f = true := hle f h1
    simp [h2]

theorem cascadeIter_monotone_env (prog : Program) (n : Nat) {e₁ e₂ : SummaryEnv}
    (hle : EnvLe e₁ e₂) :
    EnvLe (cascadeIter prog n e₁) (cascadeIter prog n e₂) := by
  induction n with
  | zero => exact hle
  | succ k ih => exact cascadeStep_monotone prog ih

theorem cascadeIter_step_inflationary (prog : Program) (n : Nat) (env₀ : SummaryEnv) :
    EnvLe (cascadeIter prog n env₀) (cascadeIter prog (n + 1) env₀) :=
  cascadeStep_inflationary prog (cascadeIter prog n env₀)

theorem cascadeIter_monotone_steps (prog : Program) (env₀ : SummaryEnv) {m n : Nat}
    (hmn : m ≤ n) :
    EnvLe (cascadeIter prog m env₀) (cascadeIter prog n env₀) := by
  induction hmn with
  | refl => exact envLe_refl _
  | @step k _ ih => exact envLe_trans ih (cascadeIter_step_inflationary prog k env₀)

theorem declared_contract_preserved (prog : Program) (env₀ : SummaryEnv) (n : Nat)
    (f : String) (hdecl : env₀ f = true) :
    cascadeIter prog n env₀ f = true :=
  cascadeIter_monotone_steps prog env₀ (Nat.zero_le n) f hdecl

/-! ## Fail-closed soundness invariants -/

/-- Any newly derived summary at step `n` must come from a non-external-inline,
summarizable same-unit body whose callees are all covered at step `n`. -/
theorem derived_summary_requires_validated_body_and_callees
    (prog : Program) (env₀ : SummaryEnv) (n : Nat) (f : String)
    (hnotdecl : env₀ f = false)
    (hcov : cascadeIter prog n env₀ f = true) :
    ∃ b, prog f = some b ∧ b.isExternalInline = false ∧ b.bodySummarizable = true ∧
      ∀ c ∈ b.callees, cascadeIter prog n env₀ c = true := by
  induction n with
  | zero =>
      simp [cascadeIter, hnotdecl] at hcov
  | succ k ih =>
      unfold cascadeIter cascadeStep at hcov
      cases hk : cascadeIter prog k env₀ f
      · simp [hk] at hcov
        cases hp : prog f with
        | none => simp [hp] at hcov
        | some b =>
            simp [hp] at hcov
            rcases hcov with ⟨⟨hni, hsum⟩, hall⟩
            refine ⟨b, rfl, hni, hsum, ?_⟩
            intro c hc
            have hck : cascadeIter prog k env₀ c = true := (allCovered_iff _ _).mp hall c hc
            exact cascadeIter_step_inflationary prog k env₀ c hck
      · rcases ih hk with ⟨b, hpb, hni, hsum, hcallees⟩
        refine ⟨b, hpb, hni, hsum, ?_⟩
        intro c hc
        exact cascadeIter_step_inflationary prog k env₀ c (hcallees c hc)

/-- Fail-closed invariant 1: an uncontracted external leaf (no declared
contract, no in-unit body) is never summarized at any iteration. -/
theorem uncontracted_leaf_never_summarized
    (prog : Program) (env₀ : SummaryEnv) (f : String)
    (hnotdecl : env₀ f = false) (hnone : prog f = none) :
    ∀ n, cascadeIter prog n env₀ f = false := by
  intro n
  cases h : cascadeIter prog n env₀ f with
  | false => rfl
  | true =>
      rcases derived_summary_requires_validated_body_and_callees prog env₀ n f hnotdecl h with
        ⟨b, hpb, _⟩
      rw [hnone] at hpb
      cases hpb

/-- Fail-closed invariant 2: an unsummarizable body without a declared contract
never publishes a summary at any iteration. -/
theorem unsummarizable_body_never_summarized
    (prog : Program) (env₀ : SummaryEnv) (f : String) (b : CalleeBody)
    (hnotdecl : env₀ f = false) (hbody : prog f = some b)
    (hunsumm : b.bodySummarizable = false) :
    ∀ n, cascadeIter prog n env₀ f = false := by
  intro n
  cases h : cascadeIter prog n env₀ f with
  | false => rfl
  | true =>
      rcases derived_summary_requires_validated_body_and_callees prog env₀ n f hnotdecl h with
        ⟨b', hpb', _, hsum', _⟩
      rw [hbody] at hpb'
      injection hpb' with heq
      subst heq
      rw [hunsumm] at hsum'
      cases hsum'

/-- Fail-closed invariant 3: a non-`static` external `inline` definition
without an explicit contract never publishes a derived summary. -/
theorem external_inline_never_summarized
    (prog : Program) (env₀ : SummaryEnv) (f : String) (b : CalleeBody)
    (hnotdecl : env₀ f = false) (hbody : prog f = some b)
    (hinline : b.isExternalInline = true) :
    ∀ n, cascadeIter prog n env₀ f = false := by
  intro n
  cases h : cascadeIter prog n env₀ f with
  | false => rfl
  | true =>
      rcases derived_summary_requires_validated_body_and_callees prog env₀ n f hnotdecl h with
        ⟨b', hpb', hni', _, _⟩
      rw [hbody] at hpb'
      injection hpb' with heq
      subst heq
      rw [hinline] at hni'
      cases hni'

/-- Fail-closed invariant 4 (transitive blocking): if a caller has no declared
contract and invokes any callee `c` that never acquires a summary, the caller
never acquires a summary at any iteration. -/
theorem caller_blocked_by_uncontracted_callee
    (prog : Program) (env₀ : SummaryEnv) (caller c : String) (b : CalleeBody)
    (hnotdecl : env₀ caller = false)
    (hbody : prog caller = some b)
    (hcalls : c ∈ b.callees)
    (hblocked : ∀ n, cascadeIter prog n env₀ c = false) :
    ∀ n, cascadeIter prog n env₀ caller = false := by
  intro n
  cases h : cascadeIter prog n env₀ caller with
  | false => rfl
  | true =>
      rcases derived_summary_requires_validated_body_and_callees prog env₀ n caller hnotdecl h with
        ⟨b', hpb', _, _, hcallees⟩
      rw [hbody] at hpb'
      injection hpb' with heq
      subst heq
      have hcTrue : cascadeIter prog n env₀ c = true := hcallees c hcalls
      rw [hblocked n] at hcTrue
      cases hcTrue

/-! ## Caller verdict under a cascade environment -/

/-- Verdict assigned to analyzing function `f` under summary environment `env`:
`Safe` only when `f` is covered or its own body is summarizable and every
callee is covered; otherwise fail-closed `Unknown`. -/
def callerVerdict (prog : Program) (env : SummaryEnv) (f : String) : Verdict :=
  if env f then
    .safe
  else
    match prog f with
    | none => .unknown
    | some b =>
        if b.bodySummarizable && allCovered env b.callees then .safe else .unknown

theorem uncontracted_callee_forces_caller_unknown
    (prog : Program) (env : SummaryEnv) (caller c : String) (b : CalleeBody)
    (hnotcov : env caller = false)
    (hbody : prog caller = some b)
    (hcalls : c ∈ b.callees)
    (hunc : env c = false) :
    callerVerdict prog env caller = .unknown := by
  unfold callerVerdict
  simp [hnotcov, hbody]
  intro _
  cases hall : allCovered env b.callees with
  | false => rfl
  | true =>
      have hcTrue := (allCovered_iff env b.callees).mp hall c hcalls
      rw [hunc] at hcTrue
      cases hcTrue

theorem validated_cascade_discharges_caller
    (prog : Program) (env₀ : SummaryEnv) (n : Nat) (caller : String) (b : CalleeBody)
    (hbody : prog caller = some b)
    (hsum : b.bodySummarizable = true)
    (hcallees : ∀ c ∈ b.callees, cascadeIter prog n env₀ c = true) :
    callerVerdict prog (cascadeIter prog n env₀) caller = .safe := by
  unfold callerVerdict
  cases hc : cascadeIter prog n env₀ caller
  · simp [hbody, hsum, (allCovered_iff _ _).mpr hcallees]
  · simp

theorem caller_verdict_stays_unknown_with_blocked_callee
    (prog : Program) (env₀ : SummaryEnv) (caller c : String) (b : CalleeBody)
    (hnotdecl : env₀ caller = false)
    (hbody : prog caller = some b)
    (hcalls : c ∈ b.callees)
    (hblocked : ∀ n, cascadeIter prog n env₀ c = false) :
    ∀ n, callerVerdict prog (cascadeIter prog n env₀) caller = .unknown := by
  intro n
  exact uncontracted_callee_forces_caller_unknown
    prog (cascadeIter prog n env₀) caller c b
    (caller_blocked_by_uncontracted_callee prog env₀ caller c b hnotdecl hbody hcalls hblocked n)
    hbody hcalls (hblocked n)

/-! ## Bridge to rule 12k (`QCore.UncontractedAccessAttribution`) -/

/-- When a caller invokes an uncontracted cascade leaf `c` (`env c = false`)
through an indirect-access argument refused by the lexical gate, rule 12k
(`reattribute`) rewrites the refusal description to `call to uncontracted
function` while preserving `writes` and keeping the node verdict `Unknown`. -/
theorem rule12k_reattributes_uncontracted_cascade_leaf_preserving_unknown
    (env : SummaryEnv) (c : String) (w : List String) (w' : List String)
    (hunc : env c = false) :
    let call : Call := {
      callee := c
      contracted := env c
      heldCallee := false
      readsDescriptor := false
    }
    let reading := some (Node.refusal (.uncontracted c) w')
    reattribute call reading (.refusal .gate w) = .refusal (.uncontracted c) w ∧
      verdict (reattribute call reading (.refusal .gate w)) = .unknown := by
  simp [reattribute, verdict, hunc]

/-- Rule 12k never promotes a gate-refused node to `Safe`, regardless of
whether the callee is contracted, held, or uncontracted. -/
theorem rule12k_never_promotes_gate_refusal_to_safe
    (call : Call) (reading : Option Node) (w : List String) :
    verdict (reattribute call reading (.refusal .gate w)) ≠ .safe := by
  rcases the_result_is_the_gate_refusal_or_the_callees call reading w with h | h <;>
    simp [h, verdict]

/-- Composing a rule-12k re-attributed gate refusal with any other node verdict
never yields `Safe`. -/
theorem rule12k_composed_verdict_never_safe
    (call : Call) (reading : Option Node) (w : List String) (other : Verdict) :
    Verdict.join (verdict (reattribute call reading (.refusal .gate w))) other ≠ .safe := by
  rcases the_result_is_the_gate_refusal_or_the_callees call reading w with h | h
  · rw [h]; exact verdict_join_unknown_never_safe_left other
  · rw [h]; exact verdict_join_unknown_never_safe_left other

/-! ## Concrete conformance witness -/

private def sampleEnv₀ : SummaryEnv
  | "c_touch" => true
  | _ => false

private def sampleProg : Program
  | "hop1" => some { callees := ["c_touch"], bodySummarizable := true }
  | "hop2" => some { callees := ["hop1"], bodySummarizable := true }
  | "top_ok" => some { callees := ["hop2"], bodySummarizable := true }
  | "mid_blocked" => some { callees := ["ext_uncontracted"], bodySummarizable := true }
  | "top_blocked" => some { callees := ["mid_blocked"], bodySummarizable := true }
  | "inline_helper" => some {
      callees := ["c_touch"],
      bodySummarizable := true,
      isExternalInline := true
    }
  | "top_inline" => some { callees := ["inline_helper"], bodySummarizable := true }
  | _ => none

theorem concrete_w45_callee_cascade_residual_witness :
    cascadeIter sampleProg 1 sampleEnv₀ "hop1" = true ∧
    cascadeIter sampleProg 2 sampleEnv₀ "hop2" = true ∧
    callerVerdict sampleProg (cascadeIter sampleProg 2 sampleEnv₀) "top_ok" = .safe ∧
    cascadeIter sampleProg 3 sampleEnv₀ "mid_blocked" = false ∧
    callerVerdict sampleProg (cascadeIter sampleProg 3 sampleEnv₀) "top_blocked" = .unknown ∧
    cascadeIter sampleProg 3 sampleEnv₀ "inline_helper" = false ∧
    callerVerdict sampleProg (cascadeIter sampleProg 3 sampleEnv₀) "top_inline" = .unknown ∧
    reattribute
      { callee := "ext_uncontracted", contracted := false, heldCallee := false, readsDescriptor := false }
      (some (.refusal (.uncontracted "ext_uncontracted") []))
      (.refusal .gate ["x"]) =
      .refusal (.uncontracted "ext_uncontracted") ["x"] := by
  decide

end QCore.W45CalleeCascadeResidual
