// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card **GATEWAY-RULE-API-BODY-REWRITE-POSITION** — LLP64-safe integration
//! test verifying:
//!
//! 1. `Position::BodyRewrite` (`"body-rewrite"`) and `Position::DerivationRow`
//!    (`"derivation-row"`) round-trip through `name()`, `Display`, and
//!    `FromStr`, while unknown spellings are refused fail-closed.
//! 2. `Position::ALL` preserves route-map section order (`§1` through `§10`,
//!    with `BodyRewrite` and `DerivationRow` in `§1` immediately after
//!    `TokenHold`, and `Transfer` last) with unique names.
//! 3. Both new positions are non-hold (`!is_hold()`), so packages placed there
//!    are switchable (`Off::Refuses`) under `check_registry` and `RulesOff`,
//!    whereas holds (`TokenHold`, `CallHold`) still require
//!    `Off::NotSwitchable`.
//! 4. Registry placement parity in `qcore_c_gateway::gateway_rules::REGISTRY`:
//!    rule `33`'s expansion arm sits at `Position::BodyRewrite`, rule `33`'s
//!    entry-row arm and rule `37`'s checked-specification settlement arm sit
//!    at `Position::DerivationRow`, and both rules remain switchable.

use qcore_c_gateway::gateway_rules::REGISTRY;
use qcore_gateway_rule_api::{
    Off, Placement, Position, RuleEntry, RulesOff, SwitchError, check_registry,
};

#[test]
fn body_rewrite_and_derivation_row_round_trip_and_refuse_unknowns() {
    assert_eq!(Position::BodyRewrite.name(), "body-rewrite");
    assert_eq!(Position::BodyRewrite.to_string(), "body-rewrite");
    assert_eq!(
        "body-rewrite".parse::<Position>(),
        Ok(Position::BodyRewrite)
    );

    assert_eq!(Position::DerivationRow.name(), "derivation-row");
    assert_eq!(Position::DerivationRow.to_string(), "derivation-row");
    assert_eq!(
        "derivation-row".parse::<Position>(),
        Ok(Position::DerivationRow)
    );

    for position in Position::ALL {
        assert_eq!(position.name().parse::<Position>(), Ok(position));
        assert_eq!(position.to_string().parse::<Position>(), Ok(position));
    }

    for invalid in ["body_rewrite", "derivation_row", "body-row", ""] {
        assert!(
            invalid.parse::<Position>().is_err(),
            "unknown position `{invalid}` must be refused"
        );
    }
}

