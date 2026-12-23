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

//! Which calls of an expression may not be made (card
//! **CONDVAR-REMAINING-GAPS**, gateway rule 10q as amended).
//!
//! The path reader makes the calls of an expression in order. C makes the ones
//! on the right of `&&` and `||`, and in the arms of `?:`, only where the left
//! side says so, and the ones under `sizeof` and its like never. A macro of a
//! read file may drop its argument or hide such an operator in its
//! replacement. A call in any of these places is read both ways: made, and not
//! made ([`may_be_skipped`]; `QCore.CondvarJoin`, section `ConditionalCalls`).

use std::collections::{BTreeMap, BTreeSet};

use super::unseen::MacroReading;
use crate::legacy_c::Token;

/// Words whose operand is not evaluated, or of which one operand is.
const UNEVALUATED: &[&str] = &[
    "sizeof",
    "typeof",
    "__typeof__",
    "__typeof",
    "typeof_unqual",
    "_Alignof",
    "alignof",
    "__alignof__",
    "__alignof",
    "_Generic",
    "_Static_assert",
    "static_assert",
    "__builtin_choose_expr",
    "__builtin_constant_p",
    "__builtin_types_compatible_p",
];

/// Whether a token is a short-circuit or conditional operator. `and` and `or`
/// are `<iso646.h>`'s names for the first two.
pub(super) fn is_guard(text: &str) -> bool {
    matches!(text, "&&" | "||" | "?" | "and" | "or")
}

/// One nesting level of the expression.
#[derive(Clone, Copy, Default)]
struct Level {
    /// Everything at this level may be skipped.
    whole: bool,
    /// What follows, to the next comma of this level, may be skipped.
    rest: bool,
    /// `?` without its `:` yet: a comma in there ends nothing.
    open_arms: usize,
}

/// The calls of `[start, end)`, by name index, that the expression may not
/// make.
pub(super) fn may_be_skipped(
    tokens: &[Token],
    (start, end): (usize, usize),
    calls: &[(usize, usize, usize)],
    macros: &BTreeMap<String, MacroReading>,
) -> BTreeSet<usize> {
    let mut skipped = BTreeSet::new();
    let mut levels = vec![Level::default()];
    let mut next = calls.iter().map(|(name, _, _)| *name).peekable();
    for index in start..end {
        let text = tokens[index].text.as_str();
        if next.next_if_eq(&index).is_some() && levels.iter().any(|level| level.whole || level.rest)
        {
            skipped.insert(index);
        }
        let last = levels.len() - 1;
        match text {
            "(" | "[" | "{" => {
                let macro_call = index > start && macros.contains_key(&tokens[index - 1].text);
                let statement_expression =
                    text == "(" && tokens.get(index + 1).is_some_and(|t| t.text == "{");
                levels.push(Level {
                    whole: macro_call || statement_expression,
                    ..Level::default()
                });
            }
            ")" | "]" | "}" => {
                levels.pop();
                if levels.is_empty() {
                    levels.push(Level::default());
                }
            }
            "," if levels[last].open_arms == 0 => levels[last].rest = false,
            ":" => levels[last].open_arms = levels[last].open_arms.saturating_sub(1),
            _ => {
                if text == "?" {
                    levels[last].open_arms += 1;
                }
                levels[last].rest |= is_guard(text)
                    || UNEVALUATED.contains(&text)
                    || macros.get(text).is_some_and(|reading| reading.guards);
            }
        }
    }
    skipped
}
