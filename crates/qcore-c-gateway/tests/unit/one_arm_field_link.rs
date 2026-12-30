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

//! Unit tests for card **W44-CALL-RESULT-ONE-ARM-LINK** (`one_arm_field_link.rs`),
//! with the decision vectors shared with
//! `proof/QCore/OneArmFieldLink.lean`.

use super::*;
use crate::field_link_join::{CONTAINED_BIT, RELEASED_BIT};

fn parse_link(name: &str) -> OneArmLink {
    match name {
        "absent" => OneArmLink::Absent,
        "must" => OneArmLink::Must,
        "conditional" => OneArmLink::Conditional,
        "partial" => OneArmLink::Partial,
        other => panic!("unknown link name: {other}"),
    }
}

fn parse_reach(name: &str) -> Reach {
    match name {
        "must" => Reach::Must,
        "conditional" => Reach::Conditional,
        "partial" => Reach::Partial,
        other => panic!("unknown reach name: {other}"),
    }
}

#[test]
fn decision_vectors_hold() {
    let vectors = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/one_arm_field_link.vectors.json"
    ));
    let mut harness = vectors.harness();
    let rows = harness.assert_table(
        "join_link",
        |row| {
            join_link(
                parse_link(row.str("left")),
                row.bool("left_present"),
                parse_link(row.str("right")),
                row.bool("right_present"),
            )
        },
        |row| parse_link(row.expected_str()),
    );
    assert_eq!(rows.len(), 15);
    let rows = harness.assert_table(
        "escape_step",
        |row| {
            let status = row.bool("tracked").then(|| {
                [
                    ("live", LIVE),
                    ("released", RELEASED_BIT),
                    ("escaped", ESCAPED),
                    ("contained", CONTAINED_BIT),
                ]
                .into_iter()
                .filter(|(name, _)| row.bool(name))
                .fold(0u8, |bits, (_, bit)| bits | bit)
            });
            escape_step(parse_reach(row.str("reach")), status)
                .code()
                .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(rows.len(), 12);
    harness.finish();
}

#[test]
fn conditional_stays_partial_for_reads() {
    assert!(!is_partial_for_read(OneArmLink::Absent));
    assert!(!is_partial_for_read(OneArmLink::Must));
    assert!(is_partial_for_read(OneArmLink::Conditional));
    assert!(is_partial_for_read(OneArmLink::Partial));
}

#[test]
fn contained_edge_under_conditional_downgrades_to_partial() {
    assert_eq!(Reach::Must.combine_contained(), Reach::Must);
    assert_eq!(Reach::Conditional.combine_contained(), Reach::Partial);
    assert_eq!(Reach::Partial.combine_contained(), Reach::Partial);
}

#[test]
fn join_semilattice_laws_hold_exhaustively() {
    let links = [
        OneArmLink::Absent,
        OneArmLink::Must,
        OneArmLink::Conditional,
        OneArmLink::Partial,
    ];
    let bools = [false, true];
    let sides: Vec<(OneArmLink, bool)> = links
        .iter()
        .copied()
        .flat_map(|l| bools.iter().copied().map(move |p| (l, p)))
        .collect();
    let join_side = |(l1, p1), (l2, p2)| (join_link(l1, p1, l2, p2), p1 || p2);
    for &a in &sides {
        assert_eq!(join_side(a, a), a, "idempotency failed for {a:?}");
        for &b in &sides {
            assert_eq!(
                join_side(a, b),
                join_side(b, a),
                "commutativity failed for {a:?}, {b:?}"
            );
            for &c in &sides {
                assert_eq!(
                    join_side(join_side(a, b), c),
                    join_side(a, join_side(b, c)),
                    "associativity failed for {a:?}, {b:?}, {c:?}"
                );
            }
        }
    }
}
