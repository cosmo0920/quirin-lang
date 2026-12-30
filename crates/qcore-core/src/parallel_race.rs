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

/// What an access does to the member it names (`QCore.ParallelRace.MemberUse`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccessKind {
    Read,
    Write,
    /// `p->buf[i] = v`, `*p->buf = v`: a write of the member's own elements or
    /// of what the member points to. The member is read; whether the member's
    /// own storage is written depends on its type, which is not read.
    WriteThrough,
    /// `f(&p->count)`: the callee may read or write the member while it runs.
    /// That it keeps no address past its return is a premise.
    AddressPassed,
}

impl AccessKind {
    /// What the access does to the member under every declaration of it.
    #[must_use]
    pub const fn proved(self) -> Option<Self> {
        match self {
            Self::Read | Self::Write => Some(self),
            Self::WriteThrough => Some(Self::Read),
            Self::AddressPassed => None,
        }
    }

    /// Whether the member may be written.
    #[must_use]
    pub const fn may_write(self) -> bool {
        !matches!(self, Self::Read)
    }

    /// Whether more may happen to the member than [`Self::proved`] says.
    #[must_use]
    pub const fn is_indirect(self) -> bool {
        matches!(self, Self::WriteThrough | Self::AddressPassed)
    }
}

/// An access to a `guarded_by` member: `QCore.ParallelRace.guardedVerdict`.
#[must_use]
pub const fn guarded_verdict(kind: AccessKind, lock_held: bool) -> ParallelVerdict {
    match (lock_held, kind.proved()) {
        (true, _) => ParallelVerdict::Safe,
        (false, Some(_)) => ParallelVerdict::Unsafe,
        (false, None) => ParallelVerdict::Unknown,
    }
}

/// An access to an `immutable` member: `QCore.ParallelRace.immutableVerdict`.
#[must_use]
pub const fn immutable_verdict(kind: AccessKind) -> ParallelVerdict {
    match kind {
        AccessKind::Read => ParallelVerdict::Safe,
        AccessKind::Write => ParallelVerdict::Unsafe,
        AccessKind::WriteThrough | AccessKind::AddressPassed => ParallelVerdict::Unknown,
    }
}

/// An access of the spawner to a `thread_confined` object before the join:
/// `QCore.ParallelRace.confinedVerdict`.
#[must_use]
pub const fn confined_verdict(kind: AccessKind) -> ParallelVerdict {
    match kind.proved() {
        Some(_) => ParallelVerdict::Unsafe,
        None => ParallelVerdict::Unknown,
    }
}

/// An access no discipline covers, by itself: an indirect one that holds no
/// lock may meet an access no reader records.
/// `QCore.ParallelRace.uncoveredVerdict`.
#[must_use]
pub const fn uncovered_verdict(kind: AccessKind, some_lock_held: bool) -> ParallelVerdict {
    if kind.is_indirect() && !some_lock_held {
        ParallelVerdict::Unknown
    } else {
        ParallelVerdict::Safe
    }
}

/// Two accesses of concurrent threads to one member. `synchronized` when they
/// share a lock or a channel orders them. `QCore.ParallelRace.conflictVerdict`.
#[must_use]
pub const fn conflict_verdict(
    first: AccessKind,
    second: AccessKind,
    synchronized: bool,
) -> ParallelVerdict {
    if synchronized {
        return ParallelVerdict::Safe;
    }
    if let (Some(a), Some(b)) = (first.proved(), second.proved())
        && (a.may_write() || b.may_write())
    {
        return ParallelVerdict::Unsafe;
    }
    if first.may_write() || second.may_write() {
        return ParallelVerdict::Unknown;
    }
    ParallelVerdict::Safe
}

/// Classification of a struct/union member's declared type after accounting for
/// any subscript operators (`[i]`) applied to the selection
/// (`QCore.ParallelRace.MemberDeclClass`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberDeclClass {
    /// Declared as an array with more dimensions than subscripts applied, so
    /// in value contexts it decays to a pointer to its first element
    /// (card PARALLEL-RACE-ARRAY-MEMBER-DECAY).
    DecayingArray,
    /// Declared as a non-array (scalar, pointer, struct) or an array fully
    /// indexed down to its element type.
    NonArray,
    /// Member declaration not visible in the audited translation units.
    UnknownType,
}

/// Syntactic value-use context around a member selection that is not directly
/// written, written-through, `&`-taken, member-selected, or called
/// (`QCore.ParallelRace.ValueUseContext`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueUseContext {
    /// Unevaluated operand of `sizeof(...)`.
    Unevaluated,
    /// Immediately dereferenced for reading (`*ctx->buf`).
    DereferencedRead,
    /// Whole operand of `==` or `!=` (`ctx->buf == p`).
    AddressComparison,
    /// Destination operand (arg 0) of a mutating standard memory operation
    /// (`memcpy`, `memmove`, `memset`, `bzero`).
    MutatingMemOp,
    /// Read-only argument (`memcpy`/`memmove` arg 1, `memcmp` arg 0/1, or a
    /// parameter contracted `read_only`).
    ReadOnlyCallArg,
    /// Whole argument to an unmodeled callee (`work(ctx->buf)`).
    UnmodeledCallArg,
    /// Bound to a pointer variable or cast to a pointer (`int *q = ctx->buf`).
    PointerEscape,
    /// Any other value-use context.
    PlainValue,
}

/// Outcome of classifying a value-use of a member under array-member decay
/// (`QCore.ParallelRace.ArrayDecayOutcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrayDecayOutcome {
    /// No memory read or write of the member occurs.
    NoAccess,
    /// Recorded as a direct or indirect member access.
    Access(AccessKind),
    /// Address escapes into an untracked pointer (`UnreadCause::KeptAddress`).
    KeptAddress,
}

/// Classify a value-use of a member given its declared array status and
/// syntactic context (`QCore.ParallelRace.arrayMemberValueUse`).
#[must_use]
pub const fn array_member_value_use(
    decl: MemberDeclClass,
    ctx: ValueUseContext,
) -> ArrayDecayOutcome {
    match (decl, ctx) {
        (_, ValueUseContext::Unevaluated) => ArrayDecayOutcome::NoAccess,
        (_, ValueUseContext::DereferencedRead) => ArrayDecayOutcome::Access(AccessKind::Read),
        (MemberDeclClass::DecayingArray, ValueUseContext::AddressComparison) => {
            ArrayDecayOutcome::NoAccess
        }
        (MemberDeclClass::DecayingArray, ValueUseContext::MutatingMemOp) => {
            ArrayDecayOutcome::Access(AccessKind::Write)
        }
        (MemberDeclClass::DecayingArray, ValueUseContext::ReadOnlyCallArg) => {
            ArrayDecayOutcome::Access(AccessKind::Read)
        }
        (MemberDeclClass::DecayingArray, ValueUseContext::UnmodeledCallArg) => {
            ArrayDecayOutcome::Access(AccessKind::AddressPassed)
        }
        (
            MemberDeclClass::DecayingArray,
            ValueUseContext::PointerEscape | ValueUseContext::PlainValue,
        ) => ArrayDecayOutcome::KeptAddress,
        (
            MemberDeclClass::NonArray | MemberDeclClass::UnknownType,
            ValueUseContext::MutatingMemOp,
        ) => ArrayDecayOutcome::Access(AccessKind::WriteThrough),
        (MemberDeclClass::UnknownType, ValueUseContext::PointerEscape) => {
            ArrayDecayOutcome::KeptAddress
        }
        (
            MemberDeclClass::NonArray,
            ValueUseContext::AddressComparison
            | ValueUseContext::ReadOnlyCallArg
            | ValueUseContext::UnmodeledCallArg
            | ValueUseContext::PointerEscape
            | ValueUseContext::PlainValue,
        )
        | (
            MemberDeclClass::UnknownType,
            ValueUseContext::AddressComparison
            | ValueUseContext::ReadOnlyCallArg
            | ValueUseContext::UnmodeledCallArg
            | ValueUseContext::PlainValue,
        ) => ArrayDecayOutcome::Access(AccessKind::Read),
    }
}

