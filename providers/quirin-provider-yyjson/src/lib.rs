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

//! yyjson resource contracts with SIMD size/alignment cell guardrails and their
//! checker plugin, a user crate on the `quirin-provider-plugin` SDK.
//!
//! Covers Fluent Bit's vendored yyjson 0.13.0 (`lib/yyjson-0.13.0/`). Every
//! extern `yyjson_api` contract is audited against its vendored C body,
//! guardrailed for 16-/32-byte SIMD alignment and `YYJSON_PADDING_SIZE` (4-byte)
//! bounds, and pinned via `quirin-audit pin`. Loaded only through
//! `providers/user-crates-load-path.json` behind the plugin firewall (rule 53).

pub mod check;

/// The crate's contract-inheritance namespace.
pub const NAMESPACE: &str = "yyjson";

/// The owned modules another contract module may `#include`, sorted. None.
pub const PUBLISHED: &[&str] = &[];

/// Every owned module, logical path to text, sorted: what the checker binds
/// a request's module digest to.
pub const MODULES: &[(&str, &str)] = &[
    ("yyjson/alc.qv", include_str!("../contracts/yyjson/alc.qv")),
    ("yyjson/doc.qv", include_str!("../contracts/yyjson/doc.qv")),
    (
        "yyjson/inlines.qv",
        include_str!("../contracts/yyjson/inlines.qv"),
    ),
    (
        "yyjson/mut_doc.qv",
        include_str!("../contracts/yyjson/mut_doc.qv"),
    ),
];
