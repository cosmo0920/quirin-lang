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

import QCore.VariadicTailActuals

/-!
# Variadic-tail identity conditionals (card CG26-TAIL-IDENTITY-CONDITIONALS)

Formalizes the fail-closed soundness boundary of gateway rule 12g
(`crates/qcore-c-gateway/src/variadic_tail_actuals.rs`) for `?:` conditional
expressions appearing as trailing actuals of a declared variadic call.

Rule 12g reads a trailing `c ? a : b` actual as custody-free `.data` **only**
when its condition `c`, then-arm `a`, and else-arm `b` are all `.data`
(carrying no tracked identity). Whenever the condition or either arm may carry
a tracked identity — whether `owned`, `freed`, `addressTaken`, or `derived` —
at the top level or nested inside a subexpression, the conditional refuses
fail-closed (`identityOperand` for an identity-carrying condition,
`identityArm` for an identity-carrying arm) and is never read as `.data` or
`.borrowed`.

Conversely, pure data conditionals such as `flag ? "yes" : "no"` and
`n > 0 ? a : b` (where every referenced name carries no tracked identity) are
admitted as `.data` under both data-only and borrowed variadic tails.
-/

namespace QCore.TailIdentityConditionals

open QCore.VariadicTailActuals

/-! ## Tracked-identity origins -/

/-- Provenance of a variable referenced inside a variadic-tail actual. -/
inductive IdentityOrigin where
  /-- Custody-free data: a non-descriptor scalar or never-bound pointer/array. -/
  | pureData
  /-- A live owned allocation tracked by the custody domain. -/
  | owned
  /-- A released allocation whose identity remains tracked for UAF checks. -/
  | freed
  /-- An object whose address was taken (`&p`), escaping alias tracking. -/
  | addressTaken
  /-- A pointer derived from or aliased to a tracked identity. -/
  | derived
  deriving DecidableEq, Repr

/-- Whether an origin may carry a tracked resource identity. -/
def IdentityOrigin.mayCarryIdentity : IdentityOrigin → Bool
  | .pureData => false
  | .owned => true
  | .freed => true
  | .addressTaken => true
  | .derived => true

/-- Environment assigning each `(name, scalar)` its provenance and rule 10l
    answerability. -/
structure OriginEnv where
  origin : Nat → Bool → IdentityOrigin
  answered : Nat → Bool

/-- Project an `OriginEnv` into rule 12g's `Facts`. -/
def OriginEnv.toFacts (env : OriginEnv) : Facts where
  carries n s := (env.origin n s).mayCarryIdentity
  answered := env.answered

theorem pureData_carries_no_identity :
    IdentityOrigin.pureData.mayCarryIdentity = false := rfl

theorem owned_carries_identity :
    IdentityOrigin.owned.mayCarryIdentity = true := rfl

theorem freed_carries_identity :
    IdentityOrigin.freed.mayCarryIdentity = true := rfl

theorem addressTaken_carries_identity :
    IdentityOrigin.addressTaken.mayCarryIdentity = true := rfl

theorem derived_carries_identity :
    IdentityOrigin.derived.mayCarryIdentity = true := rfl

/-! ## General conditional boundary -/

/-- A variadic-tail conditional is never read as a `borrowed` place under
    either tail kind. -/
theorem cond_never_borrowed (f : Facts) (bt : Bool) (c a b : Expr) (n : Nat) :
    read f bt (.cond c a b) ≠ .borrowed n := by
  intro h
  have hroot := (borrowed_is_the_whole_root f bt (.cond c a b) n h).1
  cases hroot

/-- A variadic-tail conditional is admitted as `.data` if and only if its
    condition, then-arm, and else-arm all classify as `.data`. -/
theorem cond_admitted_iff_all_data (f : Facts) (bt : Bool) (c a b : Expr) :
    read f bt (.cond c a b) = .data ↔
      classify f c = .data ∧ classify f a = .data ∧ classify f b = .data := by
  rw [read_data]
  constructor
  · intro h
    simp only [classify] at h
    split at h <;> simp_all
  · rintro ⟨hc, ha, hb⟩
    simp [classify, hc, ha, hb]

/-- If the condition classifies as an identity (and neither arm itself refuses),
    the conditional refuses by name as `.identityOperand`. -/
theorem cond_with_identity_condition_refused_by_name (f : Facts) (bt : Bool)
    (c a b : Expr) (n : Nat) (s : Bool)
    (hc : classify f c = .identity n s)
    (ha : ∀ r, classify f a ≠ .refused r)
    (hb : ∀ r, classify f b ≠ .refused r) :
    read f bt (.cond c a b) = .refused .identityOperand := by
  cases ha' : classify f a with
  | refused r => exact absurd ha' (ha r)
  | data =>
    cases hb' : classify f b with
    | refused r => exact absurd hb' (hb r)
    | data => simp [VariadicTailActuals.read, classify, hc, ha', hb']
    | identity _ _ => simp [VariadicTailActuals.read, classify, hc, ha', hb']
  | identity _ _ =>
    cases hb' : classify f b with
    | refused r => exact absurd hb' (hb r)
    | data => simp [VariadicTailActuals.read, classify, hc, ha', hb']
    | identity _ _ => simp [VariadicTailActuals.read, classify, hc, ha', hb']

