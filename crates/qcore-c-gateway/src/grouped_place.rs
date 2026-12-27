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

//! Card **PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE**: the places of a
//! token stream without their redundant parentheses.
//!
//! `(p)->f`, `((p))->f`, `(*p).f` and `(p->f)` designate what `p->f` does, and
//! `(&s)->f` what `s.f` does (C11 6.5.1p5, 6.5.2.3p3-4, 6.5.3.2p3-4). A reader
//! that recognises only the literal `NAME -> FIELD` records nothing for the
//! other spellings; the parallel-race extractor then answers `Safe` for a
//! shared member no access was recorded for. [`ungrouped`] rewrites only these
//! spellings, only where the parentheses are a primary expression, so every
//! later step reads one spelling.
//!
//! [`drops`] is the decision, `QCore.GroupedPlace.drops` in Lean, with
//! the shared vectors `tests/vectors/grouped_place.vectors.json`. That the tokens around a
//! parenthesis are classified rightly ([`before`]) is a review premise
//! (trust boundary 28): without types, `(f)(p)->x` is read as a cast of `p->x`
//! rather than a call through `f`, which records an access more, not less.

use crate::legacy_c::{Token, is_identifier, matching};

/// What stands before an opening parenthesis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Before {
    /// An operator, a separator or a keyword such as `return`: the
    /// parentheses are a primary expression.
    Expression,
    /// The `)` that ends a controlling expression: a statement begins.
    Statement,
    /// The `)` of a cast.
    Cast,
    /// `if`, `while`, `switch` or `for`: the parentheses are the statement's.
    Control,
    /// A name, `]` or a call's `)`: the parentheses hold arguments.
    Call,
}

/// What a pair of parentheses holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Content {
    /// One name, which may also be a type.
    Name,
    /// `*NAME` or `&NAME`.
    Pointed,
    /// A name with at least one member or element step: never a type.
    Place,
    /// Anything else.
    Other,
}

/// Whether the pair is redundant around a place. `selected` says that a
/// member selection follows it.
const fn drops(before: Before, content: Content, selected: bool) -> bool {
    match before {
        Before::Control | Before::Call => false,
        Before::Expression | Before::Statement | Before::Cast => match content {
            Content::Place => true,
            Content::Name | Content::Pointed => selected,
            Content::Other => false,
        },
    }
}

const CONTROL: [&str; 4] = ["if", "while", "switch", "for"];
const OPERAND: [&str; 6] = ["return", "else", "do", "case", "sizeof", "goto"];

fn text(tokens: &[Token], at: usize) -> &str {
    tokens.get(at).map_or("", |token| token.text.as_str())
}

/// The index after the member selection at `at`, when one stands there.
fn selection(tokens: &[Token], at: usize) -> Option<usize> {
    let name = match text(tokens, at) {
        "." => at + 1,
        "-" if text(tokens, at + 1) == ">" => at + 2,
        _ => return None,
    };
    is_identifier(text(tokens, name)).then_some(name + 1)
}

fn content(tokens: &[Token], open: usize, close: usize) -> Content {
    let first = text(tokens, open + 1);
    if matches!(first, "*" | "&") && close == open + 3 && is_identifier(text(tokens, open + 2)) {
        return Content::Pointed;
    }
    if !is_identifier(first) || CONTROL.contains(&first) || OPERAND.contains(&first) {
        return Content::Other;
    }
    let mut at = open + 2;
    while at < close {
        at = match selection(tokens, at) {
            Some(next) => next,
            None if text(tokens, at) == "[" => match matching(tokens, at, "[", "]") {
                Some(end) if end < close => end + 1,
                _ => return Content::Other,
            },
            None => return Content::Other,
        };
    }
    match at {
        _ if at != close => Content::Other,
        _ if close == open + 2 => Content::Name,
        _ => Content::Place,
    }
}

