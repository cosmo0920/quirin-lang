// SPDX-License-Identifier: Apache-2.0

//! snappy safe compress and uncompress array-bounds refinement contract provider (`c.array.refinement.v1`).

use std::collections::BTreeMap;

pub const CRATE_NAME: &str = "quirin-bounds-provider-snappy";
pub const LOGICAL_PATH: &str = "bounds/snappy/bounds.qv";
pub const BOUNDS_QV: &str = include_str!("../contracts/snappy/bounds.qv");

#[must_use]
pub fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([(LOGICAL_PATH.to_owned(), BOUNDS_QV.to_owned())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_bounds_module() {
        let sources = contract_sources();
        assert!(sources.contains_key(LOGICAL_PATH));
        assert!(sources[LOGICAL_PATH].contains("requires array_bounds_contract_v1;"));
    }
}
