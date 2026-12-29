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

//! Card **RELATIONAL-INIT-DECLARATOR** (gateway rule 11r amended, (10)): an
//! initialized declaration `T NAME = f(ARGS);` whose value the next
//! statement tests is read exactly as `T NAME; NAME = f(ARGS);`, which
//! rule 11r's stored-return rewrite then moves into the test.
//!
//! C11 6.7.9p13 initializes an automatic scalar with the initializer's value
//! converted as by assignment, so the two spellings store the same value in
//! the same object at the same point, evaluating the call once. The split is
//! made only where the assignment form it produces is itself rewritten
//! (the rewrite is asked on the one statement pair), so every per-exit fact
//! of the declaration form is the assignment form's, and a site the rewrite
//! declines keeps the declaration (and its `relational-untested` refusal).
//!
//! Admitted: a statement boundary (`;`, `{`, `}`), then type specifiers that
//! name a signed integer type at least as wide as `int` (`int`, `signed`,
//! `long`, optionally `const`), then one plain declarator `NAME`, `=`, and
//! the call as the whole initializer, ended by `;`. A pointer, array or
//! parenthesized declarator, a second declarator, a cast or arithmetic
//! around the call, a comma expression, a storage class, `volatile`, a
//! narrower or unsigned type and a typedef name all keep the refusal: the
//! assignment form's test reads the value the object holds, which only such
//! a type holds unchanged for every `int` the callee returns.

use super::Token;

/// The specifiers admitted before the declarator: those of a signed integer
/// type at least as wide as `int`, and `const`.
const SPECIFIERS: [&str; 4] = ["const", "int", "long", "signed"];

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

/// Whether `specifiers` spell a signed integer type at least as wide as
/// `int`: only [`SPECIFIERS`], naming a type that holds every `int`
/// unchanged by card RELATIONAL-STORED-RETURN-OBJECT-TYPE's shared predicate
/// ([`crate::relational_object_type::holds_every_value`], which rule 11r(11)
/// also asks of the assignment forms on Clang's resolved types).
fn admitted_type(specifiers: &[Token]) -> bool {
    use crate::relational_object_type::{IntegerType, holds_every_value, specified_type};
    let words = specifiers
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    words.iter().all(|word| SPECIFIERS.contains(word))
        && specified_type(&words).is_some_and(|object| holds_every_value(IntegerType::INT, object))
}

