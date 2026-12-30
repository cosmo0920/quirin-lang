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

//! Card TYPE-GROUP-NESTED-DECLARATOR (rule 74ua): `type_group_open` takes
//! the matching `(` and `type_group` reads C11 6.7.7's direct abstract
//! declarator, `_Atomic ( T )`, a `typeof` specifier and GNU attributes,
//! bound to `QCore.TypeGroupNestedDeclarator.reading` through
//! `tests/vectors/type_group_nested_declarator.vectors.json`; family S's
//! readers read through the newly recognised groups, over rule 74r's name
//! oracle. End to end: `tests/return_family_nested_declarator.rs`.

use std::collections::BTreeSet;

use super::*;
use crate::decision_vectors;
use crate::legacy_c::return_family::{NameFacts, scalar_read};

/// The Lean token class of one token (`QCore.TypeGroupNestedDeclarator.NTok`).
fn class(text: &str) -> &'static str {
    match text {
        "*" => "star",
        "(" => "lpar",
        ")" => "rpar",
        "[" => "lbrack",
        "]" => "rbrack",
        "{" | "}" => "brace",
        "_Atomic" => "atomic",
        _ if POINTER_QUALIFIERS.contains(&text) => "qual",
        _ if TYPEOF_SPECIFIERS.contains(&text) => "typeof",
        _ if ATTRIBUTE_KEYWORDS.contains(&text) => "attr",
        _ if type_word(text) => "plain",
        _ => "other",
    }
}

/// The base's `type_group_open`: the nearest `(`, then rule 74u's reading.
fn old_type_group_open(texts: &[&str], close: usize) -> Option<usize> {
    if texts.get(close) != Some(&")") {
        return None;
    }
    let open = (0..close).rev().find(|&at| texts[at] == "(")?;
    qualified_pointer_group(&texts[open + 1..close]).then_some(open)
}

/// `QCore.TypeGroupNestedDeclarator.reading`, computed by the Rust reader.
fn reading(group: &[&str]) -> &'static str {
    let mut texts = vec!["("];
    texts.extend(group);
    texts.push(")");
    let close = texts.len() - 1;
    let old = old_type_group_open(&texts, close).is_some();
    let new = type_group_open(&texts, close).is_some();
    assert_eq!(new, type_group(group), "{group:?}");
    assert_eq!(old, qualified_pointer_group(group), "{group:?}");
    match (old, new) {
        (true, true) => "both",
        (false, true) => "added",
        (false, false) => "neither",
        (true, false) => "dropped",
    }
}

/// `QCore.Vectors.TypeGroupNestedDeclaratorVectors.type_group_nested_declarator_vectors_hold`
/// binds the token reader: each spelling's classes are the row's tokens, and
/// the base's and the tip's readings are the row's `Reading`.
#[test]
fn rule_74ua_type_group_vectors_hold() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/type_group_nested_declarator.vectors.json"
    ));
    let mut harness = file.harness();
    let readings = harness.assert_table(
        "type_group_nested_declarator",
        |row| {
            let group = row.str("spelling").split_whitespace().collect::<Vec<_>>();
            assert_eq!(
                group.iter().map(|text| class(text)).collect::<Vec<_>>(),
                row.str_list("tokens"),
                "classes: {}",
                row.str("spelling")
            );
            reading(&group)
        },
        decision_vectors::VectorRow::expected_str,
    );
    assert_eq!(readings.len(), 37);
    assert!(readings.iter().all(|reading| *reading != "dropped"));
    harness.finish();
}

/// A group with no parenthesis, bracket or brace keeps rule 74u's reading
/// at the same `(` (`flat_reads_as_before`), over every qualifier and word
/// spelling rule 74u's census named.
#[test]
fn a_flat_group_reads_as_before() {
    let mut words = POINTER_QUALIFIERS.to_vec();
    words.extend([
        "long",
        "T",
        "unsigned",
        "struct",
        "s",
        "typeof",
        "__attribute__",
    ]);
    for first in &words {
        for second in ["", "*", "* const", "* *", "* x", "+ 1"] {
            let group = format!("{first} {second}");
            let group = group.split_whitespace().collect::<Vec<_>>();
            assert_eq!(
                type_group(&group),
                qualified_pointer_group(&group),
                "{group:?}"
            );
            let mut texts = vec!["x", "("];
            texts.extend(&group);
            texts.push(")");
            let close = texts.len() - 1;
            assert_eq!(
                type_group_open(&texts, close),
                old_type_group_open(&texts, close),
                "{group:?}"
            );
        }
    }
}

