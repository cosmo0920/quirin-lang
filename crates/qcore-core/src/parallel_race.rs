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

//! Semantic kernel for `c.parallel.race.v1` — master-worker data-race and
//! cross-thread use-after-free checking over `quant #parallel` contracts.
//!
//! Mirrors `proof/QCore/ParallelRace.lean`.
//!
//! Four-value verdict composition (`Safe < Unknown < Unsafe`, §L21.2):
//! - `Safe`: every concurrent access to a `quant #parallel` root is discharged
//!   by a declared `guarded_by` mutex in `must_held`, `immutable` read-only
//!   discipline, or `thread_confined` ownership with a checked join before
//!   master reuse/free, and no concurrent path has unmodeled control/aliasing.
//! - `Unsafe`: a validated reachable violation (unguarded access to a
//!   `guarded_by` field, write to an `immutable` field, master access to a
//!   `thread_confined` object before join, free/destroy before checked join,
//!   or an unsynchronized concurrent read/write or write/write conflict).
//! - `Unknown`: fail-closed on unmodeled control flow (`goto`, uncontracted
//!   indirect call, unreadable lock expression, or missing discipline on a
//!   concurrently accessed root without a proved conflict).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Verdict for `c.parallel.race.v1` (`Safe < Unknown < Unsafe`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParallelVerdict {
    Safe,
    Unknown,
    Unsafe,
}

impl ParallelVerdict {
    #[must_use]
    pub fn join(self, other: Self) -> Self {
        if self >= other { self } else { other }
    }
}

/// Read vs. write access kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccessKind {
    Read,
    Write,
}

/// One field access on a tracked root inside a function body.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FieldAccess {
    pub function: String,
    pub line: usize,
    pub root: String,
    /// Declared receiver struct/typedef type name when known (e.g.
    /// `"struct reload_ctx"` or `"struct flb_chunk_pipeline_context"`). Two
    /// accesses with distinct known owner types cannot alias.
    pub owner_type: Option<String>,
    pub field: String,
    pub kind: AccessKind,
    /// Lock field names guaranteed to be held on every path reaching this site.
    pub must_held_locks: BTreeSet<String>,
    /// True if this access occurs after a spawn of `root` on the master thread
    /// and before a checked join of that spawned worker.
    pub after_spawn_before_join: bool,
    /// Worker entry functions that are still concurrently live on `root` at
    /// this master access site (i.e. spawned on `root` and not yet joined on
    /// every path). When empty on a post-spawn access, falls back to all
    /// entries spawned by the enclosing master function (fail-closed).
    pub live_worker_entries: BTreeSet<String>,
    /// True if `root` is a formal parameter (or alias of one) or a spawned
    /// shared argument root (as opposed to an unrelated local variable).
    pub is_shared_root: bool,
    /// Channel/pipe handles on which a one-shot non-loop send occurs strictly
    /// after this access (and no send on that channel occurred before it).
    pub before_send_channels: BTreeSet<String>,
    /// Channel/pipe handles on which a receive is guaranteed to have executed
    /// on every path reaching this access.
    pub must_received_channels: BTreeSet<String>,
}

fn owner_types_may_alias(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(ta), Some(tb)) => ta == tb,
        _ => true,
    }
}

/// One thread-spawn site (`pthread_create`, `flb_worker_create`, etc.).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SpawnSite {
    pub caller: String,
    pub line: usize,
    pub entry_function: String,
    pub arg_root: String,
    pub thread_id: Option<String>,
    /// True when the spawn occurs inside a loop (multiple concurrent workers
    /// of the same entry may run simultaneously).
    pub in_loop: bool,
    /// True when each loop iteration passes a disjoint indexed slot
    /// (e.g. `&runtime->workers[i]`), so sibling workers do not alias each
    /// other's per-slot fields.
    pub arg_is_indexed_slot: bool,
    /// True when the thread is created detached (e.g. via
    /// `pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED)`).
    pub detached: bool,
}

/// One free/destroy site on a tracked root.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReleaseSite {
    pub function: String,
    pub line: usize,
    pub target: String,
    /// Thread IDs proved joined on every path reaching this release.
    pub checked_joined: BTreeSet<String>,
    /// True if a spawn of `target` happened earlier in this function.
    pub after_spawn: bool,
}

/// Synchronization discipline declared for a field or root via `quant #parallel`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParallelDiscipline {
    /// `quant #parallel guarded_by #ARG.FIELD, #ARG.LOCK;`
    GuardedBy { field: String, lock_field: String },
    /// `quant #parallel immutable #ARG.FIELD;`
    Immutable { field: String },
    /// `quant #parallel thread_confined #ARG;`
    ThreadConfined,
}

/// One registered POSIX signal handler (`signal(SIG, handler)` / `sigaction`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SignalRegistration {
    pub signal_name: String,
    pub handler: String,
    pub line: usize,
}

/// One direct function call site recorded for async-signal-safety reachability.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SignalCallSite {
    pub callee: String,
    pub line: usize,
}

/// A member access whose base the extractor does not resolve to a variable:
/// `((T *) p)->f`, `p[0].f`, `g(p)->f`, `(c ? p : q)->f`, `p->a->f` (card
/// UNREAD-MEMBER-SPELLINGS). It names no root, so it proves nothing about the
/// path it stands on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnreadAccess {
    pub line: usize,
    pub field: String,
    pub kind: AccessKind,
    /// The base names a shared root, or holds a call whose result may be one.
    pub may_be_shared: bool,
    /// The declared types of the variables and casts in the base; empty when
    /// one is not known or a call stands in it.
    pub owner_types: BTreeSet<String>,
    /// A worker that may share the base is live here (master side).
    pub after_spawn_before_join: bool,
    /// Locks guaranteed held on every path reaching this unread access.
    pub must_held_locks: BTreeSet<String>,
}

/// Where an [`UnreadAccess`] stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnreadPosition {
    /// The body of a spawned worker entry.
    WorkerEntry,
    /// A function a worker reaches; `checked` when an access there is checked
    /// at all: several workers may run it and the base may reach the context
    /// they share, or a discipline names the member.
    Helper { checked: bool },
    /// The function that spawns the worker.
    Master,
}

/// Whether an unread access refuses the report: `QCore.ParallelRace.unreadRefuses`.
#[must_use]
pub const fn unread_refuses(
    position: UnreadPosition,
    may_be_shared: bool,
    after_spawn_before_join: bool,
) -> bool {
    match position {
        UnreadPosition::WorkerEntry => may_be_shared,
        UnreadPosition::Helper { checked } => may_be_shared && checked,
        UnreadPosition::Master => after_spawn_before_join,
    }
}

/// Whether a read-only unread access to an unguarded field with zero writers
/// across all analyzed units is exempt from refusal
/// (`QCore.ParallelRace.unreadReadOnlyExempt`): two concurrent reads with no
/// writer and no `guarded_by` discipline cannot data-race.
#[must_use]
pub const fn unread_read_only_field_exempt(
    is_write: bool,
    guarded_by_discipline: bool,
    field_has_any_writer: bool,
) -> bool {
    !is_write && !guarded_by_discipline && !field_has_any_writer
}