/// The stream with each admitted `T NAME = f(ARGS); if (…)` split into
/// `T NAME ; NAME = f(ARGS); if (…)`, the added `;` on `NAME`'s line, so
/// the lines stay non-decreasing. `rewrites(window)` says whether rule
/// 11r's rewrite moves the window's assignment (`; NAME = f(ARGS) ; if (…)`)
/// into its test. `None` when nothing is split.
pub(super) fn split_tested_declarators(
    tokens: &[Token],
    is_callee: &dyn Fn(&str) -> bool,
    rewrites: &dyn Fn(&[Token]) -> bool,
) -> Option<Vec<Token>> {
    let mut out: Option<Vec<Token>> = None;
    let mut copied = 0usize;
    let mut start = 1usize;
    while start < tokens.len() {
        if !matches!(tokens[start - 1].text.as_str(), ";" | "{" | "}") {
            start += 1;
            continue;
        }
        let mut name = start;
        while name < tokens.len() && SPECIFIERS.contains(&tokens[name].text.as_str()) {
            name += 1;
        }
        let split = (|| {
            if !admitted_type(&tokens[start..name])
                || !is_identifier(&tokens.get(name)?.text)
                || tokens.get(name + 1)?.text != "="
                || tokens.get(name + 2)?.text == "="
                || !is_callee(&tokens.get(name + 2)?.text)
                || tokens.get(name + 3)?.text != "("
            {
                return None;
            }
            let close = super::matching(tokens, name + 3, "(", ")")?;
            if tokens.get(close + 1)?.text != ";"
                || tokens.get(close + 2)?.text != "if"
                || tokens.get(close + 3)?.text != "("
            {
                return None;
            }
            let if_close = super::matching(tokens, close + 3, "(", ")")?;
            let mut window = Vec::with_capacity(if_close - name + 2);
            window.push(Token {
                text: ";".to_owned(),
                line: tokens[name].line,
                separated_sign: false,
                offset: None,
            });
            window.extend_from_slice(&tokens[name..=if_close]);
            rewrites(&window).then_some(())
        })();
        if split.is_none() {
            start += 1;
            continue;
        }
        let target = out.get_or_insert_with(|| Vec::with_capacity(tokens.len() + 4));
        target.extend_from_slice(&tokens[copied..=name]);
        target.push(Token {
            text: ";".to_owned(),
            line: tokens[name].line,
            separated_sign: false,
            offset: None,
        });
        copied = name;
        start = name + 1;
    }
    let mut out = out?;
    out.extend_from_slice(&tokens[copied..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(text: &str) -> Vec<Token> {
        text.split_whitespace()
            .map(|word| Token {
                text: word.to_owned(),
                line: 1,
                separated_sign: false,
                offset: None,
            })
            .collect()
    }

    fn texts(tokens: &[Token]) -> String {
        tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn split(text: &str) -> Option<String> {
        split_tested_declarators(&stream(text), &|name| name == "take", &|window| {
            window.len() > 1
        })
        .map(|tokens| texts(&tokens))
    }

    #[test]
    fn an_admitted_declaration_splits_into_the_assignment_form() {
        assert_eq!(
            split("{ int rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }").as_deref(),
            Some("{ int rc ; rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }")
        );
        assert_eq!(
            split("{ x ; const long int rc = take ( p ) ; if ( rc ) free ( p ) ; }").as_deref(),
            Some("{ x ; const long int rc ; rc = take ( p ) ; if ( rc ) free ( p ) ; }")
        );
    }

    #[test]
    fn every_other_declaration_is_left_alone() {
        for text in [
            // A second declarator, before or after.
            "{ int a , rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            "{ int rc = take ( p ) , a ; if ( rc != 0 ) free ( p ) ; }",
            // A cast, arithmetic or a comma expression around the call.
            "{ int rc = ( int ) take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            "{ int rc = take ( p ) + 1 ; if ( rc != 0 ) free ( p ) ; }",
            "{ int rc = ( take ( p ) , 0 ) ; if ( rc != 0 ) free ( p ) ; }",
            // A storage class, `volatile`, a narrower, unsigned or typedef type.
            "{ static int rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            "{ volatile int rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            "{ char rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            "{ unsigned rc = take ( p ) ; if ( rc < 0 ) free ( p ) ; }",
            "{ status_t rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            // A pointer declarator.
            "{ int * rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            // `const` alone names no type.
            "{ const rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }",
            // No statement boundary: a `for` clause, an `else` body.
            "{ for ( int rc = take ( p ) ; if ( rc ) ; ) ; }",
            "{ if ( c ) ; else int rc = take ( p ) ; if ( rc ) free ( p ) ; }",
            // Not tested by the next statement; another callee.
            "{ int rc = take ( p ) ; x = 1 ; if ( rc != 0 ) free ( p ) ; }",
            "{ int rc = other ( p ) ; if ( rc != 0 ) free ( p ) ; }",
        ] {
            assert_eq!(split(text), None, "{text}");
        }
    }

    /// `QCore.RelationalInitDeclarator.typeVectors`, row for row.
    #[test]
    fn the_type_vectors_match_the_lean_table() {
        for (specifiers, expected) in [
            ("int", true),
            ("const int", true),
            ("long", true),
            ("long long int", true),
            ("signed", true),
            ("const", false),
            ("", false),
            ("unsigned", false),
            ("unsigned int", false),
            ("char", false),
            ("short", false),
            ("volatile int", false),
            ("static int", false),
            ("register int", false),
            ("status_t", false),
        ] {
            assert_eq!(
                admitted_type(&stream(specifiers)),
                expected,
                "{specifiers:?}"
            );
        }
    }

    #[test]
    fn a_declined_rewrite_keeps_the_declaration() {
        let tokens = stream("{ int rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }");
        assert!(split_tested_declarators(&tokens, &|name| name == "take", &|_| false).is_none());
    }

    #[test]
    fn the_added_semicolon_keeps_the_lines_in_order() {
        let mut tokens = stream("{ int rc = take ( p ) ; if ( rc != 0 ) free ( p ) ; }");
        for (index, token) in tokens.iter_mut().enumerate() {
            token.line = if index >= 9 { 3 } else { 2 };
        }
        let out =
            split_tested_declarators(&tokens, &|name| name == "take", &|_| true).expect("split");
        let lines = out.iter().map(|token| token.line).collect::<Vec<_>>();
        assert!(lines.windows(2).all(|pair| pair[0] <= pair[1]), "{lines:?}");
        assert_eq!(out[3].text, ";");
        assert_eq!(out[3].line, 2);
    }
}
