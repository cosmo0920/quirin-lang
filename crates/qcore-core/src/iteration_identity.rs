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

//! The resource identity an exact summarized loop's iteration acquires (card
//! `LOOP-SUMMARY-ITERATION-IDENTITY`, review row `R06`).
//!
//! An identity on the sequential route is the literal a program writes in
//! `qcore_acquire(ID, …)`, and one function acquires each identity at most
//! once. An exact loop is unrolled, so its iterations need different ones:
//!
//! ```text
//! identity(ID, 0) = ID
//! identity(ID, k) = ID + k * 2^32      for k >= 1 and ID < 2^32
//! ```
//!
//! The result is an ordinary identity. The cleanup lowering, the reference
//! interpreter, the ownership and typed-error models and the emitted C all
//! read it as the literal it equals, so a loop and the unrolled program that
//! writes those literals by hand are one program.
//!
//! Two `(ID, k)` pairs give one identity only when they are the same pair. A
//! program can still *write* a literal an iteration takes. Nothing here
//! decides that: the duplicate gates of those models refuse it, as they refuse
//! any identity acquired twice (`QCore.SourceLoopIteration`).
//!
//! # A loop whose count is a run-time value
//!
//! A function with a parameter-bounded loop is emitted once and called any
//! number of times (`crate::bounded_call`, card `LOOP-CALL-TRACE-IDENTITY`), so
//! its identities also depend on the call:
//!
//! ```text
//! identity(ID, epoch, k) = identity(ID, k) + epoch * 2^32
//! ```
//!
//! The *epoch* of an identity is its upper half. A call starts at the first
//! epoch no earlier call of the run used, so two calls take disjoint epochs,
//! whatever functions they reach and whatever literals those write.
//! [`identity_epochs`] is the bound: `count` iterations from epoch `e` need
//! `e + ID / 2^32 + count <= 2^32`. Then every identity fits `u64`, and the C
//! that computes it in `uint64_t` does not wrap. Anything else is refused.

use std::fmt;
use std::ops::Range;

use crate::ResourceId;

/// The distance between the identities of consecutive iterations. A literal at
/// or above it has no identity past the first iteration.
pub const ITERATION_IDENTITY_STRIDE: ResourceId = 1 << 32;

/// The identity that iteration `iteration` of an exact loop acquires where its
/// body writes `site`, or `None` when it has none. Never wraps.
#[must_use]
pub fn iteration_identity(site: ResourceId, iteration: u64) -> Option<ResourceId> {
    if iteration == 0 {
        return Some(site);
    }
    if site >= ITERATION_IDENTITY_STRIDE {
        return None;
    }
    iteration
        .checked_mul(ITERATION_IDENTITY_STRIDE)?
        .checked_add(site)
}

/// How many epochs a 64-bit identity has.
pub const IDENTITY_EPOCHS: u64 = 1 << 32;

/// Why acquisitions have no identities of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityRefusal {
    /// The site runs more than once and its literal is at or above
    /// [`ITERATION_IDENTITY_STRIDE`], as for an exact loop.
    NoFreshIdentity(ResourceId),
    /// The epochs the site needs are not all below [`IDENTITY_EPOCHS`].
    EpochsExhausted(ResourceId),
}

impl fmt::Display for IdentityRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFreshIdentity(site) => write!(
                f,
                "resource identity {site} has no fresh identity past the loop's first iteration; \
                 a body that runs more than once writes identities below \
                 {ITERATION_IDENTITY_STRIDE}"
            ),
            Self::EpochsExhausted(site) => write!(
                f,
                "the acquisitions of resource identity {site} need more than the \
                 {IDENTITY_EPOCHS} identity epochs of one run; an identity is refused rather \
                 than wrapped"
            ),
        }
    }
}

/// The epochs `count` iterations of `site` occupy in a call that starts at
/// `epoch`; empty when nothing runs. When it is `Ok`, [`call_identity`] is
/// `Some` for each of those iterations. Never wraps.
pub fn identity_epochs(
    site: ResourceId,
    epoch: u64,
    count: u64,
) -> Result<Range<u64>, IdentityRefusal> {
    if count == 0 {
        return Ok(epoch..epoch);
    }
    if count > 1 && site >= ITERATION_IDENTITY_STRIDE {
        return Err(IdentityRefusal::NoFreshIdentity(site));
    }
    epoch
        .checked_add(site / ITERATION_IDENTITY_STRIDE)
        .and_then(|first| Some(first..first.checked_add(count)?))
        .filter(|epochs| epochs.end <= IDENTITY_EPOCHS)
        .ok_or(IdentityRefusal::EpochsExhausted(site))
}

/// The identity iteration `iteration` of `site` acquires in a call that starts
/// at `epoch`, or `None` when it has none. Never wraps.
#[must_use]
pub fn call_identity(site: ResourceId, epoch: u64, iteration: u64) -> Option<ResourceId> {
    epoch
        .checked_mul(ITERATION_IDENTITY_STRIDE)?
        .checked_add(iteration_identity(site, iteration)?)
}

#[cfg(test)]
#[path = "../tests/unit/iteration_identity.rs"]
mod tests;
