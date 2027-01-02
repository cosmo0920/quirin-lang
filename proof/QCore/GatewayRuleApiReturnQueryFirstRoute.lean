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
Card **GATEWAY-RULE-API-RETURN-QUERY-FIRST-ROUTE** — Lean 4 parity model.

Formalizes the transition of `qcore_gateway_rule_api::traits::ReturnQuery` from
non-optional `origin : Nat` and `decided : Stmt` (which forced the first return
route host, rule 36 in `legacy_exact_formal_return.rs`, to fabricate
`origin := usize::MAX` and a dummy refused `Statement::Return`) to honest
`origin : Option Nat` and `decided : Option Stmt`:

1. **First-route equivalence**: `ExactFormalReturnRoute` (rule 36) reads only
   `expression`, `line`, `derivedResultCfg`, and `confirmedFormal`, so querying
   it with `origin := none, decided := none` is extensionally identical to the
   legacy placeholder query.
2. **Fallback parity**: every return fallback (`10s`, `10u`, `10y`, `10z`,
   `11g`, `11i`, `11u`, `12f`) given `origin := some o, decided := some s`
   returns the exact same answer as under the legacy non-optional query.
3. **Fail-closed preservation**: any return fallback invoked with
   `decided := none` refuses, and the stream-origin fallback (`11g`,
   `statement_expression_return`) invoked with `origin := none` also refuses.
   Disabling rule 36 refuses at the first return route. Neither change can flip
   any `Unknown` outcome to `Safe`.
-/

namespace QCore.GatewayRuleApiReturnQueryFirstRoute

/-- Abstract answer of a return route or return fallback (`Answer<Statement>`). -/
inductive RouteAnswer (Stmt : Type) where
  | admit (lowering : Stmt)
  | refuse
  deriving DecidableEq, Repr

/-- Legacy `ReturnQuery` requiring non-optional `origin` and `decided`. -/
structure LegacyReturnQuery (Tok Stmt : Type) where
  expression : List Tok
  line : Nat
  origin : Nat
  decided : Stmt
  deriving DecidableEq, Repr

/-- Honest `ReturnQuery` with optional `origin` and optional `decided`. -/
structure ReturnQuery (Tok Stmt : Type) where
  expression : List Tok
  line : Nat
  origin : Option Nat
  decided : Option Stmt
  deriving DecidableEq, Repr

/-- Construct an honest first-route query: no stream place, no prior decision. -/
def firstRouteQuery (expression : List Tok) (line : Nat) : ReturnQuery Tok Stmt :=
  { expression := expression, line := line, origin := none, decided := none }

/-- Construct an honest fallback query after `return_statement` has decided. -/
def fallbackQuery (expression : List Tok) (line : Nat) (origin : Nat) (decided : Stmt) :
    ReturnQuery Tok Stmt :=
  { expression := expression, line := line, origin := some origin, decided := some decided }

/-- Rule 36's pure decision (`rule_36_exact_formal_return::route::decide`):
    only a one-token return expression in the derived-result CFG asks
    `confirmedFormal`. -/
def rule36Decide {Tok : Type} (derivedResultCfg : Bool) (expression : List Tok)
    (confirmedFormal : Tok → Option Nat) : Option Nat :=
  match expression with
  | [tok] => if derivedResultCfg then confirmedFormal tok else none
  | _ => none