/// Whether an unlocked write to potentially shared state from a detached thread
/// is immediately `Unsafe` (`QCore.ParallelRace.detachedUnlockedWriteUnsafe`):
/// a detached thread has no join edge back to its spawner, so an unlocked write
/// to shared state cannot be ordered by join-based custody.
#[must_use]
pub const fn detached_unlocked_write_unsafe(
    is_detached: bool,
    is_write: bool,
    may_be_shared: bool,
    has_lock: bool,
) -> bool {
    is_detached && is_write && may_be_shared && !has_lock
}

/// Whether re-initializing a file-scope `pthread_mutex_t` outside `main` is
/// `Unsafe` (`QCore.ParallelRace.globalMutexReinitUnsafe`): calling
/// `pthread_mutex_init` on an already-initialized/in-use global mutex is
/// undefined behavior in POSIX.
#[must_use]
pub const fn global_mutex_reinit_unsafe(is_global_mutex: bool, is_main: bool) -> bool {
    is_global_mutex && !is_main
}

/// Whether two concurrent accesses to a file-scope global (with at least one
/// write and no common lock) are `Unsafe`
/// (`QCore.ParallelRace.unsynchronizedGlobalWriteUnsafe`).
#[must_use]
pub const fn unsynchronized_global_write_unsafe(
    concurrent: bool,
    has_write: bool,
    common_lock: bool,
) -> bool {
    concurrent && has_write && !common_lock
}

/// One refusal for the unread accesses of a function that `refuses` selects.
fn unread_diagnostic(
    summary: &ParallelFunctionSummary,
    refuses: impl Fn(&UnreadAccess) -> bool,
) -> Option<ParallelDiagnostic> {
    let mut refused = summary
        .unread_accesses
        .iter()
        .filter(|unread| refuses(unread));
    let first = refused.next()?;
    let others = refused.count();
    let more = if others == 0 {
        String::new()
    } else {
        format!(", and {others} more in this function")
    };
    Some(ParallelDiagnostic {
        function: summary.function.clone(),
        unit_path: summary.unit_path.clone(),
        line: first.line,
        verdict: ParallelVerdict::Unknown,
        severity: None,
        kind: ParallelDiagnosticKind::Unmodeled {
            reason: format!(
                "access to member `{}` through an unread base at line {}{more}",
                first.field, first.line
            ),
        },
    })
}

/// Per-function parallel-race summary extracted from one C function body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParallelFunctionSummary {
    pub function: String,
    pub unit_path: String,
    pub formal_params: Vec<String>,
    pub spawns: Vec<SpawnSite>,
    pub direct_calls: BTreeSet<String>,
    /// Direct call sites with line numbers for transitive signal-handler reachability.
    pub all_call_sites: Vec<SignalCallSite>,
    /// Signal handler registrations discovered in this function (`signal(SIG, fn)`).
    pub signal_registrations: Vec<SignalRegistration>,
    /// Per-signal reachable call sites when this function dispatches on its
    /// signal parameter via `switch (sig)` with early returns.
    pub signal_arm_calls: BTreeMap<String, Vec<SignalCallSite>>,
    /// Per-signal terminal crash-reporting path evidence when this function
    /// dispatches on its signal parameter via `switch (sig)`. `true` only when
    /// the arm ends in process termination (e.g. `abort()`, `_exit()`, `_Exit()`,
    /// `exit()`, or `raise()`) without returning or `longjmp`/`siglongjmp`.
    pub signal_arm_terminal: BTreeMap<String, bool>,
    /// True when the entire handler body unconditionally terminates the process
    /// without returning or `longjmp`/`siglongjmp`.
    pub handler_terminates: bool,
    /// Indirect member callback calls (`x->FIELD(...)` or `x.FIELD(...)`),
    /// stored as `(field_name, line)`. Resolved against program-wide callback
    /// registrations; any call with zero resolved targets stays `Unknown`.
    pub callback_calls: Vec<(String, usize)>,
    /// Function pointers stored into struct fields (`x->FIELD = fn;` or
    /// `.FIELD = fn`), mapped as `field_name -> { fn_name }`.
    pub callback_registrations: BTreeMap<String, BTreeSet<String>>,
    /// Struct callback fields assigned from an explicitly contracted external
    /// API symbol (e.g. `GetProcAddress(winmm, "timeBeginPeriod")`).
    pub contracted_external_callbacks: BTreeSet<String>,
    /// Struct/typedef names of formal parameters and direct parameter aliases
    /// in this function (used to distinguish shared worker context from local
    /// stack structs when checking transitive helper functions).
    pub shared_param_types: BTreeSet<String>,
    /// Intersection of `must_held` locks held at every direct call site to
    /// `callee` inside this function (propagated into helper functions).
    pub call_site_locks: BTreeMap<String, BTreeSet<String>>,
    pub accesses: Vec<FieldAccess>,
    /// Member accesses through a base that is no variable (fail-closed).
    pub unread_accesses: BTreeSet<UnreadAccess>,
    pub releases: Vec<ReleaseSite>,
    /// Non-loop channel/pipe sends performed by this function (`channel -> count`).
    pub sent_channels: BTreeMap<String, usize>,
    /// Channel/pipe handles sent inside a loop in this function (disqualified
    /// from one-shot happens-before ordering).
    pub loop_sent_channels: BTreeSet<String>,
    /// Channel handle aliases declared by `mk_event_channel_create` /
    /// `mk_event_add` (`(alias, target)`).
    pub channel_aliases: Vec<(String, String)>,
    /// File-scope `pthread_mutex_t` re-initialization sites `(mutex_name, line)`
    /// inside a non-`main` function (POSIX UB when invoked concurrently or
    /// multiple times).
    pub global_mutex_reinits: Vec<(String, usize)>,
    pub unmodeled_reasons: BTreeSet<String>,
}

/// Classification of a parallel-race diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParallelDiagnosticKind {
    /// Access to a `guarded_by` field without the required lock in `must_held`.
    UnguardedAccess {
        field: String,
        required_lock: String,
        kind: AccessKind,
    },
    /// Write to an `immutable` field on a concurrent path.
    ImmutableWrite { field: String },
    /// Master thread accessed a `thread_confined` root after spawn before join.
    ConfinedMasterAccess { field: String, kind: AccessKind },
    /// Master thread freed/destroyed a `quant #parallel` root before joining
    /// its spawned worker.
    FreeBeforeJoin { target: String },
    /// Unsynchronized concurrent read/write or write/write on an unconstrained
    /// field across threads with disjoint `must_held` locks.
    UnsynchronizedRace {
        field: String,
        other_function: String,
        other_line: usize,
    },
    /// Registered signal handler reaches a non-async-signal-safe call
    /// (re-entrant lock self-deadlock hazard, POSIX `signal-safety(7)`).
    AsyncSignalUnsafeCall {
        signal_name: String,
        callee: String,
        call_chain: Vec<String>,
        terminal_crash_path: bool,
    },
    /// Detached worker thread performs an unlocked write to shared state
    /// without a join edge or mutex custody.
    DetachedThreadUnsynchronizedWrite { field: String, spawner: String },
    /// Non-`main` function calls `pthread_mutex_init` on a file-scope
    /// `pthread_mutex_t`, risking re-initialization of a live mutex.
    GlobalMutexReinit { mutex: String },
    /// Fail-closed refusal (`Unknown`).
    Unmodeled { reason: String },
}

