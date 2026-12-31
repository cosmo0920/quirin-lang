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

//! Ordered concurrent execution of independent per-unit audit work (card
//! **W44-AUDIT-PARALLEL-UNITS**).
//!
//! The corpus audit's per-translation-unit work is independent: a unit's
//! analysis reads only its own source, its compile command and inputs computed
//! before the loop. What is *not* independent is publication — the report's
//! unit list, the sidecars' result lists, the counts and every line of stdout
//! are sequences in unit order. This module therefore separates the two:
//! [`run_ordered`] computes tasks on up to `jobs` threads and hands every
//! result to one consumer **strictly in task order**, on the calling thread.
//! The consumer is where results are folded and printed, so what is published
//! is a function of the task list alone, never of scheduling.
//!
//! Errors keep sequential semantics by construction: the consumer sees results
//! in task order and stops at the first one it rejects, so the error returned
//! is the first in task order, and nothing after it is ever consumed. Work
//! already running on other threads is finished and discarded, and no new task
//! starts once the consumer has stopped.
//!
//! `jobs == 1` does not start a thread: each task is computed immediately
//! before it is consumed, which is exactly the sequential loop.
use std::any::Any;
use std::num::NonZeroUsize;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Condvar, Mutex, PoisonError};

mod dispatch_window;

/// The environment variable that selects the job count when no command-line
/// flag does.
pub const JOBS_VARIABLE: &str = "QCORE_AUDIT_JOBS";

/// The default job count's ceiling. The default is the host's available
/// parallelism, capped here because every job holds one unit's analysis state
/// and runs its own Clang subprocess; the measured cost is in
/// `docs/reports/w44-audit-parallel-units/README.md`. An explicit `--jobs` or
/// [`JOBS_VARIABLE`] is not capped.
pub const DEFAULT_JOBS_CAP: usize = 16;

/// Resolve the job count: an explicit flag value first, then
/// [`JOBS_VARIABLE`], then the capped host parallelism.
///
/// An explicit value that is not a positive integer is an error, never a
/// silent fallback to some other count.
pub fn resolve_jobs(flag: Option<&str>) -> Result<usize, String> {
    let environment = std::env::var_os(JOBS_VARIABLE);
    resolve_jobs_from(
        flag,
        environment.as_ref().map(|value| value.to_str()),
        std::thread::available_parallelism().ok(),
    )
}

/// The job count of a route that takes both a `--jobs` flag and a
/// configuration `jobs` field (card W44-QUIRIN-AUDIT-PROVIDERS): the flag,
/// else the configuration, else [`JOBS_VARIABLE`], else the capped host
/// parallelism. A zero from either source is an error. The count changes wall
/// time only, so a flag overriding a configuration is not a conflict.
pub fn jobs_with_precedence(
    flag: Option<usize>,
    configuration: Option<usize>,
) -> Result<usize, String> {
    let environment = std::env::var_os(JOBS_VARIABLE);
    jobs_with_precedence_from(
        flag,
        configuration,
        environment.as_ref().map(|value| value.to_str()),
        std::thread::available_parallelism().ok(),
    )
}

fn jobs_with_precedence_from(
    flag: Option<usize>,
    configuration: Option<usize>,
    environment: Option<Option<&str>>,
    available: Option<NonZeroUsize>,
) -> Result<usize, String> {
    match (flag, configuration) {
        (Some(0), _) => Err("--jobs must be a positive integer job count, not `0`".into()),
        (Some(jobs), _) => Ok(jobs),
        (None, Some(0)) => Err("configuration `jobs` must be a positive integer, not 0".into()),
        (None, Some(jobs)) => Ok(jobs),
        (None, None) => resolve_jobs_from(None, environment, available),
    }
}

fn resolve_jobs_from(
    flag: Option<&str>,
    environment: Option<Option<&str>>,
    available: Option<NonZeroUsize>,
) -> Result<usize, String> {
    let parse = |source: &str, text: &str| {
        text.trim()
            .parse::<usize>()
            .ok()
            .filter(|jobs| *jobs > 0)
            .ok_or_else(|| format!("{source} must be a positive integer job count, not `{text}`"))
    };
    if let Some(text) = flag {
        return parse("--jobs", text);
    }
    match environment {
        Some(Some(text)) => parse(JOBS_VARIABLE, text),
        Some(None) => Err(format!("{JOBS_VARIABLE} is not valid UTF-8")),
        None => Ok(available.map_or(1, NonZeroUsize::get).min(DEFAULT_JOBS_CAP)),
    }
}