/-- First return route consultation on the honest `ReturnQuery`. -/
def askFirstRoute {Tok Stmt : Type}
    (enabled : Bool)
    (derivedResultCfg : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (q : ReturnQuery Tok Stmt) : RouteAnswer Stmt :=
  if !enabled then
    .refuse
  else
    match rule36Decide derivedResultCfg q.expression (fun tok => confirmedFormal tok q.line) with
    | some param => .admit (lower q.expression q.line param)
    | none => .refuse

/-- First return route consultation on the legacy placeholder `LegacyReturnQuery`. -/
def askFirstRouteLegacy {Tok Stmt : Type}
    (enabled : Bool)
    (derivedResultCfg : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (q : LegacyReturnQuery Tok Stmt) : RouteAnswer Stmt :=
  if !enabled then
    .refuse
  else
    match rule36Decide derivedResultCfg q.expression (fun tok => confirmedFormal tok q.line) with
    | some param => .admit (lower q.expression q.line param)
    | none => .refuse

/-- Classification of return fallback entry requirements in `legacy_route_table::returns`. -/
inductive FallbackKind where
  /-- `10s`, `10u`, `10z`, `11u`, `12f`: require a refused prior statement. -/
  | refusedOnly
  /-- `11g` (`statement_expression_return`): requires a refused prior statement and stream origin. -/
  | needsOriginAndRefused
  /-- `10y` (`nested_call_return`) and `11i` (`atomic_routed_return`): require a prior statement. -/
  | needsDecided
  deriving DecidableEq, Repr

/-- Honest return fallback dispatch (fail-closed when required optional fields are absent). -/
def askReturnFallback {Tok Stmt : Type}
    (kind : FallbackKind)
    (isRefused : Stmt → Bool)
    (runRefused : List Tok → Nat → Option Stmt)
    (runWithOrigin : List Tok → Nat → Nat → Option Stmt)
    (runOnDecided : List Tok → Nat → Stmt → Option Stmt)
    (q : ReturnQuery Tok Stmt) : RouteAnswer Stmt :=
  match kind with
  | .refusedOnly =>
    match q.decided with
    | some s =>
      if isRefused s then
        match runRefused q.expression q.line with
        | some lowered => .admit lowered
        | none => .refuse
      else
        .refuse
    | none => .refuse
  | .needsOriginAndRefused =>
    match q.decided, q.origin with
    | some s, some orig =>
      if isRefused s then
        match runWithOrigin q.expression q.line orig with
        | some lowered => .admit lowered
        | none => .refuse
      else
        .refuse
    | _, _ => .refuse
  | .needsDecided =>
    match q.decided with
    | some s =>
      match runOnDecided q.expression q.line s with
      | some lowered => .admit lowered
      | none => .refuse
    | none => .refuse

/-- Legacy return fallback dispatch over non-optional `LegacyReturnQuery`. -/
def askReturnFallbackLegacy {Tok Stmt : Type}
    (kind : FallbackKind)
    (isRefused : Stmt → Bool)
    (runRefused : List Tok → Nat → Option Stmt)
    (runWithOrigin : List Tok → Nat → Nat → Option Stmt)
    (runOnDecided : List Tok → Nat → Stmt → Option Stmt)
    (q : LegacyReturnQuery Tok Stmt) : RouteAnswer Stmt :=
  match kind with
  | .refusedOnly =>
    if isRefused q.decided then
      match runRefused q.expression q.line with
      | some lowered => .admit lowered
      | none => .refuse
    else
      .refuse
  | .needsOriginAndRefused =>
    if isRefused q.decided then
      match runWithOrigin q.expression q.line q.origin with
      | some lowered => .admit lowered
      | none => .refuse
    else
      .refuse
  | .needsDecided =>
    match runOnDecided q.expression q.line q.decided with
    | some lowered => .admit lowered
    | none => .refuse

/-- First-route consultation is independent of `origin` and `decided`. -/
theorem firstRoute_ignores_origin_and_decided {Tok Stmt : Type}
    (enabled derivedResultCfg : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (expr : List Tok) (line : Nat)
    (orig₁ orig₂ : Option Nat) (dec₁ dec₂ : Option Stmt) :
    askFirstRoute enabled derivedResultCfg confirmedFormal lower
      { expression := expr, line := line, origin := orig₁, decided := dec₁ } =
    askFirstRoute enabled derivedResultCfg confirmedFormal lower
      { expression := expr, line := line, origin := orig₂, decided := dec₂ } := by
  rfl

/-- Honest first-route query (`origin := none, decided := none`) is extensionally
    equivalent to the legacy placeholder query (`usize::MAX` + dummy refusal). -/
theorem firstRoute_equiv_legacy_placeholder {Tok Stmt : Type}
    (enabled derivedResultCfg : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (expr : List Tok) (line placeholderOrigin : Nat) (dummyRefused : Stmt) :
    askFirstRoute enabled derivedResultCfg confirmedFormal lower
      (firstRouteQuery expr line) =
    askFirstRouteLegacy enabled derivedResultCfg confirmedFormal lower
      { expression := expr, line := line, origin := placeholderOrigin, decided := dummyRefused } := by
  rfl

/-- Disabling rule 36 refuses unconditionally at the first return route. -/
theorem firstRoute_off_refuses {Tok Stmt : Type}
    (derivedResultCfg : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (q : ReturnQuery Tok Stmt) :
    askFirstRoute false derivedResultCfg confirmedFormal lower q = .refuse := by
  rfl

/-- Outside the derived-result CFG, rule 36 refuses unconditionally. -/
theorem firstRoute_non_derived_refuses {Tok Stmt : Type}
    (enabled : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (q : ReturnQuery Tok Stmt) :
    askFirstRoute enabled false confirmedFormal lower q = .refuse := by
  unfold askFirstRoute rule36Decide
  cases enabled <;> cases q.expression with
  | nil => rfl
  | cons hd tl =>
    cases tl <;> rfl

/-- When the source conjunction has no confirmation for a bare formal return,
    rule 36 refuses. -/
theorem firstRoute_unconfirmed_refuses {Tok Stmt : Type}
    (enabled derivedResultCfg : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (tok : Tok) (line : Nat) (orig : Option Nat) (dec : Option Stmt)
    (h : confirmedFormal tok line = none) :
    askFirstRoute enabled derivedResultCfg confirmedFormal lower
      { expression := [tok], line := line, origin := orig, decided := dec } = .refuse := by
  unfold askFirstRoute rule36Decide
  cases enabled <;> cases derivedResultCfg <;> simp [h]

/-- Fail-closed preservation: every return fallback refuses when `decided = none`. -/
theorem fallback_refuses_without_decided {Tok Stmt : Type}
    (kind : FallbackKind)
    (isRefused : Stmt → Bool)
    (runRefused : List Tok → Nat → Option Stmt)
    (runWithOrigin : List Tok → Nat → Nat → Option Stmt)
    (runOnDecided : List Tok → Nat → Stmt → Option Stmt)
    (expr : List Tok) (line : Nat) (origin : Option Nat) :
    askReturnFallback kind isRefused runRefused runWithOrigin runOnDecided
      { expression := expr, line := line, origin := origin, decided := none } = .refuse := by
  cases kind <;> rfl

/-- Fail-closed preservation: `statement_expression_return` (`11g`) refuses
    when `origin = none`, even if `decided = some s`. -/
theorem originFallback_refuses_without_origin {Tok Stmt : Type}
    (isRefused : Stmt → Bool)
    (runRefused : List Tok → Nat → Option Stmt)
    (runWithOrigin : List Tok → Nat → Nat → Option Stmt)
    (runOnDecided : List Tok → Nat → Stmt → Option Stmt)
    (expr : List Tok) (line : Nat) (decided : Option Stmt) :
    askReturnFallback .needsOriginAndRefused isRefused runRefused runWithOrigin runOnDecided
      { expression := expr, line := line, origin := none, decided := decided } = .refuse := by
  cases decided <;> rfl

/-- Exact parity for all return fallbacks when both `origin` and `decided` are
    supplied (`fallbackQuery`). -/
theorem fallback_equiv_legacy_when_present {Tok Stmt : Type}
    (kind : FallbackKind)
    (isRefused : Stmt → Bool)
    (runRefused : List Tok → Nat → Option Stmt)
    (runWithOrigin : List Tok → Nat → Nat → Option Stmt)
    (runOnDecided : List Tok → Nat → Stmt → Option Stmt)
    (expr : List Tok) (line orig : Nat) (decided : Stmt) :
    askReturnFallback kind isRefused runRefused runWithOrigin runOnDecided
      (fallbackQuery expr line orig decided) =
    askReturnFallbackLegacy kind isRefused runRefused runWithOrigin runOnDecided
      { expression := expr, line := line, origin := orig, decided := decided } := by
  cases kind <;> rfl

/-- Fail-closed verdict preservation: an honest query never admits where the
    legacy placeholder query refused. -/
theorem honest_firstRoute_never_promotes_refusal {Tok Stmt : Type}
    (enabled derivedResultCfg : Bool)
    (confirmedFormal : Tok → Nat → Option Nat)
    (lower : List Tok → Nat → Nat → Stmt)
    (expr : List Tok) (line placeholderOrigin : Nat) (dummyRefused : Stmt)
    (h : askFirstRouteLegacy enabled derivedResultCfg confirmedFormal lower
      { expression := expr, line := line, origin := placeholderOrigin, decided := dummyRefused } = .refuse) :
    askFirstRoute enabled derivedResultCfg confirmedFormal lower
      (firstRouteQuery expr line) = .refuse := by
  rw [firstRoute_equiv_legacy_placeholder enabled derivedResultCfg confirmedFormal lower
    expr line placeholderOrigin dummyRefused]
  exact h

end QCore.GatewayRuleApiReturnQueryFirstRoute
