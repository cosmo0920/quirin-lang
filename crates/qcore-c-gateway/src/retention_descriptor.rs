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

//! Card **FQ-34** (`OPENSSL-DESCRIPTOR-RETENTION`, gateway rule 12t, amended
//! in place; contract specification §C04.14): a retained **descriptor**.
//!
//! `resource_retained_by(fd, H)` with `resource_borrowed(fd)` and
//! `resource_kind(fd, descriptor)` on an `i32` states that the holder `H`
//! keeps using the caller's descriptor after the call (`SSL_set_fd`: the SSL
//! reads and writes `fd` through a socket BIO made with `BIO_NOCLOSE`). The
//! caller keeps custody of the descriptor; it must outlive the holder.
//!
//! The actual is read as a descriptor name only ([`descriptor_name`]): a
//! plain identifier, which route G then classes as the caller's descriptor
//! (an unrebound formal this body holds no custody of), one live descriptor
//! identity the body tracks, or anything else. Every other spelling is
//! undecided, and in particular **an integer constant is never read as a null
//! pointer constant or as static storage**: `0` is standard input, an open
//! descriptor, not "no object", so the pointer reading of rule 12t's
//! null-constant and literal arms does not apply ([`DescriptorActual::retained`]).
//! The decision itself is rule 12t's table, unchanged ([`crate::retained_by::decide`]).

use crate::retained_by::{Decision, Holder, PathRoot, Retained, decide};

/// What a retained descriptor's actual denotes, as route G reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptorActual {
    /// A plain name of an unrebound formal declared once, which this body
    /// holds no custody of: the caller's descriptor, open across the call.
    CallerFormal,
    /// A plain name bound to one live descriptor identity the body tracks.
    Tracked,
    /// A plain name the body does not track as one live identity (an
    /// untracked local, a sentinel not yet tested, a closed descriptor).
    Untracked,
    /// An integer constant (`0`, `-1`, a character constant).
    Constant,
    /// Any other expression: arithmetic, a member, a cast, a call.
    Other,
}

impl DescriptorActual {
    /// The retained class rule 12t's table reads: only the caller's
    /// descriptor and a tracked one are decided; a constant and everything
    /// else are `Other`, never `Static` or `Nothing`.
    #[must_use]
    pub fn retained(self) -> Retained {
        match self {
            Self::CallerFormal => Retained::CallerObject("fd".to_owned()),
            Self::Tracked => Retained::Tracked(1),
            Self::Untracked | Self::Constant | Self::Other => Retained::Other,
        }
    }
}

/// The one identifier a retained descriptor's actual (parentheses already
/// stripped) is spelled as, if it is one: never the lexer's literal
/// placeholder or a predefined identifier, which name no descriptor.
#[must_use]
pub fn descriptor_name<'a>(actual: &[&'a str]) -> Option<&'a str> {
    match actual {
        [name]
            if *name != "__qcore_literal__"
                && !crate::retained_by::PREDEFINED_IDENTIFIERS.contains(name)
                && name
                    .chars()
                    .next()
                    .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
                && name.chars().all(|c| c == '_' || c.is_ascii_alphanumeric()) =>
        {
            Some(name)
        }
        _ => None,
    }
}

/// Whether an actual is an integer constant spelling (for the decision
/// vectors' class reading; route G refuses every non-name alike).
#[must_use]
pub fn integer_constant(actual: &[&str]) -> bool {
    let digits = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric());
    match actual {
        [value] => value.starts_with(|c: char| c.is_ascii_digit()) && digits(value),
        ["-", value] => value.starts_with(|c: char| c.is_ascii_digit()) && digits(value),
        _ => false,
    }
}

/// The class of an actual, given what route G knows of a name: whether it
/// is an unrebound formal this body holds no custody of, and whether it
/// denotes one live tracked identity.
#[must_use]
pub fn classify(actual: &[&str], caller_formal: bool, tracked: bool) -> DescriptorActual {
    match descriptor_name(actual) {
        Some(_) if caller_formal => DescriptorActual::CallerFormal,
        Some(_) if tracked => DescriptorActual::Tracked,
        Some(_) => DescriptorActual::Untracked,
        None if integer_constant(actual) => DescriptorActual::Constant,
        None => DescriptorActual::Other,
    }
}

/// A holder class of the decision vectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolderClass {
    Frame,
    Tracked,
    Global,
    Foreign,
    Path,
}

impl HolderClass {
    /// One holder of the class.
    #[must_use]
    pub fn sample(self) -> Holder {
        match self {
            Self::Frame => Holder::Frame("state".to_owned()),
            Self::Tracked => Holder::Tracked(2),
            Self::Global => Holder::Global,
            Self::Foreign => Holder::Foreign,
            Self::Path => Holder::Path(PathRoot::Formal("loop".to_owned()), vec!["evl".to_owned()]),
        }
    }
}

/// The outcome label of the decision vectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Outlives,
    Record,
    Undecided,
}

/// Rule 12t's table over a descriptor actual's class.
#[must_use]
pub fn decide_class(actual: DescriptorActual, holder: HolderClass) -> Outcome {
    match decide(&actual.retained(), &holder.sample()) {
        Decision::Outlives => Outcome::Outlives,
        Decision::Record(..) => Outcome::Record,
        Decision::Undecided => Outcome::Undecided,
    }
}

#[cfg(test)]
#[path = "../tests/unit/retention_descriptor.rs"]
mod tests;
