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

//! Which task a free worker of [`super::run_ordered`] may start (card
//! **AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS**).
//!
//! The window of card `62f10abda` let a task start only within the next
//! `jobs` unconsumed positions in task order, so at most `jobs` products were
//! started but not yet consumed. With heaviest-first dispatch that serialised
//! the heaviest units: while one heavy unit held the consumption frontier, a
//! second heavy unit further on in task order could not start, and the other
//! workers idled. On Fluent Bit 1a9b0d53 the two heaviest librdkafka units ran
//! back to back for 1,719 s of a 2,135 s unit phase.
//!
//! The rule here keeps the window and adds a **budget beyond it**: a task
//! inside the window may always start (so the frontier task can always run and
//! the phase always progresses); a task beyond the window may start only while
//! fewer than [`BEYOND_WINDOW_BUDGET_PER_JOB`]` * jobs` tasks are started but
//! unconsumed. Workers still take tasks in the caller's dispatch order, so the
//! budget goes to the heaviest tasks first.
//!
//! **Bound.** Tasks currently beyond the window and unconsumed only grow by a
//! start that leaves the started-but-unconsumed count at most `2 * jobs`, and
//! tasks inside the window are at most `jobs`; so at most `3 * jobs` products
//! (running or completed) are ever started but unconsumed, against `jobs`
//! before. Products the consumer has taken are outside this bound, as before.
//!
//! Admission changes only which task starts when. Consumption stays strictly
//! in task order on the calling thread, so what is published (console lines,
//! report rows, counts, the first error in task order) is unchanged; this is a
//! scheduling change only and models nothing.

/// Tasks beyond the window may start while fewer than this many per job are
/// started but unconsumed. Two per job (a `3 * jobs` bound) was chosen by
/// replaying the measured Fluent Bit unit durations: the phase model gives
/// 1,021 s at 16 jobs and 1,189 s at 8 (one per job: 1,199 s and 1,686 s; no
/// bound at all: 938 s); report
/// `docs/reports/audit-dispatch-window-serialises-heavy-units/`.
pub(super) const BEYOND_WINDOW_BUDGET_PER_JOB: usize = 2;

/// The admission rule of one [`super::run_ordered`] call.
pub(super) struct Admission {
    jobs: usize,
}

impl Admission {
    /// The rule for `jobs` workers.
    pub(super) fn new(jobs: usize) -> Self {
        Self { jobs }
    }

    /// Whether unconsumed task `index` may start while `frontier` tasks are
    /// consumed and `unconsumed` tasks are started but not consumed.
    pub(super) fn may_start(&self, index: usize, frontier: usize, unconsumed: usize) -> bool {
        index < frontier.saturating_add(self.jobs)
            || unconsumed < self.jobs.saturating_mul(BEYOND_WINDOW_BUDGET_PER_JOB)
    }

    /// The most tasks started but not yet consumed at once (running or
    /// completed).
    #[cfg(test)]
    pub(super) fn retained_bound(&self) -> usize {
        self.jobs
            .saturating_mul(BEYOND_WINDOW_BUDGET_PER_JOB.saturating_add(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_always_admits_and_the_budget_bounds_starts_beyond_it() {
        let rule = Admission::new(2);
        assert_eq!(rule.retained_bound(), 6);
        // Inside the window [5, 7): always, however many are unconsumed.
        assert!(rule.may_start(5, 5, 100) && rule.may_start(6, 5, 100));
        // Beyond it: only while fewer than 4 are started but unconsumed.
        assert!(rule.may_start(40, 5, 3));
        assert!(!rule.may_start(40, 5, 4));
        assert!(!rule.may_start(7, 5, 4));
    }

    /// Replays every admission decision of a random schedule and checks the
    /// bound: starts and consumptions interleave in any legal way, and the
    /// started-but-unconsumed count never exceeds `3 * jobs`.
    #[test]
    fn no_schedule_exceeds_the_retained_bound() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for jobs in 1..6 {
            let rule = Admission::new(jobs);
            for _ in 0..200 {
                let n = 60;
                let mut started = vec![false; n];
                let mut done = vec![false; n];
                let mut frontier = 0;
                let mut unconsumed = 0;
                let mut running = 0;
                while frontier < n {
                    let startable = (frontier..n)
                        .filter(|&i| !started[i] && rule.may_start(i, frontier, unconsumed))
                        .collect::<Vec<_>>();
                    let finishing = (frontier..n)
                        .filter(|&i| started[i] && !done[i])
                        .collect::<Vec<_>>();
                    let start = running < jobs
                        && !startable.is_empty()
                        && (finishing.is_empty() || next() % 2 == 0);
                    if start {
                        let pick = startable[(next() as usize) % startable.len()];
                        started[pick] = true;
                        unconsumed += 1;
                        running += 1;
                        assert!(unconsumed <= rule.retained_bound());
                    } else {
                        let pick = finishing[(next() as usize) % finishing.len()];
                        done[pick] = true;
                        running -= 1;
                        while frontier < n && done[frontier] {
                            frontier += 1;
                            unconsumed -= 1;
                        }
                    }
                }
            }
        }
    }
}
