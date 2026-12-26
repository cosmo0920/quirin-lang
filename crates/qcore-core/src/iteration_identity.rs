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

#[cfg(test)]
#[path = "../tests/unit/iteration_identity.rs"]
mod tests;