/// Categorical operational severity attached to `Unsafe` diagnostics.
///
/// Independent of the four-value verdict lattice (`Safe < Pending < Unknown < Unsafe`):
/// severity never alters proof outcomes, verdict composition, or safety coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnsafeSeverity {
    Low,
    Medium,
    High,
    Critical,
}

impl UnsafeSeverity {
    /// Canonical display label (`"Low"`, `"Medium"`, `"High"`, `"Critical"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Critical => "Critical",
        }
    }

    /// Parse a CLI severity threshold (`low | medium | high | critical`, case-insensitive).
    pub fn parse_cli(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            "critical" => Ok(Self::Critical),
            other => Err(format!(
                "invalid severity `{other}` (expected one of: low, medium, high, critical)"
            )),
        }
    }

    /// Returns `true` when an `Unsafe` diagnostic with `severity` meets or exceeds
    /// `threshold`. Unclassified `Unsafe` findings (`None`) always block.
    #[must_use]
    pub fn meets_threshold(severity: Option<Self>, threshold: Self) -> bool {
        match severity {
            None => true,
            Some(level) => level >= threshold,
        }
    }
}

/// Returns `true` for POSIX fatal synchronous crash signals whose default
/// disposition is abnormal termination with core dump.
#[must_use]
pub fn is_fatal_crash_signal(signal_name: &str) -> bool {
    matches!(
        signal_name,
        "SIGSEGV" | "SIGFPE" | "SIGBUS" | "SIGILL" | "SIGABRT" | "SIGSYS"
    )
}

/// Deterministic severity classification for `AsyncSignalUnsafeCall` findings.
///
/// Signal identity alone never lowers severity: `Medium` is assigned only when
/// `signal_name` is a fatal crash signal AND `terminal_crash_path` is confirmed.
/// Operational signals (`SIGHUP`, `SIGCONT`, `SIGTERM`, `SIGINT`), recovery
/// paths, and unrecognized or ambiguous contexts default to `High`.
#[must_use]
pub fn classify_async_signal_severity(
    signal_name: &str,
    terminal_crash_path: bool,
) -> UnsafeSeverity {
    if is_fatal_crash_signal(signal_name) && terminal_crash_path {
        UnsafeSeverity::Medium
    } else {
        UnsafeSeverity::High
    }
}

/// Severity count breakdown across a [`ParallelAuditReport`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParallelSeverityBreakdown {
    pub total_unsafe: usize,
    pub critical: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub unclassified: usize,
    pub unknown: usize,
}

/// One diagnostic emitted by `check_parallel_program`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParallelDiagnostic {
    pub function: String,
    pub unit_path: String,
    pub line: usize,
    pub verdict: ParallelVerdict,
    pub severity: Option<UnsafeSeverity>,
    pub kind: ParallelDiagnosticKind,
}

/// Complete parallel-race audit result over a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParallelAuditReport {
    pub verdict: ParallelVerdict,
    pub worker_entries: BTreeSet<String>,
    pub checked_functions: usize,
    pub diagnostics: Vec<ParallelDiagnostic>,
}

impl ParallelAuditReport {
    /// Count `Unsafe` findings by severity level and `Unknown` findings.
    #[must_use]
    pub fn severity_breakdown(&self) -> ParallelSeverityBreakdown {
        let mut counts = ParallelSeverityBreakdown::default();
        for diag in &self.diagnostics {
            match diag.verdict {
                ParallelVerdict::Unsafe => {
                    counts.total_unsafe += 1;
                    match diag.severity {
                        Some(UnsafeSeverity::Critical) => counts.critical += 1,
                        Some(UnsafeSeverity::High) => counts.high += 1,
                        Some(UnsafeSeverity::Medium) => counts.medium += 1,
                        Some(UnsafeSeverity::Low) => counts.low += 1,
                        None => counts.unclassified += 1,
                    }
                }
                ParallelVerdict::Unknown => counts.unknown += 1,
                ParallelVerdict::Safe => {}
            }
        }
        counts
    }

    /// Number of `Unsafe` findings that block CI at `threshold`.
    /// Unclassified `Unsafe` findings (`severity == None`) always block.
    #[must_use]
    pub fn blocking_unsafe_count(&self, threshold: UnsafeSeverity) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| {
                d.verdict == ParallelVerdict::Unsafe
                    && UnsafeSeverity::meets_threshold(d.severity, threshold)
            })
            .count()
    }
}

