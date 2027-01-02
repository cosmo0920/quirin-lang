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

import QCore.CallInstantiation

/-!
# Recursive-component admission boundary (card CG03-RECURSIVE-COMPONENT-ADMISSIONS, rule 10u)

Formalizes the boundary between:
- **CG03 operand/condition/desugared acceptance** (`QCore.CallInstantiation.accept`,
  implemented in `crates/qcore-c-gateway/src/call_instantiation.rs`,
  `legacy_call_instantiation.rs`, and `legacy_condition_desugar.rs`), which
  refuses any callee in the caller's recursive component (direct self-recursion
  or mutual recursion) in every use, never relying on a provisional summary; and
- **Non-recursive validated local callees** (defined in the translation unit
  outside the caller's strongly connected component), which carry a validated
  summary and are admitted by CG03 under the use-appropriate result discipline.

Direct statement and whole-call `return` consumers that participate in the
fixed-point validation of a recursive component are modeled separately from
CG03's operand/condition/desugared acceptance.
-/

namespace QCore.RecursiveComponentBoundary

open QCore.CallInstantiation

/-- A translation unit's direct-call graph over function identifiers (`Nat`),
together with the predicate `defined` stating which identifiers have a body in
this translation unit. -/
structure CallGraph where
  defined : Nat → Bool
  calls : Nat → Nat → Prop

/-- Reflexive-transitive reachability in the direct-call graph, restricted to
locally defined functions (`defined`). -/
inductive Reaches (g : CallGraph) : Nat → Nat → Prop where
  | refl (f : Nat) (hdef : g.defined f = true) : Reaches g f f
  | step {a b c : Nat} (hdef : g.defined a = true) (hedge : g.calls a b)
      (hrest : Reaches g b c) : Reaches g a c

/-- A callee is in the caller's recursive component when it is locally defined
and can reach the caller through the unit's direct-call graph (covering both
direct self-recursion `callee = caller` and mutual recursion `callee →+ caller`).
This mirrors `Parser::recursive_local_callee` in `legacy_condition_desugar.rs`. -/
def inRecursiveComponent (g : CallGraph) (caller callee : Nat) : Prop :=
  g.defined callee = true ∧ Reaches g callee caller

/-- Summary provenance for a callee relative to a caller in `g`. -/
inductive SummaryStanding where
  | declaredExternal
  | validatedLocal
  | provisionalRecursive
  deriving DecidableEq, Repr

/-- Map `SummaryStanding` to `QCore.CallInstantiation.Standing`. -/
def toStanding : SummaryStanding → Standing
  | .declaredExternal => .declared
  | .validatedLocal => .validated
  | .provisionalRecursive => .recursive

/-- Relational specification of `Parser::call_standing` (fail-closed when
`callerKnown = false`, matching `if state.function.is_empty() { return Some(callee) }`). -/
inductive StandingOf (g : CallGraph) : Bool → Nat → Nat → SummaryStanding → Prop where
  | unknownCaller (caller callee : Nat) :
      StandingOf g false caller callee .provisionalRecursive
  | external (caller callee : Nat) (hundef : g.defined callee = false) :
      StandingOf g true caller callee .declaredExternal
  | recursive (caller callee : Nat) (hrec : inRecursiveComponent g caller callee) :
      StandingOf g true caller callee .provisionalRecursive
  | validated (caller callee : Nat) (hdef : g.defined callee = true)
      (hnotrec : ¬ Reaches g callee caller) :
      StandingOf g true caller callee .validatedLocal

/-- Direct self-recursion (`callee = caller` for a locally defined function)
always places the callee in the caller's recursive component. -/
theorem self_recursion_in_component (g : CallGraph) (f : Nat) (hdef : g.defined f = true) :
    inRecursiveComponent g f f :=
  ⟨hdef, Reaches.refl f hdef⟩

