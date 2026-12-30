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

//! Card **ARRAY-BOUNDS-INDEX-INVALIDATION**: which event ends a known index
//! range, and what a conversion leaves of one.
//!
//! Two readers keep [`IndexRefinement`] ranges: the raw-token auditor
//! (`array_bounds.rs`) and the source review
//! (`index_extent/source_observations.rs`). Each finds the events in its own
//! representation; both take the decision here.
//!
//! - [`range_survives`]: a range is kept across a store through a pointer or a
//!   call only for an object neither can reach, a non-`volatile` automatic
//!   object whose address the function never takes and that the path names
//!   without a pointer ([`status_witness::guard_admitted`]). Assembly may write
//!   any output it names, and control may enter a label (or return again from
//!   `setjmp`) with other values, so nothing survives either.
//! - [`converted`]: a range is a fact about a value, and a conversion or a
//!   wrapping operation that does not keep the value does not keep the range.
//!
//! Model: `QCore.ArrayRefinement` (`rangeSurvives`, `converted`), bound by
//! `tests/vectors/index_invalidation.vectors.json`.

use qcore_core::array_refinement::IndexRefinement;

use crate::status_witness::{self, WitnessDecl};

/// Something that may change an object without a plain assignment to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    /// A store whose destination is reached through a pointer.
    PointerStore,
    /// Any call. No contract vocabulary states that a callee writes nothing.
    Call,
    /// An assembly statement.
    Asm,
    /// A label, or a second return from `setjmp`.
    Entry,
}

/// Whether a known range of an object survives `event`.
#[must_use]
pub(crate) fn range_survives(decl: WitnessDecl, through_pointer: bool, event: Event) -> bool {
    match event {
        Event::PointerStore | Event::Call => status_witness::guard_admitted(decl, through_pointer),
        Event::Asm | Event::Entry => false,
    }
}

/// The standard C11 memory/string functions (C11 §7.24.2.1, §7.24.2.2,
/// §7.24.2.4, §7.24.6.1) whose write set is confined strictly to their first
/// argument (`dst`) at arity 3.
#[must_use]
pub(crate) fn is_dest_only_memory_callee(callee: &str) -> bool {
    matches!(callee, "memcpy" | "memmove" | "memset" | "strncpy")
}

/// Card **ARRAY-INDEX-CALLEE-WRITE-SET**: whether a known range of an object
/// survives a call to a proven destination-only memory function
/// (`memcpy`/`memmove`/`memset`/`strncpy`).
///
/// When `same_object` is true, the callee writes this object so its range is
/// always dropped. When `dst_is_local_array` is true (the destination is a
/// declared automatic local array of the function, not a parameter or
/// arbitrary pointer) and `same_object` is false, a distinct automatic,
/// non-`volatile`, directly-named object keeps its range even if its address
/// was previously taken (C11 §6.2.4p2). Otherwise, falls back fail-closed to
/// [`range_survives`] with [`Event::Call`].
#[must_use]
pub(crate) fn range_survives_dest_only_call(
    decl: WitnessDecl,
    through_pointer: bool,
    dst_is_local_array: bool,
    same_object: bool,
) -> bool {
    if same_object {
        false
    } else if dst_is_local_array {
        decl.automatic && !decl.volatile && !through_pointer
    } else {
        range_survives(decl, through_pointer, Event::Call)
    }
}

/// C11 standard library calls whose return value is bounded by a size
/// parameter (when the function is not defined in the translation unit):
/// returns `(arity, size_param_index, strict_lt, may_be_neg_one)`.
///
/// - `fread` (C11 §7.21.8.1): returns `0 <= ret <= nmemb` (arg 2 of 4).
/// - `fwrite` (C11 §7.21.8.2): returns `0 <= ret <= nmemb` (arg 2 of 4).
/// - `strftime` (C11 §7.27.3.5): returns `0 <= ret < maxsize` (arg 1 of 4,
///   when `maxsize >= 1`).
///
/// `snprintf`, `vsnprintf`, and `strlcpy` are intentionally excluded because
/// their return value can exceed the size argument on truncation.
#[must_use]
pub(crate) fn builtin_ret_bound_param(callee: &str) -> Option<(usize, usize, bool, bool)> {
    match callee {
        "fread" | "fwrite" => Some((4, 2, false, false)),
        "strftime" => Some((4, 1, true, false)),
        _ => None,
    }
}

