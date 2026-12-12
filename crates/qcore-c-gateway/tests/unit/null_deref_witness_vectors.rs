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

//! Single-source decision-vector binding for `QCore.CachedMemoryInvalidation`
//! (gateway rule 15u, `tests/vectors/cached_memory_invalidation.vectors.json`).

use super::{mentions, retain_memory_entry};

#[test]
fn cached_memory_invalidation_decision_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/cached_memory_invalidation.vectors.json"
    ));
    let mut harness = vf.harness();

    harness.assert_table(
        "mentions",
        |row| mentions(row.str("text"), row.str("name")),
        |row| row.expected_bool(),
    );

    harness.assert_table(
        "retain_after_assign",
        |row| {
            let tracked_name = row.bool("is_tracked").then(|| row.str("assigned_name"));
            retain_memory_entry(tracked_name, row.str("spelling"))
        },
        |row| row.expected_bool(),
    );

    harness.finish();
}