/-- Direct mutual recursion (`ping` calls `pong` and `pong` calls `ping`, both
locally defined) places `pong` in `ping`'s recursive component. -/
theorem mutual_recursion_in_component (g : CallGraph) (ping pong : Nat)
    (hping : g.defined ping = true) (hpong : g.defined pong = true)
    (hpongCallsPing : g.calls pong ping) :
    inRecursiveComponent g ping pong :=
  ⟨hpong, Reaches.step hpong hpongCallsPing (Reaches.refl ping hping)⟩

/-- General cycle: if `callee` reaches `mid` and `mid` calls `caller` (all
locally defined), `callee` is in `caller`'s recursive component. -/
theorem reaches_trans (g : CallGraph) {a b c : Nat}
    (hab : Reaches g a b) (hbc : Reaches g b c) : Reaches g a c := by
  induction hab with
  | refl _ _ => exact hbc
  | step hdef hedge _ ih => exact Reaches.step hdef hedge (ih hbc)

theorem cycle_in_component (g : CallGraph) (caller callee mid : Nat)
    (hcaller : g.defined caller = true) (hcallee : g.defined callee = true)
    (hmid : g.defined mid = true)
    (h1 : Reaches g callee mid) (h2 : g.calls mid caller) :
    inRecursiveComponent g caller callee :=
  ⟨hcallee, reaches_trans g h1 (Reaches.step hmid h2 (Reaches.refl caller hcaller))⟩

/-- `StandingOf` is deterministic: a caller/callee pair has a unique standing. -/
theorem standing_of_deterministic (g : CallGraph) (known : Bool) (caller callee : Nat)
    (s₁ s₂ : SummaryStanding)
    (h₁ : StandingOf g known caller callee s₁)
    (h₂ : StandingOf g known caller callee s₂) : s₁ = s₂ := by
  cases h₁ <;> cases h₂ <;> try rfl
  case external.recursive hundef hrec =>
    exact absurd hrec.1 (by simp [hundef])
  case external.validated hundef hdef _ =>
    exact absurd hdef (by simp [hundef])
  case recursive.external hrec hundef =>
    exact absurd hrec.1 (by simp [hundef])
  case recursive.validated hrec _ hnotrec =>
    exact absurd hrec.2 hnotrec
  case validated.external hdef _ hundef =>
    exact absurd hdef (by simp [hundef])
  case validated.recursive _ hnotrec hrec =>
    exact absurd hrec.2 hnotrec

/-- Any callee in the caller's recursive component is assigned
`provisionalRecursive` standing. -/
theorem recursive_component_has_provisional_standing (g : CallGraph) (caller callee : Nat)
    (s : SummaryStanding)
    (hrec : inRecursiveComponent g caller callee)
    (hs : StandingOf g true caller callee s) : s = .provisionalRecursive :=
  standing_of_deterministic g true caller callee s .provisionalRecursive hs
    (StandingOf.recursive caller callee hrec)

/-- CG03's operand/condition/desugared acceptance refuses every callee in the
caller's recursive component across every `Use`, `ResultClass`, and `identity`
flag, regardless of consumer position. -/
theorem recursive_component_refused_in_every_use (g : CallGraph) (caller callee : Nat)
    (s : SummaryStanding) (c : Consumer) (r : ResultClass) (identity : Bool) (u : Use)
    (hrec : inRecursiveComponent g caller callee)
    (hs : StandingOf g true caller callee s) :
    decideAt c (toStanding s) r identity u = .recursiveLocal := by
  have hprov := recursive_component_has_provisional_standing g caller callee s hrec hs
  subst hprov
  simp [decideAt, toStanding, accept]

/-- Direct self-recursion is refused by CG03 in every operand/condition/desugared use. -/
theorem self_recursive_callee_refused (g : CallGraph) (f : Nat) (s : SummaryStanding)
    (c : Consumer) (r : ResultClass) (identity : Bool) (u : Use)
    (hdef : g.defined f = true)
    (hs : StandingOf g true f f s) :
    decideAt c (toStanding s) r identity u = .recursiveLocal :=
  recursive_component_refused_in_every_use g f f s c r identity u
    (self_recursion_in_component g f hdef) hs