/// The job count an audit actually runs with: `requested`, except that any
/// active census stream forces one job.
///
/// Census streams are process-global and record in analysis order, and two of
/// them number records from process-global counters
/// ([`qcore_c_gateway::active_census_sinks`]). Running units one at a time
/// while one is being written keeps every census stream byte-identical to a
/// sequential run's. Nothing is printed about it: a census run's own console
/// output must not depend on the requested job count either.
pub fn effective_jobs(requested: usize) -> usize {
    if qcore_c_gateway::active_census_sinks().is_empty() {
        requested
    } else {
        1
    }
}

/// Cap concurrency by an explicit working-set planning budget (MiB).
/// This reserve is an estimate, not an RSS limit or an admission proof.
/// Oversize single units and retained report rows require cgroup measurement.
pub fn budgeted_jobs(requested: usize, budget_mib: Option<usize>) -> Result<usize, String> {
    match budget_mib {
        None => Ok(requested),
        Some(budget) if budget >= 3072 => Ok(requested.min((budget - 1024) / 2048)),
        Some(_) => Err("memory_budget_mib must be at least 3072 (1024 MiB coordinator + 2048 MiB per worker planning reserve)".into()),
    }
}

pub(crate) fn jobs_record(
    requested: usize,
    effective: usize,
    source: &str,
    budget: Option<usize>,
) -> serde_json::Value {
    let mut record =
        serde_json::json!({"requested": requested, "effective": effective, "source": source});
    if let Some(budget) = budget {
        record["memory_budget_mib"] = serde_json::json!(budget);
        record["memory_planning_reserve_mib"] =
            serde_json::json!({"coordinator": 1024, "per_worker": 2048});
        record["memory_limit_enforced"] = serde_json::json!(false);
        record["unit_reclamation"] =
            serde_json::json!(if cfg!(all(target_os = "linux", target_env = "gnu")) {
                "optional-clang-caches-and-glibc-free-pages"
            } else {
                "optional-clang-caches"
            });
    }
    record
}

const PHASE_WORKER_RESERVE: u64 = 3 << 30;
const MAX_PHASE_RECORDS: usize = 256;

#[derive(serde::Serialize)]
struct MemoryObservation {
    path: String,
    limit_bytes: u64,
    current_bytes: u64,
}
impl MemoryObservation {
    fn available(&self) -> u64 {
        self.limit_bytes.saturating_sub(self.current_bytes)
    }
}

fn headroom_jobs(requested: usize, available: u64) -> usize {
    let allowed = (available / PHASE_WORKER_RESERVE).max(1);
    requested.min(usize::try_from(allowed).unwrap_or(usize::MAX))
}

#[cfg(any(target_os = "linux", test))]
fn read_cgroup_levels(
    root: &std::path::Path,
    relative: &std::path::Path,
) -> Option<MemoryObservation> {
    use std::path::Component;
    if relative
        .components()
        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let mut path = root.join(relative);
    let mut tightest: Option<MemoryObservation> = None;
    loop {
        let values = std::fs::read_to_string(path.join("memory.max"))
            .ok()
            .and_then(|limit| limit.trim().parse::<u64>().ok())
            .zip(
                std::fs::read_to_string(path.join("memory.current"))
                    .ok()
                    .and_then(|current| current.trim().parse::<u64>().ok()),
            );
        if let Some((limit_bytes, current_bytes)) = values {
            let observation = MemoryObservation {
                path: path.display().to_string(),
                limit_bytes,
                current_bytes,
            };
            if tightest
                .as_ref()
                .is_none_or(|old| observation.available() < old.available())
            {
                tightest = Some(observation);
            }
        }
        if path == root || !path.pop() {
            break;
        }
    }
    tightest
}

#[cfg(any(target_os = "linux", test))]
fn read_proc_meminfo(text: &str) -> Option<MemoryObservation> {
    let mut total_kib = None;
    let mut available_kib = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kib = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok());
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            available_kib = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u64>().ok());
        }
    }
    let limit_bytes = total_kib?.saturating_mul(1024);
    let available_bytes = available_kib?.saturating_mul(1024);
    Some(MemoryObservation {
        path: "/proc/meminfo".to_owned(),
        limit_bytes,
        current_bytes: limit_bytes.saturating_sub(available_bytes),
    })
}

