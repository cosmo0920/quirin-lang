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

//! Card **FB-MBL-PINNED-BODIES** (gateway rule 11l(7)): route T's path budget
//! as a per-import value.
//!
//! Route T enumerates every path of a function explicitly and stops with
//! `callback path limit exceeded` (or `short-circuit path limit exceeded`)
//! once a frontier holds more paths than its budget. It never truncates, and
//! it never merges two paths, so an import that succeeds holds *every* path.
//! The budget only decides whether the import succeeds. This module lets one
//! import run under a larger budget than the default 64 ([`super::MAX_PATHS`]),
//! up to [`MAX_CONSUMER_PATHS`]:
//!
//! * **Exact.** A frontier never shrinks, because each statement continues
//!   every path at least once. So a budgeted import succeeds iff the full path
//!   list fits, and when it succeeds it returns that list, the one any larger
//!   budget returns (`QCore.TypedSourcePathBudget.run_exact`,
//!   `run_complete`, `run_mono`).
//!   The importer checks after every continuation it adds and inside nested
//!   blocks, which only refuses earlier than the model's per-statement check.
//!   `flb_input_chunk_set_limits` succeeds at 525 and refuses at 524
//!   (`ledger_log_order.rs`).
//! * **Fail-closed.** Past the budget, the import is `Unknown` with the same
//!   refusal as before (`run_exceeded`). Nothing is approximated.
//! * **Opt-in.** Only [`import_source_functions_ordering_getters_budgeted`]
//!   sets a budget, and only for the import it runs, on its own thread. Every
//!   other entry point, and every import on any other thread, reads 64, so
//!   its enumeration is unchanged byte for byte.
//!
//! The operation (512), depth (64) and node (2,048) budgets are unchanged.

use std::cell::Cell;

use super::{ControlAdmission, NodeAdmission, SourceImportProfile, SourceResult};
use crate::legacy_c::C11TranslationUnit;

/// The largest path budget a consumer may ask for.
pub const MAX_CONSUMER_PATHS: usize = 1024;

thread_local! {
    static PATHS: Cell<usize> = const { Cell::new(super::MAX_PATHS) };
}

/// Card UNIT-CFG-BUILD-REUSE: whether the default budget is in force.
pub(crate) fn idle() -> bool {
    PATHS.with(Cell::get) == super::MAX_PATHS
}

/// The path budget of the import running on this thread.
pub(super) fn max_paths() -> usize {
    PATHS.with(Cell::get)
}

/// A validated path budget: at least route T's default, at most
/// [`MAX_CONSUMER_PATHS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathBudget(usize);

impl PathBudget {
    pub fn new(paths: usize) -> Result<Self, String> {
        if (super::MAX_PATHS..=MAX_CONSUMER_PATHS).contains(&paths) {
            Ok(Self(paths))
        } else {
            Err(format!(
                "path budget {paths} outside {}..={MAX_CONSUMER_PATHS}",
                super::MAX_PATHS
            ))
        }
    }

    pub fn paths(self) -> usize {
        self.0
    }
}

/// Restores the thread's previous budget on drop, a panic included.
struct Scope(usize);

impl Drop for Scope {
    fn drop(&mut self) {
        PATHS.with(|paths| paths.set(self.0));
    }
}

pub(super) fn with_budget<T>(budget: PathBudget, run: impl FnOnce() -> T) -> T {
    let _scope = Scope(PATHS.with(|paths| paths.replace(budget.0)));
    run()
}

/// Rule 92's ordered import ([`super::ordering`]) under `budget`.
#[allow(clippy::too_many_arguments)]
pub fn import_source_functions_ordering_getters_budgeted(
    unit: &C11TranslationUnit<'_>,
    source_revision: &str,
    functions: &[&str],
    profile: &SourceImportProfile<'_>,
    admission: &NodeAdmission,
    control: &ControlAdmission,
    bodies: &[&C11TranslationUnit<'_>],
    budget: PathBudget,
) -> Result<Vec<SourceResult>, String> {
    with_budget(budget, || {
        super::ordering::import_source_functions_ordering_getters(
            unit,
            source_revision,
            functions,
            profile,
            admission,
            control,
            bodies,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_is_validated_scoped_and_restored() {
        assert!(PathBudget::new(63).is_err());
        assert!(PathBudget::new(MAX_CONSUMER_PATHS + 1).is_err());
        assert_eq!(max_paths(), super::super::MAX_PATHS);
        let inner = with_budget(PathBudget::new(MAX_CONSUMER_PATHS).unwrap(), max_paths);
        assert_eq!(inner, MAX_CONSUMER_PATHS);
        assert_eq!(max_paths(), super::super::MAX_PATHS);
        let caught = std::panic::catch_unwind(|| {
            with_budget(PathBudget::new(512).unwrap(), || panic!("inside"))
        });
        assert!(caught.is_err());
        assert_eq!(max_paths(), super::super::MAX_PATHS);
    }

    /// The constants `QCore.TypedSourcePathBudget` states.
    #[test]
    fn the_budgets_are_the_lean_ones() {
        let lean = include_str!("../../../proof/QCore/TypedSourcePathBudget.lean");
        assert!(lean.contains(&format!(
            "def defaultPaths : Nat := {}",
            super::super::MAX_PATHS
        )));
        assert!(lean.contains(&format!(
            "def maxConsumerPaths : Nat := {MAX_CONSUMER_PATHS}"
        )));
    }
}
