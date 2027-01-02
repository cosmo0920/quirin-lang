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
Card **GATEWAY-RULE-API-BODY-REWRITE-POSITION** — Lean 4 parity model.

Formalizes the addition of the two non-hold route-map §1 positions
`bodyRewrite` (`"body-rewrite"`) and `derivationRow` (`"derivation-row"`) to
`qcore_gateway_rule_api::Position`, and the placement move of rule 33's
expansion arm (`statement-rewrite` → `body-rewrite`), rule 33's entry-row arm
(`classification` → `derivation-row`), and rule 37's checked-specification
settlement arm (`classification` → `derivation-row`):

1. **Position spelling & round-trip**: every `Position` in `positionAll`
   round-trips through `positionName` / `parsePosition`, spellings are unique,
   and unknown spellings are refused fail-closed (`none`).
2. **Route-map order**: `positionAll` lists all 14 positions in monotonically
   non-decreasing major route-map section order (§1 through §10), with
   `bodyRewrite` and `derivationRow` in §1 immediately after `tokenHold`, and
   `transfer` last.
3. **Non-hold switchability**: `isHold` holds exclusively for `tokenHold` and
   `callHold`; `bodyRewrite` and `derivationRow` are non-hold, so packages
   placed there admit `off = refuses` without violating the hold law.
4. **Placement move parity & fail-closed preservation**: moving rules 33 and 37
   from their legacy effect-based positions to `bodyRewrite` and
   `derivationRow` preserves hold-law validity, switchability, and runtime
   consultation semantics (no `Unknown` outcome can flip to `Safe`).
-/

namespace QCore.GatewayRuleApiBodyRewritePosition

/-- All 14 positions of `qcore_gateway_rule_api::Position` in route-map order. -/
inductive Position where
  | tokenHold
  | bodyRewrite
  | derivationRow
  | statementPre
  | classification
  | callHold
  | statementRewrite
  | statementFallback
  | statementAttribution
  | condition
  | returnRoute
  | returnFallback
  | typedReader
  | transfer
  deriving DecidableEq, Repr

/-- `Position::ALL` in route-map order. -/
def positionAll : List Position :=
  [ .tokenHold
  , .bodyRewrite
  , .derivationRow
  , .statementPre
  , .classification
  , .callHold
  , .statementRewrite
  , .statementFallback
  , .statementAttribution
  , .condition
  , .returnRoute
  , .returnFallback
  , .typedReader
  , .transfer
  ]

/-- `Position::name`. -/
def positionName : Position → String
  | .tokenHold => "token-hold"
  | .bodyRewrite => "body-rewrite"
  | .derivationRow => "derivation-row"
  | .statementPre => "statement-pre"
  | .classification => "classification"
  | .callHold => "call-hold"
  | .statementRewrite => "statement-rewrite"
  | .statementFallback => "statement-fallback"
  | .statementAttribution => "statement-attribution"
  | .condition => "condition"
  | .returnRoute => "return-route"
  | .returnFallback => "return-fallback"
  | .typedReader => "typed-reader"
  | .transfer => "transfer"

/-- `FromStr for Position`: looks up in `positionAll`, refusing unknown names. -/
def parsePosition (s : String) : Option Position :=
  positionAll.find? (fun p => positionName p == s)

/-- Major route-map section number of each `Position::route_map_section`. -/
def routeMapMajorSection : Position → Nat
  | .tokenHold => 1
  | .bodyRewrite => 1
  | .derivationRow => 1
  | .statementPre => 2
  | .classification => 2
  | .callHold => 2
  | .statementRewrite => 2
  | .statementFallback => 2
  | .statementAttribution => 2
  | .condition => 3
  | .returnRoute => 4
  | .returnFallback => 4
  | .typedReader => 7
  | .transfer => 10

/-- `Position::is_hold`: only `tokenHold` and `callHold` narrow on admission. -/
def isHold : Position → Bool
  | .tokenHold => true
  | .callHold => true
  | _ => false

/-- `qcore_gateway_rule_api::Off`. -/
inductive Off where
  | refuses
  | notSwitchable
  deriving DecidableEq, Repr

/-- Hold-law check of `check_registry`: a placement at a hold position requires
    `off = notSwitchable`. -/
def holdLawOk (p : Position) (off : Off) : Bool :=
  !(isHold p) || (off == .notSwitchable)

/-- Abstract arm placement for rules 33 and 37. -/
structure ArmPlacement where
  ruleId : String
  arm : String
  position : Position
  off : Off
  deriving DecidableEq, Repr

/-- The three arms before GATEWAY-RULE-API-BODY-REWRITE-POSITION (placed by effect). -/
def legacyPlacements : List ArmPlacement :=
  [ { ruleId := "33", arm := "removed-selection-expansion", position := .statementRewrite, off := .refuses }
  , { ruleId := "33", arm := "removed-selection-entry", position := .classification, off := .refuses }
  , { ruleId := "37", arm := "asserted-allocation-premise", position := .classification, off := .refuses }
  ]