#[test]
fn position_all_order_sections_and_non_hold_classification() {
    assert_eq!(
        Position::ALL,
        [
            Position::TokenHold,
            Position::BodyRewrite,
            Position::DerivationRow,
            Position::StatementPre,
            Position::Classification,
            Position::CallHold,
            Position::StatementRewrite,
            Position::StatementFallback,
            Position::StatementAttribution,
            Position::Condition,
            Position::ReturnRoute,
            Position::ReturnFallback,
            Position::TypedReader,
            Position::Transfer,
        ]
    );

    assert_eq!(Position::BodyRewrite.route_map_section(), "§1");
    assert_eq!(Position::DerivationRow.route_map_section(), "§1");

    let major = |position: Position| -> u32 {
        let digits: String = position
            .route_map_section()
            .trim_start_matches('§')
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().expect("route-map section number")
    };
    let sections: Vec<u32> = Position::ALL.into_iter().map(major).collect();
    assert_eq!(sections, [1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 4, 4, 7, 10]);
    assert!(sections.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(Position::ALL.last(), Some(&Position::Transfer));

    assert!(!Position::BodyRewrite.is_hold());
    assert!(!Position::DerivationRow.is_hold());
    let holds: Vec<Position> = Position::ALL
        .into_iter()
        .filter(|position| position.is_hold())
        .collect();
    assert_eq!(holds, [Position::TokenHold, Position::CallHold]);
}

#[test]
fn non_hold_positions_are_switchable_and_holds_stay_unswitchable() {
    const BODY_ARM: &[Placement] = &[Placement {
        position: Position::BodyRewrite,
        order: None,
        arm: Some("example-body-rewrite"),
        route: "example::expand",
    }];
    const ROW_ARM: &[Placement] = &[Placement {
        position: Position::DerivationRow,
        order: None,
        arm: Some("example-derivation-row"),
        route: "example::row",
    }];
    const HOLD_ARM: &[Placement] = &[Placement {
        position: Position::TokenHold,
        order: None,
        arm: Some("example-token-hold"),
        route: "example::hold",
    }];

    let valid = [
        RuleEntry {
            id: "EX-BODY",
            crate_name: "qcore-c-gateway",
            placements: BODY_ARM,
            lean: &["QCore.GatewayRuleApiBodyRewritePosition"],
            document: "docs/agents/rules/33.md",
            reason_keys: &[],
            off: Off::Refuses,
        },
        RuleEntry {
            id: "EX-ROW",
            crate_name: "qcore-c-gateway",
            placements: ROW_ARM,
            lean: &["QCore.GatewayRuleApiBodyRewritePosition"],
            document: "docs/agents/rules/37.md",
            reason_keys: &[],
            off: Off::Refuses,
        },
        RuleEntry {
            id: "EX-HOLD",
            crate_name: "qcore-c-gateway",
            placements: HOLD_ARM,
            lean: &["QCore.CallerFrameHoldSwitch"],
            document: "docs/agents/rules/32a.md",
            reason_keys: &[],
            off: Off::NotSwitchable,
        },
    ];
    assert_eq!(check_registry(&valid), Ok(()));

    let off = RulesOff::parse("EX-BODY,EX-ROW", &valid)
        .expect("non-hold positions admit switchable rules");
    assert!(off.is_off("EX-BODY"));
    assert!(off.is_off("EX-ROW"));
    assert!(!off.is_off("EX-HOLD"));

    assert_eq!(
        RulesOff::parse("EX-HOLD", &valid),
        Err(SwitchError::NotSwitchable(vec!["EX-HOLD".into()]))
    );

    // A hold position with Off::Refuses must still be rejected fail-closed.
    let mut bad_hold = valid[2];
    bad_hold.off = Off::Refuses;
    assert!(check_registry(&[bad_hold]).is_err());
}

#[test]
fn registry_places_rules_33_and_37_at_body_rewrite_and_derivation_row() {
    assert_eq!(check_registry(REGISTRY), Ok(()));

    let rule_33 = REGISTRY
        .iter()
        .find(|entry| entry.id == "33")
        .expect("rule 33 is registered");
    assert_eq!(rule_33.crate_name, "rule-33-removed-selection");
    assert_eq!(rule_33.off, Off::Refuses);
    assert_eq!(
        rule_33.placements,
        &[
            Placement {
                position: Position::BodyRewrite,
                order: None,
                arm: Some("removed-selection-expansion"),
                route: "selection_route::expand",
            },
            Placement {
                position: Position::DerivationRow,
                order: None,
                arm: Some("removed-selection-entry"),
                route: "selection_route::row",
            },
        ]
    );

    let rule_37 = REGISTRY
        .iter()
        .find(|entry| entry.id == "37")
        .expect("rule 37 is registered");
    assert_eq!(rule_37.crate_name, "rule-37-result-constructors");
    assert_eq!(rule_37.off, Off::Refuses);
    assert_eq!(
        rule_37.placements,
        &[
            Placement {
                position: Position::TypedReader,
                order: None,
                arm: Some("sizeof-operand-exemption"),
                route: "sizeof_operand::decide",
            },
            Placement {
                position: Position::DerivationRow,
                order: None,
                arm: Some("asserted-allocation-premise"),
                route: "asserted_allocation::decide",
            },
        ]
    );

    // Both rules remain switchable under QCORE_GATEWAY_RULES_OFF.
    let off = RulesOff::parse("33,37", REGISTRY)
        .expect("rules 33 and 37 remain switchable at body-rewrite and derivation-row");
    assert!(off.is_off("33"));
    assert!(off.is_off("37"));
    assert!(!off.is_off("32a"));

    // None of the three moved arms remain at their legacy effect-based positions.
    for entry in REGISTRY {
        for placement in entry.placements {
            assert_ne!(
                (placement.position, placement.arm),
                (
                    Position::StatementRewrite,
                    Some("removed-selection-expansion")
                )
            );
            assert_ne!(
                (placement.position, placement.arm),
                (Position::Classification, Some("removed-selection-entry"))
            );
            assert_ne!(
                (placement.position, placement.arm),
                (
                    Position::Classification,
                    Some("asserted-allocation-premise")
                )
            );
        }
    }
}
