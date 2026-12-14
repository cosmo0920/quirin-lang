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

//! Card **CURRENT-RUN-WORKER-SPIN**: progress lines on standard error for
//! the `current` route, per phase and per unit, so a run that stops making
//! progress is visible within minutes instead of only when every phase ends.
//!
//! On when the route runs the opt-in cross-unit import phase
//! (`QCORE_CROSS_UNIT_LINK_MAP`, rule 4c) or when `QCORE_AUDIT_PROGRESS` is
//! set to a nonempty value; off, nothing is written and the run is
//! byte-identical. The lines are evidence of progress only: nothing the
//! route reports reads them, and a failed write is ignored.
//!
//! Each unit prints a `start` line when its analysis begins and a `done`
//! line with its wall time when it ends, so a unit that never ends is named
//! by its unmatched `start`. The cross-unit import phase also prints how many
//! homes each caller may reach and how many it holds (and so replays) under
//! the per-unit replay budget.
//!
//! Card **AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS**: the whole-program
//! `10p`/`10q` censuses of the sync pre-pass ran for hours with no I/O and
//! no line, so `scripts/gate_slot.py`'s stall deadline stopped a working run.
//! When progress is on, every census stage and every finished C5 test root
//! or spawned entry is a line too (`qcore_c_gateway::census_progress`). And
//! when `QCORE_AUDIT_PROGRESS_FILE` names a file, every progress event
//! rewrites that file with its line, whether or not the lines go to standard
//! error; `gate_slot.py` exports the variable for the progress file it
//! watches. The file is evidence of progress only, like the lines.

use std::borrow::Cow;
use std::io::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

/// The variable that turns progress on for every route mode.
pub const VARIABLE: &str = "QCORE_AUDIT_PROGRESS";

/// The variable naming a file every progress event rewrites (card
/// AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS).
pub const FILE_VARIABLE: &str = "QCORE_AUDIT_PROGRESS_FILE";

static ENABLED: AtomicBool = AtomicBool::new(false);
static STDERR: AtomicBool = AtomicBool::new(false);
static RUN_START: OnceLock<Instant> = OnceLock::new();
static FILE: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Turn progress on for this process (never off again once on): lines on
/// standard error when `on` or [`VARIABLE`] is nonempty, and the progress
/// file when [`FILE_VARIABLE`] is nonempty.
pub fn enable_if(on: bool) {
    let stderr = on || std::env::var_os(VARIABLE).is_some_and(|value| !value.is_empty());
    let file = std::env::var_os(FILE_VARIABLE).filter(|value| !value.is_empty());
    enable_with(stderr, file.map(Into::into));
}

/// [`enable_if`] with its two sinks given: lines on standard error when
/// `stderr`, and `file` rewritten on every event when given (the first file
/// wins).
pub fn enable_with(stderr: bool, file: Option<std::path::PathBuf>) {
    if !stderr && file.is_none() {
        return;
    }
    RUN_START.get_or_init(Instant::now);
    if let Some(file) = file {
        FILE.get_or_init(|| file);
    }
    if stderr {
        STDERR.store(true, Ordering::Relaxed);
    }
    ENABLED.store(true, Ordering::Relaxed);
    qcore_c_gateway::census_progress::install(census_line);
}

/// Whether progress events are written (as lines, to the file, or both).
#[must_use]
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The sink of the gateway's census notes.
fn census_line(text: &str) {
    line(text);
}

fn line(text: &str) {
    if !enabled() {
        return;
    }
    let elapsed = RUN_START
        .get()
        .map_or(0.0, |start| start.elapsed().as_secs_f64());
    let text = format!("progress: [{elapsed:.0}s] {text}");
    if STDERR.load(Ordering::Relaxed) {
        let _ = writeln!(std::io::stderr().lock(), "{text}");
    }
    if let Some(file) = FILE.get() {
        // A rewrite changes the file's mtime even when its size stays.
        let _ = std::fs::write(file, format!("{text}\n"));
    }
}

/// One progress event outside a [`Phase`]'s units (a stage of a long
/// single-threaded phase).
pub fn note(text: &str) {
    line(text);
}

/// One phase of the route over a known number of units.
pub struct Phase {
    name: Cow<'static, str>,
    total: usize,
    done: AtomicUsize,
    start: Instant,
}

impl Phase {
    /// Announce a phase of `total` units on `jobs` workers.
    #[must_use]
    pub fn begin(name: impl Into<Cow<'static, str>>, total: usize, jobs: usize) -> Self {
        let name = name.into();
        line(&format!("{name}: begin, {total} unit(s), {jobs} worker(s)"));
        Self {
            name,
            total,
            done: AtomicUsize::new(0),
            start: Instant::now(),
        }
    }

    /// Run one unit's work, announcing its start and its end.
    pub fn unit<T>(&self, label: &str, work: impl FnOnce() -> T) -> T {
        if !enabled() {
            return work();
        }
        line(&format!("{}: start {label}", self.name));
        let start = Instant::now();
        let result = work();
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        line(&format!(
            "{}: done {done}/{} {label} in {:.1}s",
            self.name,
            self.total,
            start.elapsed().as_secs_f64()
        ));
        result
    }

    /// Announce the phase's end.
    pub fn end(self, outcome: &str) {
        line(&format!(
            "{}: end, {}/{} unit(s) in {:.1}s{}{outcome}",
            self.name,
            self.done.load(Ordering::Relaxed),
            self.total,
            self.start.elapsed().as_secs_f64(),
            if outcome.is_empty() { "" } else { ": " },
        ));
    }
}

/// The cross-unit import scope of one caller unit (rule 4c, amended).
pub fn cross_unit_scope(
    library: &str,
    file: &str,
    scoped: Option<&qcore_c_gateway::legacy_c::CrossUnitCallerImports>,
) {
    let Some(scoped) = scoped else {
        return;
    };
    // Card LINK-STANDING-IMPORT-LIMITERS: the unprobed count (derived runs)
    // and, above the budget, the subset held are named too.
    line(&format!(
        "cross-unit scope {library}/{file}: {} reachable home(s) ({} named only by member facts{}), {} held and replayed (budget {}){}{}",
        scoped.reachable,
        scoped.named_only,
        if scoped.unprobed == 0 {
            String::new()
        } else {
            format!("; {} member-named left unprobed", scoped.unprobed)
        },
        scoped.homes.len(),
        qcore_c_gateway::legacy_c::CROSS_UNIT_REPLAY_BUDGET_PER_UNIT,
        if scoped.withheld.is_some() {
            "; budget exceeded, subset held"
        } else {
            ""
        },
        if scoped.homes.is_empty() {
            String::new()
        } else {
            format!(
                ": {}",
                scoped
                    .homes
                    .iter()
                    .map(|home| home.function.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    ));
}
