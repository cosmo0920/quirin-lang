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

//! What an object holds of the integer assigned to it (card
//! **CONDVAR-REMAINING-GAPS**, gateway rule 10q as amended).
//!
//! The path reader drops an arm of a test from the value it remembers of a
//! local. C converts the value to the local's type when it is stored, and to
//! the function's result type when it is returned: `char c = 256` holds 0, and
//! so does the caller's `i = f()` where `char f(void)` returns 256. A value is
//! remembered only where the declared type holds it unchanged under every data
//! model ([`Holds::keep`]; `QCore.CondvarJoin`, section `HeldValues`), and a
//! literal is read in its own base ([`literal`]).

use std::collections::BTreeMap;

use super::unseen::MacroReading;
use super::{Definition, FileScan, Val, matching, texts};
use crate::legacy_c::{Token, is_identifier};

/// The values a type holds unchanged, and whether it holds a nonzero one of
/// any size as nonzero, or pointer nullability (card
/// **W47-LIFECYCLE-PATH-FEASIBILITY**).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Holds {
    least: i64,
    most: i64,
    nonzero: bool,
    pointer: bool,
}

impl Holds {
    const fn range(least: i64, most: i64) -> Self {
        Self {
            least,
            most,
            nonzero: false,
            pointer: false,
        }
    }

    /// Whether this type is a pointer type (preserving null vs non-null
    /// pointer return tags).
    pub(super) const fn is_pointer(self) -> bool {
        self.pointer
    }

    /// The type a declaration's words name, before the declarator's name. A
    /// type this reader does not know holds zero and one: a type name, a
    /// macro, an enumeration or a floating type.
    pub(super) fn of(
        words: &[&str],
        pointer: bool,
        macros: &BTreeMap<String, MacroReading>,
    ) -> Self {
        if pointer || words.contains(&"*") {
            return Self {
                pointer: true,
                ..Self::range(0, 0)
            };
        }
        let core: Vec<&str> = words
            .iter()
            .copied()
            .filter(|word| {
                !matches!(
                    *word,
                    "const" | "register" | "auto" | "static" | "extern" | "inline" | "__inline__"
                )
            })
            .collect();
        let known = |word: &&str| {
            matches!(
                *word,
                "int" | "char" | "short" | "long" | "signed" | "unsigned" | "_Bool"
            )
        };
        if core.is_empty()
            || !core.iter().all(known)
            || words.iter().any(|word| macros.contains_key(*word))
        {
            return Self::range(0, 1);
        }
        let unsigned = core.contains(&"unsigned");
        if core.contains(&"_Bool") {
            Self {
                nonzero: true,
                ..Self::range(0, 1)
            }
        } else if core.contains(&"char") {
            // Plain `char` may be signed or not.
            Self::range(0, 127)
        } else if core.contains(&"short") {
            Self::range(if unsigned { 0 } else { -32_768 }, 32_767)
        } else {
            Self {
                nonzero: true,
                ..Self::range(
                    if unsigned { 0 } else { i64::from(i32::MIN) },
                    i64::from(i32::MAX),
                )
            }
        }
    }

    /// The value the object holds, where it is the one assigned.
    pub(super) fn keep(self, value: Val) -> Option<Val> {
        match value {
            Val::Const(0) if self.pointer => Some(Val::PtrNull),
            Val::Const(n) => (self.least..=self.most)
                .contains(&n)
                .then_some(Val::Const(n)),
            // Zero or an error number: what a test reads is which.
            Val::JoinResult(..) | Val::TimedWait | Val::NonZero => self.nonzero.then_some(value),
            Val::ThreadId(_) => Some(value),
            // Card W47-LIFECYCLE-PATH-FEASIBILITY: pointer nullability is kept
            // only by pointer types (fail-closed for non-pointer types where
            // narrowing conversion could turn a non-null pointer into 0).
            Val::PtrNull | Val::PtrNonNull => self.pointer.then_some(value),
        }
    }
}

