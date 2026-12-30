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

//! Card **W44-CALL-RESULT-ONE-ARM-LINK**: a B08 field link stored on one arm
//! only (`if (p) { r->f = copy(p); } return r;`).
//!
//! Under rule 11c ([`crate::field_link_join`]), any link present on one side
//! of a join and absent on the other becomes *partial*, so both member reads
//! and owner escapes refuse it. When the child itself is absent (never
//! acquired) on every path that does not link it, however, the link holds on
//! every path where the child exists:
//!
//! * a member read, move-out, or container unlink still sees the link as
//!   partial ([`is_partial_for_read`]), because the member does not hold the
//!   child on every path;
//! * an escape of the owner discharges the child ([`escape_step`]) whenever
//!   the child is exactly live and reached through `Must` or `Conditional`
//!   links only, because on every concrete path where the child is live the
//!   escaping owner carries it;
//! * if the child is present on an unlinked side of any join (allocated before
//!   the branch, reversed or re-assigned condition, or member overwritten on
//!   one arm after the join), [`join_link`] downgrades the link to
//!   [`OneArmLink::Partial`] and the escape refuses;
//! * stepping from a non-`Must` reach into a `contained` edge downgrades to
//!   [`Reach::Partial`] (fail-closed, because containment does not track
//!   one-arm presence).
//!
//! The Lean model is `QCore.OneArmFieldLink` (`proof/QCore/OneArmFieldLink.lean`).

use crate::field_link_join::EscapeStep;
use crate::legacy_c::{ESCAPED, LIVE};

/// Refined quality of one `(owner, field, child)` link across all paths
/// reaching a program point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OneArmLink {
    /// Not linked on any path reaching here.
    Absent,
    /// Linked on every path reaching here.
    Must,
    /// Linked on some paths and absent on others, and on every unlinked path
    /// the child was never acquired (absent from `resources`).
    Conditional,
    /// Linked on some paths and absent on others, and the child may be present
    /// on an unlinked path.
    Partial,
}

impl OneArmLink {
    #[cfg(test)]
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Must => "must",
            Self::Conditional => "conditional",
            Self::Partial => "partial",
        }
    }
}

/// Whether a side's link satisfies the invariant "whenever the child is
/// present on a path of this side, the link holds"
/// (`QCore.OneArmFieldLink.carriesWhenPresent`).
pub(crate) const fn carries_when_present(link: OneArmLink, present: bool) -> bool {
    match link {
        OneArmLink::Must | OneArmLink::Conditional => true,
        OneArmLink::Absent => !present,
        OneArmLink::Partial => false,
    }
}

/// Join two sides' links together with whether each side tracks the child in
/// `resources` (`QCore.OneArmFieldLink.joinLink`).
pub(crate) const fn join_link(
    left: OneArmLink,
    left_present: bool,
    right: OneArmLink,
    right_present: bool,
) -> OneArmLink {
    match (left, right) {
        (OneArmLink::Absent, OneArmLink::Absent) => OneArmLink::Absent,
        (OneArmLink::Must, OneArmLink::Must) => OneArmLink::Must,
        _ => {
            if carries_when_present(left, left_present)
                && carries_when_present(right, right_present)
            {
                OneArmLink::Conditional
            } else {
                OneArmLink::Partial
            }
        }
    }
}

/// Whether a member read (or move-out / unlink) must treat the link as partial
/// (`QCore.OneArmFieldLink.isPartialForRead`). Both `Conditional` and
/// `Partial` stay partial for reads.
#[cfg(test)]
pub(crate) const fn is_partial_for_read(link: OneArmLink) -> bool {
    matches!(link, OneArmLink::Conditional | OneArmLink::Partial)
}

/// Quality of a reachability path from an escaping owner to a reached child
/// (`QCore.OneArmFieldLink.Reach`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Reach {
    /// Reached along `Must` field links (and `contained` edges under `Must`).
    Must,
    /// Reached along at least one `Conditional` field link and no `Partial`
    /// edge.
    Conditional,
    /// Reached along a `Partial` link, or a `contained` edge under a non-`Must`
    /// reach.
    Partial,
}