/// Sentinel [`FieldAccess::field`] value representing an access to the whole
/// shared object (e.g. `*ctx = other`, `ctx[0] = other`, `memset(ctx, ...)`,
/// `memcpy(ctx, ...)`). Matches every member of that object
/// (`QCore.ParallelRace.FieldTarget.wholeObject`).
pub const WHOLE_OBJECT_FIELD: &str = "*";

/// Returns `true` when an access targeting `access_field` touches `target_field`:
/// either exact member equality or a whole-object access (`*`).
#[must_use]
pub fn whole_object_matches_field(access_field: &str, target_field: &str) -> bool {
    access_field == target_field || access_field == WHOLE_OBJECT_FIELD
}

/// Returns `true` when two access targets may touch a common member
/// (`QCore.ParallelRace.targetsMayConflict`).
#[must_use]
pub fn fields_may_conflict(a: &str, b: &str) -> bool {
    a == b || a == WHOLE_OBJECT_FIELD || b == WHOLE_OBJECT_FIELD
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
    /// `quant #parallel immutable_member [PARENT.]FIELD;`
    ImmutableChained {
        parent: Option<String>,
        field: String,
    },
    /// `quant #parallel parallel_initialized [PARENT.]FIELD by INIT_FN;`
    ParallelInitialized {
        parent: Option<String>,
        field: String,
        init_fn: String,
    },
    /// `quant #parallel thread_confined #ARG;`
    ThreadConfined,
    /// `quant #parallel single_threaded;`
    SingleThreaded,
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

/// Why an [`UnreadAccess`] is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnreadCause {
    /// The base is no variable: `((T *) p)->f`, `p[0].f`, `g(p)->f`,
    /// `(c ? p : q)->f`, `p->a->f` (card UNREAD-MEMBER-SPELLINGS).
    Base,
    /// `u = &p->f`: what is done through the address is not followed (card
    /// PARALLEL-RACE-UNREAD-PLAIN-USES).
    KeptAddress,
    /// `(name) & p->f`: a cast of an address or a bitwise `and`.
    UnclearOperand,
}

/// A selection of a member that is not read. It proves nothing about the path
/// it stands on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnreadAccess {
    pub line: usize,
    pub field: String,
    /// Immediate preceding member name for chained `UnreadCause::Base` accesses
    /// (e.g. `Some("ins")` for `ctx->ins->log_level`), `None` otherwise.
    pub parent_member: Option<String>,
    /// Canonical structured object path rooted at a known variable for
    /// resolvable chained, element, or compatible-cast `UnreadCause::Base`
    /// accesses (e.g. `Some("a->f")`, `Some("a[*].f")`, `Some("count")`), or
    /// `None` when the base is genuinely unreadable
    /// (card PARALLEL-RACE-UNREAD-BASE-PRECISION).
    pub resolved_path: Option<String>,
    pub cause: UnreadCause,
    /// `Write` only where the member's own storage is written whatever its
    /// type is; an address or a write through the member is not one.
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

/// Whether passing a shared root to `callee` refuses the report:
/// `QCore.ParallelRace.wholeObjectCallRefuses`.
///
/// A callee with neither a body in the audited translation units nor a
/// contract may read or write any member of the shared object, so the report
/// is refused (`Unknown`) whenever the call stands in a concurrent position
/// on a shared/live root.
#[must_use]
pub const fn whole_object_call_refuses(
    has_body: bool,
    has_contract: bool,
    position: UnreadPosition,
    may_be_shared: bool,
    after_spawn_before_join: bool,
) -> bool {
    if has_body || has_contract {
        false
    } else {
        unread_refuses(position, may_be_shared, after_spawn_before_join)
    }
}

/// A shared root passed directly to a callee that has no data-effect parallel
/// contract (card PARALLEL-RACE-WHOLE-OBJECT-WRITES). If the callee also has
/// no body in the audited translation units, the report is refused (`Unknown`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WholeObjectCall {
    pub line: usize,
    pub callee: String,
    pub root: String,
    /// Declared type of `root` when known (used to filter multi-worker helper
    /// contexts, matching [`UnreadAccess::owner_types`]).
    pub owner_type: Option<String>,
    pub may_be_shared: bool,
    pub after_spawn_before_join: bool,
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

/// Whether an unread access targeting a contracted `immutable_member` is
/// `Safe` (direct read through an unread base), `Unsafe` (direct write), or
/// `Unknown` (kept address / unclear operand / indirect use):
/// `QCore.ParallelRace.immutableMemberUnreadVerdict`.
#[must_use]
pub const fn immutable_member_unread_verdict(is_base: bool, kind: AccessKind) -> ParallelVerdict {
    if !is_base {
        return ParallelVerdict::Unknown;
    }
    match kind {
        AccessKind::Read => ParallelVerdict::Safe,
        AccessKind::Write => ParallelVerdict::Unsafe,
        AccessKind::WriteThrough | AccessKind::AddressPassed => ParallelVerdict::Unknown,
    }
}

