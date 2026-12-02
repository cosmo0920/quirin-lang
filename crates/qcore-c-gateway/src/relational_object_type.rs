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

//! Card **RELATIONAL-STORED-RETURN-OBJECT-TYPE** (gateway rule 11r amended,
//! (11)): the one predicate that decides whether a test of the object a
//! disposition callee's result is stored in reads as a test of the result.
//!
//! C stores the returned value converted to the object's type (C11
//! 6.5.16.1p2, 6.3.1.3) and the test compares that converted value, after the
//! usual arithmetic conversions with the constant (6.3.1.8). The two tests
//! agree for every returned value and every constant exactly when the object
//! holds every value of the return type unchanged *and* compares with an
//! `int` constant as the return type does:
//!
//! * a **signed** return of rank `r` (`signed char` … `long long`,
//!   `__int128`) into a signed object of rank at least `r`: C11 6.2.5p8 gives
//!   the narrower range as a subrange, and both comparisons are then
//!   mathematical (an `int` constant converts unchanged into either);
//! * an **unsigned** return into an object of the very same unsigned type: a
//!   wider unsigned object holds every value but converts a negative constant
//!   to another value (`rc == -1` is `UINT_MAX` against `unsigned int` and
//!   `ULLONG_MAX` against `unsigned long long`), so it is refused.
//!
//! Everything else is refused: a narrower or differently signed object, plain
//! `char` (its signedness is the target's), `_Bool` (it maps every nonzero
//! value to 1), an enumeration, a floating, pointer, `volatile` or `_Atomic`
//! object, and any spelling this reader does not resolve. Ranks, never
//! widths, decide, so the answer is the same on LP64 and LLP64. A typedef
//! counts only through the spelling Clang resolves it to. Rule 11r(10)'s
//! declaration check and (11)'s assignment check both ask
//! [`holds_every_value`], so the two forms cannot drift apart.
//! `QCore.RelationalStoredReturnObjectType`.

use crate::c_frontend_identity::CTypeId;

/// An integer type this predicate can answer for: its signedness and its
/// integer conversion rank (C11 6.3.1.1p1), `signed char`/`unsigned char` 1,
/// `short` 2, `int` 3, `long` 4, `long long` 5, `__int128` 6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IntegerType {
    pub(crate) signed: bool,
    pub(crate) rank: u8,
}

impl IntegerType {
    /// `int`, the return type of every disposition the loader admits (`->
    /// i32`) and of rule 11r(4)'s helpers.
    pub(crate) const INT: Self = Self {
        signed: true,
        rank: 3,
    };
}

/// The canonical arithmetic spellings with a fixed signedness, by rank.
const RANKED: [(&str, bool, u8); 12] = [
    ("signed char", true, 1),
    ("unsigned char", false, 1),
    ("short", true, 2),
    ("unsigned short", false, 2),
    ("int", true, 3),
    ("unsigned int", false, 3),
    ("long", true, 4),
    ("unsigned long", false, 4),
    ("long long", true, 5),
    ("unsigned long long", false, 5),
    ("__int128", true, 6),
    ("unsigned __int128", false, 6),
];

fn ranked(canonical: &CTypeId) -> Option<IntegerType> {
    RANKED
        .iter()
        .find(|(spelling, _, _)| *spelling == canonical.spelling())
        .map(|&(_, signed, rank)| IntegerType { signed, rank })
}

/// The integer type a Clang type spelling names (`desugaredQualType`, else
/// `qualType`: typedefs resolved by Clang), ignoring a top-level `const`.
/// `None` for every other spelling, `volatile` and `_Atomic` included.
pub(crate) fn integer_type(spelling: &str) -> Option<IntegerType> {
    let words = spelling
        .split_whitespace()
        .filter(|word| *word != "const")
        .collect::<Vec<_>>();
    if words.is_empty() {
        return None;
    }
    ranked(&CTypeId::from_canonical_spelling(&words.join(" "))?)
}

/// The integer type a specifier sequence names, `const` ignored (rule
/// 11r(10)'s lexical declaration reader). `None` for every other sequence.
pub(crate) fn specified_type(specifiers: &[&str]) -> Option<IntegerType> {
    let words = specifiers
        .iter()
        .copied()
        .filter(|word| *word != "const")
        .collect::<Vec<_>>();
    if words.is_empty() {
        return None;
    }
    ranked(&CTypeId::from_specifiers(&words, 0)?)
}

/// Whether a test of an object of type `object` holding a value returned as
/// `returned` decides every constant comparison exactly as the test of the
/// returned value does (see the module comment).
pub(crate) fn holds_every_value(returned: IntegerType, object: IntegerType) -> bool {
    match (returned.signed, object.signed) {
        (true, true) => object.rank >= returned.rank,
        (false, false) => object.rank == returned.rank,
        _ => false,
    }
}

/// [`holds_every_value`] on two Clang type spellings; `false` (refused) when
/// either names no integer type this predicate answers for.
pub(crate) fn spellings_hold(returned: &str, object: &str) -> bool {
    match (integer_type(returned), integer_type(object)) {
        (Some(returned), Some(object)) => holds_every_value(returned, object),
        _ => false,
    }
}

