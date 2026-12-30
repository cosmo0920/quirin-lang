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

//! The null property's conditional reading of protocol messages (card
//! **OTEL-PROTO-NULL-CONDITIONAL-READING**, gateway rule 93, contract
//! specification C09.3): the pure decisions, beside
//! [`crate::null_deref`]'s.
//!
//! The null walk refines only NULL tests. protobuf-c's unpack postcondition
//! makes further pointers non-NULL, but only under conditions on integers
//! and only for messages protobuf-c unpacked:
//!
//! * a **well-formed mark** ([`Mark`]) on a value: [`Mark::Message`], the
//!   pointer is NULL or designates an unpacked message; [`Mark::Array`], the
//!   pointer is the element array of a repeated message field of an unpacked
//!   message whose element count is the place `count`;
//! * **conditional path facts** ([`Fact`]) holding on every reaching path:
//!   `index < count` with a nonnegative index, `0 < count`, a oneof
//!   discriminant equal to a field number, a tested non-NULL sub-message;
//! * the **readings** that combine them: a marked message's singular
//!   sub-message keeps the mark and is non-NULL when tested present
//!   ([`member_reading`]), its repeated field is an array marked with its
//!   count and non-NULL under a positive count, its oneof message member is
//!   marked and non-NULL exactly under its case; an element below a marked
//!   array's count is non-NULL and marked ([`element_reading`]);
//! * a fact's **invalidation** ([`Facts::write_variable`],
//!   [`Facts::write_memory`], [`Facts::forget_protocol`]) and the
//!   **must-join** of two reaching paths ([`Facts::join`]);
//! * the **discharge** of a `quant wellformed` precondition at a call
//!   ([`discharged`]).
//!
//! A value without a mark gains nothing: every reading of an unmarked value
//! is [`Reading::NONE`]. Anything the facts cannot decide stays possibly
//! null. The Lean model is `QCore.NullConditional`, bound to this module by
//! shared vectors (`crates/qcore-core/tests/null_conditional.rs`).

use std::collections::BTreeMap;

/// A place a fact names, as the walk keys it: a tracked integer variable
/// (`s:ID`), a tracked pointer variable (`t:ID`), or a memory path rooted at
/// one (`t:ID^.FIELD`, with element steps `[s:ID]`).
pub type Key = String;

/// A value's well-formed mark.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mark {
    /// NULL, or a message protobuf-c unpacked.
    Message,
    /// The element array of a repeated message field of an unpacked message,
    /// whose element count is the place `count`.
    Array { count: Key },
    /// A `ProtobufCBinaryData` (`bytes`) member of an unpacked message, whose
    /// byte length is the place `len` (`data` is non-NULL iff `0 < len`).
    Bytes { len: Key },
}

/// The join of two reaching paths' marks: kept only when equal.
#[must_use]
pub fn join_marks(a: Option<&Mark>, b: Option<&Mark>) -> Option<Mark> {
    match (a, b) {
        (Some(x), Some(y)) if x == y => Some(x.clone()),
        _ => None,
    }
}

/// A conditional fact on every reaching path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fact {
    /// `0 <= index < count`.
    Below { index: Key, count: Key },
    /// `0 < count`.
    Positive { count: Key },
    /// The oneof discriminant `case` equals `number`.
    Case { case: Key, number: i128 },
    /// The sub-message pointer at `member` is not NULL.
    Present { member: Key },
}

impl Fact {
    /// Every place the fact names.
    #[must_use]
    pub fn places(&self) -> Vec<&Key> {
        match self {
            Self::Below { index, count } => vec![index, count],
            Self::Positive { count } => vec![count],
            Self::Case { case, .. } => vec![case],
            Self::Present { member } => vec![member],
        }
    }

    /// Whether the fact names the variable `root` (`s:ID` or `t:ID`), as a
    /// whole place or as the root or an element index of a path.
    #[must_use]
    pub fn names_variable(&self, root: &str) -> bool {
        self.places()
            .iter()
            .any(|key| key_names_variable(key, root))
    }
}

/// Whether `key` names the variable `root` anywhere: the key itself, a path
/// rooted at it, or an element step indexed by it.
#[must_use]
pub fn key_names_variable(key: &str, root: &str) -> bool {
    if key == root {
        return true;
    }
    let bytes = key.as_bytes();
    let mut start = 0;
    while let Some(found) = key[start..].find(root) {
        let at = start + found;
        let end = at + root.len();
        let before_ok = at == 0 || matches!(bytes[at - 1], b'[');
        let after_ok = end == key.len() || matches!(bytes[end], b'^' | b'.' | b'[' | b']');
        if before_ok && after_ok {
            return true;
        }
        start = at + 1;
    }
    false
}