/-- If the condition is `.data`, the then-arm classifies as an identity, and
    the else-arm does not refuse, the conditional refuses as `.identityArm`. -/
theorem cond_with_identity_then_arm_refused_by_name (f : Facts) (bt : Bool)
    (c a b : Expr) (n : Nat) (s : Bool)
    (hc : classify f c = .data)
    (ha : classify f a = .identity n s)
    (hb : ∀ r, classify f b ≠ .refused r) :
    read f bt (.cond c a b) = .refused .identityArm := by
  cases hb' : classify f b with
  | refused r => exact absurd hb' (hb r)
  | data => simp [VariadicTailActuals.read, classify, hc, ha, hb']
  | identity _ _ => simp [VariadicTailActuals.read, classify, hc, ha, hb']

/-- If the condition is `.data`, the then-arm does not refuse, and the else-arm
    classifies as an identity, the conditional refuses as `.identityArm`. -/
theorem cond_with_identity_else_arm_refused_by_name (f : Facts) (bt : Bool)
    (c a b : Expr) (n : Nat) (s : Bool)
    (hc : classify f c = .data)
    (ha : ∀ r, classify f a ≠ .refused r)
    (hb : classify f b = .identity n s) :
    read f bt (.cond c a b) = .refused .identityArm := by
  cases ha' : classify f a with
  | refused r => exact absurd ha' (ha r)
  | data => simp [VariadicTailActuals.read, classify, hc, ha', hb]
  | identity _ _ => simp [VariadicTailActuals.read, classify, hc, ha', hb]

/-- Any conditional containing a carrying name anywhere in its condition,
    then-arm, or else-arm (at any nesting depth) is never admitted as `.data`
    and never read as `.borrowed`. -/
theorem cond_with_any_carrying_name_refused (f : Facts) (bt : Bool) (c a b : Expr)
    (p : Nat × Bool)
    (hmem : p ∈ names c ∨ p ∈ names a ∨ p ∈ names b)
    (hcar : f.carries p.1 p.2 = true) :
    read f bt (.cond c a b) ≠ .data ∧ ∀ n, read f bt (.cond c a b) ≠ .borrowed n := by
  refine ⟨fun hd => ?_, cond_never_borrowed f bt c a b⟩
  have hnc := every_data_reading_carries_nothing f bt (.cond c a b) hd
  have hp : p ∈ names (.cond c a b) := by
    simp only [names, List.mem_append]
    rcases hmem with h | h | h
    · exact Or.inl (Or.inl h)
    · exact Or.inl (Or.inr h)
    · exact Or.inr h
  have hfalse := hnc p hp
  rw [hcar] at hfalse
  cases hfalse

/-! ## Fail-closed refusal for every tracked origin -/

/-- `p ? p : ""` refuses as `.identityOperand` whenever `p` has any tracked
    identity origin (`owned`, `freed`, `addressTaken`, or `derived`). -/
theorem cond_self_fallback_refused (env : OriginEnv) (bt : Bool) (p : Nat)
    (h : (env.origin p false).mayCarryIdentity = true) :
    read env.toFacts bt (.cond (.name p false) (.name p false) .lit) =
      .refused .identityOperand := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, h]

/-- `p ? "a" : "b"` refuses as `.identityOperand` whenever `p` is address-taken
    (or any other tracked identity origin). -/
theorem cond_address_taken_condition_refused (env : OriginEnv) (bt : Bool) (p : Nat)
    (h : env.origin p false = .addressTaken) :
    read env.toFacts bt (.cond (.name p false) .lit .lit) =
      .refused .identityOperand := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, h, IdentityOrigin.mayCarryIdentity]

/-- `c ? p : "fallback"` refuses as `.identityArm` when `c` is pure data and
    `p` is an owned pointer. -/
theorem cond_owned_then_arm_refused (env : OriginEnv) (bt : Bool) (c p : Nat)
    (hc : env.origin c true = .pureData)
    (hp : env.origin p false = .owned) :
    read env.toFacts bt (.cond (.name c true) (.name p false) .lit) =
      .refused .identityArm := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, hc, hp, IdentityOrigin.mayCarryIdentity]

/-- `c ? "fallback" : p` refuses as `.identityArm` when `c` is pure data and
    `p` is an owned pointer. -/
theorem cond_owned_else_arm_refused (env : OriginEnv) (bt : Bool) (c p : Nat)
    (hc : env.origin c true = .pureData)
    (hp : env.origin p false = .owned) :
    read env.toFacts bt (.cond (.name c true) .lit (.name p false)) =
      .refused .identityArm := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, hc, hp, IdentityOrigin.mayCarryIdentity]