/// Check a program's `ParallelFunctionSummary` table against declared
/// `ParallelDiscipline`s (keyed by worker entry or function name).
#[must_use]
pub fn check_parallel_program(
    summaries: &BTreeMap<String, ParallelFunctionSummary>,
    disciplines: &BTreeMap<String, Vec<ParallelDiscipline>>,
) -> ParallelAuditReport {
    let mut diagnostics = Vec::new();
    let mut verdict = ParallelVerdict::Safe;

    // 0. Aggregate program-wide member callback registrations (only keeping
    //    targets whose function body exists in `summaries`), plus fields
    //    explicitly bound to contracted external OS APIs.
    let mut callback_targets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut contracted_callback_fields: BTreeSet<String> = BTreeSet::new();
    for summary in summaries.values() {
        contracted_callback_fields.extend(summary.contracted_external_callbacks.iter().cloned());
        for (field, funcs) in &summary.callback_registrations {
            for target in funcs {
                if summaries.contains_key(target) {
                    callback_targets
                        .entry(field.clone())
                        .or_default()
                        .insert(target.clone());
                }
            }
        }
    }

    // 1. Collect all spawn sites and determine worker-reachable functions.
    let mut spawns: Vec<&SpawnSite> = Vec::new();
    for summary in summaries.values() {
        for spawn in &summary.spawns {
            // Avoid duplicating a single-worker flagged-descriptor spawn when an
            // explicit worker dispatcher (e.g. `input_thread`) in the audited unit
            // set already invokes that callback via `callback_calls`.
            if spawn.caller.starts_with("__descriptor_flagged_worker__::")
                && summaries.values().any(|s| {
                    s.callback_calls.iter().any(|(field, _)| {
                        callback_targets
                            .get(field)
                            .is_some_and(|targets| targets.contains(&spawn.entry_function))
                    })
                })
            {
                continue;
            }
            spawns.push(spawn);
        }
    }

    let mut worker_entries: BTreeSet<String> = BTreeSet::new();
    // Map each worker-reachable function -> set of worker entry roots that reach it.
    let mut worker_reachable: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Map each entry -> whether multiple concurrent instances can run (loop spawn or >1 spawn).
    let mut entry_spawn_count: BTreeMap<String, usize> = BTreeMap::new();
    let mut entry_multi: BTreeSet<String> = BTreeSet::new();
    // Map each detached worker entry -> spawner function name.
    let mut detached_entries: BTreeMap<String, String> = BTreeMap::new();

    // Map each worker-reachable function -> intersection of caller-held locks
    // across all reaching call paths from worker entries (empty for entries).
    let mut propagated_locks: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for spawn in &spawns {
        worker_entries.insert(spawn.entry_function.clone());
        if spawn.detached {
            detached_entries
                .entry(spawn.entry_function.clone())
                .or_insert_with(|| spawn.caller.clone());
        }
        let count = entry_spawn_count
            .entry(spawn.entry_function.clone())
            .or_insert(0);
        *count += 1;
        if (spawn.in_loop && !spawn.arg_is_indexed_slot) || *count > 1 {
            entry_multi.insert(spawn.entry_function.clone());
        }
        // BFS from entry_function over direct_calls and resolved callback_calls,
        // intersecting caller-held locksets along incoming edges.
        let mut queue: VecDeque<(String, BTreeSet<String>)> = VecDeque::new();
        queue.push_back((spawn.entry_function.clone(), BTreeSet::new()));
        let mut visited = BTreeSet::new();
        while let Some((func, incoming_locks)) = queue.pop_front() {
            worker_reachable
                .entry(func.clone())
                .or_default()
                .insert(spawn.entry_function.clone());
            propagated_locks
                .entry(func.clone())
                .and_modify(|existing| {
                    existing.retain(|l| incoming_locks.contains(l));
                })
                .or_insert_with(|| incoming_locks.clone());
            if !visited.insert(func.clone()) {
                continue;
            }
            if let Some(summary) = summaries.get(&func) {
                for callee in &summary.direct_calls {
                    let mut edge_locks = incoming_locks.clone();
                    if let Some(site_locks) = summary.call_site_locks.get(callee) {
                        edge_locks.extend(site_locks.iter().cloned());
                    }
                    if !visited.contains(callee) {
                        queue.push_back((callee.clone(), edge_locks));
                    } else if let Some(existing) = propagated_locks.get_mut(callee) {
                        existing.retain(|l| edge_locks.contains(l));
                    }
                }
                for (field, _) in &summary.callback_calls {
                    if let Some(targets) = callback_targets.get(field) {
                        for target in targets {
                            if !visited.contains(target) {
                                queue.push_back((target.clone(), BTreeSet::new()));
                            }
                        }
                    }
                }
            }
        }
    }

    // Helper: collect all disciplines applying to a worker entry (or function).
    let disciplines_for =
        |func: &str, entries: Option<&BTreeSet<String>>| -> Vec<ParallelDiscipline> {
            let mut out = Vec::new();
            if let Some(d) = disciplines.get(func) {
                out.extend(d.iter().cloned());
            }
            if let Some(entries) = entries {
                for entry in entries {
                    if let Some(d) = disciplines.get(entry) {
                        out.extend(d.iter().cloned());
                    }
                }
            }
            out
        };

    // 2. Check worker-reachable functions (unmodeled + guarded_by + immutable).
    #[allow(clippy::type_complexity)]
    let mut worker_accesses_by_field: BTreeMap<
        String,
        Vec<(&FieldAccess, BTreeSet<String>, BTreeSet<String>)>,
    > = BTreeMap::new();
    let mut master_post_spawn_accesses_by_field: BTreeMap<
        String,
        Vec<(&FieldAccess, BTreeSet<String>)>,
    > = BTreeMap::new();

    // Determine which master functions spawn a thread_confined worker.
    let mut master_spawners: BTreeMap<String, Vec<&SpawnSite>> = BTreeMap::new();
    for spawn in &spawns {
        master_spawners
            .entry(spawn.caller.clone())
            .or_default()
            .push(spawn);
    }

    let mut checked_functions = BTreeSet::new();

    // 1b. Check file-scope global `pthread_mutex_init` re-initialization hazards.
    for summary in summaries.values() {
        if summary.global_mutex_reinits.is_empty() {
            continue;
        }
        checked_functions.insert(summary.function.clone());
        for (mutex, line) in &summary.global_mutex_reinits {
            if global_mutex_reinit_unsafe(true, summary.function == "main") {
                verdict = verdict.join(ParallelVerdict::Unsafe);
                diagnostics.push(ParallelDiagnostic {
                    function: summary.function.clone(),
                    unit_path: summary.unit_path.clone(),
                    line: *line,
                    verdict: ParallelVerdict::Unsafe,
                    severity: None,
                    kind: ParallelDiagnosticKind::GlobalMutexReinit {
                        mutex: mutex.clone(),
                    },
                });
            }
        }
    }

    for (func, entries) in &worker_reachable {
        let is_worker_entry = worker_entries.contains(func);
        let Some(summary) = summaries.get(func) else {
            if is_worker_entry {
                checked_functions.insert(func.clone());
                verdict = verdict.join(ParallelVerdict::Unknown);
                diagnostics.push(ParallelDiagnostic {
                    function: func.clone(),
                    unit_path: String::new(),
                    line: 0,
                    verdict: ParallelVerdict::Unknown,
                    severity: None,
                    kind: ParallelDiagnosticKind::Unmodeled {
                        reason: format!(
                            "spawned worker entry `{func}` has no body in the audited translation units"
                        ),
                    },
                });
            }
            continue;
        };
        checked_functions.insert(func.clone());

        if is_worker_entry {
            for reason in &summary.unmodeled_reasons {
                verdict = verdict.join(ParallelVerdict::Unknown);
                diagnostics.push(ParallelDiagnostic {
                    function: summary.function.clone(),
                    unit_path: summary.unit_path.clone(),
                    line: 0,
                    verdict: ParallelVerdict::Unknown,
                    severity: None,
                    kind: ParallelDiagnosticKind::Unmodeled {
                        reason: reason.clone(),
                    },
                });
            }
            for (field, line) in &summary.callback_calls {
                if !callback_targets.contains_key(field)
                    && !contracted_callback_fields.contains(field)
                {
                    verdict = verdict.join(ParallelVerdict::Unknown);
                    diagnostics.push(ParallelDiagnostic {
                        function: summary.function.clone(),
                        unit_path: summary.unit_path.clone(),
                        line: *line,
                        verdict: ParallelVerdict::Unknown,
                        severity: None,
                        kind: ParallelDiagnosticKind::Unmodeled {
                            reason: format!(
                                "unresolved member callback call `{field}` at line {line}"
                            ),
                        },
                    });
                }
            }
        }

        let active = disciplines_for(func, Some(entries));
        let shared_types: BTreeSet<&String> = entries
            .iter()
            .filter(|entry| entry_multi.contains(*entry))
            .filter_map(|entry| summaries.get(entry))
            .flat_map(|entry| &entry.shared_param_types)
            .collect();
        let several = entries.iter().any(|entry| entry_multi.contains(entry));
        let written_fields: BTreeSet<&str> = summaries
            .values()
            .flat_map(|s| {
                s.accesses
                    .iter()
                    .filter(|a| a.kind == AccessKind::Write)
                    .map(|a| a.field.as_str())
                    .chain(
                        s.unread_accesses
                            .iter()
                            .filter(|u| u.kind == AccessKind::Write)
                            .map(|u| u.field.as_str()),
                    )
            })
            .collect();
        let detached_spawner = entries.iter().find_map(|e| detached_entries.get(e));
        if let Some(spawner) = detached_spawner {
            for unread in &summary.unread_accesses {
                let mut effective_locks = unread.must_held_locks.clone();
                if let Some(caller_locks) = propagated_locks.get(func) {
                    effective_locks.extend(caller_locks.iter().cloned());
                }
                if detached_unlocked_write_unsafe(
                    true,
                    unread.kind == AccessKind::Write,
                    unread.may_be_shared,
                    !effective_locks.is_empty(),
                ) {
                    verdict = verdict.join(ParallelVerdict::Unsafe);
                    diagnostics.push(ParallelDiagnostic {
                        function: summary.function.clone(),
                        unit_path: summary.unit_path.clone(),
                        line: unread.line,
                        verdict: ParallelVerdict::Unsafe,
                        severity: None,
                        kind: ParallelDiagnosticKind::DetachedThreadUnsynchronizedWrite {
                            field: unread.field.clone(),
                            spawner: spawner.clone(),
                        },
                    });
                }
            }
        }
        let unread = unread_diagnostic(summary, |unread| {
            let mut effective_locks = unread.must_held_locks.clone();
            if let Some(caller_locks) = propagated_locks.get(func) {
                effective_locks.extend(caller_locks.iter().cloned());
            }
            if detached_spawner.is_some()
                && detached_unlocked_write_unsafe(
                    true,
                    unread.kind == AccessKind::Write,
                    unread.may_be_shared,
                    !effective_locks.is_empty(),
                )
            {
                return false;
            }
            let guarded_by_discipline = active.iter().any(|discipline| {
                matches!(
                    discipline,
                    ParallelDiscipline::GuardedBy { field, .. } if *field == unread.field
                )
            });
            if unread_read_only_field_exempt(
                unread.kind == AccessKind::Write,
                guarded_by_discipline,
                written_fields.contains(unread.field.as_str()),
            ) {
                return false;
            }
            let position = if is_worker_entry {
                UnreadPosition::WorkerEntry
            } else {
                let reaches_context = unread.owner_types.is_empty()
                    || unread
                        .owner_types
                        .iter()
                        .any(|ty| shared_types.contains(ty));
                UnreadPosition::Helper {
                    checked: several && reaches_context
                        || active.iter().any(|discipline| {
                            matches!(discipline,
                                ParallelDiscipline::GuardedBy { field, .. }
                                | ParallelDiscipline::Immutable { field }
                                    if *field == unread.field)
                        }),
                }
            };
            unread_refuses(
                position,
                unread.may_be_shared,
                unread.after_spawn_before_join,
            )
        });
        if let Some(diagnostic) = unread {
            verdict = verdict.join(ParallelVerdict::Unknown);
            diagnostics.push(diagnostic);
        }
        for access in &summary.accesses {
            if !access.is_shared_root {
                continue;
            }
            let mut covered_by_discipline = false;
            for disc in &active {
                match disc {
                    ParallelDiscipline::GuardedBy { field, lock_field }
                        if *field == access.field =>
                    {
                        covered_by_discipline = true;
                        if !access.must_held_locks.contains(lock_field) {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::UnguardedAccess {
                                    field: access.field.clone(),
                                    required_lock: lock_field.clone(),
                                    kind: access.kind,
                                },
                            });
                        }
                    }
                    ParallelDiscipline::Immutable { field } if *field == access.field => {
                        covered_by_discipline = true;
                        if access.kind == AccessKind::Write {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::ImmutableWrite {
                                    field: access.field.clone(),
                                },
                            });
                        }
                    }
                    ParallelDiscipline::ThreadConfined => {
                        covered_by_discipline = true;
                    }
                    _ => {}
                }
            }
            if !covered_by_discipline {
                let mut effective_locks = access.must_held_locks.clone();
                if let Some(caller_locks) = propagated_locks.get(func) {
                    effective_locks.extend(caller_locks.iter().cloned());
                }
                if let Some(spawner) = detached_spawner
                    && detached_unlocked_write_unsafe(
                        true,
                        access.kind == AccessKind::Write,
                        access.is_shared_root,
                        !effective_locks.is_empty(),
                    )
                {
                    verdict = verdict.join(ParallelVerdict::Unsafe);
                    diagnostics.push(ParallelDiagnostic {
                        function: summary.function.clone(),
                        unit_path: summary.unit_path.clone(),
                        line: access.line,
                        verdict: ParallelVerdict::Unsafe,
                        severity: None,
                        kind: ParallelDiagnosticKind::DetachedThreadUnsynchronizedWrite {
                            field: access.field.clone(),
                            spawner: spawner.clone(),
                        },
                    });
                }
                let is_file_global = access.owner_type.as_deref() == Some("__global__");
                let helper_touches_shared_context = !is_worker_entry
                    && entries.iter().any(|e| entry_multi.contains(e))
                    && access.owner_type.as_deref().is_some_and(|ot| {
                        entries.iter().any(|entry| {
                            entry_multi.contains(entry)
                                && summaries
                                    .get(entry)
                                    .is_some_and(|es| es.shared_param_types.contains(ot))
                        })
                    });
                if is_worker_entry || helper_touches_shared_context || is_file_global {
                    worker_accesses_by_field
                        .entry(access.field.clone())
                        .or_default()
                        .push((access, entries.clone(), effective_locks));
                }
            }
        }
    }

    // 3. Check master spawner functions (post-spawn accesses & releases before join).
    for (caller, caller_spawns) in &master_spawners {
        checked_functions.insert(caller.clone());
        let Some(summary) = summaries.get(caller) else {
            continue;
        };

        for reason in &summary.unmodeled_reasons {
            verdict = verdict.join(ParallelVerdict::Unknown);
            diagnostics.push(ParallelDiagnostic {
                function: summary.function.clone(),
                unit_path: summary.unit_path.clone(),
                line: 0,
                verdict: ParallelVerdict::Unknown,
                severity: None,
                kind: ParallelDiagnosticKind::Unmodeled {
                    reason: reason.clone(),
                },
            });
        }

        let master_written_fields: BTreeSet<&str> = summaries
            .values()
            .flat_map(|s| {
                s.accesses
                    .iter()
                    .filter(|a| a.kind == AccessKind::Write)
                    .map(|a| a.field.as_str())
                    .chain(
                        s.unread_accesses
                            .iter()
                            .filter(|u| u.kind == AccessKind::Write)
                            .map(|u| u.field.as_str()),
                    )
            })
            .collect();
        if let Some(diagnostic) = unread_diagnostic(summary, |unread| {
            if unread_read_only_field_exempt(
                unread.kind == AccessKind::Write,
                false,
                master_written_fields.contains(unread.field.as_str()),
            ) {
                return false;
            }
            unread_refuses(
                UnreadPosition::Master,
                unread.may_be_shared,
                unread.after_spawn_before_join,
            )
        }) {
            verdict = verdict.join(ParallelVerdict::Unknown);
            diagnostics.push(diagnostic);
        }

        let spawned_entries: BTreeSet<String> = caller_spawns
            .iter()
            .map(|s| s.entry_function.clone())
            .collect();
        let active = disciplines_for(caller, Some(&spawned_entries));
        let is_confined = active
            .iter()
            .any(|d| matches!(d, ParallelDiscipline::ThreadConfined));

        for access in &summary.accesses {
            if !access.after_spawn_before_join {
                continue;
            }
            if is_confined {
                verdict = verdict.join(ParallelVerdict::Unsafe);
                diagnostics.push(ParallelDiagnostic {
                    function: summary.function.clone(),
                    unit_path: summary.unit_path.clone(),
                    line: access.line,
                    verdict: ParallelVerdict::Unsafe,
                    severity: None,
                    kind: ParallelDiagnosticKind::ConfinedMasterAccess {
                        field: access.field.clone(),
                        kind: access.kind,
                    },
                });
                continue;
            }
            let mut covered = false;
            for disc in &active {
                match disc {
                    ParallelDiscipline::GuardedBy { field, lock_field }
                        if *field == access.field =>
                    {
                        covered = true;
                        if !access.must_held_locks.contains(lock_field) {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::UnguardedAccess {
                                    field: access.field.clone(),
                                    required_lock: lock_field.clone(),
                                    kind: access.kind,
                                },
                            });
                        }
                    }
                    ParallelDiscipline::Immutable { field } if *field == access.field => {
                        covered = true;
                        if access.kind == AccessKind::Write {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::ImmutableWrite {
                                    field: access.field.clone(),
                                },
                            });
                        }
                    }
                    _ => {}
                }
            }
            if !covered {
                let live_entries = if !access.live_worker_entries.is_empty() {
                    access.live_worker_entries.clone()
                } else {
                    spawned_entries.clone()
                };
                master_post_spawn_accesses_by_field
                    .entry(access.field.clone())
                    .or_default()
                    .push((access, live_entries));
            }
        }

        // Join-before-free check on every release of a spawned arg_root.
        for release in &summary.releases {
            if !release.after_spawn {
                continue;
            }
            for spawn in caller_spawns {
                if spawn.arg_root != release.target {
                    continue;
                }
                let joined = spawn
                    .thread_id
                    .as_ref()
                    .is_some_and(|tid| release.checked_joined.contains(tid));
                if !joined {
                    verdict = verdict.join(ParallelVerdict::Unsafe);
                    diagnostics.push(ParallelDiagnostic {
                        function: summary.function.clone(),
                        unit_path: summary.unit_path.clone(),
                        line: release.line,
                        verdict: ParallelVerdict::Unsafe,
                        severity: None,
                        kind: ParallelDiagnosticKind::FreeBeforeJoin {
                            target: release.target.clone(),
                        },
                    });
                }
            }
        }
    }

    // 3b. Build canonical channel equivalence classes from `channel_aliases`
    //     and disqualify any channel sent inside a loop, sent more than once,
    //     or sent by a multi-instance worker (fail-closed one-shot HB soundness).
    let channel_canon_map = build_channel_canon_map(summaries);
    let canon_ch = |ch: &str| -> String {
        channel_canon_map
            .get(ch)
            .cloned()
            .unwrap_or_else(|| ch.to_owned())
    };
    let mut total_channel_sends: BTreeMap<String, usize> = BTreeMap::new();
    let mut disqualified_channels: BTreeSet<String> = BTreeSet::new();
    for (func, summary) in summaries {
        for ch in &summary.loop_sent_channels {
            disqualified_channels.insert(canon_ch(ch));
        }
        let is_multi_worker_func = worker_reachable
            .get(func)
            .is_some_and(|entries| entries.iter().any(|e| entry_multi.contains(e)));
        for (ch, count) in &summary.sent_channels {
            let c = canon_ch(ch);
            *total_channel_sends.entry(c.clone()).or_insert(0) += *count;
            if is_multi_worker_func {
                disqualified_channels.insert(c);
            }
        }
    }
    for (c, count) in total_channel_sends {
        if count > 1 {
            disqualified_channels.insert(c);
        }
    }

    // 4. Unconstrained concurrent conflict check (master vs worker, and
    //    worker vs worker when multiple instances of an entry can run).
    for (field, w_accesses) in &worker_accesses_by_field {
        // Master vs. worker conflict (only when that master actually spawns one
        // of the worker entries reaching `wa`).
        if let Some(m_accesses) = master_post_spawn_accesses_by_field.get(field) {
            for (wa, w_entries, w_locks) in w_accesses {
                for (ma, m_entries) in m_accesses {
                    if !w_entries.iter().any(|e| m_entries.contains(e)) {
                        continue;
                    }
                    if !owner_types_may_alias(wa.owner_type.as_deref(), ma.owner_type.as_deref()) {
                        continue;
                    }
                    let has_write = wa.kind == AccessKind::Write || ma.kind == AccessKind::Write;
                    let common_lock = w_locks.iter().any(|l| ma.must_held_locks.contains(l));
                    let channel_ordered =
                        ordered_by_channel(wa, ma, &canon_ch, &disqualified_channels);
                    if has_write && !common_lock && !channel_ordered {
                        verdict = verdict.join(ParallelVerdict::Unsafe);
                        diagnostics.push(ParallelDiagnostic {
                            function: wa.function.clone(),
                            unit_path: summaries
                                .get(&wa.function)
                                .map(|s| s.unit_path.clone())
                                .unwrap_or_default(),
                            line: wa.line,
                            verdict: ParallelVerdict::Unsafe,
                            severity: None,
                            kind: ParallelDiagnosticKind::UnsynchronizedRace {
                                field: field.clone(),
                                other_function: ma.function.clone(),
                                other_line: ma.line,
                            },
                        });
                    }
                }
            }
        }

        // Worker vs. worker conflict (when an entry is spawned >1 times or in a loop).
        for (i, (wa1, entries1, locks1)) in w_accesses.iter().enumerate() {
            for (j, (wa2, entries2, locks2)) in w_accesses.iter().enumerate() {
                if j < i {
                    continue;
                }
                let concurrent_workers = entries1.iter().any(|e1| {
                    entries2
                        .iter()
                        .any(|e2| e1 != e2 || entry_multi.contains(e1))
                });
                if !concurrent_workers {
                    continue;
                }
                if !owner_types_may_alias(wa1.owner_type.as_deref(), wa2.owner_type.as_deref()) {
                    continue;
                }
                let has_write = wa1.kind == AccessKind::Write || wa2.kind == AccessKind::Write;
                let common_lock = locks1.iter().any(|l| locks2.contains(l));
                let channel_ordered =
                    ordered_by_channel(wa1, wa2, &canon_ch, &disqualified_channels);
                if has_write && !common_lock && !channel_ordered {
                    verdict = verdict.join(ParallelVerdict::Unsafe);
                    diagnostics.push(ParallelDiagnostic {
                        function: wa1.function.clone(),
                        unit_path: summaries
                            .get(&wa1.function)
                            .map(|s| s.unit_path.clone())
                            .unwrap_or_default(),
                        line: wa1.line,
                        verdict: ParallelVerdict::Unsafe,
                        severity: None,
                        kind: ParallelDiagnosticKind::UnsynchronizedRace {
                            field: field.clone(),
                            other_function: wa2.function.clone(),
                            other_line: wa2.line,
                        },
                    });
                }
            }
        }
    }

    diagnostics.sort();
    diagnostics.dedup();

    ParallelAuditReport {
        verdict,
        worker_entries,
        checked_functions: checked_functions.len(),
        diagnostics,
    }
}