/// Whether an unread access targeting a contracted `parallel_initialized`
/// member is `Safe` (read anywhere, or write inside `init_fn`), `Unsafe`
/// (write outside `init_fn`), or `Unknown` (non-base / indirect use):
/// `QCore.ParallelRace.parallelInitializedUnreadVerdict`.
#[must_use]
pub const fn parallel_initialized_unread_verdict(
    is_base: bool,
    in_init_fn: bool,
    kind: AccessKind,
) -> ParallelVerdict {
    if !is_base {
        return ParallelVerdict::Unknown;
    }
    match kind {
        AccessKind::Read => ParallelVerdict::Safe,
        AccessKind::Write => {
            if in_init_fn {
                ParallelVerdict::Safe
            } else {
                ParallelVerdict::Unsafe
            }
        }
        AccessKind::WriteThrough | AccessKind::AddressPassed => ParallelVerdict::Unknown,
    }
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
/// `Unsafe` (`QCore.ParallelRace.globalMutexReinitUnsafeWithOnce`): calling
/// `pthread_mutex_init` on an already-initialized/in-use global mutex is
/// undefined behavior in POSIX, unless the containing function is invoked
/// exclusively via a single `pthread_once` / `call_once` control variable
/// (with zero direct calls or other worker/callback/signal registrations).
#[must_use]
pub const fn global_mutex_reinit_unsafe_with_once(
    is_global_mutex: bool,
    is_main: bool,
    single_once_only: bool,
) -> bool {
    is_global_mutex && !is_main && !single_once_only
}

/// Legacy wrapper for [`global_mutex_reinit_unsafe_with_once`] when the
/// function is not proved to execute exclusively under a single `pthread_once`.
#[must_use]
pub const fn global_mutex_reinit_unsafe(is_global_mutex: bool, is_main: bool) -> bool {
    global_mutex_reinit_unsafe_with_once(is_global_mutex, is_main, false)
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

/// What the report refuses in one function: `(line, reason)`.
type Refusals = BTreeSet<(usize, String)>;

/// The refusals for the unread accesses that `refuses` selects.
fn unread_refusals(
    summary: &ParallelFunctionSummary,
    refuses: impl Fn(&UnreadAccess) -> bool,
) -> Refusals {
    summary
        .unread_accesses
        .iter()
        .filter(|unread| refuses(unread))
        .map(|unread| {
            let field = &unread.field;
            let what = match unread.cause {
                UnreadCause::Base => format!("access to member `{field}` through an unread base"),
                UnreadCause::KeptAddress => format!("kept address of member `{field}`"),
                UnreadCause::UnclearOperand => {
                    format!("cast address or value of member `{field}`")
                }
            };
            (unread.line, what)
        })
        .collect()
}

/// The refusal for an indirect access that is not decided.
fn indirect_refusal(access: &FieldAccess) -> (usize, String) {
    let field = &access.field;
    let what = if access.kind == AccessKind::AddressPassed {
        format!("address of member `{field}` passed to a call")
    } else {
        format!("write through member `{field}`")
    };
    (access.line, what)
}

/// The refusal for an unread base access that could not be discharged.
fn unread_base_refusal(unread: &UnreadAccess) -> (usize, String) {
    let field = &unread.field;
    (
        unread.line,
        format!("access to member `{field}` through an unread base"),
    )
}

/// Single known owner type for a resolved [`UnreadAccess`], or `None` when
/// unknown or ambiguous (fail-closed aliasing).
fn unread_owner_type(unread: &UnreadAccess) -> Option<&str> {
    if unread.owner_types.len() == 1 {
        unread.owner_types.iter().next().map(String::as_str)
    } else {
        None
    }
}

/// One `Unknown` for everything refused in a function.
fn refusal_diagnostic(
    summary: &ParallelFunctionSummary,
    refusals: &Refusals,
) -> Option<ParallelDiagnostic> {
    let (line, what) = refusals.first()?;
    let more = match refusals.len() - 1 {
        0 => String::new(),
        others => format!(", and {others} more in this function"),
    };
    Some(ParallelDiagnostic {
        function: summary.function.clone(),
        unit_path: summary.unit_path.clone(),
        line: *line,
        verdict: ParallelVerdict::Unknown,
        severity: None,
        kind: ParallelDiagnosticKind::Unmodeled {
            reason: format!("{what} at line {line}{more}"),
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
    /// Selections of a member that are not read (fail-closed).
    pub unread_accesses: BTreeSet<UnreadAccess>,
    /// Shared roots handed to a callee without a data-effect contract;
    /// refused (`Unknown`) when the callee also has no body in `summaries`.
    pub whole_object_calls: BTreeSet<WholeObjectCall>,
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
    /// One-shot initialization registrations `(once_control_var, init_fn)`
    /// discovered from `pthread_once(&once_control, init_fn)` or C11
    /// `call_once(&once_control, init_fn)`.
    pub once_registrations: Vec<(String, String)>,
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
    /// Unsynchronized race where at least one conflicting function is
    /// contracted `single_threaded` (e.g. init-only phase). Verdict stays
    /// `Unsafe` with `Low` severity and an explicit single-thread precondition.
    ConditionalSingleThreadRace {
        field: String,
        other_function: String,
        other_line: usize,
        single_threaded_function: String,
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

/// Contracted threading environment for a function (`quant #parallel
/// single_threaded;` / `multi_threaded;`). Undeclared functions default to
/// `Unknown` (fail-closed, treated as potentially concurrent).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ThreadingDomain {
    SingleThreaded,
    MultiThreaded,
    Unknown,
}

/// Classify a conflict between two functions by their threading domains.
///
/// Never flips an `Unsafe` race to `Safe`: if at least one side is contracted
/// `SingleThreaded`, returns `Some(UnsafeSeverity::Low)` (conditional `Unsafe`);
/// otherwise returns `None` (unconditional blocking `Unsafe`).
#[must_use]
pub const fn classify_threading_conflict(
    first: ThreadingDomain,
    second: ThreadingDomain,
) -> Option<UnsafeSeverity> {
    match (first, second) {
        (ThreadingDomain::SingleThreaded, _) | (_, ThreadingDomain::SingleThreaded) => {
            Some(UnsafeSeverity::Low)
        }
        _ => None,
    }
}

/// Reclassify `UnsynchronizedRace` diagnostics involving a contracted
/// `single_threaded` function (or a callee whose every known caller is
/// `single_threaded`) into `ConditionalSingleThreadRace` (`Unsafe [Low]`).
///
/// Fail-closed: `multi_threaded` and uncontracted (`Unknown`) functions remain
/// unconditional blocking `Unsafe`, and no `Unsafe` verdict is ever lowered to
/// `Safe`.
pub fn classify_threading_domains(
    summaries: &BTreeMap<String, ParallelFunctionSummary>,
    single_threaded: &BTreeSet<String>,
    multi_threaded: &BTreeSet<String>,
    report: &mut ParallelAuditReport,
) {
    if single_threaded.is_empty() {
        return;
    }
    let mut callers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (caller, summary) in summaries {
        for callee in &summary.direct_calls {
            callers
                .entry(callee.clone())
                .or_default()
                .insert(caller.clone());
        }
    }
    let mut effective_single: BTreeSet<String> = single_threaded
        .iter()
        .filter(|name| !multi_threaded.contains(*name))
        .cloned()
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for (callee, callee_callers) in &callers {
            if effective_single.contains(callee)
                || multi_threaded.contains(callee)
                || callee_callers.is_empty()
            {
                continue;
            }
            if callee_callers.iter().all(|c| effective_single.contains(c)) {
                effective_single.insert(callee.clone());
                changed = true;
            }
        }
    }
    let domain_of = |name: &str| {
        if effective_single.contains(name) {
            ThreadingDomain::SingleThreaded
        } else if multi_threaded.contains(name) {
            ThreadingDomain::MultiThreaded
        } else {
            ThreadingDomain::Unknown
        }
    };
    for diag in &mut report.diagnostics {
        if diag.verdict != ParallelVerdict::Unsafe || diag.severity.is_some() {
            continue;
        }
        let ParallelDiagnosticKind::UnsynchronizedRace {
            field,
            other_function,
            other_line,
        } = &diag.kind
        else {
            continue;
        };
        let d1 = domain_of(&diag.function);
        let d2 = domain_of(other_function);
        if let Some(sev) = classify_threading_conflict(d1, d2) {
            let st_fn = if d1 == ThreadingDomain::SingleThreaded {
                diag.function.clone()
            } else {
                other_function.clone()
            };
            diag.severity = Some(sev);
            diag.kind = ParallelDiagnosticKind::ConditionalSingleThreadRace {
                field: field.clone(),
                other_function: other_function.clone(),
                other_line: *other_line,
                single_threaded_function: st_fn,
            };
        }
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
    #[allow(clippy::type_complexity)]
    let mut resolved_worker_by_path: BTreeMap<
        String,
        Vec<(
            &str,
            &UnreadAccess,
            BTreeSet<String>,
            BTreeSet<String>,
            bool,
        )>,
    > = BTreeMap::new();
    #[allow(clippy::type_complexity)]
    let mut resolved_master_by_path: BTreeMap<
        String,
        Vec<(
            &str,
            &UnreadAccess,
            BTreeSet<String>,
            BTreeSet<String>,
            bool,
        )>,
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
    // What is refused in a function as a worker's and as a spawner's.
    let mut worker_refusals: BTreeMap<&str, Refusals> = BTreeMap::new();
    let mut master_refusals: BTreeMap<&str, Refusals> = BTreeMap::new();

    // 1b. Check file-scope global `pthread_mutex_init` re-initialization hazards.
    let mut once_controls_by_fn: BTreeMap<&str, BTreeSet<(&str, &str)>> = BTreeMap::new();
    let mut direct_or_other_invoked: BTreeSet<&str> = BTreeSet::new();
    for s in summaries.values() {
        for (once_ctrl, init_fn) in &s.once_registrations {
            once_controls_by_fn
                .entry(init_fn.as_str())
                .or_default()
                .insert((s.unit_path.as_str(), once_ctrl.as_str()));
        }
        for callee in &s.direct_calls {
            direct_or_other_invoked.insert(callee.as_str());
        }
        for sp in &s.spawns {
            direct_or_other_invoked.insert(sp.entry_function.as_str());
        }
        for cbs in s.callback_registrations.values() {
            for cb in cbs {
                direct_or_other_invoked.insert(cb.as_str());
            }
        }
        for sr in &s.signal_registrations {
            direct_or_other_invoked.insert(sr.handler.as_str());
        }
    }
    for summary in summaries.values() {
        if summary.global_mutex_reinits.is_empty() {
            continue;
        }
        checked_functions.insert(summary.function.clone());
        let single_once_only = once_controls_by_fn
            .get(summary.function.as_str())
            .is_some_and(|ctrls| ctrls.len() == 1)
            && !direct_or_other_invoked.contains(summary.function.as_str());
        for (mutex, line) in &summary.global_mutex_reinits {
            if global_mutex_reinit_unsafe_with_once(
                true,
                summary.function == "main",
                single_once_only,
            ) {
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

    let global_immutable_chained: BTreeSet<(Option<&str>, &str)> = disciplines
        .get("__immutable_members__")
        .into_iter()
        .flatten()
        .filter_map(|d| match d {
            ParallelDiscipline::ImmutableChained { parent, field } => {
                Some((parent.as_deref(), field.as_str()))
            }
            _ => None,
        })
        .collect();
    let matches_global_immutable = |unread: &UnreadAccess| {
        global_immutable_chained.contains(&(None, unread.field.as_str()))
            || unread.parent_member.as_deref().is_some_and(|p| {
                global_immutable_chained.contains(&(Some(p), unread.field.as_str()))
            })
    };
    let global_parallel_init: Vec<(Option<&str>, &str, &str)> = disciplines
        .get("__parallel_initialized__")
        .into_iter()
        .flatten()
        .filter_map(|d| match d {
            ParallelDiscipline::ParallelInitialized {
                parent,
                field,
                init_fn,
            } => Some((parent.as_deref(), field.as_str(), init_fn.as_str())),
            _ => None,
        })
        .collect();
    let parallel_init_verdict_for = |func_name: &str, unread: &UnreadAccess| {
        let mut matched = false;
        let mut in_init = false;
        for &(parent, field, init_fn) in &global_parallel_init {
            if field == unread.field.as_str()
                && (parent.is_none() || parent == unread.parent_member.as_deref())
            {
                matched = true;
                if init_fn == func_name {
                    in_init = true;
                }
            }
        }
        matched.then(|| {
            parallel_initialized_unread_verdict(
                unread.cause == UnreadCause::Base,
                in_init,
                unread.kind,
            )
        })
    };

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
        let detached_spawner = entries.iter().find_map(|e| detached_entries.get(e));
        let detached_shared_types: BTreeSet<&String> = entries
            .iter()
            .filter(|entry| detached_entries.contains_key(*entry))
            .filter_map(|entry| summaries.get(entry))
            .flat_map(|entry| &entry.shared_param_types)
            .collect();
        let detached_unread_may_be_shared = |unread: &UnreadAccess| {
            unread.may_be_shared
                && (is_worker_entry
                    || unread.owner_types.is_empty()
                    || unread
                        .owner_types
                        .iter()
                        .any(|ty| detached_shared_types.contains(ty)))
        };
        if let Some(spawner) = detached_spawner {
            for unread in &summary.unread_accesses {
                let mut effective_locks = unread.must_held_locks.clone();
                if let Some(caller_locks) = propagated_locks.get(func) {
                    effective_locks.extend(caller_locks.iter().cloned());
                }
                if detached_unlocked_write_unsafe(
                    true,
                    unread.kind == AccessKind::Write,
                    detached_unread_may_be_shared(unread),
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
        for unread in &summary.unread_accesses {
            let is_imm_write = (matches_global_immutable(unread)
                && immutable_member_unread_verdict(unread.cause == UnreadCause::Base, unread.kind)
                    == ParallelVerdict::Unsafe)
                || parallel_init_verdict_for(func, unread) == Some(ParallelVerdict::Unsafe);
            if is_imm_write {
                verdict = verdict.join(ParallelVerdict::Unsafe);
                diagnostics.push(ParallelDiagnostic {
                    function: summary.function.clone(),
                    unit_path: summary.unit_path.clone(),
                    line: unread.line,
                    verdict: ParallelVerdict::Unsafe,
                    severity: None,
                    kind: ParallelDiagnosticKind::ImmutableWrite {
                        field: unread.field.clone(),
                    },
                });
            }
        }
        let mut refused = unread_refusals(summary, |unread| {
            if matches_global_immutable(unread) {
                match immutable_member_unread_verdict(
                    unread.cause == UnreadCause::Base,
                    unread.kind,
                ) {
                    ParallelVerdict::Safe | ParallelVerdict::Unsafe => return false,
                    ParallelVerdict::Unknown => {}
                }
            }
            if let Some(ParallelVerdict::Safe | ParallelVerdict::Unsafe) =
                parallel_init_verdict_for(func, unread)
            {
                return false;
            }
            let mut effective_locks = unread.must_held_locks.clone();
            if let Some(caller_locks) = propagated_locks.get(func) {
                effective_locks.extend(caller_locks.iter().cloned());
            }
            if detached_spawner.is_some()
                && detached_unlocked_write_unsafe(
                    true,
                    unread.kind == AccessKind::Write,
                    detached_unread_may_be_shared(unread),
                    !effective_locks.is_empty(),
                )
            {
                return false;
            }
            // Card PARALLEL-RACE-UNREAD-BASE-PRECISION: a chained, element, or
            // compatible-cast base rooted at a known variable with a held lock
            // is checked by structured object path + lockset comparison below.
            if unread.cause == UnreadCause::Base
                && unread.resolved_path.is_some()
                && !effective_locks.is_empty()
            {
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
                let is_single_threaded_helper = disciplines
                    .get(func)
                    .is_some_and(|ds| ds.contains(&ParallelDiscipline::SingleThreaded));
                let helper_concurrent = several && !is_single_threaded_helper;
                UnreadPosition::Helper {
                    checked: helper_concurrent && reaches_context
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
        for unread in &summary.unread_accesses {
            if unread.cause != UnreadCause::Base || !unread.may_be_shared {
                continue;
            }
            let Some(path) = unread.resolved_path.as_deref() else {
                continue;
            };
            if matches_global_immutable(unread)
                && immutable_member_unread_verdict(true, unread.kind) != ParallelVerdict::Unknown
            {
                continue;
            }
            if matches!(
                parallel_init_verdict_for(func, unread),
                Some(ParallelVerdict::Safe | ParallelVerdict::Unsafe)
            ) {
                continue;
            }
            let mut effective_locks = unread.must_held_locks.clone();
            if let Some(caller_locks) = propagated_locks.get(func) {
                effective_locks.extend(caller_locks.iter().cloned());
            }
            let has_lock = !effective_locks.is_empty();
            let reaches_context = unread.owner_types.is_empty()
                || unread
                    .owner_types
                    .iter()
                    .any(|ty| shared_types.contains(ty));
            let is_single_threaded_helper = disciplines
                .get(func)
                .is_some_and(|ds| ds.contains(&ParallelDiscipline::SingleThreaded));
            let helper_concurrent = several && !is_single_threaded_helper;
            let mut covered_by_discipline = false;
            if has_lock {
                for disc in &active {
                    match disc {
                        ParallelDiscipline::GuardedBy { field, lock_field } if field == path => {
                            covered_by_discipline = true;
                            let held = effective_locks.contains(lock_field);
                            let found = guarded_verdict(unread.kind, held);
                            if found == ParallelVerdict::Unknown {
                                refused.insert(unread_base_refusal(unread));
                            } else if found == ParallelVerdict::Unsafe {
                                verdict = verdict.join(ParallelVerdict::Unsafe);
                                diagnostics.push(ParallelDiagnostic {
                                    function: summary.function.clone(),
                                    unit_path: summary.unit_path.clone(),
                                    line: unread.line,
                                    verdict: ParallelVerdict::Unsafe,
                                    severity: None,
                                    kind: ParallelDiagnosticKind::UnguardedAccess {
                                        field: field.clone(),
                                        required_lock: lock_field.clone(),
                                        kind: unread.kind.proved().unwrap_or(unread.kind),
                                    },
                                });
                            }
                        }
                        ParallelDiscipline::Immutable { field } if field == path => {
                            covered_by_discipline = true;
                            let found = immutable_verdict(unread.kind);
                            if found == ParallelVerdict::Unknown {
                                refused.insert(unread_base_refusal(unread));
                            } else if found == ParallelVerdict::Unsafe {
                                verdict = verdict.join(ParallelVerdict::Unsafe);
                                diagnostics.push(ParallelDiagnostic {
                                    function: summary.function.clone(),
                                    unit_path: summary.unit_path.clone(),
                                    line: unread.line,
                                    verdict: ParallelVerdict::Unsafe,
                                    severity: None,
                                    kind: ParallelDiagnosticKind::ImmutableWrite {
                                        field: field.clone(),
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
            }
            if !covered_by_discipline && (is_worker_entry || (helper_concurrent && reaches_context))
            {
                resolved_worker_by_path
                    .entry(path.to_owned())
                    .or_default()
                    .push((
                        summary.function.as_str(),
                        unread,
                        entries.clone(),
                        effective_locks,
                        has_lock,
                    ));
            }
        }
        for call in &summary.whole_object_calls {
            let has_body = summaries.contains_key(&call.callee);
            let position = if is_worker_entry {
                UnreadPosition::WorkerEntry
            } else {
                let reaches_context = call
                    .owner_type
                    .as_ref()
                    .is_none_or(|ty| shared_types.contains(ty));
                let is_single_threaded_helper = disciplines
                    .get(func)
                    .is_some_and(|ds| ds.contains(&ParallelDiscipline::SingleThreaded));
                let helper_concurrent = several && !is_single_threaded_helper;
                let has_member_discipline = active.iter().any(|discipline| {
                    matches!(
                        discipline,
                        ParallelDiscipline::GuardedBy { .. } | ParallelDiscipline::Immutable { .. }
                    )
                });
                UnreadPosition::Helper {
                    checked: (helper_concurrent || has_member_discipline) && reaches_context,
                }
            };
            if whole_object_call_refuses(
                has_body,
                false,
                position,
                call.may_be_shared,
                call.after_spawn_before_join,
            ) {
                refused.insert((
                    call.line,
                    format!(
                        "shared root `{}` passed to unmodeled callee `{}`",
                        call.root, call.callee
                    ),
                ));
            }
        }
        for access in &summary.accesses {
            if !access.is_shared_root {
                continue;
            }
            let is_whole = access.field == WHOLE_OBJECT_FIELD;
            let mut covered_by_discipline = false;
            for disc in &active {
                match disc {
                    ParallelDiscipline::GuardedBy { field, lock_field }
                        if whole_object_matches_field(&access.field, field) =>
                    {
                        if !is_whole {
                            covered_by_discipline = true;
                        }
                        let held = access.must_held_locks.contains(lock_field);
                        let found = guarded_verdict(access.kind, held);
                        if found == ParallelVerdict::Unknown {
                            refused.insert(indirect_refusal(access));
                        } else if found == ParallelVerdict::Unsafe {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::UnguardedAccess {
                                    field: field.clone(),
                                    required_lock: lock_field.clone(),
                                    kind: access.kind.proved().unwrap_or(access.kind),
                                },
                            });
                        }
                    }
                    ParallelDiscipline::Immutable { field }
                        if whole_object_matches_field(&access.field, field) =>
                    {
                        if !is_whole {
                            covered_by_discipline = true;
                        }
                        let found = immutable_verdict(access.kind);
                        if found == ParallelVerdict::Unknown {
                            refused.insert(indirect_refusal(access));
                        } else if found == ParallelVerdict::Unsafe {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::ImmutableWrite {
                                    field: field.clone(),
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
                let is_file_global = access.owner_type.as_deref() == Some("__global__");
                let detached_access_may_be_shared = access.is_shared_root
                    && (is_worker_entry
                        || is_file_global
                        || match access.owner_type.as_ref() {
                            Some(ot) => detached_shared_types.contains(ot),
                            None => true,
                        });
                if let Some(spawner) = detached_spawner
                    && detached_unlocked_write_unsafe(
                        true,
                        access.kind == AccessKind::Write,
                        detached_access_may_be_shared,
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
                // As an unread access: a type that is not known may be the
                // context's.
                let checked = is_worker_entry
                    || several
                        && access
                            .owner_type
                            .as_ref()
                            .is_none_or(|ty| shared_types.contains(ty));
                let some_lock = !access.must_held_locks.is_empty()
                    || propagated_locks
                        .get(func)
                        .is_some_and(|locks| !locks.is_empty());
                if checked && uncovered_verdict(access.kind, some_lock) == ParallelVerdict::Unknown
                {
                    refused.insert(indirect_refusal(access));
                }
            }
        }
        worker_refusals.insert(func, refused);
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

        let spawned_entries: BTreeSet<String> = caller_spawns
            .iter()
            .map(|s| s.entry_function.clone())
            .collect();
        let active = disciplines_for(caller, Some(&spawned_entries));
        let is_confined = active
            .iter()
            .any(|d| matches!(d, ParallelDiscipline::ThreadConfined));

        let mut refused = unread_refusals(summary, |unread| {
            if unread.cause == UnreadCause::Base
                && unread.resolved_path.is_some()
                && !unread.must_held_locks.is_empty()
            {
                return false;
            }
            unread_refuses(
                UnreadPosition::Master,
                unread.may_be_shared,
                unread.after_spawn_before_join,
            )
        });
        for unread in &summary.unread_accesses {
            if !unread.after_spawn_before_join || unread.cause != UnreadCause::Base {
                continue;
            }
            let Some(path) = unread.resolved_path.as_deref() else {
                continue;
            };
            let has_lock = !unread.must_held_locks.is_empty();
            if has_lock {
                if is_confined {
                    if confined_verdict(unread.kind) == ParallelVerdict::Unknown {
                        refused.insert(unread_base_refusal(unread));
                    } else {
                        verdict = verdict.join(ParallelVerdict::Unsafe);
                        diagnostics.push(ParallelDiagnostic {
                            function: summary.function.clone(),
                            unit_path: summary.unit_path.clone(),
                            line: unread.line,
                            verdict: ParallelVerdict::Unsafe,
                            severity: None,
                            kind: ParallelDiagnosticKind::ConfinedMasterAccess {
                                field: path.to_owned(),
                                kind: unread.kind.proved().unwrap_or(unread.kind),
                            },
                        });
                    }
                    continue;
                }
                let mut covered = false;
                for disc in &active {
                    match disc {
                        ParallelDiscipline::GuardedBy { field, lock_field } if field == path => {
                            covered = true;
                            let held = unread.must_held_locks.contains(lock_field);
                            let found = guarded_verdict(unread.kind, held);
                            if found == ParallelVerdict::Unknown {
                                refused.insert(unread_base_refusal(unread));
                            } else if found == ParallelVerdict::Unsafe {
                                verdict = verdict.join(ParallelVerdict::Unsafe);
                                diagnostics.push(ParallelDiagnostic {
                                    function: summary.function.clone(),
                                    unit_path: summary.unit_path.clone(),
                                    line: unread.line,
                                    verdict: ParallelVerdict::Unsafe,
                                    severity: None,
                                    kind: ParallelDiagnosticKind::UnguardedAccess {
                                        field: field.clone(),
                                        required_lock: lock_field.clone(),
                                        kind: unread.kind.proved().unwrap_or(unread.kind),
                                    },
                                });
                            }
                        }
                        ParallelDiscipline::Immutable { field } if field == path => {
                            covered = true;
                            let found = immutable_verdict(unread.kind);
                            if found == ParallelVerdict::Unknown {
                                refused.insert(unread_base_refusal(unread));
                            } else if found == ParallelVerdict::Unsafe {
                                verdict = verdict.join(ParallelVerdict::Unsafe);
                                diagnostics.push(ParallelDiagnostic {
                                    function: summary.function.clone(),
                                    unit_path: summary.unit_path.clone(),
                                    line: unread.line,
                                    verdict: ParallelVerdict::Unsafe,
                                    severity: None,
                                    kind: ParallelDiagnosticKind::ImmutableWrite {
                                        field: field.clone(),
                                    },
                                });
                            }
                        }
                        _ => {}
                    }
                }
                if !covered {
                    resolved_master_by_path
                        .entry(path.to_owned())
                        .or_default()
                        .push((
                            summary.function.as_str(),
                            unread,
                            spawned_entries.clone(),
                            unread.must_held_locks.clone(),
                            true,
                        ));
                }
            } else {
                resolved_master_by_path
                    .entry(path.to_owned())
                    .or_default()
                    .push((
                        summary.function.as_str(),
                        unread,
                        spawned_entries.clone(),
                        BTreeSet::new(),
                        false,
                    ));
            }
        }
        for call in &summary.whole_object_calls {
            let has_body = summaries.contains_key(&call.callee);
            if whole_object_call_refuses(
                has_body,
                false,
                UnreadPosition::Master,
                call.may_be_shared,
                call.after_spawn_before_join,
            ) {
                refused.insert((
                    call.line,
                    format!(
                        "shared root `{}` passed to unmodeled callee `{}`",
                        call.root, call.callee
                    ),
                ));
            }
        }

        for access in &summary.accesses {
            if !access.after_spawn_before_join {
                continue;
            }
            if is_confined && confined_verdict(access.kind) == ParallelVerdict::Unknown {
                refused.insert(indirect_refusal(access));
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
                        kind: access.kind.proved().unwrap_or(access.kind),
                    },
                });
                continue;
            }
            let is_whole = access.field == WHOLE_OBJECT_FIELD;
            let mut covered = false;
            for disc in &active {
                match disc {
                    ParallelDiscipline::GuardedBy { field, lock_field }
                        if whole_object_matches_field(&access.field, field) =>
                    {
                        if !is_whole {
                            covered = true;
                        }
                        let held = access.must_held_locks.contains(lock_field);
                        let found = guarded_verdict(access.kind, held);
                        if found == ParallelVerdict::Unknown {
                            refused.insert(indirect_refusal(access));
                        } else if found == ParallelVerdict::Unsafe {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::UnguardedAccess {
                                    field: field.clone(),
                                    required_lock: lock_field.clone(),
                                    kind: access.kind.proved().unwrap_or(access.kind),
                                },
                            });
                        }
                    }
                    ParallelDiscipline::Immutable { field }
                        if whole_object_matches_field(&access.field, field) =>
                    {
                        if !is_whole {
                            covered = true;
                        }
                        let found = immutable_verdict(access.kind);
                        if found == ParallelVerdict::Unknown {
                            refused.insert(indirect_refusal(access));
                        } else if found == ParallelVerdict::Unsafe {
                            verdict = verdict.join(ParallelVerdict::Unsafe);
                            diagnostics.push(ParallelDiagnostic {
                                function: summary.function.clone(),
                                unit_path: summary.unit_path.clone(),
                                line: access.line,
                                verdict: ParallelVerdict::Unsafe,
                                severity: None,
                                kind: ParallelDiagnosticKind::ImmutableWrite {
                                    field: field.clone(),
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
                let some_lock = !access.must_held_locks.is_empty();
                if uncovered_verdict(access.kind, some_lock) == ParallelVerdict::Unknown {
                    refused.insert(indirect_refusal(access));
                }
            }
        }
        master_refusals.insert(caller, refused);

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
    //    A whole-object access (`*`) touches every non-global member of its
    //    object and conflicts with any named-member or whole-object access on
    //    a potentially aliasing owner type.
    for (field, w_accesses) in &worker_accesses_by_field {
        // Master vs. worker conflict (only when that master actually spawns one
        // of the worker entries reaching `wa`).
        let mut master_lists = Vec::new();
        if field == WHOLE_OBJECT_FIELD {
            for (m_field, m_accesses) in &master_post_spawn_accesses_by_field {
                master_lists.push((m_field.as_str(), m_accesses.as_slice(), true));
            }
        } else {
            if let Some(m_accesses) = master_post_spawn_accesses_by_field.get(field) {
                master_lists.push((field.as_str(), m_accesses.as_slice(), false));
            }
            if let Some(m_whole) = master_post_spawn_accesses_by_field.get(WHOLE_OBJECT_FIELD) {
                master_lists.push((field.as_str(), m_whole.as_slice(), true));
            }
        }
        for (report_field, m_accesses, skip_globals) in master_lists {
            for (wa, w_entries, w_locks) in w_accesses {
                if skip_globals && wa.owner_type.as_deref() == Some("__global__") {
                    continue;
                }
                for (ma, m_entries) in m_accesses {
                    if skip_globals && ma.owner_type.as_deref() == Some("__global__") {
                        continue;
                    }
                    if !w_entries.iter().any(|e| m_entries.contains(e)) {
                        continue;
                    }
                    if !owner_types_may_alias(wa.owner_type.as_deref(), ma.owner_type.as_deref()) {
                        continue;
                    }
                    let common_lock = w_locks.iter().any(|l| ma.must_held_locks.contains(l));
                    let channel_ordered =
                        ordered_by_channel(wa, ma, &canon_ch, &disqualified_channels);
                    let found = conflict_verdict(wa.kind, ma.kind, common_lock || channel_ordered);
                    if found == ParallelVerdict::Unknown {
                        let access = if wa.kind.is_indirect() { wa } else { ma };
                        let side = if wa.kind.is_indirect() {
                            &mut worker_refusals
                        } else {
                            &mut master_refusals
                        };
                        side.entry(access.function.as_str())
                            .or_default()
                            .insert(indirect_refusal(access));
                    } else if found == ParallelVerdict::Unsafe {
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
                                field: report_field.to_owned(),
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
                let common_lock = locks1.iter().any(|l| locks2.contains(l));
                let channel_ordered =
                    ordered_by_channel(wa1, wa2, &canon_ch, &disqualified_channels);
                let found = conflict_verdict(wa1.kind, wa2.kind, common_lock || channel_ordered);
                if found == ParallelVerdict::Unknown {
                    let access = if wa1.kind.is_indirect() { wa1 } else { wa2 };
                    worker_refusals
                        .entry(access.function.as_str())
                        .or_default()
                        .insert(indirect_refusal(access));
                } else if found == ParallelVerdict::Unsafe {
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

        // Cross-check named-member worker accesses against whole-object worker accesses.
        if field != WHOLE_OBJECT_FIELD
            && let Some(w_whole) = worker_accesses_by_field.get(WHOLE_OBJECT_FIELD)
        {
            for (wa1, entries1, locks1) in w_accesses {
                if wa1.owner_type.as_deref() == Some("__global__") {
                    continue;
                }
                for (wa2, entries2, locks2) in w_whole {
                    let concurrent_workers = entries1.iter().any(|e1| {
                        entries2
                            .iter()
                            .any(|e2| e1 != e2 || entry_multi.contains(e1))
                    });
                    if !concurrent_workers {
                        continue;
                    }
                    if !owner_types_may_alias(wa1.owner_type.as_deref(), wa2.owner_type.as_deref())
                    {
                        continue;
                    }
                    let common_lock = locks1.iter().any(|l| locks2.contains(l));
                    let channel_ordered =
                        ordered_by_channel(wa1, wa2, &canon_ch, &disqualified_channels);
                    let found =
                        conflict_verdict(wa1.kind, wa2.kind, common_lock || channel_ordered);
                    if found == ParallelVerdict::Unknown {
                        let access = if wa1.kind.is_indirect() { wa1 } else { wa2 };
                        worker_refusals
                            .entry(access.function.as_str())
                            .or_default()
                            .insert(indirect_refusal(access));
                    } else if found == ParallelVerdict::Unsafe {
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
    }

    // 4b. Resolved chained/element/cast path conflict check
    //     (card PARALLEL-RACE-UNREAD-BASE-PRECISION):
    //     Compare held locks across concurrent accesses on each resolved path
    //     (and against plain/whole-object accesses on the same path). When at
    //     least one side holds a lock and conflicts with an unlocked or
    //     disjoint-lock access, report `Unsafe`; when concurrent reads hold
    //     disjoint locks, keep fail-closed `Unknown`.
    for (path, rw_list) in &resolved_worker_by_path {
        // Master (resolved) vs. Worker (resolved) on `path`.
        if let Some(rm_list) = resolved_master_by_path.get(path) {
            for (w_fn, wu, w_entries, w_locks, w_has_lock) in rw_list {
                for (m_fn, mu, m_entries, m_locks, m_has_lock) in rm_list {
                    if !*w_has_lock && !*m_has_lock {
                        continue;
                    }
                    if !w_entries.iter().any(|e| m_entries.contains(e)) {
                        continue;
                    }
                    if !owner_types_may_alias(unread_owner_type(wu), unread_owner_type(mu)) {
                        continue;
                    }
                    let common_lock = w_locks.iter().any(|l| m_locks.contains(l));
                    let found = conflict_verdict(wu.kind, mu.kind, common_lock);
                    if found == ParallelVerdict::Unsafe {
                        verdict = verdict.join(ParallelVerdict::Unsafe);
                        diagnostics.push(ParallelDiagnostic {
                            function: (*w_fn).to_owned(),
                            unit_path: summaries
                                .get(*w_fn)
                                .map(|s| s.unit_path.clone())
                                .unwrap_or_default(),
                            line: wu.line,
                            verdict: ParallelVerdict::Unsafe,
                            severity: None,
                            kind: ParallelDiagnosticKind::UnsynchronizedRace {
                                field: path.clone(),
                                other_function: (*m_fn).to_owned(),
                                other_line: mu.line,
                            },
                        });
                    } else if found == ParallelVerdict::Unknown || !common_lock {
                        if *w_has_lock {
                            worker_refusals
                                .entry(*w_fn)
                                .or_default()
                                .insert(unread_base_refusal(wu));
                        }
                        if *m_has_lock {
                            master_refusals
                                .entry(*m_fn)
                                .or_default()
                                .insert(unread_base_refusal(mu));
                        }
                    }
                }
            }
        }

        // Master (plain/whole-object) vs. Worker (resolved, locked) on `path`.
        let mut plain_master_lists = Vec::new();
        if let Some(m_accesses) = master_post_spawn_accesses_by_field.get(path) {
            plain_master_lists.push((m_accesses.as_slice(), false));
        }
        if let Some(m_whole) = master_post_spawn_accesses_by_field.get(WHOLE_OBJECT_FIELD) {
            plain_master_lists.push((m_whole.as_slice(), true));
        }
        for (m_accesses, skip_globals) in plain_master_lists {
            for (w_fn, wu, w_entries, w_locks, w_has_lock) in rw_list {
                if !*w_has_lock {
                    continue;
                }
                for (ma, m_entries) in m_accesses {
                    if skip_globals && ma.owner_type.as_deref() == Some("__global__") {
                        continue;
                    }
                    if !w_entries.iter().any(|e| m_entries.contains(e)) {
                        continue;
                    }
                    if !owner_types_may_alias(unread_owner_type(wu), ma.owner_type.as_deref()) {
                        continue;
                    }
                    let common_lock = w_locks.iter().any(|l| ma.must_held_locks.contains(l));
                    let found = conflict_verdict(wu.kind, ma.kind, common_lock);
                    if found == ParallelVerdict::Unsafe {
                        verdict = verdict.join(ParallelVerdict::Unsafe);
                        diagnostics.push(ParallelDiagnostic {
                            function: (*w_fn).to_owned(),
                            unit_path: summaries
                                .get(*w_fn)
                                .map(|s| s.unit_path.clone())
                                .unwrap_or_default(),
                            line: wu.line,
                            verdict: ParallelVerdict::Unsafe,
                            severity: None,
                            kind: ParallelDiagnosticKind::UnsynchronizedRace {
                                field: path.clone(),
                                other_function: ma.function.clone(),
                                other_line: ma.line,
                            },
                        });
                    } else if found == ParallelVerdict::Unknown {
                        worker_refusals
                            .entry(*w_fn)
                            .or_default()
                            .insert(unread_base_refusal(wu));
                    }
                }
            }
        }

        // Worker (resolved) vs. Worker (resolved) on `path`.
        for (i, (w_fn1, wu1, entries1, locks1, has_lock1)) in rw_list.iter().enumerate() {
            for (j, (w_fn2, wu2, entries2, locks2, has_lock2)) in rw_list.iter().enumerate() {
                if j < i || (!*has_lock1 && !*has_lock2) {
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
                if !owner_types_may_alias(unread_owner_type(wu1), unread_owner_type(wu2)) {
                    continue;
                }
                let common_lock = locks1.iter().any(|l| locks2.contains(l));
                let found = conflict_verdict(wu1.kind, wu2.kind, common_lock);
                if found == ParallelVerdict::Unsafe {
                    verdict = verdict.join(ParallelVerdict::Unsafe);
                    diagnostics.push(ParallelDiagnostic {
                        function: (*w_fn1).to_owned(),
                        unit_path: summaries
                            .get(*w_fn1)
                            .map(|s| s.unit_path.clone())
                            .unwrap_or_default(),
                        line: wu1.line,
                        verdict: ParallelVerdict::Unsafe,
                        severity: None,
                        kind: ParallelDiagnosticKind::UnsynchronizedRace {
                            field: path.clone(),
                            other_function: (*w_fn2).to_owned(),
                            other_line: wu2.line,
                        },
                    });
                } else if found == ParallelVerdict::Unknown || !common_lock {
                    if *has_lock1 {
                        worker_refusals
                            .entry(*w_fn1)
                            .or_default()
                            .insert(unread_base_refusal(wu1));
                    }
                    if *has_lock2 {
                        worker_refusals
                            .entry(*w_fn2)
                            .or_default()
                            .insert(unread_base_refusal(wu2));
                    }
                }
            }
        }

        // Worker (resolved, locked) vs. Worker (plain/whole-object) on `path`.
        let mut plain_worker_lists = Vec::new();
        if let Some(w_plain) = worker_accesses_by_field.get(path) {
            plain_worker_lists.push((w_plain.as_slice(), false));
        }
        if let Some(w_whole) = worker_accesses_by_field.get(WHOLE_OBJECT_FIELD) {
            plain_worker_lists.push((w_whole.as_slice(), true));
        }
        for (w_plain, skip_globals) in plain_worker_lists {
            for (w_fn1, wu1, entries1, locks1, has_lock1) in rw_list {
                if !*has_lock1 {
                    continue;
                }
                for (wa2, entries2, locks2) in w_plain {
                    if skip_globals && wa2.owner_type.as_deref() == Some("__global__") {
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
                    if !owner_types_may_alias(unread_owner_type(wu1), wa2.owner_type.as_deref()) {
                        continue;
                    }
                    let common_lock = locks1.iter().any(|l| locks2.contains(l));
                    let found = conflict_verdict(wu1.kind, wa2.kind, common_lock);
                    if found == ParallelVerdict::Unsafe {
                        verdict = verdict.join(ParallelVerdict::Unsafe);
                        diagnostics.push(ParallelDiagnostic {
                            function: (*w_fn1).to_owned(),
                            unit_path: summaries
                                .get(*w_fn1)
                                .map(|s| s.unit_path.clone())
                                .unwrap_or_default(),
                            line: wu1.line,
                            verdict: ParallelVerdict::Unsafe,
                            severity: None,
                            kind: ParallelDiagnosticKind::UnsynchronizedRace {
                                field: path.clone(),
                                other_function: wa2.function.clone(),
                                other_line: wa2.line,
                            },
                        });
                    } else if found == ParallelVerdict::Unknown {
                        worker_refusals
                            .entry(*w_fn1)
                            .or_default()
                            .insert(unread_base_refusal(wu1));
                    }
                }
            }
        }
    }

    // Master (resolved, locked) vs. Worker (plain/whole-object) on `path`.
    for (path, rm_list) in &resolved_master_by_path {
        let mut plain_worker_lists = Vec::new();
        if let Some(w_plain) = worker_accesses_by_field.get(path) {
            plain_worker_lists.push((w_plain.as_slice(), false));
        }
        if let Some(w_whole) = worker_accesses_by_field.get(WHOLE_OBJECT_FIELD) {
            plain_worker_lists.push((w_whole.as_slice(), true));
        }
        for (w_plain, skip_globals) in plain_worker_lists {
            for (m_fn, mu, m_entries, m_locks, m_has_lock) in rm_list {
                if !*m_has_lock {
                    continue;
                }
                for (wa, w_entries, w_locks) in w_plain {
                    if skip_globals && wa.owner_type.as_deref() == Some("__global__") {
                        continue;
                    }
                    if !w_entries.iter().any(|e| m_entries.contains(e)) {
                        continue;
                    }
                    if !owner_types_may_alias(wa.owner_type.as_deref(), unread_owner_type(mu)) {
                        continue;
                    }
                    let common_lock = w_locks.iter().any(|l| m_locks.contains(l));
                    let found = conflict_verdict(wa.kind, mu.kind, common_lock);
                    if found == ParallelVerdict::Unsafe {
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
                                field: path.clone(),
                                other_function: (*m_fn).to_owned(),
                                other_line: mu.line,
                            },
                        });
                    } else if found == ParallelVerdict::Unknown {
                        master_refusals
                            .entry(*m_fn)
                            .or_default()
                            .insert(unread_base_refusal(mu));
                    }
                }
            }
        }
    }

    for (function, refusals) in worker_refusals.iter().chain(&master_refusals) {
        if let Some(diagnostic) = summaries
            .get(*function)
            .and_then(|summary| refusal_diagnostic(summary, refusals))
        {
            verdict = verdict.join(ParallelVerdict::Unknown);
            diagnostics.push(diagnostic);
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

    #[test]
    fn array_member_value_use_matches_lean_model() {
        use ArrayDecayOutcome::{Access, KeptAddress, NoAccess};
        use MemberDeclClass::{DecayingArray, NonArray, UnknownType};
        use ValueUseContext::{
            AddressComparison, DereferencedRead, MutatingMemOp, PlainValue, PointerEscape,
            ReadOnlyCallArg, Unevaluated, UnmodeledCallArg,
        };

        assert_eq!(
            array_member_value_use(DecayingArray, MutatingMemOp),
            Access(AccessKind::Write)
        );
        assert_eq!(
            conflict_verdict(AccessKind::Write, AccessKind::Read, false),
            ParallelVerdict::Unsafe
        );
        assert_eq!(
            array_member_value_use(DecayingArray, UnmodeledCallArg),
            Access(AccessKind::AddressPassed)
        );
        assert_ne!(
            conflict_verdict(AccessKind::AddressPassed, AccessKind::Read, false),
            ParallelVerdict::Safe
        );
        assert_eq!(
            array_member_value_use(DecayingArray, PointerEscape),
            KeptAddress
        );
        assert_eq!(
            array_member_value_use(DecayingArray, PlainValue),
            KeptAddress
        );
        assert_eq!(
            array_member_value_use(DecayingArray, ReadOnlyCallArg),
            Access(AccessKind::Read)
        );
        assert_eq!(
            array_member_value_use(DecayingArray, DereferencedRead),
            Access(AccessKind::Read)
        );
        assert_eq!(array_member_value_use(DecayingArray, Unevaluated), NoAccess);
        assert_eq!(
            array_member_value_use(DecayingArray, AddressComparison),
            NoAccess
        );
        assert_eq!(
            array_member_value_use(UnknownType, MutatingMemOp),
            Access(AccessKind::WriteThrough)
        );
        assert_eq!(
            array_member_value_use(UnknownType, PointerEscape),
            KeptAddress
        );
        assert_eq!(
            array_member_value_use(NonArray, PlainValue),
            Access(AccessKind::Read)
        );
        assert_eq!(
            array_member_value_use(NonArray, MutatingMemOp),
            Access(AccessKind::WriteThrough)
        );
    }
}
