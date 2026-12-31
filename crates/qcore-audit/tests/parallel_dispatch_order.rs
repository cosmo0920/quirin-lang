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

//! Integration tests for `qcore_audit::parallel` weighted LPT dispatch and
//! bounded-memory deterministic ordered consumption
//! (card `AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS`).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use qcore_audit::parallel::{
    heaviest_first, max_unconsumed_products, run_ordered, run_ordered_weighted,
};

struct XorShift64(u64);

impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// Deterministic input-order output preservation across randomized/adversarial
/// weights and completion timings for both `run_ordered` and
/// `run_ordered_weighted`.
#[test]
fn deterministic_input_order_under_adversarial_completion_times() {
    let mut rng = XorShift64(0x9e37_79b9_7f4a_7c15);
    let count = 64usize;
    let tasks: Vec<(usize, u64, usize)> = (0..count)
        .map(|idx| {
            let weight = rng.next_u64() % 10_000;
            let yields = (rng.next_u64() % 16) as usize;
            (idx, weight, yields)
        })
        .collect();
    let expected: Vec<String> = (0..count)
        .map(|idx| format!("unit-{idx:03}:w={}", tasks[idx].1))
        .collect();

    for jobs in [1, 2, 4, 8] {
        // Weighted LPT dispatch via `run_ordered_weighted`.
        let mut out_weighted = Vec::with_capacity(count);
        run_ordered_weighted(
            tasks.clone(),
            jobs,
            |&(_, weight, _)| weight,
            |(idx, weight, yields)| {
                for _ in 0..yields {
                    std::thread::yield_now();
                }
                format!("unit-{idx:03}:w={weight}")
            },
            |row| {
                out_weighted.push(row);
                Ok::<(), ()>(())
            },
        )
        .unwrap();
        assert_eq!(out_weighted, expected);

        // Explicit reversed dispatch via `run_ordered`.
        let reversed: Vec<usize> = (0..count).rev().collect();
        let mut out_reversed = Vec::with_capacity(count);
        run_ordered(
            tasks.clone(),
            jobs,
            Some(reversed),
            |(idx, weight, yields)| {
                for _ in 0..yields {
                    std::thread::yield_now();
                }
                format!("unit-{idx:03}:w={weight}")
            },
            |row| {
                out_reversed.push(row);
                Ok::<(), ()>(())
            },
        )
        .unwrap();
        assert_eq!(out_reversed, expected);
    }
}

/// Helper that verifies two heavy tasks separated far beyond the old `jobs`
/// window overlap concurrently using an atomic counter + condvar rendezvous
/// (no wall-clock sleeps to induce concurrency).
fn assert_heavy_pair_overlaps(count: usize, heavy_a: usize, heavy_b: usize, jobs: usize) {
    let tasks: Vec<(usize, u64)> = (0..count)
        .map(|idx| {
            let weight = if idx == heavy_a {
                100_000
            } else if idx == heavy_b {
                95_000
            } else {
                1
            };
            (idx, weight)
        })
        .collect();

    let active_heavy = AtomicUsize::new(0);
    let peak_heavy = AtomicUsize::new(0);
    let rendezvous = (Mutex::new(false), Condvar::new());
    let mut consumed = Vec::with_capacity(count);

    run_ordered_weighted(
        tasks,
        jobs,
        |&(_, weight)| weight,
        |(idx, _weight)| {
            if idx == heavy_a || idx == heavy_b {
                let now = active_heavy.fetch_add(1, Ordering::SeqCst) + 1;
                peak_heavy.fetch_max(now, Ordering::SeqCst);
                let (lock, cv) = &rendezvous;
                let mut both_entered = lock.lock().unwrap();
                if now >= 2 {
                    *both_entered = true;
                    cv.notify_all();
                } else {
                    let (_guard, _) = cv
                        .wait_timeout_while(both_entered, Duration::from_secs(5), |done| !*done)
                        .unwrap();
                }
                active_heavy.fetch_sub(1, Ordering::SeqCst);
            }
            idx
        },
        |idx| {
            consumed.push(idx);
            Ok::<(), ()>(())
        },
    )
    .unwrap();

    assert_eq!(
        consumed,
        (0..count).collect::<Vec<_>>(),
        "output must remain in exact input order"
    );
    assert_eq!(
        peak_heavy.load(Ordering::SeqCst),
        2,
        "heavy units ({heavy_a}, {heavy_b}) separated beyond window must overlap concurrently at jobs={jobs}"
    );
}

#[test]
fn two_heavy_units_beyond_window_overlap_concurrently() {
    // Shape 1: heavy unit 0 holds the frontier while heavy unit 45 sits far
    // beyond the old `jobs` window.
    assert_heavy_pair_overlaps(60, 0, 45, 2);
    assert_heavy_pair_overlaps(60, 0, 45, 4);

    // Shape 2: both heavy units sit beyond the initial `[0, jobs)` window.
    assert_heavy_pair_overlaps(60, 12, 48, 2);
    assert_heavy_pair_overlaps(60, 12, 48, 4);
}

