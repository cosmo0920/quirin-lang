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

import QCore.ContractRevisionMode

/-!
# Route-level enforcement of contract revision pins

Card **W45-REVISION-PIN-ROUTES** (contract spec §C06.2).

`qcore_audit::contract_revision::apply_pins` runs on the four `quirin-audit`
verdict-publishing routes (`current`, `contracts`, configured `CONFIG.json`,
and `pinned`). Direct gateway callers (`analyze_unrestricted_c11`) and compiler
source routes (`source.extern-call.v1`, `source.ffi.v1`,
`source.quant-variant.v1`) do not evaluate revision pins against an audited C
source.

This module models the complete route inventory and proves the fail-closed
boundary:
* A pinned contract is admitted **if and only if** the route evaluates pins AND
  the pin was evaluated and matched against the audited source.
* Every non-evaluating route (`gatewayDirect`, `sourceExternCall`, `sourceFfi`,
  `sourceQuantVariant`) refuses any pinned contract fail-closed as
  `refusedUnevaluated`, yielding `Unknown` (never `Safe`, never `Pending`).
* Every `quirin-audit` route admits a pinned contract when evaluated and
  matched, holds it as `heldMismatch` (`Pending`) when evaluated and
  mismatched, and refuses it as `refusedUnevaluated` (`Unknown`) if unevaluated.
* A `flexible` contract is unaffected and admitted on every route.
-/

namespace QCore.RevisionPinRoutes

open QCore.ContractRevisionMode

/-- Complete inventory of verdict-publishing routes. -/
inductive Route where
  | auditCurrent
  | auditContracts
  | auditConfigured
  | auditPinned
  | gatewayDirect
  | sourceExternCall
  | sourceFfi
  | sourceQuantVariant
  deriving DecidableEq, Repr

/-- Whether `r` evaluates contract revision pins against an audited source via
`qcore_audit::contract_revision::apply_pins`. -/
def Route.evaluatesPins : Route → Bool
  | .auditCurrent => true
  | .auditContracts => true
  | .auditConfigured => true
  | .auditPinned => true
  | .gatewayDirect => false
  | .sourceExternCall => false
  | .sourceFfi => false
  | .sourceQuantVariant => false

/-- Pin evaluation state carried on a loaded contract environment. -/
inductive PinEvalState where
  | unevaluated
  | evaluatedMatched
  | evaluatedMismatched
  deriving DecidableEq, Repr

/-- Route decision for a contract declaration. -/
inductive RouteDecision where
  | admitted
  | heldMismatch
  | refusedUnevaluated
  deriving DecidableEq, Repr

/-- Four-value verdict projection for a call resting solely on this decision. -/
inductive RouteVerdict where
  | safe
  | pending
  | unknown
  deriving DecidableEq, Repr

/-- Fail-closed route decision for a contract with effective revision mode `m`
and pin evaluation state `eval` on route `r`. -/
def routeDecision (r : Route) (m : Mode) (eval : PinEvalState) : RouteDecision :=
  match m with
  | .flexible => .admitted
  | .pinned =>
    if r.evaluatesPins then
      match eval with
      | .evaluatedMatched => .admitted
      | .evaluatedMismatched => .heldMismatch
      | .unevaluated => .refusedUnevaluated
    else
      .refusedUnevaluated

/-- Verdict produced when a call relies on a declaration with decision `d`. -/
def decisionVerdict : RouteDecision → RouteVerdict
  | .admitted => .safe
  | .heldMismatch => .pending
  | .refusedUnevaluated => .unknown

/-- A pinned contract is admitted on route `r` if and only if `r` evaluates
pins and the pin was evaluated and matched against the audited source. -/
theorem pinned_admitted_iff_evaluated_and_matched (r : Route) (eval : PinEvalState) :
    routeDecision r .pinned eval = .admitted ↔
      r.evaluatesPins = true ∧ eval = .evaluatedMatched := by
  cases r <;> cases eval <;> simp [routeDecision, Route.evaluatesPins]

/-- Every route that does not evaluate pins refuses any pinned contract
fail-closed as `refusedUnevaluated`. -/
theorem non_evaluating_route_refuses_pinned (r : Route) (eval : PinEvalState)
    (h : r.evaluatesPins = false) :
    routeDecision r .pinned eval = .refusedUnevaluated := by
  simp [routeDecision, h]

/-- Direct gateway calls never admit a pinned contract without pin evaluation,
and their verdict is `unknown` (never `safe`, never `pending`). -/
theorem gateway_direct_refuses_pinned (eval : PinEvalState) :
    routeDecision .gatewayDirect .pinned eval = .refusedUnevaluated ∧
      decisionVerdict (routeDecision .gatewayDirect .pinned eval) = .unknown := by
  simp [routeDecision, Route.evaluatesPins, decisionVerdict]

/-- Compiler source routes (`source.extern-call.v1`, `source.ffi.v1`,
`source.quant-variant.v1`) never admit a pinned contract. -/
theorem compiler_routes_refuse_pinned (eval : PinEvalState) :
    routeDecision .sourceExternCall .pinned eval = .refusedUnevaluated ∧
      routeDecision .sourceFfi .pinned eval = .refusedUnevaluated ∧
      routeDecision .sourceQuantVariant .pinned eval = .refusedUnevaluated := by
  simp [routeDecision, Route.evaluatesPins]

/-- On any `quirin-audit` route, a matched pin is admitted, a mismatched pin is
held as `heldMismatch` (`pending`), and an unevaluated pin is refused as
`refusedUnevaluated` (`unknown`). -/
theorem audit_route_pinned_cases (r : Route) (h : r.evaluatesPins = true) :
    routeDecision r .pinned .evaluatedMatched = .admitted ∧
      routeDecision r .pinned .evaluatedMismatched = .heldMismatch ∧
      routeDecision r .pinned .unevaluated = .refusedUnevaluated := by
  simp [routeDecision, h]

/-- A flexible contract is admitted on every route regardless of pin evaluation
state. -/
theorem flexible_admitted_on_every_route (r : Route) (eval : PinEvalState) :
    routeDecision r .flexible eval = .admitted := by
  rfl

/-- An unevaluated pinned contract never produces `safe` or `pending` on any
route. -/
theorem unevaluated_pin_is_always_unknown (r : Route) :
    decisionVerdict (routeDecision r .pinned .unevaluated) = .unknown := by
  cases r <;> rfl

/-- A mismatched pinned contract never produces `safe` on any route. -/
theorem mismatched_pin_never_safe (r : Route) :
    decisionVerdict (routeDecision r .pinned .evaluatedMismatched) ≠ .safe := by
  cases r <;> simp [routeDecision, Route.evaluatesPins, decisionVerdict]

end QCore.RevisionPinRoutes