/// The functions C11 §7.13.1.1 and POSIX let return more than once. A name
/// here only ever drops ranges.
#[must_use]
pub(crate) fn returns_again(callee: &str) -> bool {
    matches!(
        callee.trim_start_matches('_'),
        "setjmp" | "sigsetjmp" | "savectx" | "getcontext" | "vfork"
    )
}

/// An integer type: the width every supported target gives it at least
/// (`long` is 32 bits on Windows), and its signedness (`None` for plain
/// `char`, which the target decides).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IntType {
    pub min_bits: u32,
    /// The width is the same on every target.
    pub exact: bool,
    pub signed: Option<bool>,
}

impl IntType {
    pub(crate) const INT: Self = Self::new(32, true, Some(true));
    pub(crate) const SIZE: Self = Self::new(64, true, Some(false));

    const fn new(min_bits: u32, exact: bool, signed: Option<bool>) -> Self {
        Self {
            min_bits,
            exact,
            signed,
        }
    }

    /// The type a canonical or `<stdint.h>` spelling names.
    pub(crate) fn of_spelling(ty: &str) -> Option<Self> {
        let words: Vec<&str> = ty
            .split_whitespace()
            .filter(|word| {
                !matches!(
                    *word,
                    "const" | "static" | "register" | "auto" | "inline" | "extern"
                )
            })
            .collect();
        Self::of_words(&words)
    }

    pub(crate) fn of_words(words: &[&str]) -> Option<Self> {
        let known = |bits, signed| Some(Self::new(bits, true, Some(signed)));
        if let [word] = words {
            match *word {
                "uint8_t" | "__uint8_t" | "u8" => return known(8, false),
                "int8_t" | "__int8_t" | "i8" => return known(8, true),
                "uint16_t" | "__uint16_t" => return known(16, false),
                "int16_t" | "__int16_t" => return known(16, true),
                "uint32_t" | "__uint32_t" | "u_int" | "u32" => return known(32, false),
                "int32_t" | "__int32_t" => return known(32, true),
                "uint64_t" | "__uint64_t" | "u64" => return known(64, false),
                "int64_t" | "__int64_t" => return known(64, true),
                "size_t" | "uintptr_t" | "__SIZE_TYPE__" => return known(64, false),
                "ssize_t" | "ptrdiff_t" | "__PTRDIFF_TYPE__" | "intptr_t" => {
                    return known(64, true);
                }
                "u_long" => return Some(Self::new(32, false, Some(false))),
                "_Bool" | "bool" => return None,
                _ => {}
            }
        }
        let (mut unsigned, mut signed, mut base, mut longs) = (false, false, "", 0);
        for word in words {
            match *word {
                "unsigned" => unsigned = true,
                "signed" => signed = true,
                "char" | "short" => base = word,
                "int" if base.is_empty() => base = word,
                "int" => {}
                "long" => longs += 1,
                _ => return None,
            }
        }
        if words.is_empty() {
            return None;
        }
        Some(match (base, longs) {
            ("char", 0) if !unsigned && !signed => Self::new(8, true, None),
            ("char", 0) => Self::new(8, true, Some(!unsigned)),
            ("short", 0) => Self::new(16, true, Some(!unsigned)),
            (_, 0) => Self::new(32, true, Some(!unsigned)),
            (_, 1) => Self::new(32, false, Some(!unsigned)),
            _ => Self::new(64, true, Some(!unsigned)),
        })
    }

    pub(crate) fn is_unsigned(self) -> bool {
        self.signed == Some(false)
    }

    /// The integer promotions (C11 §6.3.1.1p2).
    pub(crate) fn promoted(self) -> Self {
        if self.min_bits < 32 { Self::INT } else { self }
    }