/// The class of what precedes the parenthesis at `open`.
fn before(tokens: &[Token], open: usize) -> Before {
    let Some(previous) = open.checked_sub(1) else {
        return Before::Expression;
    };
    match text(tokens, previous) {
        word if CONTROL.contains(&word) => Before::Control,
        word if OPERAND.contains(&word) => Before::Expression,
        "]" => Before::Call,
        ")" => {
            let mut depth = 0usize;
            let opener = (0..=previous).rev().find(|at| {
                match text(tokens, *at) {
                    ")" => depth += 1,
                    "(" => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            let Some(opener) = opener else {
                return Before::Call;
            };
            match opener.checked_sub(1).map_or("", |at| text(tokens, at)) {
                word if CONTROL.contains(&word) => Before::Statement,
                ")" | "]" => Before::Call,
                word if is_identifier(word) && !OPERAND.contains(&word) => Before::Call,
                _ if matches!(text(tokens, opener + 1), "*" | "&") => Before::Call,
                _ => Before::Cast,
            }
        }
        word if is_identifier(word) => Before::Call,
        _ => Before::Expression,
    }
}

/// `tokens` with every redundant pair of parentheses around a place removed.
/// The kept tokens keep their lines.
pub(crate) fn ungrouped(mut tokens: Vec<Token>) -> Vec<Token> {
    loop {
        let mut changed = false;
        let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
        let mut at = 0;
        while at < tokens.len() {
            let close = (text(&tokens, at) == "(")
                .then(|| matching(&tokens, at, "(", ")"))
                .flatten();
            let Some(close) = close else {
                out.push(tokens[at].clone());
                at += 1;
                continue;
            };
            let held = content(&tokens, at, close);
            // `((p))` and `(*(p))`: no operand follows, so the inner pair is
            // no cast and redundant whatever stands outside.
            let doubled = at > 0
                && matches!(text(&tokens, at - 1), "(" | "*" | "&")
                && text(&tokens, close + 1) == ")";
            let selected = selection(&tokens, close + 1).is_some();
            if held == Content::Other || !(doubled || drops(before(&tokens, at), held, selected)) {
                out.push(tokens[at].clone());
                at += 1;
                continue;
            }
            if doubled || held != Content::Pointed {
                out.extend_from_slice(&tokens[at + 1..close]);
                at = close + 1;
                changed = true;
                continue;
            }
            // `(*p).f` is `p->f` and `(&s)->f` is `s.f`; the other two
            // selections (`(*p)->f`, `(&s).f`) are no such place.
            let arrow = text(&tokens, close + 1) == "-";
            match (text(&tokens, at + 1), arrow) {
                ("*", false) => {
                    let dot = &tokens[close + 1];
                    out.push(tokens[at + 2].clone());
                    for sign in ["-", ">"] {
                        out.push(Token {
                            text: sign.to_owned(),
                            ..dot.clone()
                        });
                    }
                    at = close + 2;
                    changed = true;
                }
                ("&", true) => {
                    let sign = &tokens[close + 1];
                    out.push(tokens[at + 2].clone());
                    out.push(Token {
                        text: ".".to_owned(),
                        ..sign.clone()
                    });
                    at = close + 3;
                    changed = true;
                }
                _ => {
                    out.extend_from_slice(&tokens[at..=close]);
                    at = close + 1;
                }
            }
        }
        tokens = out;
        if !changed {
            return tokens;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::tokenize_with_conditionals;

    fn read(source: &str) -> String {
        let words: Vec<String> = ungrouped(tokenize_with_conditionals(source).0)
            .into_iter()
            .map(|token| token.text)
            .collect();
        words.join(" ")
    }

    #[test]
    fn a_redundant_pair_around_a_place_goes() {
        for (source, expected) in [
            ("(p)->f = 1;", "p - > f = 1 ;"),
            ("((p))->f++;", "p - > f + + ;"),
            ("(*p).f = 1;", "p - > f = 1 ;"),
            ("(*(p)).f = 1;", "p - > f = 1 ;"),
            ("(&s)->f = 1;", "s . f = 1 ;"),
            ("(p->f) = 1;", "p - > f = 1 ;"),
            ("((p)->f)++;", "p - > f + + ;"),
            ("(p->a[i + 1]) = 1;", "p - > a [ i + 1 ] = 1 ;"),
            ("(p->cb)(1);", "p - > cb ( 1 ) ;"),
            ("return (p)->f;", "return p - > f ;"),
            ("if (c) (p)->f = 1;", "if ( c ) p - > f = 1 ;"),
            ("if (c) (p->f) = 1;", "if ( c ) p - > f = 1 ;"),
            ("(void) (p)->f;", "( void ) p - > f ;"),
            ("lock(&(p)->m);", "lock ( & p - > m ) ;"),
            ("lock((&(p)->m));", "lock ( ( & p - > m ) ) ;"),
            ("((*p)).f = 1;", "p - > f = 1 ;"),
            (
                "(p)->a = 1; (*q)->f = (r)->b;",
                "p - > a = 1 ; ( * q ) - > f = r - > b ;",
            ),
        ] {
            assert_eq!(read(source), expected, "{source}");
        }
    }

    #[test]
    fn every_other_pair_stays() {
        for source in [
            "f ( p ) - > x = 1 ;",
            "a [ 0 ] ( p ) - > x ;",
            "f ( a ) ( p ) - > x ;",
            "( * fp ) ( p ) - > x ;",
            "if ( p - > f ) return 1 ;",
            "while ( p - > f ) ;",
            "( T ) x ;",
            "( p ) = q ;",
            "( * p ) = q ;",
            "( * pp ) - > f = 1 ;",
            "( c ? a : b ) - > f = 1 ;",
            "( p + 1 ) - > f = 1 ;",
            "f ( ( a , b ) ) ;",
            "int f ( T x ) { }",
        ] {
            assert_eq!(read(&source.replace("- >", "->")), source);
        }
    }

    #[test]
    fn the_shared_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/grouped_place.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "grouping",
            |row| {
                let before = match row.str("before") {
                    "expression" => Before::Expression,
                    "statement" => Before::Statement,
                    "cast" => Before::Cast,
                    "control" => Before::Control,
                    "call" => Before::Call,
                    other => panic!("unknown context `{other}`"),
                };
                let content = match row.str("content") {
                    "name" => Content::Name,
                    "pointed" => Content::Pointed,
                    "place" => Content::Place,
                    "other" => Content::Other,
                    value => panic!("unknown content `{value}`"),
                };
                drops(before, content, row.bool("selected"))
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.finish();
    }
}
