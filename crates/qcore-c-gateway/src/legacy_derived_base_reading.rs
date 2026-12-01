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

//! Card **DERIVED-BASE-CAST-READING** (gateway rule 12y amended): the base
//! shapes a declared derived result's actual may take beyond
//! [`derived_base`]'s place, `place ± offset`, literal and `&NAME`.
//!
//! * **A value-preserving pointer cast** `( T * ) place`, for the `Borrowed`
//!   extent only, as before the card (rule 12y's `cast_place`): the
//!   conversion keeps the address (C11 6.3.2.3p7). An exact or interior
//!   result over a cast is **not** read lexically: this reader sees no type,
//!   so it cannot tell a pointer operand from an integer one; the typed
//!   statement fallback (rule 12h, `uncast_value_statement`) already reads an
//!   identity-preserving cast of a place there from Clang's conversion class.
//! * **A member address** `& P -> m` (then only `.` member steps), for the
//!   `Borrowed` extent only. It designates a sub-object of the object `P`
//!   points to (C11 6.5.2.3p4), so a result borrowed from it lies inside that
//!   object: it is read as `P` plus an offset, exactly as `P + n` (rule 12y:
//!   an offset keeps a borrow a borrow). The borrow's parent is then `P`'s
//!   root name, so a write to `P` or to the member (a store whose root is
//!   `P`'s), a release of `P`, a rebinding of `P` and every other mutation
//!   rule 12y lists end it. An exact or interior result is **not** read over
//!   a member address: `&p->first` may equal `p` (C11 6.7.2.1p15), and an
//!   interior binding would accuse a release the C program may validly make.
//!
//! Every other shape stays [`DerivedBase::Unmodeled`] and keeps the refusal:
//! an unresolved pointer (a call, a variable subscript, a cast group that is
//! not a pointer type), a subscript or arrow after the last member step, a
//! cast of anything but a place, arithmetic after a cast.

use qcore_schemas::contract::DerivedExtent;

use super::DerivedBase;
use super::token_shapes::{canonical_place, cast_place, is_identifier, strip_parentheses};

/// The pointer place `P` of a member address `& P -> m (. f)*`, or `None`.
pub(super) fn member_address_pointer(argument: &[&str]) -> Option<String> {
    let argument = strip_parentheses(argument);
    let ["&", rest @ ..] = argument else {
        return None;
    };
    let rest = strip_parentheses(rest);
    // The whole member path must itself be a place this importer spells.
    canonical_place(rest)?;
    let arrow = rest.windows(2).rposition(|pair| pair == ["-", ">"])?;
    let tail = &rest[arrow + 2..];
    let [member, steps @ ..] = tail else {
        return None;
    };
    if !is_identifier(member) || steps.len() % 2 != 0 {
        return None;
    }
    if !steps
        .chunks(2)
        .all(|step| step[0] == "." && is_identifier(step[1]))
    {
        return None;
    }
    canonical_place(&rest[..arrow])
}

/// Hook (legacy_classify.rs, derived-result base): what an actual
/// [`derived_base`] left `Unmodeled` denotes for a result of `extent`.
pub(super) fn widened_derived_base(argument: &[&str], extent: DerivedExtent) -> DerivedBase {
    if extent != DerivedExtent::Borrowed {
        return DerivedBase::Unmodeled;
    }
    if let Some(place) = cast_place(argument) {
        return DerivedBase::Place {
            place,
            offset: false,
        };
    }
    if let Some(place) = member_address_pointer(argument) {
        return DerivedBase::Place {
            place,
            offset: true,
        };
    }
    DerivedBase::Unmodeled
}

/// The shape vectors shared with `QCore.DerivedBaseReading`
/// (`base_reading_vectors_hold`): the actual's tokens, the extent (`b`
/// borrowed, `e` exact, `i` interior) and the reading (`None` for
/// `Unmodeled`, else the place and whether it is an offset of it).
#[cfg(test)]
type BaseReadingVector = (&'static str, char, Option<(&'static str, bool)>);

#[cfg(test)]
const BASE_READING_VECTORS: [BaseReadingVector; 15] = [
    ("& ins - > properties", 'b', Some(("ins", true))),
    ("& ( ins - > properties )", 'b', Some(("ins", true))),
    (
        "& ctx - > ins - > properties",
        'b',
        Some(("ctx->ins", true)),
    ),
    ("& ins - > p . head", 'b', Some(("ins", true))),
    ("& ins - > properties", 'e', None),
    ("& ins - > properties", 'i', None),
    ("& ins - > a [ 0 ]", 'b', None),
    ("& s . m", 'b', None),
    ("& f ( ) - > m", 'b', None),
    ("( const char * ) s", 'b', Some(("s", false))),
    ("( const char * ) s", 'e', None),
    ("( const char * ) s", 'i', None),
    ("( struct t * ) p - > q", 'b', Some(("p->q", false))),
    ("( char * ) s + 1", 'b', None),
    ("( long ) s", 'b', None),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn extent(code: char) -> DerivedExtent {
        match code {
            'b' => DerivedExtent::Borrowed,
            'e' => DerivedExtent::Exact,
            _ => DerivedExtent::Interior,
        }
    }

    #[test]
    fn base_reading_vectors_hold() {
        for (text, code, expected) in BASE_READING_VECTORS {
            let words = text.split_whitespace().collect::<Vec<_>>();
            let read = widened_derived_base(&words, extent(code));
            let expected = expected.map_or(DerivedBase::Unmodeled, |(place, offset)| {
                DerivedBase::Place {
                    place: place.to_owned(),
                    offset,
                }
            });
            assert_eq!(read, expected, "{text} ({code})");
        }
    }

    #[test]
    fn every_vector_is_one_the_old_reader_left_unmodeled() {
        for (text, ..) in BASE_READING_VECTORS {
            let words = text.split_whitespace().collect::<Vec<_>>();
            assert_eq!(
                super::super::derived_base(&words),
                DerivedBase::Unmodeled,
                "{text}"
            );
        }
    }
}
