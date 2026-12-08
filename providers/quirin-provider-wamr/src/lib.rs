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

//! WAMR 2.4.1 C API resource contracts and their checker plugin, a user crate
//! on the `quirin-provider-plugin` SDK.
//!
//! Covers all 27 WAMR C API functions called by Fluent Bit's vendored WAMR
//! (`lib/wasm-micro-runtime-WAMR-2.4.1/`), including runtime/module/instance/
//! exec-env lifecycle, function lookup/reflection/invocation, guest linear-
//! memory allocation/translation (`resource_out_derived` /
//! `resource_return_interior`), and `bh_read_file_to_buffer`. Pinned via
//! `quirin-audit pin` and loaded only through
//! `providers/user-crates-load-path.json` behind the plugin firewall (rule 53).

pub mod check;

/// The crate's contract-inheritance namespace.
pub const NAMESPACE: &str = "wamr";

/// The owned modules another contract module may `#include`, sorted. None.
pub const PUBLISHED: &[&str] = &[];

/// Every owned module, logical path to text, sorted: what the checker binds
/// a request's module digest to.
pub const MODULES: &[(&str, &str)] = &[
    ("wamr/exec.qv", include_str!("../contracts/wamr/exec.qv")),
    (
        "wamr/memory.qv",
        include_str!("../contracts/wamr/memory.qv"),
    ),
    (
        "wamr/runtime.qv",
        include_str!("../contracts/wamr/runtime.qv"),
    ),
];