/// The facts of one set of reaching paths, each with whether it is
/// **persistent**: its places lie inside a marked message, so it survives a
/// call and a store that names no protocol message record (the premise that
/// no write reaches an unpacked message before its release).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    held: BTreeMap<Fact, bool>,
}

impl Facts {
    /// No fact.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add `fact` (persistent when `persistent`).
    pub fn add(&mut self, fact: Fact, persistent: bool) {
        let entry = self.held.entry(fact).or_insert(persistent);
        *entry = *entry || persistent;
    }

    /// Whether `fact` holds.
    #[must_use]
    pub fn holds(&self, fact: &Fact) -> bool {
        self.held.contains_key(fact)
    }

    /// Every fact, with its persistence.
    pub fn iter(&self) -> impl Iterator<Item = (&Fact, bool)> {
        self.held.iter().map(|(f, p)| (f, *p))
    }

    /// Whether no fact holds.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// The must-join of two reaching paths: a fact holds after the join only
    /// when it holds on both, persistent only when it is on both.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self {
            held: self
                .held
                .iter()
                .filter_map(|(fact, p)| other.held.get(fact).map(|q| (fact.clone(), *p && *q)))
                .collect(),
        }
    }

    /// A write to the variable `root`: every fact naming it is forgotten.
    pub fn write_variable(&mut self, root: &str) {
        self.held.retain(|fact, _| !fact.names_variable(root));
    }

    /// A call or a store to memory naming no protocol message record: every
    /// fact with a memory place that is not persistent is forgotten (a fact
    /// on variables only survives).
    pub fn write_memory(&mut self) {
        self.held
            .retain(|fact, persistent| *persistent || fact.places().iter().all(|k| is_variable(k)));
    }

    /// A store into a protocol message record: every fact with a memory
    /// place is forgotten, persistent or not.
    pub fn forget_protocol(&mut self) {
        self.held
            .retain(|fact, _| fact.places().iter().all(|k| is_variable(k)));
    }

    /// Every fact forgotten (a label a later `goto` reaches, an asm).
    pub fn clear(&mut self) {
        self.held.clear();
    }
}

/// Whether `key` is a whole variable (no memory step).
#[must_use]
pub fn is_variable(key: &str) -> bool {
    !key.contains(['^', '.', '['])
}

/// How a marked message's member is laid out (protobuf-c 1.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    /// A singular message-typed member (NULL exactly when absent).
    Singular,
    /// A repeated message-typed member whose count member is the place
    /// `count`.
    Repeated { count: Key },
    /// A message-typed member of a oneof whose discriminant is the place
    /// `case`, selected when it equals `number`.
    Member { case: Key, number: i128 },
    /// A singular `string` member (`char *`, never NULL on an unpacked
    /// message; `otp_string_nonnull`).
    String,
    /// A `string` member of a oneof whose discriminant is `case`, selected
    /// when it equals `number` (`otp_string_nonnull`).
    StringMember { case: Key, number: i128 },
    /// A singular `bytes` member (`ProtobufCBinaryData`), whose byte length
    /// is the place `len` (`otp_bytes_data_iff_length`).
    Bytes { len: Key },
    /// A `bytes` member of a oneof whose discriminant is `case`, selected
    /// when it equals `number`, with byte length `len`
    /// (`otp_bytes_data_iff_length`).
    BytesMember { case: Key, number: i128, len: Key },
    /// Anything else (a scalar, a repeated string/bytes, an unread layout).
    Other,
}

/// Why a reading is non-NULL (the proof's kind).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Why {
    /// A singular sub-message tested present.
    Present,
    /// A repeated array under a positive count (or an index below it).
    Array,
    /// A oneof message member under its tested case.
    Selected,
    /// An element below the array's count.
    Element,
    /// A singular or selected-oneof `string` member (`otp_string_nonnull`).
    String,
    /// A `bytes` member's `data` under a positive `len`
    /// (`otp_bytes_data_iff_length`).
    BytesData,
}

impl Why {
    /// The proof's spelling (`wellformed:KIND`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Array => "array",
            Self::Selected => "selected",
            Self::Element => "element",
            Self::String => "string",
            Self::BytesData => "bytes-data",
        }
    }
}

/// What a reading gives: a non-NULL proof kind, and a mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub non_null: Option<Why>,
    pub mark: Option<Mark>,
}

impl Reading {
    /// Nothing.
    pub const NONE: Self = Self {
        non_null: None,
        mark: None,
    };
}

/// Whether the facts make `count` positive (a positive-count fact, or an
/// index below it).
#[must_use]
pub fn positive(count: &str, facts: &Facts) -> bool {
    facts.iter().any(|(fact, _)| match fact {
        Fact::Positive { count: c } => c == count,
        Fact::Below { count: c, .. } => c == count,
        _ => false,
    })
}

