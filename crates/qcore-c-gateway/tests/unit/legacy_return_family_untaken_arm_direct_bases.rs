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

//! Card **RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES**: token-position pruning of
//! unevaluated constant-conditional arms in Family S's direct tests, rules
//! 74r/74t/74w/74y walks, and may-bind refusal.
//! End to end: `tests/return_family_untracked_conditional_access/untaken_arm_direct_bases.rs`.

use super::*;

/// `p`, `a`, `b`, `k` are untracked, `n` is a declared scalar (not untracked),
/// `q` may be bound; `long` and `int` are type names.
struct Names {
    objects: BTreeSet<String>,
}

impl NameFacts for Names {
    fn untracked(&self, name: &str) -> bool {
        !matches!(name, "q" | "n")
    }

    fn declared_scalar(&self, name: &str) -> bool {
        name == "n"
    }

    fn type_name(&self, words: &[&str]) -> bool {
        matches!(words, ["int"] | ["long"])
    }

    fn objects(&self) -> &BTreeSet<String> {
        &self.objects
    }
}

fn names() -> Names {
    Names {
        objects: ["n", "p", "q"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    }
}

fn tokens(expression: &str) -> Vec<&str> {
    expression.split_whitespace().collect()
}

fn read(expression: &str) -> Option<ScalarRead> {
    scalar_read(&tokens(expression), &names())
}

fn sorted_bases(expression: &str) -> Option<Vec<String>> {
    read(expression).map(|read| {
        let mut bases = read.bases;
        bases.sort();
        bases
    })
}

fn sorted_arrows(expression: &str) -> Option<Vec<String>> {
    read(expression).map(|read| {
        let mut arrows = read.arrow_roots;
        arrows.sort();
        arrows
    })
}

const LEAN: &str = include_str!("../../../../proof/QCore/ReturnFamilyUntakenArmDirectBases.lean");

fn lean_untaken_vectors() -> Vec<(String, Vec<String>, bool)> {
    let body = LEAN
        .split("def untakenVectors : ")
        .nth(1)
        .expect("untakenVectors");
    let body = &body[..body.find("\n]").expect("end of untakenVectors")];
    body.split("\n  (\"")
        .skip(1)
        .map(|row| {
            let spelling = row.split('"').next().expect("spelling").to_owned();
            let tail = row.trim_end().trim_end_matches(',').trim_end_matches(')');
            let (before_refused, refused_str) = tail.rsplit_once(',').expect("refused");
            let refused = refused_str.trim() == "true";
            let list_start = before_refused.rfind('[').expect("bases [");
            let list_end = before_refused.rfind(']').expect("bases ]");
            let inner = before_refused[list_start + 1..list_end].trim();
            let mut bases: Vec<String> = if inner.is_empty() {
                Vec::new()
            } else {
                inner
                    .split(',')
                    .map(|item| item.trim().trim_matches('"').to_owned())
                    .collect()
            };
            bases.sort();
            (spelling, bases, refused)
        })
        .collect()
}

/// Cross-check `QCore.ReturnFamilyUntakenArmDirectBases.untakenVectors`
/// against `scalar_read`.
#[test]
fn untaken_arm_lean_vectors_hold() {
    let rows = lean_untaken_vectors();
    assert_eq!(rows.len(), 12);
    for (spelling, expected_bases, expected_refused) in rows {
        let actual = sorted_bases(&spelling);
        if expected_refused {
            assert_eq!(actual, None, "expected refusal for {spelling}");
        } else {
            assert_eq!(actual, Some(expected_bases), "bases of {spelling}");
        }
    }
}

/// Direct tests (`->`, `[]`, `*`), loaded arms, and rules 74r/74t/74w/74y
/// walks in an unevaluated constant-conditional arm are pruned.
#[test]
fn untaken_arm_direct_and_walk_bases_are_pruned() {
    for (expression, expected_bases, expected_arrows) in [
        ("0 ? p - > n : a - > n", vec!["a"], vec!["a"]),
        ("1 ? a - > n : p - > n", vec!["a"], vec!["a"]),
        ("( 2 - 2 ) ? p - > n : a - > n", vec!["a"], vec!["a"]),
        ("0 ? p [ 0 ] : a - > n", vec!["a"], vec!["a"]),
        ("0 ? * p : a - > n", vec!["a"], vec!["a"]),
        ("( 0 ? p - > next : a ) - > n", vec!["a"], vec!["a"]),
        ("( 1 ? a : p - > next ) - > n", vec!["a"], vec!["a"]),
        // Rule 74r in untaken arm.
        ("0 ? * ( long * ) p : a - > n", vec!["a"], vec!["a"]),
        // Rule 74t in untaken arm.
        ("0 ? ( ( long * ) p ) - > n : a - > n", vec!["a"], vec!["a"]),
        // Rule 74w in untaken arm.
        ("0 ? ( p + 1 ) - > n : a - > n", vec!["a"], vec!["a"]),
        // Rule 74y in untaken arm.
        ("0 ? 1 [ p ] : a - > n", vec!["a"], vec!["a"]),
        // Nested decided conditionals.
        ("0 ? p - > n : 1 ? a - > n : b - > n", vec!["a"], vec!["a"]),
        ("1 ? 0 ? p - > n : a - > n : b - > n", vec!["a"], vec!["a"]),
        // Decided inner inside undecided outer.
        (
            "k ? ( 0 ? p - > n : a - > n ) : b - > n",
            vec!["a", "b"],
            vec!["a", "b"],
        ),
        // Rule 82 + 74w inside untaken arm of accessed conditional.
        ("( 0 ? 1 + p - n : a ) - > n", vec!["a"], vec!["a"]),
    ] {
        let exp_b: Vec<String> = expected_bases.into_iter().map(str::to_owned).collect();
        let exp_a: Vec<String> = expected_arrows.into_iter().map(str::to_owned).collect();
        assert_eq!(sorted_bases(expression), Some(exp_b), "bases: {expression}");
        assert_eq!(
            sorted_arrows(expression),
            Some(exp_a),
            "arrows: {expression}"
        );
    }
}

/// Taken arm, undecided condition, and same name appearing outside the
/// untaken arm keep every base and `->` root (fail-closed).
#[test]
fn taken_arm_and_undecided_condition_keep_bases() {
    for (expression, expected_bases) in [
        ("0 ? a - > n : p - > n", vec!["p"]),
        ("1 ? p - > n : a - > n", vec!["p"]),
        ("k ? p - > n : a - > n", vec!["a", "p"]),
        ("sizeof ( int ) - 4 ? p - > n : a - > n", vec!["a", "p"]),
        ("1 / 0 ? p - > n : a - > n", vec!["a", "p"]),
        ("( int ) 0 ? p - > n : a - > n", vec!["a", "p"]),
        ("2147483647 + 1 ? p - > n : a - > n", vec!["a", "p"]),
        ("k + 0 ? p - > n : a - > n", vec!["a", "p"]),
        ("( 0 ? p - > next : p ) - > n", vec!["p"]),
        ("( 0 ? p - > n : a - > n ) + p - > n", vec!["a", "p"]),
        ("0 ? * ( long * ) a : * ( long * ) p", vec!["p"]),
        ("k ? ( p + 1 ) - > n : a - > n", vec!["a", "p"]),
    ] {
        let exp: Vec<String> = expected_bases.into_iter().map(str::to_owned).collect();
        assert_eq!(sorted_bases(expression), Some(exp), "{expression}");
    }
}

/// May-bind root `q` in an untaken arm is pruned; in a taken arm or under an
/// undecided condition it keeps its refusal (fail-closed).
#[test]
fn may_bind_pruned_only_in_untaken_arm() {
    for (expression, expected_bases) in [
        ("0 ? q - > n : a - > n", vec!["a"]),
        ("1 ? a - > n : q - > n", vec!["a"]),
        ("0 ? * q : a - > n", vec!["a"]),
        ("0 ? q [ 0 ] : a - > n", vec!["a"]),
        ("( 0 ? q - > next : a ) - > n", vec!["a"]),
    ] {
        let exp: Vec<String> = expected_bases.into_iter().map(str::to_owned).collect();
        assert_eq!(sorted_bases(expression), Some(exp), "{expression}");
    }
    for expression in [
        "0 ? a - > n : q - > n",
        "1 ? q - > n : a - > n",
        "k ? q - > n : a - > n",
        "k ? a - > n : q - > n",
        "0 ? a - > n : * q",
        "1 ? q [ 0 ] : a - > n",
        "( 0 ? a : q - > next ) - > n",
    ] {
        assert_eq!(read(expression), None, "must refuse: {expression}");
    }
}

/// Syntactic refusals (calls, assignments, commas, unary `&`, GNU `?:`) are
/// never pruned even when inside an untaken arm.
#[test]
fn syntactic_refusals_in_untaken_arm_stay_refused() {
    for expression in [
        "0 ? f ( p ) : a - > n",
        "0 ? ( p = a ) : a - > n",
        "0 ? ( p , a ) : a - > n",
        "0 ? & p - > n : a - > n",
        "0 ? : a - > n",
        "( 0 ? p : - a ) - > n",
        "( 0 ? \"s\" : a ) [ 0 ]",
    ] {
        assert_eq!(read(expression), None, "must refuse: {expression}");
    }
}
