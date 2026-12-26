// SPDX-License-Identifier: Apache-2.0

//! Array-bounds refinement contract provider for tutf8e (`c.array.refinement.v1`).

use std::collections::BTreeMap;

pub const CRATE_NAME: &str = "quirin-bounds-provider-tutf8e";
pub const LOGICAL_PATH: &str = "bounds/tutf8e/bounds.qv";
pub const BOUNDS_QV: &str = include_str!("../contracts/tutf8e/bounds.qv");

#[must_use]
pub fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([(LOGICAL_PATH.to_owned(), BOUNDS_QV.to_owned())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_bounds_module() {
        assert!(contract_sources().contains_key(LOGICAL_PATH));
    }
}