/// The member `member` (keyed `member_key`) of a value marked `base`.
#[must_use]
pub fn member_reading(
    base: Option<&Mark>,
    field: &Field,
    member_key: &str,
    facts: &Facts,
) -> Reading {
    if base != Some(&Mark::Message) {
        return Reading::NONE;
    }
    match field {
        Field::Singular => Reading {
            non_null: facts
                .holds(&Fact::Present {
                    member: member_key.to_owned(),
                })
                .then_some(Why::Present),
            mark: Some(Mark::Message),
        },
        Field::Repeated { count } => Reading {
            non_null: positive(count, facts).then_some(Why::Array),
            mark: Some(Mark::Array {
                count: count.clone(),
            }),
        },
        Field::Member { case, number } => {
            if facts.holds(&Fact::Case {
                case: case.clone(),
                number: *number,
            }) {
                Reading {
                    non_null: Some(Why::Selected),
                    mark: Some(Mark::Message),
                }
            } else {
                Reading::NONE
            }
        }
        Field::String => Reading {
            non_null: Some(Why::String),
            mark: None,
        },
        Field::StringMember { case, number } => {
            if facts.holds(&Fact::Case {
                case: case.clone(),
                number: *number,
            }) {
                Reading {
                    non_null: Some(Why::String),
                    mark: None,
                }
            } else {
                Reading::NONE
            }
        }
        Field::Bytes { len } => Reading {
            non_null: None,
            mark: Some(Mark::Bytes { len: len.clone() }),
        },
        Field::BytesMember { case, number, len } => {
            if facts.holds(&Fact::Case {
                case: case.clone(),
                number: *number,
            }) {
                Reading {
                    non_null: None,
                    mark: Some(Mark::Bytes { len: len.clone() }),
                }
            } else {
                Reading::NONE
            }
        }
        Field::Other => Reading::NONE,
    }
}

/// The `data` pointer of a `bytes` member marked `bytes`
/// (`otp_bytes_data_iff_length`: non-NULL when its `len` place is positive).
#[must_use]
pub fn bytes_data_reading(bytes: Option<&Mark>, facts: &Facts) -> Reading {
    let Some(Mark::Bytes { len }) = bytes else {
        return Reading::NONE;
    };
    if positive(len, facts) {
        Reading {
            non_null: Some(Why::BytesData),
            mark: None,
        }
    } else {
        Reading::NONE
    }
}

/// The element at the index variable `index` of a value marked `array`.
#[must_use]
pub fn element_reading(array: Option<&Mark>, index: &str, facts: &Facts) -> Reading {
    let Some(Mark::Array { count }) = array else {
        return Reading::NONE;
    };
    if facts.holds(&Fact::Below {
        index: index.to_owned(),
        count: count.clone(),
    }) {
        Reading {
            non_null: Some(Why::Element),
            mark: Some(Mark::Message),
        }
    } else {
        Reading::NONE
    }
}

/// Whether a value marked `array` is itself non-NULL (its count positive).
#[must_use]
pub fn array_base(array: Option<&Mark>, facts: &Facts) -> bool {
    matches!(array, Some(Mark::Array { count }) if positive(count, facts))
}

/// A `quant wellformed` precondition's form.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Form {
    /// `quant wellformed #B;`: `B` is NULL or an unpacked message.
    Message,
    /// `quant wellformed #B[#N];`: `B` is a marked element array whose count
    /// is the actual at position `count`.
    Array { count: usize },
}

/// Whether an actual discharges a precondition of form `form`: for
/// [`Form::Message`] the actual is marked a message or is NULL on every
/// path; for [`Form::Array`] the actual is a marked array whose count is the
/// place the count actual reads (`count_actual`).
#[must_use]
pub fn discharged(
    form: &Form,
    actual: Option<&Mark>,
    actual_null: bool,
    count_actual: Option<&str>,
) -> bool {
    match form {
        Form::Message => actual == Some(&Mark::Message) || actual_null,
        Form::Array { .. } => {
            matches!((actual, count_actual), (Some(Mark::Array { count }), Some(c)) if count == c)
        }
    }
}

/// Card OTEL-PROTO-NULL-CONDITIONAL-READING: whether a comparison of a
/// signed index converted to the unsigned type of the count may stand for
/// `0 <= index` (the count of an allocated array of pointers is below half
/// the unsigned range, so a negative index converts above it).
#[must_use]
pub fn converted_index_nonnegative(index_signed: bool, converted_to_unsigned: bool) -> bool {
    !index_signed || converted_to_unsigned
}
