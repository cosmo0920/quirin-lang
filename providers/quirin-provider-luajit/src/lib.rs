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

//! LuaJIT C API resource contracts and their checker plugin, a user crate on
//! the `quirin-provider-plugin` SDK.
//!
//! Covers all 66 LuaJIT C API functions called by Fluent Bit's vendored LuaJIT
//! (`lib/luajit-c6ffc141/`), with explicit `#no_longjmp` / `#may_longjmp` /
//! `#no_return` classification in `quirin-luajit-check` and pinned via
//! `quirin-audit pin`. Loaded only through `providers/user-crates-load-path.json`
//! behind the plugin firewall (rule 53).

pub mod check;

/// The crate's contract-inheritance namespace.
pub const NAMESPACE: &str = "luajit";

/// The owned modules another contract module may `#include`, sorted. None.
pub const PUBLISHED: &[&str] = &[];

/// Every owned module, logical path to text, sorted: what the checker binds
/// a request's module digest to.
pub const MODULES: &[(&str, &str)] = &[
    (
        "luajit/call_debug.qv",
        include_str!("../contracts/luajit/call_debug.qv"),
    ),
    (
        "luajit/error.qv",
        include_str!("../contracts/luajit/error.qv"),
    ),
    (
        "luajit/inspect.qv",
        include_str!("../contracts/luajit/inspect.qv"),
    ),
    (
        "luajit/push_raw.qv",
        include_str!("../contracts/luajit/push_raw.qv"),
    ),
    (
        "luajit/stack.qv",
        include_str!("../contracts/luajit/stack.qv"),
    ),
    (
        "luajit/state.qv",
        include_str!("../contracts/luajit/state.qv"),
    ),
    (
        "luajit/table_alloc.qv",
        include_str!("../contracts/luajit/table_alloc.qv"),
    ),
];