    /// The type of greater rank of two of one signedness.
    pub(crate) fn wider(self, other: Self) -> Self {
        if (other.min_bits, !other.exact) > (self.min_bits, !self.exact) {
            other
        } else {
            self
        }
    }

    /// Values every target's version of the type holds.
    pub(crate) fn guaranteed(self) -> (i128, i128) {
        let bits = self.min_bits;
        match self.signed {
            Some(false) => (0, (1_i128 << bits) - 1),
            Some(true) => (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1),
            None => (0, (1_i128 << (bits - 1)) - 1),
        }
    }

    /// Whether every target's version of the type holds `value`.
    pub(crate) fn holds(self, value: i128) -> bool {
        let (lo, hi) = self.guaranteed();
        (lo..=hi).contains(&value)
    }

    /// What is known of a value from its type alone.
    pub(crate) fn range(self) -> IndexRefinement {
        let (lo, hi) = self.guaranteed();
        match (self.signed, self.min_bits) {
            (None, _) => {
                let (lo, hi) = self.limits();
                IndexRefinement::range(lo, hi)
            }
            (_, bits) if bits < 32 => IndexRefinement::range(lo, hi),
            (Some(false), _) => IndexRefinement::non_negative(),
            (Some(true), _) => IndexRefinement::top(),
        }
    }

    /// Every value of `self` is a value of `to`, on every target.
    pub(crate) fn embeds(self, to: Self) -> bool {
        self == to || {
            let (lo, hi) = self.limits();
            let (min, max) = to.guaranteed();
            min <= lo && hi <= max
        }
    }

    /// A conversion to `to` keeps every bit, whatever it makes of the sign.
    pub(crate) fn bits_embed(self, to: Self) -> bool {
        let widest = if self.exact { self.min_bits } else { 64 };
        widest <= to.min_bits || (self.min_bits, self.exact) == (to.min_bits, to.exact)
    }

    /// No value of any target's version of the type lies outside these.
    fn limits(self) -> (i128, i128) {
        let bits = if self.exact { self.min_bits } else { 64 };
        let lo = if self.signed == Some(false) {
            0
        } else {
            -(1_i128 << (bits - 1))
        };
        let hi = if self.signed == Some(true) {
            (1_i128 << (bits - 1)) - 1
        } else {
            (1_i128 << bits) - 1
        };
        (lo, hi)
    }

    /// A conversion from `self` to `to` changes only negative values, so a
    /// value that compares below a bound of `to`'s lower half is unchanged.
    pub(crate) fn changes_only_negatives(self, to: Self) -> bool {
        self.signed != Some(false)
            && to.signed == Some(false)
            && if self.exact {
                self.min_bits <= to.min_bits
            } else {
                to.min_bits >= 64 || !to.exact
            }
    }

    /// The lower bound `lo` after increments only: a signed counter of at
    /// least `int` width keeps it (an overflow is undefined), an unsigned one
    /// may wrap to zero, and a narrower signed one may turn negative.
    pub(crate) fn lower_after_increments(self, lo: i128) -> Option<i128> {
        match self.signed {
            Some(true) if self.min_bits >= 32 => Some(lo),
            Some(false) => Some(lo.min(0)),
            _ => None,
        }
    }
}

/// What is known of a value of range `value`, once stored in or converted to
/// `to` (C11 §6.3.1.3, §6.2.5p9): the range itself when every value in it is a
/// value of `to`, and otherwise only what `to` can hold.
#[must_use]
pub(crate) fn converted(
    value: &IndexRefinement,
    from: Option<IntType>,
    to: IntType,
) -> IndexRefinement {
    let (min, max) = to.guaranteed();
    let limits = from.map(IntType::limits);
    let lo = value.lo.or(limits.map(|(lo, _)| lo));
    let hi = value.hi.or(limits.map(|(_, hi)| hi));
    if from == Some(to) || lo.is_some_and(|lo| lo >= min) && hi.is_some_and(|hi| hi <= max) {
        return value.clone();
    }
    to.range()
}

