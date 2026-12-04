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
//! The window of card `62f10abda` lets a task start only within the next
//! `jobs` unconsumed positions in task order, so at most `jobs` products are
//! started but not yet consumed. With heaviest-first dispatch that serialised
//! the heaviest units: while one heavy unit held the consumption frontier, a
//! second heavy unit further on in task order could not start, and the other
//! workers idled. On Fluent Bit 1a9b0d53 the two heaviest librdkafka units ran
//! back to back for 1,719 s of a 2,135 s unit phase.
//!
//! The rule here keeps the window and adds a **heavy lane**: the first `jobs`
//! tasks of the caller's dispatch order (the heaviest, when the order is
//! heaviest-first; their weights are known before dispatch) may start at any
//! time. Every other task still starts only inside the window. So at most
//! `jobs` window tasks and `jobs` lane tasks are started but unconsumed at
//! once: the bound on retained products is `2 * jobs`, against `jobs` before.
//! With no dispatch order the lane is the first `jobs` tasks, which the window
//! already admits, so the rule is exactly the window's.
//!
//! Admission changes only which task starts when. Consumption stays strictly
//! in task order on the calling thread, so what is published (console lines,
//! report rows, counts, the first error in task order) is unchanged; this is a
//! scheduling change only and models nothing.

/// The admission rule of one [`super::run_ordered`] call.
pub(super) struct Admission {
    jobs: usize,
    lane: Vec<bool>,
}

impl Admission {
    /// The rule for `jobs` workers over the dispatch order `order` (a
    /// permutation of the task indices, already validated).
    pub(super) fn new(order: &[usize], jobs: usize) -> Self {
        let mut lane = vec![false; order.len()];
        for &index in order.iter().take(jobs) {
            lane[index] = true;
        }
        Self { jobs, lane }
    }

    /// Whether task `index` may start while `frontier` tasks are consumed.
    pub(super) fn may_start(&self, index: usize, frontier: usize) -> bool {
        index < frontier.saturating_add(self.jobs) || self.lane[index]
    }

    /// The most tasks started but not yet consumed at once (running or
    /// completed): `jobs` inside the window plus `jobs` in the lane.
    #[cfg(test)]
    pub(super) fn retained_bound(&self) -> usize {
        self.jobs.saturating_mul(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lane_is_the_head_of_the_dispatch_order_and_the_window_follows_the_frontier() {
        let rule = Admission::new(&[7, 3, 0, 1, 2, 4, 5, 6], 2);
        // Window [0, 2) at the start, plus the lane {7, 3}.
        let start = (0..8).filter(|&i| rule.may_start(i, 0)).collect::<Vec<_>>();
        assert_eq!(start, vec![0, 1, 3, 7]);
        // Window [5, 7) once five tasks are consumed (a consumed task is never
        // asked about again), plus the lane task 7.
        let later = (5..8).filter(|&i| rule.may_start(i, 5)).collect::<Vec<_>>();
        assert_eq!(later, vec![5, 6, 7]);
        let rule = Admission::new(&[0, 1, 7, 3, 2, 4, 5, 6], 2);
        assert!(!rule.may_start(7, 0) && rule.may_start(7, 6));
        assert_eq!(rule.retained_bound(), 4);
    }

    #[test]
    fn task_order_dispatch_admits_exactly_the_window() {
        for jobs in 1..6 {
            let rule = Admission::new(&(0..20).collect::<Vec<_>>(), jobs);
            for frontier in 0..20 {
                for index in frontier..20 {
                    assert_eq!(rule.may_start(index, frontier), index < frontier + jobs);
                }
            }
        }
    }
}
