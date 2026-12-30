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
//! including parity checks against `proof/QCore/OneArmFieldLink.lean`.

use super::*;
use crate::field_link_join::{CONTAINED_BIT, RELEASED_BIT};

const LEAN: &str = include_str!("../../../../proof/QCore/OneArmFieldLink.lean");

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
fn join_vectors_hold_in_rust() {
    for &(left, lp, right, rp, expected) in JOIN_VECTORS {
        let got = join_link(parse_link(left), lp, parse_link(right), rp);
        assert_eq!(
            got.code(),
            expected,
            "join_link({left}, {lp}, {right}, {rp})"
        );
    }
}

#[test]
fn escape_vectors_hold_in_rust() {
    for &((reach, tracked, live, released, escaped, contained), expected) in ESCAPE_VECTORS {
        let status = tracked.then(|| {
            let mut bits = 0u8;
            if live {
                bits |= LIVE;
            }
            if released {
                bits |= RELEASED_BIT;
            }
            if escaped {
                bits |= ESCAPED;
            }
            if contained {
                bits |= CONTAINED_BIT;
            }
            bits
        });
        let got = escape_step(parse_reach(reach), status);
        assert_eq!(
            got.code(),
            expected,
            "escape_step({reach}, {status:?})"
        );
    }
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

#[test]
fn lean_join_vectors_match_rust() {
    let table = LEAN
        .split("def joinVectors : List (OneArmLink × Bool × OneArmLink × Bool × OneArmLink) := [")
        .nth(1)
        .expect("joinVectors header");
    let table = &table[..table.find("\n]").expect("end of joinVectors")];
    let rows: Vec<Vec<String>> = table
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('('))
        .map(|row| {
            row.trim_end_matches(',')
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split(',')
                .map(|cell| {
                    cell.trim()
                        .trim_start_matches('.')
                        .replace(['«', '»'], "")
                })
                .collect()
        })
        .collect();
    assert_eq!(rows.len(), JOIN_VECTORS.len());
    for (lean_row, &(l1, p1, l2, p2, j)) in rows.iter().zip(JOIN_VECTORS) {
        assert_eq!(
            lean_row,
            &vec![
                l1.to_owned(),
                p1.to_string(),
                l2.to_owned(),
                p2.to_string(),
                j.to_owned()
            ]
        );
    }
}

#[test]
fn lean_escape_vectors_match_rust() {
    let table = LEAN
        .split("def escapeVectors : List (Reach × Bool × Bool × Bool × Bool × Bool × Step) := [")
        .nth(1)
        .expect("escapeVectors header");
    let table = &table[..table.find("\n]").expect("end of escapeVectors")];
    let rows: Vec<Vec<String>> = table
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('('))
        .map(|row| {
            row.trim_end_matches(',')
                .trim_start_matches('(')
                .trim_end_matches(')')
                .split(',')
                .map(|cell| {
                    cell.trim()
                        .trim_start_matches('.')
                        .replace(['«', '»'], "")
                })
                .collect()
        })
        .collect();
    assert_eq!(rows.len(), ESCAPE_VECTORS.len());
    for (lean_row, &((r, t, l, rel, e, c), step)) in rows.iter().zip(ESCAPE_VECTORS) {
        assert_eq!(
            lean_row,
            &vec![
                r.to_owned(),
                t.to_string(),
                l.to_string(),
                rel.to_string(),
                e.to_string(),
                c.to_string(),
                step.to_owned()
            ]
        );
    }
}