fn build_channel_canon_map(
    summaries: &BTreeMap<String, ParallelFunctionSummary>,
) -> BTreeMap<String, String> {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for summary in summaries.values() {
        for (a, b) in &summary.channel_aliases {
            adj.entry(a.clone()).or_default().insert(b.clone());
            adj.entry(b.clone()).or_default().insert(a.clone());
        }
    }
    let mut canon: BTreeMap<String, String> = BTreeMap::new();
    for node in adj.keys() {
        if canon.contains_key(node) {
            continue;
        }
        let mut comp = BTreeSet::new();
        let mut queue = VecDeque::new();
        comp.insert(node.clone());
        queue.push_back(node.clone());
        while let Some(cur) = queue.pop_front() {
            if let Some(neighbors) = adj.get(&cur) {
                for next in neighbors {
                    if comp.insert(next.clone()) {
                        queue.push_back(next.clone());
                    }
                }
            }
        }
        if let Some(rep) = comp.iter().next().cloned() {
            for member in comp {
                canon.insert(member, rep.clone());
            }
        }
    }
    canon
}

/// Strictly directional one-shot channel/pipe happens-before check:
/// returns `true` only when one access is proved strictly before a non-loop,
/// unique send on channel `C` and the other is proved strictly after a
/// must-receive on the same canonical channel `C`.
fn ordered_by_channel(
    a: &FieldAccess,
    b: &FieldAccess,
    canon_ch: &dyn Fn(&str) -> String,
    disqualified_channels: &BTreeSet<String>,
) -> bool {
    let a_before_b = a.before_send_channels.iter().any(|ch| {
        let c = canon_ch(ch);
        !disqualified_channels.contains(&c)
            && b.must_received_channels
                .iter()
                .any(|rch| canon_ch(rch) == c)
    });
    let b_before_a = b.before_send_channels.iter().any(|ch| {
        let c = canon_ch(ch);
        !disqualified_channels.contains(&c)
            && a.must_received_channels
                .iter()
                .any(|rch| canon_ch(rch) == c)
    });
    a_before_b || b_before_a
}