/-- Mutual recursion (`ping` <-> `pong`) is refused by CG03 in every
operand/condition/desugared use. -/
theorem mutually_recursive_callee_refused (g : CallGraph) (ping pong : Nat)
    (s : SummaryStanding) (c : Consumer) (r : ResultClass) (identity : Bool) (u : Use)
    (hping : g.defined ping = true) (hpong : g.defined pong = true)
    (hpongCallsPing : g.calls pong ping)
    (hs : StandingOf g true ping pong s) :
    decideAt c (toStanding s) r identity u = .recursiveLocal :=
  recursive_component_refused_in_every_use g ping pong s c r identity u
    (mutual_recursion_in_component g ping pong hping hpong hpongCallsPing) hs

/-- Fail-closed unknown caller: when the enclosing function name is unknown,
CG03 refuses the call as `recursiveLocal`. -/
theorem unknown_caller_refused (g : CallGraph) (caller callee : Nat)
    (s : SummaryStanding) (c : Consumer) (r : ResultClass) (identity : Bool) (u : Use)
    (hs : StandingOf g false caller callee s) :
    decideAt c (toStanding s) r identity u = .recursiveLocal := by
  cases hs
  simp [decideAt, toStanding, accept]

/-- Provisional summary exclusion: CG03 never admits any call whose standing is
`provisionalRecursive`. Equivalently, any CG03 admission must come from a
declared external contract or a validated local summary. -/
theorem cg03_never_admits_provisional_summary (g : CallGraph) (known : Bool) (caller callee : Nat)
    (s : SummaryStanding) (c : Consumer) (r : ResultClass) (identity : Bool) (u : Use)
    (hs : StandingOf g known caller callee s)
    (hadmit : decideAt c (toStanding s) r identity u = .accept) :
    s = .declaredExternal ∨ s = .validatedLocal := by
  cases s with
  | declaredExternal => exact Or.inl rfl
  | validatedLocal => exact Or.inr rfl
  | provisionalRecursive =>
    simp [decideAt, toStanding, accept] at hadmit

/-- Positive control: a non-recursive locally defined callee (`defined callee`
and `¬ Reaches g callee caller`) receives `validatedLocal` standing and is
admitted by CG03 in `tested` (condition / scalar return operand) use whenever
its result is resource-free (`none` or `derived`). -/
theorem validated_nonrecursive_local_admitted_in_condition (g : CallGraph) (caller callee : Nat)
    (c : Consumer) (r : ResultClass) (identity : Bool)
    (hdef : g.defined callee = true)
    (hnotrec : ¬ Reaches g callee caller)
    (hfree : r.resourceFree = true) :
    ∃ s : SummaryStanding,
      StandingOf g true caller callee s ∧
      s = .validatedLocal ∧
      decideAt c (toStanding s) r identity .tested = .accept := by
  refine ⟨.validatedLocal, StandingOf.validated caller callee hdef hnotrec, rfl, ?_⟩
  simp [decideAt, toStanding, accept, hfree]

/-- Boundary separation: even if an older fixed-point consumer (direct statement
or whole-call `return`) admits a recursive-component callee during SCC
validation, CG03's operand/condition/desugared acceptance still declines it
with `recursiveLocal`. -/
inductive LegacyFixedPointConsumer where
  | directStatement
  | wholeCallReturn
  deriving DecidableEq, Repr

/-- An older fixed-point consumer may admit a recursive-component callee on its
own fixed-point route, while CG03 declines it. -/
theorem fixed_point_admission_does_not_widen_cg03 (_legacy : LegacyFixedPointConsumer)
    (g : CallGraph) (caller callee : Nat) (s : SummaryStanding)
    (c : Consumer) (r : ResultClass) (identity : Bool) (u : Use)
    (hrec : inRecursiveComponent g caller callee)
    (hs : StandingOf g true caller callee s) :
    decideAt c (toStanding s) r identity u ≠ .accept := by
  rw [recursive_component_refused_in_every_use g caller callee s c r identity u hrec hs]
  decide

end QCore.RecursiveComponentBoundary
