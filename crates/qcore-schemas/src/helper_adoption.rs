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

//! Card **CUSTODY-BREAKAGE-HELPER-ADOPTION**: a derived adoption summary for a
//! same-unit helper that stores an unrebound formal `q` into a pointer member
//! `m` of the fresh result `R` it returns (`obj->m = q; return obj;`).
//!
//! The summary lives in a side table of its own
//! ([`crate::contract::ResourceContracts::helper_adoption`]), never in
//! [`crate::contract::ResourceContracts::functions`]: every consumer that does
//! not read helper adoption sees an uncontracted callee and fails closed,
//! preserving rule 74a / 74aa's refusal.
//!
//! The Lean model is `QCore.HelperAdoption`.

use serde::{Deserialize, Serialize};

use crate::contract::{ResourceFunctionContract, ResourceReturnMode};

/// One adopted formal-to-result-member store (`result->field = param`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HelperAdoptionMember {
    /// Zero-based parameter index of the unrebound formal `q`.
    pub parameter: usize,
    /// Pointer member name `m` on the returned fresh result `R`.
    pub field: String,
}

/// A validated derived adoption summary for a same-unit helper.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelperAdoptionContract {
    /// The underlying validated custody contract (with each adopted formal
    /// `Borrowed` and `result: ResourceReturnMode::Owned { nullable }`).
    /// Never installed in `ResourceContracts::functions`.
    pub contract: ResourceFunctionContract,
    /// The member adoptions that hold on every non-null return of the fresh
    /// result `R`.
    pub adoptions: Vec<HelperAdoptionMember>,
}

impl HelperAdoptionContract {
    /// The underlying owned-result contract, if valid (`Owned` result and at
    /// least one adoption).
    #[must_use]
    pub fn owned_reading(&self) -> Option<&ResourceFunctionContract> {
        (!self.adoptions.is_empty()
            && matches!(self.contract.result, ResourceReturnMode::Owned { .. }))
        .then_some(&self.contract)
    }
}
