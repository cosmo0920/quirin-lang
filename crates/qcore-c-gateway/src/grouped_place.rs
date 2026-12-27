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
//! rather than a call through `f`, which records an access more, not less. A
//! reader that would lose the call asks [`ungrouped_calls_kept`] or
//! [`ungrouped_with_indices`], where `(NAME)` before a pair makes it a call's.
//!
//! Card **UNREAD-MEMBER-SPELLINGS** gives two more readers this stream: the
//! summary derivation of a declared body and the condvar census.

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

/// The words a cast of one word may hold; any other word may be a function.
const TYPE_WORDS: [&str; 10] = [
    "void", "char", "short", "int", "long", "float", "double", "signed", "unsigned", "_Bool",
];

/// Whether the `)` before `open` closes `(NAME)`: a cast to a typedef name or
/// a call through a grouped function name, which tokens cannot tell apart.
fn after_grouped_name(tokens: &[Token], open: usize) -> bool {
    open >= 3
        && text(tokens, open - 1) == ")"
        && text(tokens, open - 3) == "("
        && is_identifier(text(tokens, open - 2))
        && !TYPE_WORDS.contains(&text(tokens, open - 2))
}

/// `tokens` with every redundant pair of parentheses around a place removed.
/// The kept tokens keep their lines.
pub(crate) fn ungrouped(tokens: Vec<Token>) -> Vec<Token> {
    ungroup(tokens, false).0
}

/// [`ungrouped`] for a reader that would lose a call: `(f)(p)->x`, which may
/// call `f`, keeps its parentheses. `None` when nothing is redundant.
pub(crate) fn ungrouped_calls_kept(tokens: &[Token]) -> Option<Vec<Token>> {
    let read = ungroup(tokens.to_vec(), true).0;
    (read != tokens).then_some(read)
}

/// The stream of [`ungrouped_calls_kept`], and for every index into `tokens`,
/// its end included, the index of the first token kept from there on, so that
/// marks into the stream stay where they were.
pub(crate) fn ungrouped_with_indices(tokens: Vec<Token>) -> (Vec<Token>, Vec<usize>) {
    let end = tokens.len();
    let (read, origins) = ungroup(tokens, true);
    let map = (0..=end)
        .map(|index| origins.partition_point(|origin| *origin < index))
        .collect();
    (read, map)
}

/// The rewritten stream and the index each kept token had in `tokens`.
fn ungroup(mut tokens: Vec<Token>, keep_calls: bool) -> (Vec<Token>, Vec<usize>) {
    let mut origins: Vec<usize> = (0..tokens.len()).collect();
    loop {
        let mut changed = false;
        let mut out: Vec<Token> = Vec::with_capacity(tokens.len());
        let mut kept: Vec<usize> = Vec::with_capacity(tokens.len());
        let mut at = 0;
        while at < tokens.len() {
            let close = (text(&tokens, at) == "(")
                .then(|| matching(&tokens, at, "(", ")"))
                .flatten();
            let Some(close) = close else {
                out.push(tokens[at].clone());
                kept.push(origins[at]);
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
            let before = if keep_calls && after_grouped_name(&tokens, at) {
                Before::Call
            } else {
                before(&tokens, at)
            };
            if held == Content::Other || !(doubled || drops(before, held, selected)) {
                out.push(tokens[at].clone());
                kept.push(origins[at]);
                at += 1;
                continue;
            }
            if doubled || held != Content::Pointed {
                out.extend_from_slice(&tokens[at + 1..close]);
                kept.extend_from_slice(&origins[at + 1..close]);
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
                    kept.push(origins[at + 2]);
                    for sign in ["-", ">"] {
                        out.push(Token {
                            text: sign.to_owned(),
                            ..dot.clone()
                        });
                        kept.push(origins[close + 1]);
                    }
                    at = close + 2;
                    changed = true;
                }
                ("&", true) => {
                    let sign = &tokens[close + 1];
                    out.push(tokens[at + 2].clone());
                    kept.push(origins[at + 2]);
                    out.push(Token {
                        text: ".".to_owned(),
                        ..sign.clone()
                    });
                    kept.push(origins[close + 1]);
                    at = close + 3;
                    changed = true;
                }
                _ => {
                    out.extend_from_slice(&tokens[at..=close]);
                    kept.extend_from_slice(&origins[at..=close]);
                    at = close + 1;
                }
            }
        }
        tokens = out;
        origins = kept;
        if !changed {
            return (tokens, origins);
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

    /// `(f)(p)->x` may call `f`: a reader of effects keeps the parentheses.
    #[test]
    fn a_possible_call_keeps_its_parentheses() {
        for (source, expected) in [
            ("(f)(p)->x;", None),
            ("return (f)(p)->x;", None),
            ("p->x;", None),
            ("(void) (p)->f;", Some("( void ) p - > f ;")),
            ("(T *) (p)->f;", Some("( T * ) p - > f ;")),
            ("(struct t) (p)->f;", Some("( struct t ) p - > f ;")),
            ("g((p)->f, &(*q).m);", Some("g ( p - > f , & q - > m ) ;")),
        ] {
            let read = ungrouped_calls_kept(&tokenize_with_conditionals(source).0).map(|tokens| {
                let words: Vec<String> = tokens.into_iter().map(|token| token.text).collect();
                words.join(" ")
            });
            assert_eq!(read.as_deref(), expected, "{source}");
        }
    }

    #[test]
    fn every_index_keeps_its_place() {
        for source in [
            "a; (*p).f = (q)->g; b;",
            "a; ((p)->f)(1); (&s)->f; b;",
            "a; p->f; b;",
            "",
        ] {
            let tokens = tokenize_with_conditionals(source).0;
            let (read, map) = ungrouped_with_indices(tokens.clone());
            assert_eq!(map.len(), tokens.len() + 1, "{source}");
            assert_eq!(map.last(), Some(&read.len()), "{source}");
            assert!(map.is_sorted(), "{source}");
            // A name is found where the map sends it.
            for (index, token) in tokens.iter().enumerate() {
                if is_identifier(&token.text) {
                    assert_eq!(read[map[index]].text, token.text, "{source}");
                }
            }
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