fn observe_memory() -> Option<MemoryObservation> {
    #[cfg(target_os = "linux")]
    {
        let cgroup = std::fs::read_to_string("/proc/self/cgroup")
            .ok()
            .and_then(|membership| {
                let relative = membership
                    .lines()
                    .find_map(|line| line.strip_prefix("0::"))?;
                read_cgroup_levels(
                    std::path::Path::new("/sys/fs/cgroup"),
                    std::path::Path::new(relative.trim_start_matches('/')),
                )
            });
        let host = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|text| read_proc_meminfo(&text));
        match (cgroup, host) {
            (Some(c), Some(h)) => Some(if c.available() <= h.available() { c } else { h }),
            (Some(c), None) => Some(c),
            (None, Some(h)) => Some(h),
            (None, None) => None,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

#[derive(Default)]
struct PhaseTrace {
    records: Vec<serde_json::Value>,
    omitted: usize,
}
thread_local! {
    static PHASE_TRACE: std::cell::RefCell<PhaseTrace> = std::cell::RefCell::new(PhaseTrace::default());
}

pub(crate) fn reset_admission_trace() {
    PHASE_TRACE.with(|trace| *trace.borrow_mut() = PhaseTrace::default());
}

pub(crate) fn take_admission_trace() -> serde_json::Value {
    let trace = PHASE_TRACE.with(|trace| std::mem::take(&mut *trace.borrow_mut()));
    serde_json::json!({
        "scope": "bounded parallel-dispatch attempts on the coordinating thread; serial requests are not listed; planning estimates only, not a hard memory limit or verdict input",
        "per_worker_reserve_bytes": PHASE_WORKER_RESERVE,
        "phases": trace.records, "omitted": trace.omitted,
    })
}

fn admit_phase(requested: usize, tasks: usize) -> usize {
    // Free idle pages before observing retained coordinator and ancestor use.
    scoped_work(|| ());
    let observation = observe_memory();
    let admitted = observation.as_ref().map_or(requested, |memory| {
        headroom_jobs(requested, memory.available())
    });
    PHASE_TRACE.with(|trace| {
        let mut trace = trace.borrow_mut();
        if trace.records.len() < MAX_PHASE_RECORDS {
            trace.records.push(serde_json::json!({"tasks": tasks, "requested_maximum": requested,
                "admitted": admitted, "observation": observation,
                "observation_status": if observation.is_some() { "available" } else { "unavailable-no-extra-cap" }}));
        } else { trace.omitted = trace.omitted.saturating_add(1); }
    });
    admitted
}

pub(crate) fn reclaim_allocator_pages() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: glibc's thread-safe allocator operation accepts a
        // size_t pad and only releases already free pages; it cannot
        // invalidate live Rust allocations, including the result.
        unsafe {
            malloc_trim(0);
        }
    }
}

/// Release optional unit caches before asking the allocator to return free
/// pages. Results and active Rc/Arc leases remain live and must stay valid.
/// This is an allocation policy only: it cannot establish any audit result.
pub(crate) fn scoped_work<R>(work: impl FnOnce() -> R) -> R {
    struct ReclaimOnExit;
    impl Drop for ReclaimOnExit {
        fn drop(&mut self) {
            reclaim_allocator_pages();
        }
    }
    let _reclaim = ReclaimOnExit;
    qcore_c_gateway::with_audit_unit_lifetimes(work)
}

/// A dispatch order for [`run_ordered`] that starts the heaviest tasks first
/// (longest-processing-time-first), ties in task order.
///
/// On the pinned corpus a unit's source size ranks its analysis time closely
/// (Spearman 0.88 over the 185 units, and the largest file is the slowest
/// unit), so the audit weighs units by source bytes. A weight only moves wall
/// time: consumption order, and therefore every output, is independent of it.
pub fn heaviest_first(weights: &[u64]) -> Vec<usize> {
    let mut order = (0..weights.len()).collect::<Vec<_>>();
    order.sort_by(|left, right| weights[*right].cmp(&weights[*left]).then(left.cmp(right)));
    order
}

/// The maximum number of started-but-unconsumed products (active plus
/// completed-but-unconsumed) that [`run_ordered`] permits for `jobs` workers.
pub fn max_unconsumed_products(jobs: usize) -> usize {
    if jobs <= 1 {
        jobs
    } else {
        jobs.saturating_mul(dispatch_window::BEYOND_WINDOW_BUDGET_PER_JOB.saturating_add(1))
    }
}