/-- The three arms after GATEWAY-RULE-API-BODY-REWRITE-POSITION (placed where consulted). -/
def updatedPlacements : List ArmPlacement :=
  [ { ruleId := "33", arm := "removed-selection-expansion", position := .bodyRewrite, off := .refuses }
  , { ruleId := "33", arm := "removed-selection-entry", position := .derivationRow, off := .refuses }
  , { ruleId := "37", arm := "asserted-allocation-premise", position := .derivationRow, off := .refuses }
  ]

/-- Adjacent-pair monotonicity predicate on a list of natural numbers. -/
def nonDecreasing : List Nat → Bool
  | [] => true
  | [_] => true
  | a :: b :: rest => decide (a ≤ b) && nonDecreasing (b :: rest)

/-- Abstract consultation outcome: switching off a switchable rule forces refusal. -/
inductive ConsultAnswer (α : Type) where
  | admit (v : α)
  | refuse
  deriving DecidableEq, Repr

/-- Runtime consultation of an arm depends only on switch state (`ruleOff`),
    switchability (`off`), and the underlying decision `ask`, never on the
    arm's non-hold metadata `Position`. -/
def consultArm {α : Type} (p : ArmPlacement) (ruleOff : Bool) (ask : ConsultAnswer α) :
    ConsultAnswer α :=
  match p.off with
  | .notSwitchable => ask
  | .refuses => if ruleOff then .refuse else ask

-- ============================================================================
-- Theorems
-- ============================================================================

/-- Every `Position` round-trips through `positionName` and `parsePosition`. -/
theorem parsePosition_positionName (p : Position) :
    parsePosition (positionName p) = some p := by
  cases p <;> decide

/-- `positionName` is injective across all 14 positions. -/
theorem positionName_injective (p q : Position) (h : positionName p = positionName q) :
    p = q := by
  cases p <;> cases q <;> first | rfl | (simp [positionName] at h)

/-- Unknown spellings (including underscore variants) are refused fail-closed. -/
theorem parsePosition_unknown_refused :
    parsePosition "body_rewrite" = none ∧
    parsePosition "derivation_row" = none ∧
    parsePosition "" = none := by
  decide

/-- `positionAll` has length 14, monotonically non-decreasing major section
    numbers, and ends with `transfer`. -/
theorem positionAll_route_map_order :
    positionAll.length = 14 ∧
    nonDecreasing (positionAll.map routeMapMajorSection) = true ∧
    positionAll.getLast? = some .transfer := by
  decide

/-- `bodyRewrite` and `derivationRow` are non-hold §1 positions. -/
theorem new_positions_are_section1_non_holds :
    routeMapMajorSection .bodyRewrite = 1 ∧
    routeMapMajorSection .derivationRow = 1 ∧
    isHold .bodyRewrite = false ∧
    isHold .derivationRow = false := by
  decide

/-- `isHold` holds exclusively for `tokenHold` and `callHold`. -/
theorem isHold_iff_token_or_call (p : Position) :
    isHold p = true ↔ p = .tokenHold ∨ p = .callHold := by
  cases p <;> decide

/-- Both new positions satisfy the hold law with `off = refuses`, while holds
    refuse `off = refuses`. -/
theorem holdLaw_new_positions_switchable_and_holds_fixed :
    holdLawOk .bodyRewrite .refuses = true ∧
    holdLawOk .derivationRow .refuses = true ∧
    holdLawOk .tokenHold .refuses = false ∧
    holdLawOk .callHold .refuses = false ∧
    holdLawOk .tokenHold .notSwitchable = true ∧
    holdLawOk .callHold .notSwitchable = true := by
  decide

/-- Every updated placement for rules 33 and 37 satisfies the hold law and
    remains switchable (`off = refuses`). -/
theorem updatedPlacements_valid_and_switchable :
    updatedPlacements.all (fun p => holdLawOk p.position p.off && (p.off == .refuses)) = true := by
  decide

/-- Moving an arm between any two non-hold positions preserves runtime
    consultation semantics identically for every switch state and decision. -/
theorem consultArm_invariant_under_position_move {α : Type}
    (id arm : String) (oldPos newPos : Position) (ruleOff : Bool) (ask : ConsultAnswer α) :
    consultArm { ruleId := id, arm := arm, position := newPos, off := .refuses } ruleOff ask =
    consultArm { ruleId := id, arm := arm, position := oldPos, off := .refuses } ruleOff ask := by
  rfl

/-- Pairwise parity: every moved arm in `updatedPlacements` has the exact same
    runtime consultation behavior as its legacy counterpart in
    `legacyPlacements`, and switching off a rule always refuses (fail-closed). -/
theorem updated_vs_legacy_consult_parity {α : Type} (ruleOff : Bool) (ask : ConsultAnswer α) :
    (updatedPlacements.map (fun p => consultArm p ruleOff ask) =
     legacyPlacements.map (fun p => consultArm p ruleOff ask)) ∧
    (∀ p ∈ updatedPlacements, consultArm p true ask = .refuse) := by
  constructor
  · simp [updatedPlacements, legacyPlacements, consultArm]
  · intro p hp
    simp only [updatedPlacements, List.mem_cons, List.not_mem_nil, or_false] at hp
    rcases hp with rfl | rfl | rfl <;> rfl

end QCore.GatewayRuleApiBodyRewritePosition