/// The group is the one whose `(` matches the `)`: an inner group is
/// crossed, and an unbalanced one makes no group.
#[test]
fn the_matching_parenthesis_opens_the_group() {
    let texts = "* ( long * ( * ) [ 4 ] ) p"
        .split_whitespace()
        .collect::<Vec<_>>();
    assert_eq!(type_group_open(&texts, 10), Some(1));
    assert_eq!(old_type_group_open(&texts, 10), None);
    let texts = "( long ) ( * ) )".split_whitespace().collect::<Vec<_>>();
    assert_eq!(type_group_open(&texts, 6), None);
    let texts = ") * )".split_whitespace().collect::<Vec<_>>();
    assert_eq!(type_group_open(&texts, 2), None);
}

/// Rule 74r's oracle: every name but `q` and `n` is untracked, `n` is a
/// declared scalar.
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
        matches!(words, ["int"] | ["long"] | ["char"])
    }

    fn objects(&self) -> &BTreeSet<String> {
        &self.objects
    }
}

fn bases(expression: &str) -> Option<Vec<String>> {
    let names = Names {
        objects: ["n", "p", "q"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    };
    scalar_read(&expression.split_whitespace().collect::<Vec<_>>(), &names).map(|read| read.bases)
}

/// Every reader of `type_group_open` through a nested declarator group: the
/// untracked root `p` is the sole base (rules 74r, 74t, 74w, 74y). Under
/// card CAST-TYPE-WORD-NESTED-DECLARATOR, the group's own type words (`T`,
/// `const`) are no roots and do not appear in `bases`.
#[test]
fn an_untracked_root_through_a_nested_group_is_a_base() {
    let wrong = [
        // Rule 74r.
        "* * ( T * ( * ) [ 4 ] ) p",
        "* * ( T * ( * const ) [ 4 ] ) p",
        // Rule 74t.
        "( ( T * ( * ) [ 4 ] ) p ) [ 0 ] [ 0 ]",
        "( ( T * ( * ) [ 4 ] ) p ) - > f",
        // Rule 74w.
        "( ( T * ( * ) [ 4 ] ) p + n ) - > f",
        // Rule 74y.
        "n [ ( T * ( * ) [ 4 ] ) p ]",
    ]
    .into_iter()
    .filter(|expression| bases(expression) != Some(vec!["p".to_owned()]))
    .map(|expression| format!("{expression}: {:?}", bases(expression)))
    .collect::<Vec<_>>();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Rule 12h(4) through a nested group: a may-bind member or subscript root
/// whose count the group used to stop now counts the `*` beyond it, a second
/// dereference, and refuses. At the base it was admitted with the base `q`.
#[test]
fn a_may_bind_root_counts_through_a_nested_group() {
    for expression in [
        "* ( T * ( * ) [ 4 ] ) q - > f",
        "* ( T * ( * ) [ 4 ] ) q [ 0 ]",
    ] {
        assert_eq!(bases(expression), None, "{expression}");
    }
}

/// The readings the card keeps: a value cast through a nested group is no
/// dereference, a cast arm through a nested group now reads the operand's
/// root (CAST-TYPE-WORD-NESTED-DECLARATOR), and a group that is also an
/// expression (a call, a subscript, a product) is still no type group.
#[test]
fn the_base_readings_are_kept() {
    assert_eq!(bases("( T * ( * ) [ 4 ] ) p"), Some(vec![]));
    assert_eq!(bases("( T * ( * const ) [ 4 ] ) p"), Some(vec![]));
    assert_eq!(bases("* ( long * ) p"), Some(vec!["p".to_owned()]));
    // A `)` followed by `(` that `is_cast_group` does not resolve is read as
    // a call, at the base and still (rule 74h).
    assert_eq!(bases("* * ( T * ( * ) [ 4 ] ) ( char * ) p"), None);
    // Card CAST-TYPE-WORD-NESTED-DECLARATOR: rule 74x's arm reads through
    // both flat (rule 74u) and nested (rule 74ua) type groups, yielding `p`
    // and never the group's type word `T`.
    assert_eq!(
        bases("( n ? ( T * ( * ) [ 4 ] ) p : 0 ) - > f"),
        Some(vec!["p".to_owned()])
    );
    assert_eq!(
        bases("( n ? ( T * ) p : 0 ) - > f"),
        Some(vec!["p".to_owned()])
    );
    for group in [
        "f ( x )",
        "a [ 0 ]",
        "a * ( b )",
        "long ( )",
        "long ( * p )",
    ] {
        let group = group.split_whitespace().collect::<Vec<_>>();
        assert!(!type_group(&group), "{group:?}");
    }
}

/// Card CAST-TYPE-WORD-NESTED-DECLARATOR: `nested_type_word` identifies
/// specifier words and pointer qualifiers inside nested abstract declarator
/// groups, never operands, flat groups, VLA array dimensions, `typeof`
/// operands, attribute arguments or expression-shaped groups.
#[test]
fn nested_type_words_positive_and_fail_closed_negative() {
    // Positive: specifier and pointer-qualifier positions in nested groups.
    let expr = "* * ( T * ( * const ) [ 4 ] ) p"
        .split_whitespace()
        .collect::<Vec<_>>();
    assert!(nested_type_word(&expr, 3)); // T
    assert!(nested_type_word(&expr, 7)); // const
    assert!(!nested_type_word(&expr, 13)); // p

    let atomic = "* ( _Atomic ( long ) * ) p"
        .split_whitespace()
        .collect::<Vec<_>>();
    assert!(nested_type_word(&atomic, 2)); // _Atomic
    assert!(nested_type_word(&atomic, 4)); // long
    assert!(!nested_type_word(&atomic, 8)); // p

    // Negative: flat groups keep their prior reading (never nested_type_word).
    for flat_expr in ["* ( long * ) p", "( a * b )", "* ( long * ) ( p )"] {
        let tokens = flat_expr.split_whitespace().collect::<Vec<_>>();
        for idx in 0..tokens.len() {
            assert!(!nested_type_word(&tokens, idx), "{flat_expr} @ {idx}");
        }
    }

    // Negative (fail-closed): VLA array dimension `* p` inside `[ * p ]` is
    // an evaluated expression operand, never a type word.
    let vla = "* * ( T * ( * ) [ * p ] ) r"
        .split_whitespace()
        .collect::<Vec<_>>();
    assert!(nested_type_word(&vla, 3)); // T
    assert!(!nested_type_word(&vla, 10)); // p inside [ * p ]
    assert!(!nested_type_word(&vla, 13)); // r
    assert_eq!(
        bases("* * ( T * ( * ) [ * p ] ) r"),
        Some(vec!["p".to_owned(), "r".to_owned()])
    );
    // A may-bind variable inside a VLA array dimension still refuses.
    assert_eq!(bases("* * ( T * ( * ) [ * q ] ) r"), None);

    // Negative (fail-closed): `typeof` operand and attribute arguments are
    // never type words.
    let typeof_expr = "* ( __typeof__ ( p ) ) r"
        .split_whitespace()
        .collect::<Vec<_>>();
    assert!(!nested_type_word(&typeof_expr, 4)); // p
    let attr_expr = "* ( long * __attribute__ ( ( aligned ( n ) ) ) ) p"
        .split_whitespace()
        .collect::<Vec<_>>();
    assert!(nested_type_word(&attr_expr, 2)); // long
    assert!(!nested_type_word(&attr_expr, 8)); // n

    // Negative (fail-closed): expression-shaped groups never mark any word.
    for non_type in ["( f ( x ) )", "( a [ 0 ] )", "( a * ( b ) )"] {
        let tokens = non_type.split_whitespace().collect::<Vec<_>>();
        for idx in 0..tokens.len() {
            assert!(!nested_type_word(&tokens, idx), "{non_type} @ {idx}");
        }
    }
}

/// Card CAST-TYPE-WORD-NESTED-DECLARATOR: rule 74x's conditional arm through
/// nested declarator casts preserves all operand roots and fails closed on
/// may-bind operands, expression-shaped groups and VLA dimensions.
#[test]
fn conditional_arm_through_nested_group_positive_and_fail_closed() {
    assert_eq!(
        bases("( n ? ( T * ( * const ) [ 4 ] ) p : ( T * ( * ) [ 4 ] ) r ) [ 0 ]"),
        Some(vec!["p".to_owned(), "r".to_owned()])
    );
    // Fail-closed: may-bind operand in a nested cast arm refuses.
    assert_eq!(bases("( n ? ( T * ( * ) [ 4 ] ) q : 0 ) - > f"), None);
    // Fail-closed: expression-shaped groups in an arm still refuse.
    assert_eq!(bases("( n ? ( f ( x ) ) p : 0 ) - > f"), None);
    assert_eq!(bases("( n ? ( a * ( b ) ) p : 0 ) - > f"), None);
    // Fail-closed: VLA dimension `* p` inside a nested cast arm remains a base.
    assert_eq!(
        bases("( n ? ( T * ( * ) [ * p ] ) r : 0 ) - > f"),
        Some(vec!["p".to_owned(), "r".to_owned()])
    );
}
