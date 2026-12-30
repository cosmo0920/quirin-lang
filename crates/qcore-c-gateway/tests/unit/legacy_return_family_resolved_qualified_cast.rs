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

//! Card **RETURN-FAMILY-RESOLVED-QUALIFIED-CAST**: unit tests for
//! `cast_target`, `is_cast_group`, `operator_at`, family S (`scalar_read`),
//! and family K (`cast_call`) over qualified pointer casts, plus the
//! cross-checked Lean vector table `QCore.ReturnFamilyResolvedQualifiedCast.castTargetVectors`.

use super::*;

struct Names;

impl NameFacts for Names {
    fn untracked(&self, name: &str) -> bool {
        !matches!(name, "q" | "n")
    }

    fn declared_scalar(&self, name: &str) -> bool {
        name == "n"
    }

    fn type_name(&self, words: &[&str]) -> bool {
        matches!(
            words,
            ["int"]
                | ["char"]
                | ["void"]
                | ["size_t"]
                | ["struct", "s"]
                | ["const", "char"]
                | ["const", "int"]
        )
    }

    fn objects(&self) -> &BTreeSet<String> {
        static NONE: BTreeSet<String> = BTreeSet::new();
        &NONE
    }
}

fn texts(expression: &str) -> Vec<&str> {
    expression.split_whitespace().collect()
}

fn read(expression: &str) -> Option<ScalarRead> {
    scalar_read(&texts(expression), &Names)
}

fn parse_lean_option_bool(token: &str) -> Option<bool> {
    match token.trim() {
        "none" => None,
        "some true" => Some(true),
        "some false" => Some(false),
        other => panic!("unexpected Lean Option Bool: {other}"),
    }
}

/// Cross-check every row of `QCore.ReturnFamilyResolvedQualifiedCast.castTargetVectors`
/// against Rust's `cast_target` (trust boundary 28).
#[test]
fn lean_cast_target_vectors_match_rust() {
    const LEAN: &str =
        include_str!("../../../../proof/QCore/ReturnFamilyResolvedQualifiedCast.lean");
    let body = LEAN
        .split("def castTargetVectors : List (String × List Tok × Bool × Option Bool × Option Bool) := [")
        .nth(1)
        .expect("castTargetVectors");
    let rows = body[..body.find("\n]").expect("end")]
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('('))
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 27);
    for row in rows {
        let spelling = row.split('"').nth(1).expect("spelling");
        let after_toks = row.rsplit("], ").next().expect("after tokens");
        let fields = after_toks
            .trim_end_matches(',')
            .trim_end_matches(')')
            .split(", ")
            .collect::<Vec<_>>();
        assert_eq!(fields.len(), 3, "row: {row}");
        let resolved: bool = fields[0].parse().expect("resolved bool");
        let expected_new = parse_lean_option_bool(fields[2]);

        struct FixedResolved(bool);
        impl NameFacts for FixedResolved {
            fn untracked(&self, _: &str) -> bool {
                true
            }
            fn declared_scalar(&self, _: &str) -> bool {
                false
            }
            fn type_name(&self, _: &[&str]) -> bool {
                self.0
            }
            fn objects(&self) -> &BTreeSet<String> {
                static NONE: BTreeSet<String> = BTreeSet::new();
                &NONE
            }
        }

        let group = texts(spelling);
        assert_eq!(
            cast_target(&group, &FixedResolved(resolved)),
            expected_new,
            "spelling: {spelling:?} (resolved={resolved})"
        );
    }
}

#[test]
fn family_s_admits_resolved_qualified_pointer_casts() {
    // `(T * const)(x)` is no longer misread as a function call.
    assert_eq!(
        read("( char * const ) ( p )").map(|r| r.bases),
        Some(vec![])
    );
    assert_eq!(
        read("( const char * const ) ( p )").map(|r| r.bases),
        Some(vec![])
    );
    assert_eq!(
        read("( char * restrict ) ( p )").map(|r| r.bases),
        Some(vec![])
    );
    assert_eq!(
        read("( char * _Nonnull ) ( p )").map(|r| r.bases),
        Some(vec![])
    );
    assert_eq!(
        read("( const char * const * ) ( p )").map(|r| r.bases),
        Some(vec![])
    );
    assert_eq!(
        read("* ( char * const ) ( p )").map(|r| r.bases),
        Some(vec!["p".to_owned()])
    );
    // `operator_at` resolves `(T * const)` as Unary, so a single dereference
    // of a may-bind root `q` is admitted with `q` as base.
    assert_eq!(
        read("( char * const ) * q").map(|r| r.bases),
        Some(vec!["q".to_owned()])
    );
    assert_eq!(
        read("( char * const ) ( * q )").map(|r| r.bases),
        Some(vec!["q".to_owned()])
    );
    assert_eq!(
        read("( char * const ) * p").map(|r| r.bases),
        Some(vec!["p".to_owned()])
    );
}

#[test]
fn family_s_refuses_volatile_atomic_and_unsafe_shapes() {
    for expression in [
        // Fail-closed qualifiers after `*`.
        "( char * volatile ) ( p )",
        "( char * __volatile ) ( p )",
        "( char * __volatile__ ) ( p )",
        "( char * _Atomic ) ( p )",
        "( char * const volatile ) ( p )",
        "( char * volatile ) * q",
        "( char * _Atomic ) * q",
        // Non-qualifier word after `*` (product, not a cast).
        "( char * b ) ( p )",
        // Unresolved type name.
        "( unknown_t * const ) ( p )",
        // Address-of after a resolved qualified cast still refuses.
        "( char * const ) & p",
        "( char * const ) & n",
        // May-bind root used as value or under a second dereference still refuses.
        "( char * const ) ( q )",
        "* ( char * const ) * q",
        "* ( char * const ) q",
        "* ( char * const ) ( * q )",
        "* ( char * const ) q - > f",
    ] {
        assert_eq!(read(expression), None, "{expression}");
    }
}

#[test]
fn family_k_admits_resolved_qualified_pointer_casts_and_refuses_volatile_atomic() {
    let shape = |expression: &str| cast_call(&texts(expression), &Names);
    assert_eq!(
        shape("( char * const ) f ( p )"),
        Some(CastCall {
            pointer_targets: vec![true],
            call: (5, 9),
        })
    );
    assert_eq!(
        shape("( const char * const * restrict ) ( void * const ) f ( p )"),
        Some(CastCall {
            pointer_targets: vec![true, true],
            call: (13, 17),
        })
    );
    assert_eq!(
        shape("( char * _Nonnull ) f ( p )"),
        Some(CastCall {
            pointer_targets: vec![true],
            call: (5, 9),
        })
    );
    for expression in [
        "( char * volatile ) f ( p )",
        "( char * __volatile ) f ( p )",
        "( char * __volatile__ ) f ( p )",
        "( char * _Atomic ) f ( p )",
        "( char * const volatile ) f ( p )",
        "( char * b ) f ( p )",
        "( unknown_t * const ) f ( p )",
        "( * const ) f ( p )",
    ] {
        assert_eq!(shape(expression), None, "{expression}");
    }
}