/// Bounded concurrency (`jobs`) and bounded retained unconsumed products
/// (`<= max_unconsumed_products(jobs)`) are strictly respected under
/// heaviest-first dispatch.
#[test]
fn bounded_concurrency_and_retained_products_strictly_respected() {
    struct LiveProduct<'a> {
        index: usize,
        live: &'a AtomicUsize,
    }
    impl Drop for LiveProduct<'_> {
        fn drop(&mut self) {
            self.live.fetch_sub(1, Ordering::SeqCst);
        }
    }

    let count = 80usize;
    let tasks: Vec<(usize, u64)> = (0..count)
        .map(|idx| {
            // Put heavy weights at the tail and at index 0 to stress both
            // beyond-window admission and frontier holding.
            let weight = if idx == 0 {
                50_000
            } else {
                (idx as u64) * 100
            };
            (idx, weight)
        })
        .collect();

    for jobs in [1, 2, 3, 4] {
        let active_workers = AtomicUsize::new(0);
        let peak_workers = AtomicUsize::new(0);
        let live_products = AtomicUsize::new(0);
        let peak_products = AtomicUsize::new(0);
        let mut expected_next = 0usize;

        run_ordered_weighted(
            tasks.clone(),
            jobs,
            |&(_, weight)| weight,
            |(idx, _weight)| {
                let workers_now = active_workers.fetch_add(1, Ordering::SeqCst) + 1;
                peak_workers.fetch_max(workers_now, Ordering::SeqCst);

                let products_now = live_products.fetch_add(1, Ordering::SeqCst) + 1;
                peak_products.fetch_max(products_now, Ordering::SeqCst);

                for _ in 0..(idx % 8) {
                    std::thread::yield_now();
                }

                active_workers.fetch_sub(1, Ordering::SeqCst);
                LiveProduct {
                    index: idx,
                    live: &live_products,
                }
            },
            |product| {
                assert_eq!(product.index, expected_next);
                expected_next += 1;
                drop(product);
                Ok::<(), ()>(())
            },
        )
        .unwrap();

        assert_eq!(expected_next, count);
        assert_eq!(active_workers.load(Ordering::SeqCst), 0);
        assert_eq!(live_products.load(Ordering::SeqCst), 0);
        assert!(
            peak_workers.load(Ordering::SeqCst) <= jobs,
            "active workers exceeded jobs={jobs}: peak={}",
            peak_workers.load(Ordering::SeqCst)
        );
        assert!(
            peak_products.load(Ordering::SeqCst) <= max_unconsumed_products(jobs),
            "retained products exceeded bound={} at jobs={jobs}: peak={}",
            max_unconsumed_products(jobs),
            peak_products.load(Ordering::SeqCst)
        );
    }
}

/// Fail-closed error and panic propagation: the first error or panic in input
/// task order always wins, even when a heavier later task fails or panics
/// earlier in wall time, and no task after it is ever consumed.
#[test]
fn error_and_panic_propagation_stay_fail_closed_in_task_order() {
    let count = 50usize;
    let tasks: Vec<(usize, u64)> = (0..count)
        .map(|idx| {
            let weight = match idx {
                42 => 100_000,
                11 => 50_000,
                _ => idx as u64,
            };
            (idx, weight)
        })
        .collect();

    // Error case: task 42 is heavier and dispatched before task 11, yet task
    // 11's error must be returned and only 0..11 consumed.
    for jobs in [1, 2, 4] {
        let mut consumed = Vec::new();
        let result = run_ordered_weighted(
            tasks.clone(),
            jobs,
            |&(_, weight)| weight,
            |(idx, _weight)| {
                if idx == 11 || idx == 42 {
                    Err(idx)
                } else {
                    Ok(idx)
                }
            },
            |outcome| {
                let idx = outcome?;
                consumed.push(idx);
                Ok(())
            },
        );
        assert_eq!(result, Err(11));
        assert_eq!(consumed, (0..11).collect::<Vec<_>>());
    }

    // Panic case: heavier task 35 panics early, and task 7 also panics.
    // Task 7's panic must be raised at index 7 after exactly 0..7 are consumed.
    let panic_tasks: Vec<(usize, u64)> = (0..40)
        .map(|idx| {
            let weight = if idx == 35 { 100_000 } else { idx as u64 };
            (idx, weight)
        })
        .collect();

    let mut consumed_before_panic = Vec::new();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        run_ordered_weighted(
            panic_tasks,
            4,
            |&(_, weight)| weight,
            |(idx, _weight)| {
                assert!(idx != 7, "task 7 panicked");
                assert!(idx != 35, "task 35 panicked");
                idx
            },
            |idx| {
                consumed_before_panic.push(idx);
                Ok::<(), ()>(())
            },
        )
    }));
    assert!(outcome.is_err());
    assert_eq!(consumed_before_panic, (0..7).collect::<Vec<_>>());
}

/// `heaviest_first` produces a valid permutation sorted descending by weight
/// with deterministic tie-breaking by input index.
#[test]
fn heaviest_first_breaks_ties_deterministically_by_input_index() {
    let weights = [10, 50, 50, 10, 100, 0, 50];
    assert_eq!(heaviest_first(&weights), vec![4, 1, 2, 6, 0, 3, 5]);
}