/// The result of an operation computed in type `ty` whose mathematical range
/// is `value`. Unsigned arithmetic wraps; a signed overflow is undefined, so a
/// signed result is the mathematical one.
#[must_use]
pub(crate) fn computed(value: &IndexRefinement, ty: Option<IntType>) -> IndexRefinement {
    match ty {
        Some(ty) if ty.signed == Some(true) && ty.min_bits >= 32 => value.clone(),
        Some(ty) => converted(value, None, ty),
        // Every type an operation is computed in holds these.
        None => {
            let every = 0..=i128::from(i32::MAX);
            if value.lo.is_some_and(|lo| every.contains(&lo))
                && value.hi.is_some_and(|hi| every.contains(&hi))
            {
                value.clone()
            } else {
                IndexRefinement::top()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision_vectors;

    /// `QCore.ArrayRefinement.rangeSurvives` and `converted`, bound through
    /// `tests/vectors/index_invalidation.vectors.json`.
    #[test]
    fn decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/index_invalidation.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "range_survives",
            |row| {
                let event = match row.str("event") {
                    "pointerStore" => Event::PointerStore,
                    "call" => Event::Call,
                    "asm" => Event::Asm,
                    "entry" => Event::Entry,
                    other => panic!("unknown event {other}"),
                };
                let decl = WitnessDecl {
                    automatic: row.bool("automatic"),
                    volatile: row.bool("isVolatile"),
                    address_taken: row.bool("addressTaken"),
                };
                range_survives(decl, row.bool("throughPointer"), event)
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 64);
        let rows = harness.assert_table(
            "range_survives_dest_only_call",
            |row| {
                let decl = WitnessDecl {
                    automatic: row.bool("automatic"),
                    volatile: row.bool("isVolatile"),
                    address_taken: row.bool("addressTaken"),
                };
                range_survives_dest_only_call(
                    decl,
                    row.bool("throughPointer"),
                    row.bool("dstIsLocalArray"),
                    row.bool("sameObject"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 64);
        let types = ["unsigned char", "signed char", "unsigned short", "short"]
            .map(|name| IntType::of_spelling(name).expect("an integer type"));
        let rows = harness.assert_table(
            "converted",
            |row| {
                let limits = (row.int("min"), row.int("max"));
                let to = types
                    .into_iter()
                    .find(|ty| ty.guaranteed() == limits)
                    .expect("a type with these limits");
                let value = IndexRefinement::range(row.int("lo"), row.int("hi"));
                let out = converted(&value, None, to);
                (
                    out.lo.expect("a lower bound"),
                    out.hi.expect("an upper bound"),
                )
            },
            decision_vectors::VectorRow::expected_pair_int,
        );
        assert_eq!(rows.len(), 28);
        harness.finish();
    }

    /// `long` has 32 bits on Windows and 64 on Linux: neither width may be
    /// assumed (`docs/development/windows-types.md`).
    #[test]
    fn a_long_is_read_at_both_widths() {
        let long = IntType::of_spelling("unsigned long").expect("an integer type");
        let big = IndexRefinement::exact(1_i128 << 40);
        assert_eq!(converted(&big, None, long), IndexRefinement::non_negative());
        let int = IntType::INT;
        let from_long = IntType::of_spelling("long");
        assert!(!from_long.expect("an integer type").embeds(int));
        assert!(!long.embeds(IntType::of_spelling("unsigned int").expect("an integer type")));
    }

    #[test]
    fn plain_char_has_no_sign_here() {
        let char_type = IntType::of_spelling("char").expect("an integer type");
        let range = converted(&IndexRefinement::exact(200), None, char_type);
        assert_eq!((range.lo, range.hi), (Some(-128), Some(255)));
    }

    #[test]
    fn unsigned_arithmetic_wraps_and_signed_does_not() {
        let below = IndexRefinement::range(-1, 8);
        let unsigned = IntType::of_spelling("unsigned int");
        assert_eq!(computed(&below, unsigned), IndexRefinement::non_negative());
        assert_eq!(computed(&below, Some(IntType::INT)), below);
        assert_eq!(computed(&below, None), IndexRefinement::top());
    }
}