/// Check every registered POSIX signal handler for async-signal-safety
/// (re-entrant lock self-deadlock / POSIX `signal-safety(7)`).
///
/// Fail-closed:
/// - Reachable call in `async_signal_unsafe` -> `Unsafe` (`AsyncSignalUnsafeCall`).
/// - Reachable call to an uncontracted external function not in `summaries`
///   and not in `async_signal_safe` -> `Unknown` (`Unmodeled`).
/// - Every reachable call is either an in-program helper whose own calls are
///   safe or declared `async_signal_safe` -> `Safe`.
pub fn check_signal_handlers(
    summaries: &BTreeMap<String, ParallelFunctionSummary>,
    async_signal_unsafe: &BTreeSet<String>,
    async_signal_safe: &BTreeSet<String>,
    report: &mut ParallelAuditReport,
) {
    let mut registrations: BTreeSet<(String, String)> = BTreeSet::new();
    for summary in summaries.values() {
        for reg in &summary.signal_registrations {
            registrations.insert((reg.signal_name.clone(), reg.handler.clone()));
        }
    }
    if registrations.is_empty() {
        return;
    }

    for (signal_name, handler) in registrations {
        let Some(handler_summary) = summaries.get(&handler) else {
            continue;
        };
        let initial_calls: &[SignalCallSite] = handler_summary
            .signal_arm_calls
            .get(&signal_name)
            .map(Vec::as_slice)
            .unwrap_or(&handler_summary.all_call_sites);
        let terminal_crash_path = handler_summary
            .signal_arm_terminal
            .get(&signal_name)
            .copied()
            .unwrap_or(handler_summary.handler_terminates);

        let mut visited_helpers: BTreeSet<String> = BTreeSet::new();
        visited_helpers.insert(handler.clone());
        let mut queue: VecDeque<(String, usize, Vec<String>)> = VecDeque::new();
        for site in initial_calls {
            queue.push_back((site.callee.clone(), site.line, vec![handler.clone()]));
        }

        while let Some((callee, line, chain)) = queue.pop_front() {
            if async_signal_unsafe.contains(&callee) {
                report.verdict = report.verdict.join(ParallelVerdict::Unsafe);
                let severity = classify_async_signal_severity(&signal_name, terminal_crash_path);
                report.diagnostics.push(ParallelDiagnostic {
                    function: handler.clone(),
                    unit_path: handler_summary.unit_path.clone(),
                    line,
                    verdict: ParallelVerdict::Unsafe,
                    severity: Some(severity),
                    kind: ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                        signal_name: signal_name.clone(),
                        callee,
                        call_chain: chain,
                        terminal_crash_path,
                    },
                });
                continue;
            }
            if async_signal_safe.contains(&callee) {
                continue;
            }
            if let Some(helper) = summaries.get(&callee) {
                if visited_helpers.insert(callee.clone()) {
                    let mut next_chain = chain;
                    next_chain.push(callee);
                    for next_site in &helper.all_call_sites {
                        queue.push_back((
                            next_site.callee.clone(),
                            next_site.line,
                            next_chain.clone(),
                        ));
                    }
                }
                continue;
            }
            report.verdict = report.verdict.join(ParallelVerdict::Unknown);
            report.diagnostics.push(ParallelDiagnostic {
                function: handler.clone(),
                unit_path: handler_summary.unit_path.clone(),
                line,
                verdict: ParallelVerdict::Unknown,
                severity: None,
                kind: ParallelDiagnosticKind::Unmodeled {
                    reason: format!(
                        "signal handler `{handler}` (for `{signal_name}`) calls uncontracted external `{callee}` (async-signal-safety unproved)"
                    ),
                },
            });
        }
    }
    report.diagnostics.sort();
    report.diagnostics.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_summary(name: &str) -> ParallelFunctionSummary {
        ParallelFunctionSummary {
            function: name.to_owned(),
            unit_path: "test.c".to_owned(),
            ..Default::default()
        }
    }

    #[test]
    fn guarded_by_with_lock_held_is_safe_and_without_lock_is_unsafe() {
        let mut master = mk_summary("master");
        master.spawns.push(SpawnSite {
            caller: "master".into(),
            line: 10,
            entry_function: "worker".into(),
            arg_root: "ctx".into(),
            thread_id: Some("tid".into()),
            in_loop: false,
            arg_is_indexed_slot: false,
            detached: false,
        });
        master.releases.push(ReleaseSite {
            function: "master".into(),
            line: 20,
            target: "ctx".into(),
            checked_joined: BTreeSet::from(["tid".into()]),
            after_spawn: true,
        });

        let mut worker = mk_summary("worker");
        worker.accesses.push(FieldAccess {
            function: "worker".into(),
            line: 5,
            root: "ctx".into(),
            owner_type: Some("struct job".into()),
            field: "count".into(),
            kind: AccessKind::Write,
            must_held_locks: BTreeSet::from(["lock".into()]),
            after_spawn_before_join: false,
            live_worker_entries: BTreeSet::new(),
            is_shared_root: true,
            before_send_channels: BTreeSet::new(),
            must_received_channels: BTreeSet::new(),
        });

        let disciplines = BTreeMap::from([(
            "worker".into(),
            vec![ParallelDiscipline::GuardedBy {
                field: "count".into(),
                lock_field: "lock".into(),
            }],
        )]);

        let summaries = BTreeMap::from([
            ("master".into(), master.clone()),
            ("worker".into(), worker.clone()),
        ]);
        let ok = check_parallel_program(&summaries, &disciplines);
        assert_eq!(ok.verdict, ParallelVerdict::Safe, "{:?}", ok.diagnostics);

        // Drop the lock -> must become Unsafe(UnguardedAccess).
        let mut unlocked_worker = worker;
        unlocked_worker.accesses[0].must_held_locks.clear();
        let bad_summaries = BTreeMap::from([
            ("master".into(), master),
            ("worker".into(), unlocked_worker),
        ]);
        let bad = check_parallel_program(&bad_summaries, &disciplines);
        assert_eq!(bad.verdict, ParallelVerdict::Unsafe);
        assert!(bad.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::UnguardedAccess { ref field, .. } if field == "count"
        )));
    }

    #[test]
    fn free_before_join_is_unsafe() {
        let mut master = mk_summary("master");
        master.spawns.push(SpawnSite {
            caller: "master".into(),
            line: 10,
            entry_function: "worker".into(),
            arg_root: "ctx".into(),
            thread_id: Some("tid".into()),
            in_loop: false,
            arg_is_indexed_slot: false,
            detached: false,
        });
        master.releases.push(ReleaseSite {
            function: "master".into(),
            line: 15,
            target: "ctx".into(),
            checked_joined: BTreeSet::new(),
            after_spawn: true,
        });
        let worker = mk_summary("worker");
        let summaries = BTreeMap::from([("master".into(), master), ("worker".into(), worker)]);
        let report = check_parallel_program(&summaries, &BTreeMap::new());
        assert_eq!(report.verdict, ParallelVerdict::Unsafe);
        assert!(report.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::FreeBeforeJoin { ref target } if target == "ctx"
        )));
    }

    #[test]
    fn unmodeled_worker_stays_unknown_fail_closed() {
        let mut master = mk_summary("master");
        master.spawns.push(SpawnSite {
            caller: "master".into(),
            line: 10,
            entry_function: "worker".into(),
            arg_root: "ctx".into(),
            thread_id: Some("tid".into()),
            in_loop: false,
            arg_is_indexed_slot: false,
            detached: false,
        });
        let mut worker = mk_summary("worker");
        worker
            .unmodeled_reasons
            .insert("unmodeled goto in worker".into());
        let summaries = BTreeMap::from([("master".into(), master), ("worker".into(), worker)]);
        let report = check_parallel_program(&summaries, &BTreeMap::new());
        assert_eq!(report.verdict, ParallelVerdict::Unknown);
    }

    #[test]
    fn directional_channel_hb_orders_pre_send_before_post_recv_and_rejects_post_send_or_loop() {
        let mut master = mk_summary("master");
        master.spawns.push(SpawnSite {
            caller: "master".into(),
            line: 10,
            entry_function: "worker".into(),
            arg_root: "ctx".into(),
            thread_id: Some("tid".into()),
            in_loop: false,
            arg_is_indexed_slot: false,
            detached: false,
        });
        master.sent_channels.insert("ch_event".into(), 1);
        master.accesses.push(FieldAccess {
            function: "master".into(),
            line: 12,
            root: "ctx".into(),
            owner_type: None,
            field: "payload".into(),
            kind: AccessKind::Write,
            must_held_locks: BTreeSet::new(),
            after_spawn_before_join: true,
            live_worker_entries: BTreeSet::from(["worker".into()]),
            is_shared_root: true,
            before_send_channels: BTreeSet::from(["ch_event".into()]),
            must_received_channels: BTreeSet::new(),
        });

        let mut worker = mk_summary("worker");
        worker.accesses.push(FieldAccess {
            function: "worker".into(),
            line: 30,
            root: "ctx".into(),
            owner_type: None,
            field: "payload".into(),
            kind: AccessKind::Read,
            must_held_locks: BTreeSet::new(),
            after_spawn_before_join: false,
            live_worker_entries: BTreeSet::new(),
            is_shared_root: true,
            before_send_channels: BTreeSet::new(),
            must_received_channels: BTreeSet::from(["ch_event".into()]),
        });

        // 1. Pre-send write -> post-recv read on unique non-loop channel -> Safe.
        let ok = check_parallel_program(
            &BTreeMap::from([
                ("master".into(), master.clone()),
                ("worker".into(), worker.clone()),
            ]),
            &BTreeMap::new(),
        );
        assert_eq!(ok.verdict, ParallelVerdict::Safe, "{:?}", ok.diagnostics);

        // 2. Post-send write on master (not in before_send_channels) -> Unsafe.
        let mut master_post = master.clone();
        master_post.accesses.push(FieldAccess {
            function: "master".into(),
            line: 15,
            root: "ctx".into(),
            owner_type: None,
            field: "payload".into(),
            kind: AccessKind::Write,
            must_held_locks: BTreeSet::new(),
            after_spawn_before_join: true,
            live_worker_entries: BTreeSet::from(["worker".into()]),
            is_shared_root: true,
            before_send_channels: BTreeSet::new(),
            must_received_channels: BTreeSet::new(),
        });
        let post_bad = check_parallel_program(
            &BTreeMap::from([
                ("master".into(), master_post),
                ("worker".into(), worker.clone()),
            ]),
            &BTreeMap::new(),
        );
        assert_eq!(post_bad.verdict, ParallelVerdict::Unsafe);

        // 3. Loop-sent channel is disqualified -> Unsafe.
        let mut master_loop = master.clone();
        master_loop.loop_sent_channels.insert("ch_event".into());
        let loop_bad = check_parallel_program(
            &BTreeMap::from([
                ("master".into(), master_loop),
                ("worker".into(), worker.clone()),
            ]),
            &BTreeMap::new(),
        );
        assert_eq!(loop_bad.verdict, ParallelVerdict::Unsafe);

        // 4. Multiple sends on the same channel are disqualified -> Unsafe.
        let mut master_multi = master;
        master_multi.sent_channels.insert("ch_event".into(), 2);
        let multi_bad = check_parallel_program(
            &BTreeMap::from([("master".into(), master_multi), ("worker".into(), worker)]),
            &BTreeMap::new(),
        );
        assert_eq!(multi_bad.verdict, ParallelVerdict::Unsafe);
    }
}
