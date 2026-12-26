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

//! Fluent Bit core ingestion and buffer array-bounds refinement contract
//! provider (`c.array.refinement.v1`).

use std::collections::BTreeMap;

pub const CRATE_NAME: &str = "quirin-bounds-provider-fluent-bit";
pub const LOGICAL_PATH: &str = "bounds/fluent_bit/bounds.qv";
pub const GZIP_LOGICAL_PATH: &str = "bounds/fluent_bit/gzip_bounds.qv";
pub const PACK_UTF8_JSON_LOGICAL_PATH: &str = "bounds/fluent_bit/pack_utf8_json_bounds.qv";
pub const FLUENT_BIT_BOUNDS_QV: &str = include_str!("../contracts/fluent_bit/bounds.qv");
pub const FLUENT_BIT_GZIP_BOUNDS_QV: &str = include_str!("../contracts/fluent_bit/gzip_bounds.qv");
pub const FLUENT_BIT_PACK_UTF8_JSON_BOUNDS_QV: &str =
    include_str!("../contracts/fluent_bit/pack_utf8_json_bounds.qv");

#[must_use]
pub fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([
        (LOGICAL_PATH.to_owned(), FLUENT_BIT_BOUNDS_QV.to_owned()),
        (
            GZIP_LOGICAL_PATH.to_owned(),
            FLUENT_BIT_GZIP_BOUNDS_QV.to_owned(),
        ),
        (
            PACK_UTF8_JSON_LOGICAL_PATH.to_owned(),
            FLUENT_BIT_PACK_UTF8_JSON_BOUNDS_QV.to_owned(),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_fluent_bit_bounds_module() {
        assert!(contract_sources().contains_key(LOGICAL_PATH));
    }

    #[test]
    fn exposes_pack_utf8_json_bounds_module() {
        let sources = contract_sources();
        assert!(sources.contains_key(PACK_UTF8_JSON_LOGICAL_PATH));
        assert!(sources[PACK_UTF8_JSON_LOGICAL_PATH].contains("flb_pack_json_ext"));
        assert!(sources[PACK_UTF8_JSON_LOGICAL_PATH].contains("flb_utf8_decode"));
    }
}