/// Compute `work` over `tasks` on up to `jobs` threads in
/// longest-processing-time-first (heaviest-first) dispatch order determined by
/// `weight`, while passing every result to `consume` strictly in input task
/// order.
///
/// Heavy tasks beyond the moving consumption window `[frontier, frontier + jobs)`
/// are admitted while fewer than `2 * jobs` tasks are started but unconsumed,
/// keeping retained products bounded by [`max_unconsumed_products`]`(jobs)`
/// (`3 * jobs` for `jobs > 1`) while allowing separated heavy tasks to overlap
/// concurrently.
///
/// Errors and panics follow the same fail-closed, task-order semantics as
/// [`run_ordered`].
pub fn run_ordered_weighted<T, R, E>(
    tasks: Vec<T>,
    jobs: usize,
    weight: impl Fn(&T) -> u64,
    work: impl Fn(T) -> R + Sync,
    consume: impl FnMut(R) -> Result<(), E>,
) -> Result<(), E>
where
    T: Send,
    R: Send,
{
    let weights = tasks.iter().map(weight).collect::<Vec<_>>();
    let dispatch = heaviest_first(&weights);
    run_ordered(tasks, jobs, Some(dispatch), work, consume)
}

enum Slot<R> {
    Pending,
    Done(R),
    Panicked(Box<dyn Any + Send>),
    Taken,
}