impl Reach {
    /// Combine the current path quality with the next field-link edge quality
    /// (`QCore.OneArmFieldLink.Reach.combine`).
    pub(crate) const fn combine(self, edge: Self) -> Self {
        match (self, edge) {
            (Self::Partial, _) | (_, Self::Partial) => Self::Partial,
            (Self::Conditional, _) | (_, Self::Conditional) => Self::Conditional,
            (Self::Must, Self::Must) => Self::Must,
        }
    }

    /// Step across a `contained` edge: fail-closed to `Partial` unless the
    /// container itself was reached along `Must` links only
    /// (`QCore.OneArmFieldLink.Reach.combineContained`).
    pub(crate) const fn combine_contained(self) -> Self {
        match self {
            Self::Must => Self::Must,
            Self::Conditional | Self::Partial => Self::Partial,
        }
    }

    /// Join two alternative reachability paths to the same child
    /// (conservatively takes the weaker / higher-risk quality).
    pub(crate) const fn join(self, other: Self) -> Self {
        self.combine(other)
    }

    #[cfg(test)]
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Must => "must",
            Self::Conditional => "conditional",
            Self::Partial => "partial",
        }
    }
}

/// Escape decision for one child reached from an escaping owner
/// (`QCore.OneArmFieldLink.escapeStep`).
pub(crate) const fn escape_step(reach: Reach, status: Option<u8>) -> EscapeStep {
    match status {
        None => EscapeStep::Keep,
        Some(ESCAPED) => EscapeStep::Keep,
        Some(LIVE) if !matches!(reach, Reach::Partial) => EscapeStep::Escape,
        Some(bits) if bits & LIVE != 0 => EscapeStep::Refuse,
        Some(_) => EscapeStep::Withdraw,
    }
}

/// `(left, left_present, right, right_present, joined)`, shared with
/// `QCore.OneArmFieldLink.joinVectors`.
#[cfg(test)]
pub(crate) const JOIN_VECTORS: &[(&str, bool, &str, bool, &str)] = &[
    ("absent", false, "absent", false, "absent"),
    ("absent", true, "absent", false, "absent"),
    ("must", true, "must", true, "must"),
    ("must", true, "absent", false, "conditional"),
    ("absent", false, "must", true, "conditional"),
    ("must", true, "absent", true, "partial"),
    ("absent", true, "must", true, "partial"),
    ("conditional", true, "absent", false, "conditional"),
    ("conditional", true, "must", true, "conditional"),
    ("conditional", true, "conditional", true, "conditional"),
    ("conditional", true, "absent", true, "partial"),
    ("absent", true, "conditional", true, "partial"),
    ("partial", true, "absent", false, "partial"),
    ("partial", true, "must", true, "partial"),
    ("partial", true, "conditional", true, "partial"),
];

/// `(reach, tracked, live, released, escaped, contained)` and the step, shared
/// with `QCore.OneArmFieldLink.escapeVectors`.
#[cfg(test)]
pub(crate) type EscapeVector = ((&'static str, bool, bool, bool, bool, bool), &'static str);

#[cfg(test)]
pub(crate) const ESCAPE_VECTORS: &[EscapeVector] = &[
    (("must", false, false, false, false, false), "keep"),
    (("conditional", false, false, false, false, false), "keep"),
    (("partial", false, false, false, false, false), "keep"),
    (("must", true, true, false, false, false), "escape"),
    (("conditional", true, true, false, false, false), "escape"),
    (("partial", true, true, false, false, false), "refuse"),
    (("conditional", true, true, true, false, false), "refuse"),
    (("conditional", true, true, false, true, false), "refuse"),
    (("conditional", true, true, false, false, true), "refuse"),
    (("conditional", true, false, false, true, false), "keep"),
    (("conditional", true, false, true, false, false), "withdraw"),
    (("conditional", true, false, false, false, true), "withdraw"),
];

#[cfg(test)]
#[path = "../tests/unit/one_arm_field_link.rs"]
mod tests;
