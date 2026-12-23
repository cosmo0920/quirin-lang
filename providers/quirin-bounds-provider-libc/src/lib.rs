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

//! Standard C / POSIX array-bounds refinement contract provider
//! (`c.array.refinement.v1`).

use std::collections::BTreeMap;

pub const CRATE_NAME: &str = "quirin-bounds-provider-libc";
pub const LOGICAL_PATH: &str = "bounds/libc/bounds.qv";
pub const LIBC_BOUNDS_QV: &str = include_str!("../contracts/libc/bounds.qv");

#[must_use]
pub fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([(LOGICAL_PATH.to_owned(), LIBC_BOUNDS_QV.to_owned())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_libc_bounds_module() {
        assert!(contract_sources().contains_key(LOGICAL_PATH));
    }
}