/// Strip matching outer parentheses from a token-text slice.
pub(super) fn strip_outer_parens<'a>(mut words: &'a [&'a str]) -> &'a [&'a str] {
    while words.len() >= 2 && words.first() == Some(&"(") && words.last() == Some(&")") {
        let mut depth = 0usize;
        let mut matches_end = true;
        for (i, w) in words.iter().enumerate() {
            match *w {
                "(" => depth += 1,
                ")" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && i + 1 < words.len() {
                        matches_end = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if matches_end && depth == 0 {
            words = &words[1..words.len() - 1];
        } else {
            break;
        }
    }
    words
}

/// Whether `words` is a null pointer constant: `NULL`, `0`, or a parenthesized
/// or pointer-cast form such as `(void *)0` or `(struct foo *)NULL` (card
/// **W47-LIFECYCLE-PATH-FEASIBILITY**).
pub(super) fn is_null_literal<'a>(mut words: &'a [&'a str]) -> bool {
    loop {
        words = strip_outer_parens(words);
        // Leading pointer cast `(TYPE *...) ...`.
        if words.first() == Some(&"(")
            && let Some(close) = words.iter().position(|w| *w == ")")
            && close >= 2
            && words[close - 1] == "*"
            && !words[1..close].contains(&"(")
            && close + 1 < words.len()
        {
            words = &words[close + 1..];
            continue;
        }
        break;
    }
    matches!(words, ["NULL"] | ["0"])
}

/// An integer literal without a suffix, in the base its spelling gives, that
/// is an `int` under every data model.
fn literal(text: &str) -> Option<i64> {
    let (digits, base) = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => (&text[2..], 16),
        [b'0', _, ..] => (&text[1..], 8),
        [b'0'..=b'9', ..] => (text, 10),
        _ => return None,
    };
    i32::from_str_radix(digits, base).ok().map(i64::from)
}

/// `N` or `- N`.
pub(super) fn signed_literal(words: &[&str]) -> Option<i64> {
    match words {
        [value] => literal(value),
        ["-", value] => literal(value).map(|value| -value),
        _ => None,
    }
}

/// What each parameter of a definition holds, by name.
pub(super) fn parameters<'a>(
    tokens: &'a [Token],
    definition: &Definition,
    macros: &BTreeMap<String, MacroReading>,
) -> BTreeMap<&'a str, Holds> {
    let Some((open, close)) = parameter_list(tokens, definition) else {
        return BTreeMap::new();
    };
    super::arguments(tokens, open, close)
        .into_iter()
        .filter_map(|range| {
            let words = texts(tokens, range);
            let name = words.iter().rposition(|word| is_identifier(word))?;
            let pointer = words.iter().any(|word| matches!(*word, "*" | "[" | "("));
            Some((words[name], Holds::of(&words[..name], pointer, macros)))
        })
        .collect()
}

/// What a call of the function holds of the value it returns.
pub(super) fn result(
    scan: &FileScan,
    definition: &Definition,
    macros: &BTreeMap<String, MacroReading>,
) -> Holds {
    let tokens = scan.tokens.as_slice();
    let Some(name) = parameter_list(tokens, definition).and_then(|(open, _)| open.checked_sub(1))
    else {
        return Holds::range(0, 0);
    };
    let start = (0..name)
        .rev()
        .find(|index| matches!(tokens[*index].text.as_str(), ";" | "}"))
        .map_or(0, |index| index + 1);
    Holds::of(&texts(tokens, (start, name)), false, macros)
}

/// The parentheses of the parameter list, which ends just before the body.
pub(super) fn parameter_list(tokens: &[Token], definition: &Definition) -> Option<(usize, usize)> {
    let close = definition.body.0.checked_sub(1)?;
    let open = (0..close).rev().find(|index| {
        tokens[*index].text == "(" && matching(tokens, *index, "(", ")") == Some(close)
    })?;
    Some((open, close))
}
