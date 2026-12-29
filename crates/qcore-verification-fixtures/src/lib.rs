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

//! Shared test-fixture modules for `qcore-verification`, `compiler` route
//! parity tests, and `providers/conformance`.
//!
//! This crate is `publish = false` and admitted only as a `[dev-dependencies]`
//! entry of core and provider test targets; no production crate may depend on
//! it (`compiler/tests/workspace_layering.rs`).

pub mod boolean_source;
pub mod call_use_source;
pub mod cleanup_replay_source;
pub mod composition_source;
pub mod counter_source;
pub mod file_close_composition;
pub mod filesystem_chunk_close_composition;
pub mod memory_close_composition;
pub mod reactor_program;
pub mod teardown_source;
pub mod unsupported_close_composition;