/// Card **HANDOFF-STORED-RETURN-OBJECT-TYPE** (gateway rule 12m amended): an
/// object of the very type the call returns, as Clang resolves both, a
/// top-level `const` ignored. The store is then no conversion at all, so the
/// object holds every returned value and compares as the call does, whatever
/// the type (on an integer type this is [`holds_every_value`]'s diagonal;
/// beyond it, an enumeration or `_Bool` result). A `volatile` or `_Atomic`
/// object is refused: its later read need not be the value stored.
pub(crate) fn spellings_identical(returned: &str, object: &str) -> bool {
    let words = |spelling: &str| {
        spelling
            .split_whitespace()
            .filter(|word| *word != "const")
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let (returned, object) = (words(returned), words(object));
    !object.is_empty()
        && returned == object
        && !object
            .iter()
            .any(|word| word.starts_with("volatile") || word.starts_with("_Atomic"))
}

/// Rule 12m's admission of a stored hand-off result: [`spellings_hold`], or
/// [`spellings_identical`] (a hand-off's result is an enumeration, which
/// [`spellings_hold`] never ranks, so only the identical type is admitted
/// there; rule 12m also refuses every store Clang writes a conversion into).
pub(crate) fn handoff_spellings_hold(returned: &str, object: &str) -> bool {
    spellings_hold(returned, object) || spellings_identical(returned, object)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `QCore.HandOffStoredReturnObjectType.handoffVectors`, row for row
    /// (checked against the Lean text): `(returned, object, admitted)` on
    /// Clang's resolved spellings.
    const HANDOFF_VECTORS: [(&str, &str, bool); 20] = [
        ("enum hx_res_t", "enum hx_res_t", true),
        ("hx_res_t", "hx_res_t", true),
        ("enum hx_res_t", "const enum hx_res_t", true),
        ("_Bool", "_Bool", true),
        ("int", "int", true),
        ("int", "long", true),
        ("unsigned int", "unsigned int", true),
        ("enum hx_res_t", "int", false),
        ("enum hx_res_t", "unsigned int", false),
        ("enum hx_res_t", "long long", false),
        ("enum hx_res_t", "char", false),
        ("enum hx_res_t", "unsigned char", false),
        ("enum hx_res_t", "short", false),
        ("enum hx_res_t", "_Bool", false),
        ("enum hx_res_t", "enum other", false),
        ("enum hx_res_t", "volatile enum hx_res_t", false),
        ("_Atomic(int)", "_Atomic(int)", false),
        ("int", "enum hx_res_t", false),
        ("int", "char", false),
        ("enum hx_res_t", "", false),
    ];

    #[test]
    fn the_handoff_vectors_match_the_lean_table() {
        let lean = include_str!("../../../proof/QCore/HandOffStoredReturnObjectType.lean");
        let start = lean.find("def handoffVectors").expect("the Lean vectors");
        let end = start + lean[start..].find("\n]").expect("the vectors end");
        let entries = lean[start..end]
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('('))
            .map(|line| line.trim_end_matches(',').to_owned())
            .collect::<Vec<_>>();
        let words = |spelling: &str| {
            let quoted = spelling
                .split_whitespace()
                .map(|word| format!("\"{word}\""))
                .collect::<Vec<_>>();
            format!("[{}]", quoted.join(", "))
        };
        let rendered = HANDOFF_VECTORS
            .iter()
            .map(|(returned, object, expected)| {
                assert_eq!(
                    handoff_spellings_hold(returned, object),
                    *expected,
                    "{returned} -> {object}"
                );
                format!("({}, {}, {expected})", words(returned), words(object))
            })
            .collect::<Vec<_>>();
        assert_eq!(entries, rendered);
    }

    /// `QCore.RelationalStoredReturnObjectType.objectVectors`, row for row:
    /// `(returned, object, admitted)` on Clang's resolved spellings.
    const OBJECT_VECTORS: [(&str, &str, bool); 26] = [
        ("int", "int", true),
        ("int", "const int", true),
        ("int", "long", true),
        ("int", "long long", true),
        ("int", "__int128", true),
        ("int", "char", false),
        ("int", "signed char", false),
        ("int", "unsigned char", false),
        ("int", "short", false),
        ("int", "unsigned short", false),
        ("int", "unsigned int", false),
        ("int", "unsigned long", false),
        ("int", "unsigned long long", false),
        ("int", "_Bool", false),
        ("int", "volatile int", false),
        ("int", "_Atomic(int)", false),
        ("int", "enum e", false),
        ("int", "double", false),
        ("int", "int *", false),
        ("long", "int", false),
        ("long", "long long", true),
        ("short", "int", true),
        ("unsigned int", "unsigned int", true),
        ("unsigned int", "unsigned long", false),
        ("unsigned int", "long long", false),
        ("unsigned int", "int", false),
    ];

    #[test]
    fn the_object_vectors_match_the_lean_table() {
        for (returned, object, expected) in OBJECT_VECTORS {
            assert_eq!(
                spellings_hold(returned, object),
                expected,
                "{returned} -> {object}"
            );
        }
    }

    #[test]
    fn spellings_resolve_to_ranks() {
        assert_eq!(integer_type("int"), Some(IntegerType::INT));
        assert_eq!(integer_type("const int"), Some(IntegerType::INT));
        assert_eq!(
            integer_type("long long"),
            Some(IntegerType {
                signed: true,
                rank: 5
            })
        );
        assert_eq!(
            integer_type("unsigned int"),
            Some(IntegerType {
                signed: false,
                rank: 3
            })
        );
        for refused in [
            "char",
            "_Bool",
            "bool",
            "float",
            "volatile int",
            "q_obj_t",
            "",
        ] {
            assert_eq!(integer_type(refused), None, "{refused}");
        }
        assert_eq!(
            specified_type(&["long", "long", "int"]),
            integer_type("long long")
        );
        assert_eq!(specified_type(&["signed"]), Some(IntegerType::INT));
        assert_eq!(specified_type(&["const"]), None);
    }
}
