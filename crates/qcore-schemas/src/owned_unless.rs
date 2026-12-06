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

//! Card **R130-CFL-ARENA-EXT** (contract spec §C04.3.7, gateway rule 111):
//! a result owned by the caller **unless** a pointer argument is non-NULL
//! (`resource_return_owned_unless(p, n)`).
//!
//! USER DECISION 2026-12-06: "We need to cover the contracts of CFL as much
//! as we can hold the information of their custody. if there's lack of
//! capability to handle them. we can extend the capability of custody."
//!
//! CFL's arena constructors (`cfl_variant_create_from_null_in(arena)` and
//! its siblings) return a fresh heap object the caller owns when `arena` is
//! NULL, and otherwise a block carved from the arena, which keeps it until
//! the arena is destroyed. No [`crate::contract::ResourceReturnMode`] states
//! both arms: `Owned` read on the arena arm accuses a correct caller of a
//! leak, the derived modes read on the heap arm hide one. So the declaration
//! lives in a table of its own
//! ([`crate::contract::ResourceContracts::owned_unless`]), never in the
//! function table: every consumer that does not read it (cross-unit records,
//! callback candidates, indirect calls, the `.qr` bridge, the typed routes)
//! sees an uncontracted callee and fails closed.
//!
//! The arm is chosen by the argument, which makes the mode an instance of a
//! selected implementation: an allocator interface with a heap
//! implementation (`Owned`) and an arena implementation (a block the arena
//! keeps), selected by the nullness of the allocator argument. The whole
//! reading is [`OwnedUnlessContract::heap_reading`] plus the gateway's one
//! route module (`legacy_owned_unless.rs`), so it can be re-expressed as such
//! an implementation without touching any other consumer.
//!
//! The Lean model is `QCore.OwnedUnlessResult`.

use serde::{Deserialize, Serialize};

use crate::contract::{ResourceFunctionContract, ResourceReturnMode};

/// A loaded `resource_return_owned_unless(p, n)` declaration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnedUnlessContract {
    /// The position of the selecting pointer parameter (`arena`).
    pub parameter: usize,
    /// The declaration as the heap arm reads it: every parameter mode as
    /// declared (each `Borrowed`, the loader admits nothing else), the result
    /// `Owned { nullable }`.
    pub heap: ResourceFunctionContract,
}

impl OwnedUnlessContract {
    /// The heap arm: the contract a call whose selecting argument is NULL
    /// obeys. `None` when `heap` is not an owned-result contract.
    #[must_use]
    pub fn heap_reading(&self) -> Option<&ResourceFunctionContract> {
        matches!(self.heap.result, ResourceReturnMode::Owned { .. }).then_some(&self.heap)
    }

    /// Whether the result may be NULL on either arm.
    #[must_use]
    pub fn nullable(&self) -> bool {
        matches!(
            self.heap.result,
            ResourceReturnMode::Owned { nullable: true }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::ResourceParameterMode;

    #[test]
    fn the_heap_reading_is_the_owned_contract_and_nothing_else() {
        let owned = OwnedUnlessContract {
            parameter: 0,
            heap: ResourceFunctionContract::new(
                [ResourceParameterMode::Borrowed],
                ResourceReturnMode::Owned { nullable: true },
            ),
        };
        assert!(owned.heap_reading().is_some());
        assert!(owned.nullable());
        let none = OwnedUnlessContract {
            parameter: 0,
            heap: ResourceFunctionContract::new(
                [ResourceParameterMode::Borrowed],
                ResourceReturnMode::None,
            ),
        };
        assert!(none.heap_reading().is_none());
    }
}