/// Compute `work` over `tasks` on up to `jobs` threads and pass every result to
/// `consume` in task order, stopping at the first error `consume` returns.
///
/// `dispatch` is the order in which tasks are *started* when `jobs > 1`: a
/// permutation of `0..tasks.len()` (for example, longest first). A task within
/// the next `jobs` unconsumed positions may always start; a task beyond them
/// only while fewer than `2 * jobs` tasks are started but unconsumed
/// ([`dispatch_window`]); active and completed-but-unconsumed products
/// together are therefore at most `3 * jobs`. It never
/// changes the order of consumption. `None` starts tasks in task order. It is
/// ignored when `jobs == 1`, which computes each task just before consuming
/// it.
///
/// A panic in `work` is re-raised on the calling thread when the consumer
/// reaches that task, after every earlier result has been consumed — the point
/// at which a sequential loop would have panicked.
pub fn run_ordered<T, R, E>(
    tasks: Vec<T>,
    jobs: usize,
    dispatch: Option<Vec<usize>>,
    work: impl Fn(T) -> R + Sync,
    mut consume: impl FnMut(R) -> Result<(), E>,
) -> Result<(), E>
where
    T: Send,
    R: Send,
{
    let count = tasks.len();
    if jobs <= 1 || count <= 1 {
        for task in tasks {
            consume(scoped_work(|| work(task)))?;
        }
        return Ok(());
    }
    let order = match dispatch {
        Some(order) => {
            let mut seen = vec![false; count];
            for &index in &order {
                assert!(
                    index < count && !std::mem::replace(&mut seen[index], true),
                    "dispatch order must be a permutation of the task indices"
                );
            }
            assert_eq!(order.len(), count, "dispatch order must name every task");
            order
        }
        None => (0..count).collect(),
    };
    // Validate the caller's dispatch permutation before any pressure-based
    // reduction to one job, so malformed plans never become accepted.
    let jobs = admit_phase(jobs, count);
    if jobs == 1 {
        for task in tasks {
            consume(scoped_work(|| work(task)))?;
        }
        return Ok(());
    }
    // Bound started-but-not-consumed tasks, including completed results.
    // Inside the moving window a task may always start; beyond it only while
    // the started-but-unconsumed count is under a budget: a slow early unit
    // cannot cause the rest of the corpus to accumulate behind it without
    // bound, and cannot keep the heaviest units from starting.
    let admission = dispatch_window::Admission::new(jobs);
    struct State<T, R> {
        pending: Vec<Option<T>>,
        order: Vec<usize>,
        slots: Vec<Slot<R>>,
        frontier: usize,
        stop: bool,
    }
    let state = Mutex::new(State {
        pending: tasks.into_iter().map(Some).collect(),
        order,
        slots: (0..count).map(|_| Slot::Pending).collect(),
        frontier: 0,
        stop: false,
    });
    let ready = Condvar::new();
    struct StopOnExit<'a, T, R>(&'a Mutex<State<T, R>>, &'a Condvar);
    impl<T, R> Drop for StopOnExit<'_, T, R> {
        fn drop(&mut self) {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).stop = true;
            self.1.notify_all();
        }
    }
    std::thread::scope(|scope| {
        for _ in 0..jobs.min(count) {
            scope.spawn(|| {
                loop {
                    let next =
                        {
                            let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
                            loop {
                                if guard.stop || guard.order.is_empty() {
                                    break None;
                                }
                                let frontier = guard.frontier;
                                // Every consumed task was started, and a started
                                // task has left `order`.
                                let unconsumed = count - guard.order.len() - frontier;
                                if let Some(position) = guard.order.iter().position(|&index| {
                                    admission.may_start(index, frontier, unconsumed)
                                }) {
                                    let index = guard.order.remove(position);
                                    let task = guard.pending[index]
                                        .take()
                                        .expect("each task dispatched once");
                                    break Some((index, task));
                                }
                                guard = ready.wait(guard).unwrap_or_else(PoisonError::into_inner);
                            }
                        };
                    let Some((index, task)) = next else { break };
                    let outcome =
                        match catch_unwind(AssertUnwindSafe(|| scoped_work(|| work(task)))) {
                            Ok(result) => Slot::Done(result),
                            Err(payload) => Slot::Panicked(payload),
                        };
                    state.lock().unwrap_or_else(PoisonError::into_inner).slots[index] = outcome;
                    ready.notify_all();
                }
            });
        }
        let _stop = StopOnExit(&state, &ready);
        for index in 0..count {
            let slot = {
                let mut guard = state.lock().unwrap_or_else(PoisonError::into_inner);
                while matches!(guard.slots[index], Slot::Pending) {
                    guard = ready.wait(guard).unwrap_or_else(PoisonError::into_inner);
                }
                std::mem::replace(&mut guard.slots[index], Slot::Taken)
            };
            match slot {
                Slot::Done(result) => consume(result)?,
                Slot::Panicked(payload) => resume_unwind(payload),
                Slot::Pending | Slot::Taken => unreachable!("each slot is consumed once"),
            }
            state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .frontier = index + 1;
            ready.notify_all();
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn phase_headroom_never_omits_a_unit_or_exceeds_the_requested_maximum() {
        assert_eq!(headroom_jobs(4, 7_000_000_000), 2);
        assert_eq!(headroom_jobs(4, 1_500_000_000), 1);
        assert_eq!(headroom_jobs(4, 0), 1);
        for requested in 1..16 {
            for available in [0, 1, PHASE_WORKER_RESERVE, u64::MAX] {
                let admitted = headroom_jobs(requested, available);
                assert!((1..=requested).contains(&admitted));
            }
        }
    }

    #[test]
    fn cgroup_observations_use_the_tightest_finite_ancestor_and_reject_escape() {
        let root = std::env::temp_dir().join(format!(
            "qcore-memory-plan-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let leaf = root.join("parent/leaf");
        std::fs::create_dir_all(&leaf).unwrap();
        std::fs::write(root.join("memory.max"), "10000000000\n").unwrap();
        std::fs::write(root.join("memory.current"), "1000000000\n").unwrap();
        std::fs::write(leaf.join("memory.max"), "7000000000\n").unwrap();
        std::fs::write(leaf.join("memory.current"), "6000000000\n").unwrap();
        assert_eq!(
            read_cgroup_levels(&root, std::path::Path::new("parent/leaf"))
                .unwrap()
                .available(),
            1_000_000_000
        );
        std::fs::write(leaf.join("memory.max"), "max\n").unwrap();
        assert_eq!(
            read_cgroup_levels(&root, std::path::Path::new("parent/leaf"))
                .unwrap()
                .available(),
            9_000_000_000
        );
        std::fs::write(root.join("memory.current"), "12000000000\n").unwrap();
        assert_eq!(
            read_cgroup_levels(&root, std::path::Path::new("parent/leaf"))
                .unwrap()
                .available(),
            0
        );
        assert!(read_cgroup_levels(&root, std::path::Path::new("../escape")).is_none());
        std::fs::write(root.join("memory.max"), "unavailable").unwrap();
        assert!(read_cgroup_levels(&root, std::path::Path::new("parent/leaf")).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn proc_meminfo_observation_reads_total_and_available_kib() {
        let sample = "MemTotal:       16384000 kB\nMemFree:         1000000 kB\nMemAvailable:    6291456 kB\n";
        let obs = read_proc_meminfo(sample).expect("parsed meminfo");
        assert_eq!(obs.path, "/proc/meminfo");
        assert_eq!(obs.limit_bytes, 16_384_000 * 1024);
        assert_eq!(obs.available(), 6_291_456 * 1024);
        assert_eq!(headroom_jobs(8, obs.available()), 2);
        assert!(read_proc_meminfo("MemTotal: 100 kB\n").is_none());
        assert!(read_proc_meminfo("MemAvailable: 100 kB\n").is_none());
    }

    #[test]
    fn the_window_bounds_live_products_including_out_of_order_completions() {
        struct Product<'a>(&'a AtomicUsize);
        impl Drop for Product<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        // Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: the reversed
        // dispatch starts tasks 99, 98, ... beyond the window while fewer than
        // `2 * jobs` are unconsumed; live products stay within `3 * jobs`.
        for jobs in [2, 3, 4] {
            let live = AtomicUsize::new(0);
            let consumed = AtomicUsize::new(0);
            run_ordered(
                (0..100).collect(),
                jobs,
                Some((0..100).rev().collect()),
                |index| {
                    assert!(live.fetch_add(1, Ordering::SeqCst) < 3 * jobs);
                    if index == 0 {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    (index, Product(&live))
                },
                |(index, product)| {
                    assert_eq!(index, consumed.load(Ordering::SeqCst));
                    drop(product);
                    consumed.fetch_add(1, Ordering::SeqCst);
                    Ok::<(), ()>(())
                },
            )
            .unwrap();
            assert_eq!(live.load(Ordering::SeqCst), 0);
            assert_eq!(consumed.load(Ordering::SeqCst), 100);
        }
    }

    /// Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: products started
    /// but not consumed never exceed `3 * jobs` (the window plus the budget
    /// beyond it), whatever the dispatch order, while the consumer is slow
    /// and the head of the task order is the slowest task.
    #[test]
    fn retained_products_stay_within_three_times_the_job_count() {
        struct Product<'a>(&'a AtomicUsize);
        impl Drop for Product<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let weights = (0..60u64).map(|i| (i * 37) % 23).collect::<Vec<_>>();
        for jobs in [2, 4, 8] {
            for dispatch in [
                None,
                Some((0..60).rev().collect::<Vec<_>>()),
                Some(heaviest_first(&weights)),
            ] {
                let live = AtomicUsize::new(0);
                let peak = AtomicUsize::new(0);
                let mut consumed = 0;
                run_ordered(
                    (0..60).collect::<Vec<usize>>(),
                    jobs,
                    dispatch,
                    |index| {
                        let now = live.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(now, Ordering::SeqCst);
                        if index == 0 {
                            std::thread::sleep(Duration::from_millis(30));
                        }
                        (index, Product(&live))
                    },
                    |(index, product)| {
                        assert_eq!(index, consumed);
                        consumed += 1;
                        std::thread::sleep(Duration::from_millis(1));
                        drop(product);
                        Ok::<(), ()>(())
                    },
                )
                .unwrap();
                assert_eq!(consumed, 60);
                assert_eq!(live.load(Ordering::SeqCst), 0);
                assert!(peak.load(Ordering::SeqCst) <= 3 * jobs);
            }
        }
    }

    /// Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: the Fluent Bit
    /// shape. Task 0 is heavy and holds the consumption frontier; task 40, the
    /// other heavy task, lies far beyond the window. Under heaviest-first
    /// dispatch it now starts while task 0 still runs (task 0 waits for it,
    /// with a timeout); under the old window it could start only after task 0
    /// was consumed, so task 0's wait timed out and the two ran back to back.
    #[test]
    fn a_heavy_task_beyond_the_window_starts_while_the_frontier_task_runs() {
        let mut weights = vec![1u64; 50];
        weights[0] = 100;
        weights[40] = 90;
        for jobs in [2, 4, 16] {
            let started = (Mutex::new(false), Condvar::new());
            let mut seen = Vec::new();
            reset_admission_trace();
            run_ordered(
                (0..50).collect::<Vec<usize>>(),
                jobs,
                Some(heaviest_first(&weights)),
                |index| {
                    let (flag, signal) = &started;
                    if index == 40 {
                        *flag.lock().unwrap() = true;
                        signal.notify_all();
                        return (index, true);
                    }
                    if index == 0 {
                        let guard = flag.lock().unwrap();
                        let (guard, _) = signal
                            .wait_timeout_while(guard, Duration::from_secs(20), |on| !*on)
                            .unwrap();
                        return (index, *guard);
                    }
                    (index, true)
                },
                |result| {
                    seen.push(result);
                    Ok::<(), ()>(())
                },
            )
            .unwrap();
            assert_eq!(
                seen.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
                (0..50).collect::<Vec<_>>()
            );
            // The phase admission may lower the job count under cgroup memory
            // pressure; one admitted job is the sequential loop, where task 0
            // runs alone by definition.
            let admitted = take_admission_trace()["phases"][0]["admitted"]
                .as_u64()
                .expect("one parallel phase was admitted");
            if admitted >= 2 {
                assert!(
                    seen[0].1,
                    "task 40 did not start while task 0 ran ({jobs} jobs)"
                );
            }
        }
    }

    /// Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: consumption order
    /// and the first error in task order are independent of the job count and
    /// of the dispatch order, starts beyond the window included.
    #[test]
    fn order_and_first_error_are_independent_of_jobs_and_dispatch() {
        let weights = (0..40u64).map(|i| (i * 13) % 11).collect::<Vec<_>>();
        let orders = [
            None,
            Some((0..40).rev().collect::<Vec<_>>()),
            Some(heaviest_first(&weights)),
            Some((0..40).map(|i| (i * 7) % 40).collect::<Vec<_>>()),
        ];
        for jobs in [1, 2, 3, 8, 16, 64] {
            for dispatch in &orders {
                let mut seen = Vec::new();
                let result = run_ordered(
                    (0..40).collect::<Vec<usize>>(),
                    jobs,
                    dispatch.clone(),
                    |task| {
                        std::thread::sleep(Duration::from_millis(weights[task]));
                        if task == 17 || task == 31 {
                            Err(task)
                        } else {
                            Ok(task * 3)
                        }
                    },
                    |result| {
                        seen.push(result?);
                        Ok(())
                    },
                );
                assert_eq!(result, Err(17));
                assert_eq!(seen, (0..17).map(|task| task * 3).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn a_consumer_panic_wakes_workers_waiting_at_the_window_boundary() {
        let outcome = catch_unwind(|| {
            run_ordered(
                (0..100).collect(),
                3,
                Some((0..100).rev().collect()),
                |index| index,
                |_| -> Result<(), ()> { panic!("consumer stopped") },
            )
        });
        assert!(outcome.is_err());
    }

    #[test]
    fn memory_planning_caps_explicit_jobs_without_claiming_a_hard_limit() {
        assert_eq!(budgeted_jobs(16, Some(7168)), Ok(3));
        assert_eq!(budgeted_jobs(16, Some(6144)), Ok(2));
        assert_eq!(budgeted_jobs(16, Some(3072)), Ok(1));
        assert_eq!(budgeted_jobs(2, Some(7168)), Ok(2));
        assert_eq!(budgeted_jobs(16, None), Ok(16));
        assert!(budgeted_jobs(16, Some(0)).is_err());
        assert!(budgeted_jobs(16, Some(3071)).is_err());
        assert_eq!(
            jobs_record(16, 3, "command_line", Some(7168))["memory_limit_enforced"],
            false
        );
        assert!(
            jobs_record(4, 4, "default", None)
                .get("memory_budget_mib")
                .is_none()
        );
    }

    /// Card W44-QUIRIN-AUDIT-PROVIDERS: flag over configuration over
    /// environment over the capped host default.
    #[test]
    fn a_configured_route_prefers_flag_then_configuration_then_environment() {
        let host = NonZeroUsize::new(32);
        let env = Some(Some("5"));
        assert_eq!(
            jobs_with_precedence_from(Some(3), Some(7), env, host),
            Ok(3)
        );
        assert_eq!(jobs_with_precedence_from(None, Some(7), env, host), Ok(7));
        assert_eq!(jobs_with_precedence_from(None, None, env, host), Ok(5));
        assert_eq!(
            jobs_with_precedence_from(None, None, None, host),
            Ok(DEFAULT_JOBS_CAP)
        );
        assert_eq!(
            jobs_with_precedence_from(None, None, None, NonZeroUsize::new(4)),
            Ok(4)
        );
        assert_eq!(jobs_with_precedence_from(Some(1), None, env, host), Ok(1));
        // A zero is an error from either source, and a bad environment value
        // is an error only when it is the source consulted.
        assert!(jobs_with_precedence_from(Some(0), Some(7), env, host).is_err());
        assert!(jobs_with_precedence_from(None, Some(0), env, host).is_err());
        assert_eq!(
            jobs_with_precedence_from(None, Some(2), Some(Some("x")), host),
            Ok(2)
        );
        assert!(jobs_with_precedence_from(None, None, Some(Some("x")), host).is_err());
    }

    #[test]
    fn job_count_prefers_the_flag_then_the_environment_then_the_capped_host() {
        let host = NonZeroUsize::new(64);
        assert_eq!(resolve_jobs_from(Some("3"), Some(Some("5")), host), Ok(3));
        assert_eq!(resolve_jobs_from(None, Some(Some("5")), host), Ok(5));
        assert_eq!(resolve_jobs_from(None, Some(Some("64")), host), Ok(64));
        assert_eq!(resolve_jobs_from(None, None, host), Ok(DEFAULT_JOBS_CAP));
        assert_eq!(resolve_jobs_from(None, None, NonZeroUsize::new(4)), Ok(4));
        assert_eq!(resolve_jobs_from(None, None, None), Ok(1));
    }

    #[test]
    fn a_malformed_job_count_is_an_error_not_a_fallback() {
        for text in ["0", "-1", "four", ""] {
            assert!(resolve_jobs_from(Some(text), None, NonZeroUsize::new(8)).is_err());
            assert!(resolve_jobs_from(None, Some(Some(text)), NonZeroUsize::new(8)).is_err());
        }
        assert!(resolve_jobs_from(None, Some(None), NonZeroUsize::new(8)).is_err());
    }

    /// Later tasks finish first (reverse sleeps), yet the consumer sees task
    /// order at every job count and every dispatch order.
    #[test]
    fn consumption_is_in_task_order_whatever_the_completion_order() {
        let tasks = (0..24).collect::<Vec<usize>>();
        let reversed = (0..24).rev().collect::<Vec<usize>>();
        for jobs in [1, 2, 4, 8, 16, 64] {
            for dispatch in [None, Some(reversed.clone())] {
                let mut seen = Vec::new();
                run_ordered(
                    tasks.clone(),
                    jobs,
                    dispatch,
                    |task| {
                        std::thread::sleep(Duration::from_millis((24 - task as u64) * 2));
                        task * 10
                    },
                    |result| {
                        seen.push(result);
                        Ok::<(), ()>(())
                    },
                )
                .unwrap();
                assert_eq!(seen, (0..24).map(|task| task * 10).collect::<Vec<_>>());
            }
        }
    }

    /// Two tasks fail; the later one fails first in wall time. The error
    /// returned is the earlier one's, nothing after it is consumed, and every
    /// result before it is.
    #[test]
    fn the_first_error_in_task_order_wins() {
        for jobs in [1, 3, 8] {
            let mut consumed = Vec::new();
            let result = run_ordered(
                (0..12).collect::<Vec<usize>>(),
                jobs,
                None,
                |task| {
                    if task == 5 {
                        std::thread::sleep(Duration::from_millis(60));
                    }
                    if task == 5 || task == 9 {
                        Err(format!("task {task} failed"))
                    } else {
                        Ok(task)
                    }
                },
                |result| {
                    let task = result?;
                    consumed.push(task);
                    Ok(())
                },
            );
            assert_eq!(result, Err("task 5 failed".to_owned()));
            assert_eq!(consumed, vec![0, 1, 2, 3, 4]);
        }
    }

    /// Once the consumer stops, no new task is started.
    #[test]
    fn no_task_starts_after_the_consumer_stops() {
        let started = AtomicUsize::new(0);
        let result = run_ordered(
            (0..1000).collect::<Vec<usize>>(),
            4,
            None,
            |task| {
                started.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(1));
                task
            },
            |task| if task == 3 { Err(()) } else { Ok(()) },
        );
        assert_eq!(result, Err(()));
        assert!(started.load(Ordering::SeqCst) < 1000);
    }

    #[test]
    fn a_worker_panic_is_raised_at_its_position_in_task_order() {
        let mut consumed = Vec::new();
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            run_ordered(
                (0..8).collect::<Vec<usize>>(),
                4,
                None,
                |task| {
                    assert!(task != 6, "task six panics");
                    task
                },
                |task| {
                    consumed.push(task);
                    Ok::<(), ()>(())
                },
            )
        }));
        assert!(outcome.is_err());
        assert_eq!(consumed, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn heaviest_first_is_a_stable_descending_permutation() {
        assert_eq!(heaviest_first(&[3, 9, 0, 9, 5]), vec![1, 3, 4, 0, 2]);
        assert_eq!(heaviest_first(&[]), Vec::<usize>::new());
    }

    #[test]
    #[should_panic(expected = "permutation")]
    fn a_dispatch_order_that_repeats_a_task_is_refused() {
        let _ = run_ordered(
            vec![1, 2, 3],
            2,
            Some(vec![0, 0, 1]),
            |task| task,
            |_| Ok::<(), ()>(()),
        );
    }
}
