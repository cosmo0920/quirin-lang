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

//! Card **RUST-SIDE-CONTRACT-MIGRATION** phase 2 (user decision of
//! 2026-11-29): the testing-only home of contract facts about C callees
//! that production must not carry.
//!
//! **The mechanism.** A production reader binds its facts from a provider
//! module through a function that takes module texts (for example
//! `qcore_c_gateway::list_length_bound::ReadOnlyLibrary::from_modules`);
//! production passes the provider's reviewed module alone. An end-to-end
//! test passes this crate's module **beside** it, through the consumer's
//! `*_with_library` entry point, and runs the real analysis on a fixture.
//! So a testing-only fact reaches an end-to-end run without entering a
//! production route:
//!
//! * this crate is `publish = false` and is only ever a `[dev-dependencies]`
//!   entry (`compiler/tests/workspace_layering.rs`
//!   `e2e_contracts_are_a_dev_dependency_only`);
//! * its modules use the provider grammar and layout (`contracts/<ns>/*.qv`),
//!   so a fact retired here keeps its exact text;
//! * it has no test binary of its own (`test = false`): the tests live in
//!   their consumers' existing test files.
//!
//! A fact retired from production (destination (ii) of the card's plan)
//! moves here with the fixture that exercises it. Running such facts through
//! `quirin-audit` itself (a test profile whose load path adds this crate) is
//! registered follow-up RSCM-E2E-AUDIT-ROUTE.

/// A frame-effect module (gateway rule 48 as amended) declaring the fixture
/// callee `e2e_probe_reads_only` to write no object.
pub const FRAME_EFFECTS: &str = include_str!("../contracts/e2e/frame_effects.qv");

/// The logical path of [`FRAME_EFFECTS`] under this crate's `contracts/`.
pub const FRAME_EFFECTS_MODULE: &str = "e2e/frame_effects.qv";

/// The fixture callee [`FRAME_EFFECTS`] declares.
pub const PROBE_CALLEE: &str = "e2e_probe_reads_only";