/-- `c ? p : "fallback"` refuses as `.identityArm` when `p` is freed. -/
theorem cond_freed_arm_refused (env : OriginEnv) (bt : Bool) (c p : Nat)
    (hc : env.origin c true = .pureData)
    (hp : env.origin p false = .freed) :
    read env.toFacts bt (.cond (.name c true) (.name p false) .lit) =
      .refused .identityArm := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, hc, hp, IdentityOrigin.mayCarryIdentity]

/-- `c ? q : "fallback"` refuses as `.identityArm` when `q` is derived. -/
theorem cond_derived_arm_refused (env : OriginEnv) (bt : Bool) (c q : Nat)
    (hc : env.origin c true = .pureData)
    (hq : env.origin q false = .derived) :
    read env.toFacts bt (.cond (.name c true) (.name q false) .lit) =
      .refused .identityArm := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, hc, hq, IdentityOrigin.mayCarryIdentity]

/-- `c ? owned_a : owned_b` refuses as `.identityArm` when both arms are owned. -/
theorem cond_both_arms_owned_refused (env : OriginEnv) (bt : Bool) (c a b : Nat)
    (hc : env.origin c true = .pureData)
    (ha : env.origin a false = .owned)
    (hb : env.origin b false = .owned) :
    read env.toFacts bt (.cond (.name c true) (.name a false) (.name b false)) =
      .refused .identityArm := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, hc, ha, hb, IdentityOrigin.mayCarryIdentity]

/-! ## Positive controls: pure data conditionals -/

/-- A conditional in the arithmetic fragment whose condition and both arms
    carry no tracked identity is admitted as `.data`. -/
theorem pure_data_cond_admitted (f : Facts) (bt : Bool) (c a b : Expr)
    (hac : arithmetic c = true) (haa : arithmetic a = true) (hab : arithmetic b = true)
    (hnc : nothingCarried f c) (hna : nothingCarried f a) (hnb : nothingCarried f b) :
    read f bt (.cond c a b) = .data := by
  rw [cond_admitted_iff_all_data]
  exact ⟨nothing_carried_data f c hac hnc,
         nothing_carried_data f a haa hna,
         nothing_carried_data f b hab hnb⟩

/-- Positive control: `flag ? "yes" : "no"` with a pure-data scalar `flag`
    is admitted as `.data` under either tail. -/
theorem flag_string_cond_admitted (env : OriginEnv) (bt : Bool) (flag : Nat)
    (hf : env.origin flag true = .pureData) :
    read env.toFacts bt (.cond (.name flag true) .lit .lit) = .data := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, hf, IdentityOrigin.mayCarryIdentity]

/-- Positive control: `n > 0 ? a : b` with pure-data scalars `n`, `a`, `b`
    is admitted as `.data` under either tail. -/
theorem scalar_comparison_cond_admitted (env : OriginEnv) (bt : Bool) (n a b : Nat)
    (hn : env.origin n true = .pureData)
    (ha : env.origin a true = .pureData)
    (hb : env.origin b true = .pureData) :
    read env.toFacts bt
      (.cond (.binary false (.name n true) .lit) (.name a true) (.name b true)) = .data := by
  simp [VariadicTailActuals.read, classify, OriginEnv.toFacts, hn, ha, hb, IdentityOrigin.mayCarryIdentity]

/-! ## Fail-closed verdict soundness -/

/-- Admission verdict of one variadic-tail actual reading. -/
inductive TailVerdict where
  | admitted
  | refused
  deriving DecidableEq, Repr

/-- Fail-closed projection from `Reading` to `TailVerdict`: only `.data` and
    `.borrowed` are admitted; every `.refused` stays refused. -/
def tailVerdict : Reading → TailVerdict
  | .data => .admitted
  | .borrowed _ => .admitted
  | .refused _ => .refused

/-- Every variadic-tail conditional referencing any identity-carrying name
    refuses fail-closed (`tailVerdict = .refused`). -/
theorem identity_cond_is_fail_closed (f : Facts) (bt : Bool) (c a b : Expr)
    (p : Nat × Bool)
    (hmem : p ∈ names c ∨ p ∈ names a ∨ p ∈ names b)
    (hcar : f.carries p.1 p.2 = true) :
    tailVerdict (read f bt (.cond c a b)) = .refused := by
  have ⟨hnd, hnb⟩ := cond_with_any_carrying_name_refused f bt c a b p hmem hcar
  cases hr : read f bt (.cond c a b) with
  | data => exact absurd hr hnd
  | borrowed n => exact absurd hr (hnb n)
  | refused _ => rfl

end QCore.TailIdentityConditionals
