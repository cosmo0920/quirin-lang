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

//! The task route's `own<Buffer>` shared under a checked mutex, **from
//! source** (card CONF-12, `MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`).
//!
//! Card CONF-10 composed the task route's `ScopedTaskLedger` with the
//! `CheckedMutexInvariantV1` checker over one trace at the model level
//! (`qcore_core::task_mutex_share`), and no source text reached it. This module
//! is the source half: a task-route spelling of a mutex, a guard and a
//! `share … under …` capture, lowered so that **every CFG path** of the entry —
//! the success path and the failure edge of every allocation and every spawn —
//! becomes one `ComposedEvent` trace handed to the unedited
//! [`check_task_mutex_share`]. The module is admitted only when every path is.
//!
//! ```text
//! module     ::= one "concurrency checked;" marker, one entry, and workers the entry spawns
//! entry      ::= "fn" NAME "(" ")" "->" ("i32" | "unit") [effects] "{" stmt* [return] "}"
//! stmt       ::= "let" B "=" "qcore_buffer_new" "(" INT ")" "?" ";"   -- fallible: AllocError
//!              | "let" M "=" "mutex" "guards" B ";"                     -- Protect
//!              | "thread" "scope" S "{" stmt* "}"                       -- EnterScope … ExitScope
//!              | "let" H "=" "spawn" S W "(" share ("," share)* ")" "?" ";"  -- fallible: SpawnError
//!              | "join" "move" H ["?"] ";"                              -- Join
//!              | "with" "lock" M "as" G "{" inner* "}"                  -- Lock … Unlock
//!              | ("read" B | "write" B ["=" INT]) ";"                    -- an unguarded reach
//!              | "drop" B ";"                                           -- Unprotect* then Drop
//! share      ::= "share" B "under" M
//! worker     ::= "fn" W "(" P ":" "shared<Buffer>" ("," …)* ")" "->" "unit" "{" wstmt* ["return" ";"] "}"
//! wstmt      ::= "with" "lock" P "as" G "{" inner* "}" | ("read" P | "write" P ["=" INT]) ";"
//! inner      ::= "open" G ";" | "close" G ["unchanged"] ";" | ("read" NAME "with" G | "write" NAME "with" G ["=" INT]) ";"
//! ```
//!
//! # What decides what
//!
//! The lowering decides only what the source says: which names denote which
//! Buffer, generation, child and guard, and the shape of each path. Every
//! admission is the checkers':
//!
//! * the **judgment**, `admits_capture(OwnedBuffer, ShareUnderMutex,
//!   MutexShare)` — the row card CONF-12 adds through `TransferClass`'s
//!   `mediated_under` direction — classifies each capture against its worker
//!   parameter, and a parameter that is not `shared<Buffer>` is refused with
//!   the judgment's own reason;
//! * the **share gate** (rule 1 of `task_mutex_share`) decides whether the
//!   named generation is live, protects this Buffer, and whether the creator
//!   holds its custody — the lowering hands it the generation the name denotes
//!   *now*, live or not, and does not pre-judge it;
//! * the **reach gate** and the **release gate** (rules 2 and 3), the
//!   **ledger** (custody, reservation, completion, join, scope) and the **mutex
//!   checker** (every guard, every invariant, every reach of a protected
//!   payload) decide the rest, each on the composed trace.
//!
//! # The paths
//!
//! Every fallible site (`qcore_buffer_new(…)?`, `spawn …?`) splits the entry:
//! its success edge continues; its failure edge performs no `Acquire` (no
//! Buffer is minted) or no `Spawn` (no child is created) and propagates the
//! error. On a failure edge the entry's structured frame is released in a
//! fixed order — every outstanding child joined, then every live generation
//! destroyed, then every live Buffer dropped, then every open scope exited —
//! and that release is **checked like any other event**: the joins come first
//! because rule 3 refuses a release while a share is outstanding, and the
//! composed check is what admits it (`QCore.TaskMutexShareSource`
//! `theFailureCleanupPassesTheReleaseGate`). A normal exit releases nothing
//! implicitly: a Buffer not dropped, a generation not destroyed or a child not
//! joined there is the composition's `Unfinished` refusal.
//!
//! Each CFG path is lowered under **two schedules**: every child's body placed
//! immediately after its spawn, and every child's body placed immediately
//! before its join. The composition's reach and release rules are
//! interleaving-independent (`QCore.TaskMutexShare`
//! `aSharedBufferIsReachableOnlyThroughTheProtocol`,
//! `theLenderKeepsCustodyWhileShared`); the mutex checker's quiescence is
//! interleaving-relative (CONF-10's
//! `rule_three_refuses_a_release_the_mutex_checker_alone_admits`), so the
//! release gate is kept and the two extreme placements are both checked rather
//! than one chosen.
//!
//! # What this does not do
//!
//! It emits no C itself, and nothing is claimed about contention, data races in
//! C, deadlock or the C memory model. The Buffer's payload is one whole-payload
//! atom, as in `task_mutex_share`; payload values are not modelled, so a
//! `qcore_buffer_new` operand is read only as an `i32` literal.
//!
//! # The compile route (card `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`)
//!
//! `compile_files` lowers a module here on `source.task-mutex.v1` exactly when
//! [`selects_task_mutex_route`] holds: the module spells a mutex generation
//! beside a task expression **and** one of its functions lowers as this
//! grammar's entry. Every other module — one without a spawn, or one with any
//! statement, capture, parameter or effect outside the grammar — keeps the
//! route it had, `source.mutex.guard.v1`, and that route's refusal. A module
//! inside the grammar that a checker refuses is refused here, at the checker's
//! own code and span. [`CheckedTaskMutexModule::recheck`] rechecks every
//! path's certificate and the path plan itself, and
//! [`CheckedTaskMutexModule::program`] hands the paths to
//! `qcore_core::task_mutex_c_emit`.
use std::collections::{BTreeMap, BTreeSet};

use crate::frontend::*;
use crate::lexer::{Span, Symbol, Token, TokenKind};
use qcore_core::mutex_invariant::{InvariantWitness, MutexId};
use qcore_core::scoped_tasks::ROOT_TASK;
use qcore_core::task_mutex_c_emit::{CertifiedTrace, TaskMutexProgram};
use qcore_core::task_mutex_interleaving::{PathCoverage, covered_interleavings};
use qcore_core::task_mutex_share::{
    BufferAccess, BufferId, ComposedEvent, ComposedScope, ComposedTask, MutexShare,
    TaskMutexShareCertificate, TaskMutexShareRecheckError, TaskMutexShareRefusal,
    check_task_mutex_share, project_mutex_event, recheck_task_mutex_share_certificate,
};
use qcore_core::transfer::{
    AdmittedTransfer, ShareProtocol, TransferKind, TransferMode, admits_capture,
};

const ROOT: ComposedTask = ROOT_TASK as ComposedTask;

/// The worker parameter type a `share … under …` capture delivers.
pub const SHARED_BUFFER_TYPE: &str = "shared<Buffer>";

/// A module that declares a mutex generation **and** spells a task expression.
/// Syntactic only; it grants nothing.
pub fn has_source_task_mutex(source: &SourceProgram) -> bool {
    crate::source_mutex::has_source_mutex(source) && !source.task_expressions().is_empty()
}

/// The driver's selector for `source.task-mutex.v1`: [`has_source_task_mutex`],
/// and some function of the module lowers as this grammar's entry. It decides
/// shape only and no admission: a selected module still has every path checked.
/// A module outside the grammar is not selected, so it keeps its earlier route
/// and that route's refusal.
pub fn selects_task_mutex_route(source: &SourceProgram) -> bool {
    has_source_task_mutex(source)
        && source
            .declarations
            .iter()
            .filter(|declaration| declaration.value.kind == DeclarationKind::Function)
            .any(|declaration| lower_source_task_mutex(source, &declaration.value.name).is_ok())
}

/// Which edge ends a CFG path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathExit {
    /// Every fallible site succeeded and the entry returned normally.
    Normal,
    /// The allocation at this span failed and its `AllocError` propagated.
    AllocationFailed(Span),
    /// The spawn at this span failed and its `SpawnError` propagated.
    SpawnFailed(Span),
}

/// Where a child's body is placed in a path's trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChildSchedule {
    /// Immediately after its spawn.
    AfterSpawn,
    /// Immediately before its join (explicit, or the failure edge's).
    BeforeJoin,
}

/// One CFG path under one schedule: the composed trace the checker is given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskMutexPath {
    pub exit: PathExit,
    pub schedule: ChildSchedule,
    pub events: Vec<ComposedEvent>,
    /// Source span of the event at the same index.
    pub spans: Vec<Span>,
    /// Explicit source-spelled `i32` values for `Access { Write }` events,
    /// keyed by event index in `events`.
    pub writes: BTreeMap<usize, i32>,
}

/// The whole lowering of one entry: every path, both schedules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoweredTaskMutexModule {
    pub entry: String,
    pub paths: Vec<TaskMutexPath>,
    /// Source Buffer names and their composed identities, in allocation order.
    pub buffers: Vec<(String, BufferId)>,
    /// Source generation names, their identities and the Buffer each protects.
    pub generations: Vec<(String, MutexId, BufferId)>,
    /// The fallible sites, in source order.
    pub fallible_sites: Vec<PathExit>,
    /// The value each Buffer is allocated with.
    pub initial: BTreeMap<BufferId, i32>,
    /// The entry's `return INT;` value, or `None` for a `unit` entry.
    pub result: Option<i32>,
    /// The source functions whose bodies the paths contain: the entry and
    /// every worker it spawns.
    pub functions: BTreeSet<String>,
    /// Fallback span for a refusal that names no event.
    pub entry_span: Span,
}

/// A lowered module every path of which the composed check admitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedTaskMutexModule {
    pub lowered: LoweredTaskMutexModule,
    /// One certificate per path, in [`LoweredTaskMutexModule::paths`] order.
    pub certificates: Vec<TaskMutexShareCertificate>,
    /// Why every interleaving of each path of [`Self::program`] is admitted,
    /// in that program's order: published when the concurrent program was
    /// selected, and `None` for the serial program.
    pub concurrent: Option<Vec<PathCoverage>>,
}

/// Why a checked module's published evidence does not hold of its paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskMutexModuleRecheckError {
    /// The paths are not exactly the normal exit and every fallible site's
    /// failure edge, each under both schedules, with one certificate each.
    PathPlan,
    /// The certificate of the path at this index does not recheck.
    Path {
        index: usize,
        error: TaskMutexShareRecheckError,
    },
    /// The published coverage is not what the paths have.
    Coverage,
    /// An explicit write value names an index that is not a `Write` event.
    WriteValue { path: usize, event: usize },
}

/// The paths a lowering with these fallible sites has, in order. Lean twin:
/// `QCore.TaskMutexShareSource.paths`.
fn path_plan(sites: &[PathExit]) -> impl Iterator<Item = (PathExit, ChildSchedule)> + '_ {
    std::iter::once(PathExit::Normal)
        .chain(sites.iter().copied())
        .flat_map(|exit| {
            [ChildSchedule::AfterSpawn, ChildSchedule::BeforeJoin].map(|schedule| (exit, schedule))
        })
}

impl CheckedTaskMutexModule {
    /// Recheck the published evidence: the paths are the whole path plan of
    /// the fallible sites, and every path's certificate rechecks against that
    /// path's own trace. A published coverage must be the one those paths have.
    pub fn recheck(&self) -> Result<(), TaskMutexModuleRecheckError> {
        let paths = &self.lowered.paths;
        if self.certificates.len() != paths.len()
            || !path_plan(&self.lowered.fallible_sites)
                .eq(paths.iter().map(|path| (path.exit, path.schedule)))
        {
            return Err(TaskMutexModuleRecheckError::PathPlan);
        }
        for (index, (path, certificate)) in paths.iter().zip(&self.certificates).enumerate() {
            recheck_task_mutex_share_certificate(&path.events, certificate)
                .map_err(|error| TaskMutexModuleRecheckError::Path { index, error })?;
            for &event in path.writes.keys() {
                if !matches!(
                    path.events.get(event),
                    Some(ComposedEvent::Access {
                        access: BufferAccess::Write,
                        ..
                    })
                ) {
                    return Err(TaskMutexModuleRecheckError::WriteValue { path: index, event });
                }
            }
        }
        if let Some(coverage) = &self.concurrent {
            let recomputed = self
                .program()
                .and_then(|program| covered_interleavings(&program).ok());
            if recomputed.as_ref() != Some(coverage) {
                return Err(TaskMutexModuleRecheckError::Coverage);
            }
        }
        Ok(())
    }

    /// What `qcore_core::task_mutex_c_emit` renders: the paths whose children
    /// run directly after their spawns, the normal exit first and then one
    /// failure path per fallible site, in source order. `None` when the module
    /// has no normal path, which the lowering never produces.
    #[must_use]
    pub fn program(&self) -> Option<TaskMutexProgram> {
        let mut rendered = self
            .lowered
            .paths
            .iter()
            .zip(&self.certificates)
            .filter(|(path, _)| path.schedule == ChildSchedule::AfterSpawn);
        let trace =
            |(path, certificate): (&TaskMutexPath, &TaskMutexShareCertificate)| CertifiedTrace {
                events: path.events.clone(),
                certificate: certificate.clone(),
            };
        let (normal_path, normal_cert) = rendered
            .next()
            .filter(|(path, _)| path.exit == PathExit::Normal)?;
        let normal = trace((normal_path, normal_cert));
        Some(TaskMutexProgram {
            normal,
            failures: rendered.map(trace).collect(),
            initial: self.lowered.initial.clone(),
            writes: normal_path.writes.clone(),
            result: self.lowered.result,
        })
    }
}

fn failure(span: Span, message: impl Into<String>) -> SourceDiagnostic {
    SourceDiagnostic {
        code: "Q600",
        pass: SemanticPass::Concurrency,
        span,
        message: message.into(),
    }
}

fn word(token: Option<&Token>, expected: &str) -> bool {
    matches!(token.map(|t| &t.kind), Some(TokenKind::Word(w)) if w == expected)
}

fn symbol(token: Option<&Token>, expected: Symbol) -> bool {
    matches!(token.map(|t| &t.kind), Some(TokenKind::Symbol(s)) if *s == expected)
}

fn name(token: Option<&Token>) -> Option<&str> {
    match &token?.kind {
        TokenKind::Word(w) => Some(w),
        _ => None,
    }
}

/// The tokens inside `span`.
fn span_tokens(source: &SourceProgram, span: Span) -> Vec<Token> {
    source
        .tokens_near(span)
        .iter()
        .filter(|token| token.span.start >= span.start && token.span.end <= span.end)
        .cloned()
        .collect()
}

/// The tokens inside `span`, cut at the first `{` (a structured statement's
/// header).
fn header_tokens(source: &SourceProgram, span: Span) -> Vec<Token> {
    let mut tokens = span_tokens(source, span);
    if let Some(brace) = tokens
        .iter()
        .position(|token| token.kind == TokenKind::Symbol(Symbol::LeftBrace))
    {
        tokens.truncate(brace);
    }
    tokens
}

/// Spelled type text with whitespace removed, for an exact comparison.
fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// One step of the creator's straight-line script. Fallible steps split the
/// CFG; the rest are events.
#[derive(Clone, Debug)]
enum Step {
    Event(ComposedEvent, Option<i32>, Span),
    Alloc {
        buffer: BufferId,
        span: Span,
    },
    Spawn {
        scope: ComposedScope,
        child: ComposedTask,
        shares: Vec<MutexShare>,
        body: Vec<(ComposedEvent, Option<i32>, Span)>,
        span: Span,
    },
    Join {
        child: ComposedTask,
        span: Span,
    },
}

/// A critical section being lowered: its guard's source name and identity,
/// and the generation it holds.
#[derive(Clone, Copy)]
struct Section<'a> {
    name: &'a str,
    guard: u32,
    mutex: MutexId,
}

#[derive(Default)]
struct Lowering {
    steps: Vec<Step>,
    /// Source Buffer names to identities; a dropped name is removed.
    buffer_of: BTreeMap<String, BufferId>,
    all_buffers: Vec<(String, BufferId)>,
    /// Source generation names to identities, kept after destruction so a
    /// share naming a destroyed generation reaches the share gate as absent.
    mutex_of: BTreeMap<String, MutexId>,
    /// Live generations, in creation order, with the Buffer each protects.
    live_generations: Vec<(MutexId, BufferId)>,
    all_generations: Vec<(String, MutexId, BufferId)>,
    /// Handles not yet joined.
    handle_of: BTreeMap<String, ComposedTask>,
    /// Open scopes, innermost last.
    scopes: Vec<(String, ComposedScope)>,
    fallible_sites: Vec<PathExit>,
    next_buffer: BufferId,
    next_mutex: MutexId,
    next_guard: u32,
    next_task: ComposedTask,
    next_scope: ComposedScope,
    initial: BTreeMap<BufferId, i32>,
    functions: BTreeSet<String>,
    /// What the entry's effect row admits.
    effects: EntryEffects,
}

#[derive(Default, Clone, Copy)]
struct EntryEffects {
    alloc: bool,
    spawn: bool,
    join: bool,
    may_block: bool,
    alloc_error: bool,
    spawn_error: bool,
}

impl Lowering {
    fn event(&mut self, event: ComposedEvent, span: Span) {
        self.steps.push(Step::Event(event, None, span));
    }

    fn event_with_value(&mut self, event: ComposedEvent, value: Option<i32>, span: Span) {
        self.steps.push(Step::Event(event, value, span));
    }

    fn mint_guard(&mut self) -> u32 {
        self.next_guard += 1;
        self.next_guard
    }

    fn buffer(&self, name: Option<&str>, span: Span) -> Result<BufferId, SourceDiagnostic> {
        let name = name.ok_or_else(|| failure(span, "expected a Buffer name"))?;
        self.buffer_of.get(name).copied().ok_or_else(|| {
            failure(
                span,
                format!("`{name}` is not a live Buffer of this entry (allocated and not dropped)"),
            )
        })
    }
}

/// Lower one entry to its paths. Nothing here is evidence: every path still
/// has to pass [`check_task_mutex_share`] ([`LoweredTaskMutexModule::check`]).
pub fn lower_source_task_mutex(
    source: &SourceProgram,
    entry: &str,
) -> Result<LoweredTaskMutexModule, Vec<SourceDiagnostic>> {
    crate::module_imports::check_source_imports(source)?;
    lower(source, entry).map_err(|diagnostic| vec![diagnostic])
}

/// Lower, then check every path with the unedited composed check.
pub fn check_source_task_mutex(
    source: &SourceProgram,
    entry: &str,
) -> Result<CheckedTaskMutexModule, Vec<SourceDiagnostic>> {
    let lowered = lower_source_task_mutex(source, entry)?;
    let certificates = lowered.check().map_err(|diagnostic| vec![diagnostic])?;
    Ok(CheckedTaskMutexModule {
        lowered,
        certificates,
        concurrent: None,
    })
}

impl LoweredTaskMutexModule {
    /// Check every path; the first refusal refuses the module, located at the
    /// refused event's own source span and naming the path it was found on.
    pub fn check(&self) -> Result<Vec<TaskMutexShareCertificate>, SourceDiagnostic> {
        self.paths
            .iter()
            .map(|path| {
                check_task_mutex_share(&path.events).map_err(|refusal| self.locate(path, &refusal))
            })
            .collect()
    }

    /// Present one refusal at its own span, under the code its checker
    /// assigns (`Q6xx` for the mutex checker's, `Q600` for the ledger's and
    /// the composition's).
    pub fn locate(
        &self,
        path: &TaskMutexPath,
        refusal: &TaskMutexShareRefusal,
    ) -> SourceDiagnostic {
        let at = |event: Option<usize>| {
            event
                .and_then(|index| path.spans.get(index).copied())
                .unwrap_or(self.entry_span)
        };
        let on = format!("{:?} path, children {:?}", path.exit, path.schedule);
        match refusal {
            TaskMutexShareRefusal::Ledger { event, error } => SourceDiagnostic {
                code: "Q600",
                pass: SemanticPass::Concurrency,
                span: at(Some(*event)),
                message: format!("the scoped-task ledger refuses this on the {on}: {error:?}"),
            },
            TaskMutexShareRefusal::Composition { event, rule } => SourceDiagnostic {
                code: "Q600",
                pass: SemanticPass::Concurrency,
                span: at(*event),
                message: format!("the task/mutex composition refuses this on the {on}: {rule:?}"),
            },
            TaskMutexShareRefusal::Mutex(diagnostics) => {
                // The projected program skips ledger-only events, so its event
                // indices are mapped back to the composed trace's.
                let projected: Vec<usize> = path
                    .events
                    .iter()
                    .enumerate()
                    .filter(|(_, event)| project_mutex_event(event).is_some())
                    .map(|(index, _)| index)
                    .collect();
                let first = diagnostics.first();
                let span = first
                    .and_then(crate::source_mutex::event_index)
                    .and_then(|index| projected.get(index).copied())
                    .map_or(self.entry_span, |index| at(Some(index)));
                SourceDiagnostic {
                    code: first.map_or("Q600", |diagnostic| diagnostic.code()),
                    pass: SemanticPass::Concurrency,
                    span,
                    message: format!(
                        "the checked mutex model refuses this on the {on}: {diagnostics:?}"
                    ),
                }
            }
        }
    }
}

fn lower(source: &SourceProgram, entry: &str) -> Result<LoweredTaskMutexModule, SourceDiagnostic> {
    let module_span = source
        .declarations
        .first()
        .map_or(Span { start: 0, end: 0 }, |declaration| declaration.span);
    // The task route's own rule: a module that spawns carries one marker.
    let markers = source
        .declarations
        .iter()
        .filter(|declaration| declaration.value.kind == DeclarationKind::ConcurrencyProfile)
        .count();
    if markers != 1 {
        return Err(failure(
            module_span,
            "the task-mutex lowering requires exactly one `concurrency checked;` marker",
        ));
    }
    let mut entry_declaration = None;
    let mut workers = BTreeMap::new();
    for declaration in &source.declarations {
        if declaration.value.kind == DeclarationKind::Function {
            plain_function(source, declaration)?;
        }
        match declaration.value.kind {
            DeclarationKind::ConcurrencyProfile => {}
            DeclarationKind::Function if declaration.value.name == entry => {
                entry_declaration = Some(declaration);
            }
            DeclarationKind::Function => {
                workers.insert(declaration.value.name.clone(), declaration);
            }
            _ => {
                return Err(failure(
                    declaration.span,
                    format!(
                        "the task-mutex lowering admits one entry function and its \
                         `shared<Buffer>` workers; `{}` is outside it",
                        declaration.value.name
                    ),
                ));
            }
        }
    }
    let Some(declaration) = entry_declaration else {
        return Err(failure(
            module_span,
            format!("entry function `{entry}` has no source body in this module"),
        ));
    };
    if !declaration.value.parameters.is_empty() {
        return Err(failure(
            declaration.span,
            "the task-mutex entry takes no parameters",
        ));
    }
    let body = declaration
        .value
        .body
        .as_ref()
        .ok_or_else(|| failure(declaration.span, "entry function requires a source body"))?;
    let header = span_tokens(
        source,
        Span {
            start: declaration.span.start,
            end: body.span.start,
        },
    );
    let mut state = Lowering {
        effects: entry_effects(&header, declaration.span)?,
        ..Lowering::default()
    };
    let returns_i32 = match declaration
        .value
        .result_type
        .as_ref()
        .and_then(SourceResultType::executable_type)
    {
        Some(ExecutableResultType::I32) => true,
        Some(ExecutableResultType::Unit) => false,
        None => {
            return Err(failure(
                declaration.span,
                "the task-mutex entry returns `i32` or `unit`",
            ));
        }
    };
    let statements = body.statements.as_slice();
    let (last, rest) = match statements.split_last() {
        Some((last, rest)) if matches!(last.value, StatementKind::Return) => (Some(last), rest),
        _ => (None, statements),
    };
    let mut result = None;
    if let Some(last) = last {
        let tokens = header_tokens(source, last.span);
        let shape_ok = if returns_i32 {
            tokens.len() == 3 && matches!(tokens[1].kind, TokenKind::Integer(_))
        } else {
            tokens.len() == 2
        };
        if !shape_ok || !symbol(tokens.last(), Symbol::Semicolon) {
            return Err(failure(
                last.span,
                "the task-mutex entry ends with `return INT;` (an `i32` entry) or `return;`",
            ));
        }
        if returns_i32 {
            result = Some(i32_literal(tokens.get(1), last.span)?);
        }
    } else if returns_i32 {
        return Err(failure(
            body.span,
            "an `i32` task-mutex entry ends with `return INT;`",
        ));
    }
    for statement in rest {
        lower_parent_statement(source, statement, None, &workers, &mut state)?;
    }
    if let Some((scope, _)) = state.scopes.last() {
        return Err(failure(
            body.span,
            format!("thread scope `{scope}` is still open at the entry's end"),
        ));
    }

    // A path contains the entry and every worker it spawns. A function no path
    // contains would be published unchecked.
    if let Some((worker, declaration)) = workers
        .iter()
        .find(|(worker, _)| !state.functions.contains(*worker))
    {
        return Err(failure(
            declaration.span,
            format!("`{worker}` is never spawned, so no checked path contains its body"),
        ));
    }

    let paths = path_plan(&state.fallible_sites)
        .map(|(exit, schedule)| emit_path(&state.steps, exit, schedule))
        .collect();
    state.functions.insert(entry.to_owned());
    Ok(LoweredTaskMutexModule {
        entry: entry.to_owned(),
        paths,
        buffers: state.all_buffers,
        generations: state.all_generations,
        fallible_sites: state.fallible_sites,
        initial: state.initial,
        result,
        functions: state.functions,
        entry_span: declaration.span,
    })
}

/// A decimal literal of the route's one value type.
fn i32_literal(token: Option<&Token>, span: Span) -> Result<i32, SourceDiagnostic> {
    match token.map(|token| &token.kind) {
        Some(TokenKind::Integer(text)) => text.parse().ok(),
        _ => None,
    }
    .ok_or_else(|| failure(span, "a literal on this route is a decimal `i32`"))
}

/// A signed decimal `i32` literal (`[ "-" ], NAT`), range-checked with no
/// wrapping.
fn signed_i32_literal(tokens: &[Token], span: Span) -> Result<i32, SourceDiagnostic> {
    match tokens {
        [
            Token {
                kind: TokenKind::Integer(text),
                ..
            },
        ] => text.parse().ok(),
        [
            Token {
                kind: TokenKind::Symbol(Symbol::Minus),
                ..
            },
            Token {
                kind: TokenKind::Integer(text),
                ..
            },
        ] => format!("-{text}").parse().ok(),
        _ => None,
    }
    .ok_or_else(|| failure(span, "a literal on this route is a decimal `i32`"))
}

/// A function of this grammar starts `fn NAME (`, so it has no generic
/// parameters, and carries no contract, attribute or alias; its name is not
/// one the owned-buffer profile reserves.
fn plain_function(
    source: &SourceProgram,
    declaration: &Located<SourceDeclaration>,
) -> Result<(), SourceDiagnostic> {
    let value = &declaration.value;
    if let Some(refusal) =
        crate::source_contract_gate::first_refusal(value.function_contract.as_ref())
    {
        return Err(refusal);
    }
    let tokens = header_tokens(source, declaration.span);
    let reserved = matches!(
        value.name.as_str(),
        "qcore_buffer_new"
            | "qcore_buffer_read"
            | "qcore_buffer_write"
            | "qcore_stack_local"
            | "qcore_stack_read"
            | "qcore_raw_ptr"
            | "qcore_error_payload"
            | "AllocError"
            | "ArithmeticError"
    );
    if !word(tokens.first(), "fn")
        || name(tokens.get(1)) != Some(value.name.as_str())
        || !symbol(tokens.get(2), Symbol::LeftParen)
        || value.function_contract.is_some()
        || value.c_ffi.is_some()
        || value.platform_span.is_some()
        || value.alias_of.is_some()
        || reserved
    {
        return Err(failure(
            declaration.span,
            "a task-mutex function is `fn NAME(…)` with no generic parameter, contract, \
             attribute, alias or reserved name",
        ));
    }
    Ok(())
}

/// The entry's effect row: the names this route's statements require, and no
/// other. It directly follows the result type.
fn entry_effects(header: &[Token], span: Span) -> Result<EntryEffects, SourceDiagnostic> {
    let mut effects = EntryEffects::default();
    // `fn NAME ( ) -> TYPE` is six tokens.
    let start = 6;
    if header.len() <= start {
        return Ok(effects);
    }
    let bad = || {
        failure(
            span,
            "the task-mutex entry's effect row admits alloc, spawn, join, may_block, \
             throws<AllocError> and throws<SpawnError> only",
        )
    };
    if !word(header.get(start), "effects")
        || !symbol(header.get(start + 1), Symbol::LeftBrace)
        || !symbol(header.last(), Symbol::RightBrace)
    {
        return Err(bad());
    }
    let mut cursor = start + 2;
    let end = header.len() - 1;
    while cursor < end {
        match name(header.get(cursor)) {
            Some("alloc") => effects.alloc = true,
            Some("spawn") => effects.spawn = true,
            Some("join") => effects.join = true,
            Some("may_block") => effects.may_block = true,
            Some("throws")
                if symbol(header.get(cursor + 1), Symbol::Less)
                    && symbol(header.get(cursor + 3), Symbol::Greater) =>
            {
                match name(header.get(cursor + 2)) {
                    Some("AllocError") => effects.alloc_error = true,
                    Some("SpawnError") => effects.spawn_error = true,
                    _ => return Err(bad()),
                }
                cursor += 3;
            }
            _ => return Err(bad()),
        }
        cursor += 1;
        if cursor < end {
            if !symbol(header.get(cursor), Symbol::Comma) {
                return Err(bad());
            }
            cursor += 1;
        }
    }
    Ok(effects)
}

/// Lower one statement of the creator's body, outside or inside one of its
/// critical sections.
fn lower_parent_statement(
    source: &SourceProgram,
    statement: &Located<StatementKind>,
    section: Option<Section<'_>>,
    workers: &BTreeMap<String, &Located<SourceDeclaration>>,
    state: &mut Lowering,
) -> Result<(), SourceDiagnostic> {
    let span = statement.span;
    let tokens = header_tokens(source, span);
    let outside = |what: &str| -> Result<(), SourceDiagnostic> {
        if section.is_some() {
            return Err(failure(
                span,
                format!("{what} is outside a critical section only on this route"),
            ));
        }
        Ok(())
    };
    match &statement.value {
        StatementKind::Let {
            binding: Some(binding),
        } if word(tokens.get(3), "qcore_buffer_new") => {
            outside("an allocation")?;
            lower_alloc(&tokens, span, binding, state)
        }
        StatementKind::Let {
            binding: Some(binding),
        } if word(tokens.get(3), "mutex") => {
            outside("a mutex declaration")?;
            lower_protect(&tokens, span, binding, state)
        }
        StatementKind::Let {
            binding: Some(binding),
        } if word(tokens.get(3), "spawn") => {
            outside("a spawn")?;
            lower_spawn(source, span, binding, workers, state)
        }
        StatementKind::Expression if word(tokens.first(), "join") => {
            outside("a join")?;
            lower_join(&tokens, span, state)
        }
        StatementKind::ThreadScope { name: scope, body } => {
            outside("a thread scope")?;
            if let Some(clause) = source.scope_clause(span) {
                return Err(failure(
                    clause,
                    "a thread scope on this route is exactly `thread scope NAME { … }`",
                ));
            }
            state.next_scope += 1;
            let id = state.next_scope;
            state.scopes.push((scope.clone(), id));
            state.event(
                ComposedEvent::EnterScope {
                    task: ROOT,
                    scope: id,
                },
                span,
            );
            for inner in &body.statements {
                lower_parent_statement(source, inner, None, workers, state)?;
            }
            state.scopes.pop();
            let exit = Span {
                start: body.span.end.saturating_sub(1),
                end: body.span.end,
            };
            state.event(
                ComposedEvent::ExitScope {
                    task: ROOT,
                    scope: id,
                },
                exit,
            );
            Ok(())
        }
        StatementKind::WithLock { guard, body } => {
            if section.is_some() {
                return Err(failure(
                    span,
                    "a nested critical section is outside this route (it declares no lock ranks)",
                ));
            }
            let mutex_name = name(tokens.get(2));
            let mutex = mutex_name
                .and_then(|mutex_name| state.mutex_of.get(mutex_name).copied())
                .ok_or_else(|| {
                    failure(span, "`with lock` names a mutex generation of this entry")
                })?;
            let guard_id = state.mint_guard();
            state.event(
                ComposedEvent::Lock {
                    task: ROOT,
                    mutex,
                    guard: guard_id,
                },
                span,
            );
            let inner = Section {
                name: guard,
                guard: guard_id,
                mutex,
            };
            for statement in &body.statements {
                lower_parent_statement(source, statement, Some(inner), workers, state)?;
            }
            let exit = Span {
                start: body.span.end.saturating_sub(1),
                end: body.span.end,
            };
            state.event(
                ComposedEvent::Unlock {
                    task: ROOT,
                    guard: guard_id,
                },
                exit,
            );
            Ok(())
        }
        StatementKind::Drop { place: Some(place) } => {
            outside("a drop")?;
            if tokens.len() != 3 || !symbol(tokens.get(2), Symbol::Semicolon) {
                return Err(failure(span, "a release is exactly `drop BUFFER;`"));
            }
            let buffer = state.buffer(Some(place), span)?;
            // The generations over this Buffer are destroyed first, newest
            // first: the release gate decides each.
            let protecting: Vec<MutexId> = state
                .live_generations
                .iter()
                .rev()
                .filter(|(_, protects)| *protects == buffer)
                .map(|(mutex, _)| *mutex)
                .collect();
            for mutex in protecting {
                state.event(ComposedEvent::Unprotect { task: ROOT, mutex }, span);
                state.live_generations.retain(|(live, _)| *live != mutex);
            }
            state.event(ComposedEvent::Drop { task: ROOT, buffer }, span);
            state.buffer_of.remove(place);
            Ok(())
        }
        StatementKind::Expression => {
            let (event, value) = lower_inner(&tokens, span, ROOT, section, |name, span| {
                state.buffer(name, span)
            })?;
            state.event_with_value(event, value, span);
            Ok(())
        }
        _ => Err(failure(
            span,
            "statement is outside the task-mutex lowering's grammar",
        )),
    }
}

/// `open G;`, `close G [unchanged];`, `read B [with G];`,
/// `write B [with G] [= INT];` — shared by the creator and its workers.
/// `resolve` names the Buffer.
fn lower_inner(
    tokens: &[Token],
    span: Span,
    task: ComposedTask,
    section: Option<Section<'_>>,
    resolve: impl FnOnce(Option<&str>, Span) -> Result<BufferId, SourceDiagnostic>,
) -> Result<(ComposedEvent, Option<i32>), SourceDiagnostic> {
    let names_guard =
        |index: usize| section.is_some_and(|section| name(tokens.get(index)) == Some(section.name));
    let in_section = || {
        section.ok_or_else(|| {
            failure(
                span,
                "this statement names a guard and is admitted only inside its critical section",
            )
        })
    };
    if word(tokens.first(), "open") {
        let section = in_section()?;
        if tokens.len() != 3 || !names_guard(1) || !symbol(tokens.get(2), Symbol::Semicolon) {
            return Err(failure(span, "this statement is exactly `open GUARD;`"));
        }
        return Ok((
            ComposedEvent::OpenInvariant {
                task,
                guard: section.guard,
            },
            None,
        ));
    }
    if word(tokens.first(), "close") {
        let section = in_section()?;
        let witness = if tokens.len() == 4
            && word(tokens.get(2), "unchanged")
            && names_guard(1)
            && symbol(tokens.get(3), Symbol::Semicolon)
        {
            // Checked by the mutex model, not declared.
            InvariantWitness::NoWriteOccurred
        } else if tokens.len() == 3 && names_guard(1) && symbol(tokens.get(2), Symbol::Semicolon) {
            InvariantWitness::Declared {
                invariant: section.mutex,
            }
        } else {
            return Err(failure(
                span,
                "this statement is exactly `close GUARD;` or `close GUARD unchanged;`",
            ));
        };
        return Ok((
            ComposedEvent::CloseInvariant {
                task,
                guard: section.guard,
                witness,
            },
            None,
        ));
    }
    let access = if word(tokens.first(), "read") {
        BufferAccess::Read
    } else if word(tokens.first(), "write") {
        BufferAccess::Write
    } else {
        return Err(failure(
            span,
            "statement is outside the task-mutex lowering's grammar",
        ));
    };
    let bad_reach = || {
        failure(
            span,
            "a reach is `read NAME;`, `write NAME [= INT];`, `read NAME with GUARD;` or \
             `write NAME with GUARD [= INT];`",
        )
    };
    let (guard, value) = if symbol(tokens.last(), Symbol::Semicolon) {
        if word(tokens.get(2), "with") {
            let section = in_section()?;
            if !names_guard(3) {
                return Err(failure(
                    span,
                    "a guarded reach names this critical section's own guard",
                ));
            }
            if tokens.len() == 5 {
                (Some(section.guard), None)
            } else if access == BufferAccess::Write
                && tokens.len() >= 7
                && symbol(tokens.get(4), Symbol::Equal)
            {
                let value = signed_i32_literal(&tokens[5..tokens.len() - 1], span)?;
                (Some(section.guard), Some(value))
            } else {
                return Err(bad_reach());
            }
        } else if tokens.len() == 3 {
            (None, None)
        } else if access == BufferAccess::Write
            && tokens.len() >= 5
            && symbol(tokens.get(2), Symbol::Equal)
        {
            let value = signed_i32_literal(&tokens[3..tokens.len() - 1], span)?;
            (None, Some(value))
        } else {
            return Err(bad_reach());
        }
    } else {
        return Err(bad_reach());
    };
    let buffer = resolve(name(tokens.get(1)), span)?;
    Ok((
        ComposedEvent::Access {
            task,
            buffer,
            access,
            guard,
        },
        value,
    ))
}

/// `let B = qcore_buffer_new(INT)?;`
fn lower_alloc(
    tokens: &[Token],
    span: Span,
    binding: &str,
    state: &mut Lowering,
) -> Result<(), SourceDiagnostic> {
    let shape = tokens.len() == 9
        && symbol(tokens.get(2), Symbol::Equal)
        && symbol(tokens.get(4), Symbol::LeftParen)
        && matches!(tokens.get(5).map(|t| &t.kind), Some(TokenKind::Integer(_)))
        && symbol(tokens.get(6), Symbol::RightParen)
        && symbol(tokens.get(7), Symbol::Question)
        && symbol(tokens.get(8), Symbol::Semicolon);
    if !shape {
        return Err(failure(
            span,
            "an allocation on this route is exactly `let NAME = qcore_buffer_new(INT)?;`",
        ));
    }
    if !state.effects.alloc || !state.effects.alloc_error {
        return Err(failure(
            span,
            "an allocation requires the alloc and throws<AllocError> effects",
        ));
    }
    if state.buffer_of.contains_key(binding) || state.mutex_of.contains_key(binding) {
        return Err(failure(
            span,
            format!("`{binding}` is already bound in this entry"),
        ));
    }
    let initial = i32_literal(tokens.get(5), span)?;
    state.next_buffer += 1;
    let buffer = state.next_buffer;
    state.initial.insert(buffer, initial);
    state.buffer_of.insert(binding.to_owned(), buffer);
    state.all_buffers.push((binding.to_owned(), buffer));
    state.fallible_sites.push(PathExit::AllocationFailed(span));
    state.steps.push(Step::Alloc { buffer, span });
    Ok(())
}

/// `let M = mutex guards B;`
fn lower_protect(
    tokens: &[Token],
    span: Span,
    binding: &str,
    state: &mut Lowering,
) -> Result<(), SourceDiagnostic> {
    if tokens.len() != 7
        || !symbol(tokens.get(2), Symbol::Equal)
        || !word(tokens.get(4), "guards")
        || !symbol(tokens.get(6), Symbol::Semicolon)
    {
        return Err(failure(
            span,
            "a mutex declaration on this route is exactly `let NAME = mutex guards BUFFER;` \
             (lock ranks are outside it)",
        ));
    }
    if state.buffer_of.contains_key(binding) || state.mutex_of.contains_key(binding) {
        return Err(failure(
            span,
            format!("`{binding}` is already bound in this entry"),
        ));
    }
    let buffer = state.buffer(name(tokens.get(5)), span)?;
    state.next_mutex += 1;
    let mutex = state.next_mutex;
    state.mutex_of.insert(binding.to_owned(), mutex);
    state.live_generations.push((mutex, buffer));
    state
        .all_generations
        .push((binding.to_owned(), mutex, buffer));
    state.event(
        ComposedEvent::Protect {
            task: ROOT,
            mutex,
            buffer,
            invariant: mutex,
        },
        span,
    );
    Ok(())
}

/// `join move H;` or `join move H?;`
fn lower_join(tokens: &[Token], span: Span, state: &mut Lowering) -> Result<(), SourceDiagnostic> {
    let shape = word(tokens.get(1), "move")
        && match tokens.len() {
            4 => symbol(tokens.get(3), Symbol::Semicolon),
            5 => {
                symbol(tokens.get(3), Symbol::Question) && symbol(tokens.get(4), Symbol::Semicolon)
            }
            _ => false,
        };
    if !shape {
        return Err(failure(
            span,
            "a join on this route is exactly `join move HANDLE;` (its worker returns `unit`)",
        ));
    }
    if !state.effects.join || !state.effects.may_block {
        return Err(failure(span, "join requires join and may_block effects"));
    }
    let handle = name(tokens.get(2)).unwrap_or_default();
    let child = state.handle_of.remove(handle).ok_or_else(|| {
        failure(
            span,
            format!("`{handle}` is not an unjoined task handle of this entry"),
        )
    })?;
    state.steps.push(Step::Join { child, span });
    Ok(())
}

/// `let H = spawn S W(share B under M, …)?;`
fn lower_spawn(
    source: &SourceProgram,
    span: Span,
    binding: &str,
    workers: &BTreeMap<String, &Located<SourceDeclaration>>,
    state: &mut Lowering,
) -> Result<(), SourceDiagnostic> {
    let Some(expression) = source
        .task_expressions()
        .iter()
        .find(|expression| expression.statement_span == span)
    else {
        return Err(failure(span, "expected a spawn expression"));
    };
    let SourceTaskExpressionKind::Spawn {
        scope,
        worker,
        captures,
    } = &expression.kind
    else {
        return Err(failure(span, "expected a spawn expression"));
    };
    if !expression.propagates_error {
        return Err(failure(
            span,
            "a spawn on this route discriminates its failure with `?`",
        ));
    }
    source
        .read_task_local(span, expression.span)
        .map_err(|(span, message)| failure(span, message))?;
    if !state.effects.spawn || !state.effects.spawn_error {
        return Err(failure(
            span,
            "spawn requires spawn and throws<SpawnError> effects",
        ));
    }
    let Some((scope_name, scope_id)) = state.scopes.last().cloned() else {
        return Err(failure(span, "a spawn names an open thread scope"));
    };
    if scope.value != scope_name {
        return Err(failure(
            scope.span,
            "a spawn names the innermost open thread scope",
        ));
    }
    let declaration = workers.get(&worker.value).ok_or_else(|| {
        failure(
            worker.span,
            format!(
                "spawn worker `{}` is not a source worker of this module",
                worker.value
            ),
        )
    })?;
    if declaration.value.parameters.len() != captures.len() {
        return Err(failure(
            worker.span,
            format!(
                "spawn worker `{}` expects {} captures, received {}",
                worker.value,
                declaration.value.parameters.len(),
                captures.len()
            ),
        ));
    }
    if state.handle_of.contains_key(binding) {
        return Err(failure(
            span,
            format!("`{binding}` is already a live handle"),
        ));
    }

    // Each capture: classified by the judgment against its parameter, then
    // resolved to the Buffer and the generation the names denote now.
    let mut shares = Vec::new();
    let mut bound = BTreeMap::new();
    for (capture, parameter) in captures.iter().zip(&declaration.value.parameters) {
        let SourceCaptureMode::ShareUnderMutex { mutex } = &capture.value.mode else {
            return Err(failure(
                capture.span,
                "the task-mutex lowering admits `share BUFFER under MUTEX` captures only; \
                 copy, move, read-share and lend captures are the task route's",
            ));
        };
        let SourcePlace::Name(place) = &capture.value.place.value else {
            return Err(failure(
                capture.span,
                "a mutex share names a whole Buffer binding",
            ));
        };
        let received = if compact(&parameter.type_source) == SHARED_BUFFER_TYPE {
            TransferKind::MutexShare
        } else if compact(&parameter.type_source).starts_with("own<Buffer") {
            TransferKind::OwnedBuffer
        } else if compact(&parameter.type_source).starts_with("borrow<Buffer") {
            TransferKind::ReadLoan
        } else if compact(&parameter.type_source).starts_with("lend<Buffer") {
            TransferKind::WriteLease
        } else {
            TransferKind::Unmodeled
        };
        match admits_capture(
            TransferKind::OwnedBuffer,
            TransferMode::ShareUnderMutex,
            received,
        ) {
            Ok(AdmittedTransfer::ShareUnderMutex(ShareProtocol::CheckedMutex)) => {}
            Ok(other) => {
                return Err(failure(
                    capture.span,
                    format!(
                        "the transferability judgment admits this capture as {other:?}, which \
                         is not a mutex-mediated share"
                    ),
                ));
            }
            Err(refusal) => {
                return Err(failure(
                    capture.span,
                    format!(
                        "the transferability judgment refuses this capture: `share {} under {}` \
                         delivers `{SHARED_BUFFER_TYPE}` and the worker declares `{}` \
                         ({refusal:?})",
                        place.value, mutex.value, parameter.type_source
                    ),
                ));
            }
        }
        let buffer = state.buffer(Some(&place.value), place.span)?;
        let generation = state.mutex_of.get(&mutex.value).copied().ok_or_else(|| {
            failure(
                mutex.span,
                format!(
                    "`{}` is not a mutex generation of this entry: a Buffer crosses under a \
                     verified mutex protocol, and this capture names none",
                    mutex.value
                ),
            )
        })?;
        shares.push(MutexShare {
            buffer,
            mutex: generation,
        });
        bound.insert(parameter.name.value.clone(), (buffer, generation));
    }

    state.next_task += 1;
    let child = state.next_task;
    let body = lower_worker(source, declaration, child, &bound, state)?;
    state.handle_of.insert(binding.to_owned(), child);
    state.functions.insert(worker.value.clone());
    state.fallible_sites.push(PathExit::SpawnFailed(span));
    state.steps.push(Step::Spawn {
        scope: scope_id,
        child,
        shares,
        body,
        span,
    });
    Ok(())
}

/// A worker's body, lowered as child `child`: its critical sections over the
/// shares it received, then its completion.
fn lower_worker(
    source: &SourceProgram,
    declaration: &Located<SourceDeclaration>,
    child: ComposedTask,
    bound: &BTreeMap<String, (BufferId, MutexId)>,
    state: &mut Lowering,
) -> Result<Vec<(ComposedEvent, Option<i32>, Span)>, SourceDiagnostic> {
    let body = declaration
        .value
        .body
        .as_ref()
        .ok_or_else(|| failure(declaration.span, "a worker requires a source body"))?;
    let header = span_tokens(
        source,
        Span {
            start: declaration.span.start,
            end: body.span.start,
        },
    );
    let arrow = header
        .iter()
        .position(|token| symbol(Some(token), Symbol::Arrow))
        .ok_or_else(|| failure(declaration.span, "a worker declares its result"))?;
    if header.len() != arrow + 2 || !word(header.get(arrow + 1), "unit") {
        return Err(failure(
            declaration.span,
            "a task-mutex worker returns `unit` and declares no effects",
        ));
    }
    for parameter in &declaration.value.parameters {
        if compact(&parameter.type_source) != SHARED_BUFFER_TYPE || parameter.usage.is_some() {
            return Err(failure(
                parameter.type_span,
                format!(
                    "a task-mutex worker parameter is exactly `NAME: {SHARED_BUFFER_TYPE}` \
                     (ungraded)"
                ),
            ));
        }
    }
    let statements = body.statements.as_slice();
    let rest = match statements.split_last() {
        Some((last, rest)) if matches!(last.value, StatementKind::Return) => {
            let tokens = header_tokens(source, last.span);
            if tokens.len() != 2 || !symbol(tokens.get(1), Symbol::Semicolon) {
                return Err(failure(last.span, "a worker ends with `return;`"));
            }
            rest
        }
        _ => statements,
    };
    let share_of = |name: Option<&str>, span: Span| {
        name.and_then(|name| bound.get(name).copied())
            .ok_or_else(|| {
                failure(
                    span,
                    "a worker reaches only a `shared<Buffer>` parameter it received",
                )
            })
    };
    let mut events = Vec::new();
    for statement in rest {
        let span = statement.span;
        let tokens = header_tokens(source, span);
        match &statement.value {
            StatementKind::WithLock { guard, body } => {
                let (_, mutex) = share_of(name(tokens.get(2)), span)?;
                let guard_id = state.mint_guard();
                events.push((
                    ComposedEvent::Lock {
                        task: child,
                        mutex,
                        guard: guard_id,
                    },
                    None,
                    span,
                ));
                let section = Section {
                    name: guard,
                    guard: guard_id,
                    mutex,
                };
                for inner in &body.statements {
                    let tokens = header_tokens(source, inner.span);
                    if !matches!(inner.value, StatementKind::Expression) {
                        return Err(failure(
                            inner.span,
                            "a worker's critical section holds open, close and guarded reaches \
                             only",
                        ));
                    }
                    let (event, value) =
                        lower_inner(&tokens, inner.span, child, Some(section), |n, s| {
                            share_of(n, s).map(|(buffer, _)| buffer)
                        })?;
                    events.push((event, value, inner.span));
                }
                let exit = Span {
                    start: body.span.end.saturating_sub(1),
                    end: body.span.end,
                };
                events.push((
                    ComposedEvent::Unlock {
                        task: child,
                        guard: guard_id,
                    },
                    None,
                    exit,
                ));
            }
            StatementKind::Expression => {
                let (event, value) = lower_inner(&tokens, span, child, None, |n, s| {
                    share_of(n, s).map(|(buffer, _)| buffer)
                })?;
                events.push((event, value, span));
            }
            _ => {
                return Err(failure(
                    span,
                    "a task-mutex worker's body holds critical sections and reaches only",
                ));
            }
        }
    }
    let end = Span {
        start: body.span.end.saturating_sub(1),
        end: body.span.end,
    };
    events.push((ComposedEvent::Complete { child }, None, end));
    Ok(events)
}

/// One CFG path under one schedule.
///
/// The failure edge at `exit` performs no `Acquire` or `Spawn`, then releases
/// the frame in the fixed order the module header states: outstanding
/// children joined (each child's body first under
/// [`ChildSchedule::BeforeJoin`]), live generations destroyed newest first,
/// live Buffers dropped newest first, open scopes exited innermost first.
fn emit_path(steps: &[Step], exit: PathExit, schedule: ChildSchedule) -> TaskMutexPath {
    let mut events = Vec::new();
    let mut spans = Vec::new();
    let mut writes = BTreeMap::new();
    let mut push =
        |events: &mut Vec<ComposedEvent>, event: ComposedEvent, value: Option<i32>, span: Span| {
            if let Some(value) = value {
                writes.insert(events.len(), value);
            }
            events.push(event);
            spans.push(span);
        };
    // The frame, tracked as the path runs, for the failure edge's release.
    let mut buffers: Vec<BufferId> = Vec::new();
    let mut generations: Vec<(MutexId, BufferId)> = Vec::new();
    let mut outstanding: Vec<OutstandingChild<'_>> = Vec::new();
    let mut scopes: Vec<ComposedScope> = Vec::new();
    for step in steps {
        match step {
            Step::Alloc { span, .. } if exit == PathExit::AllocationFailed(*span) => {
                release(
                    &mut events,
                    &mut push,
                    *span,
                    schedule,
                    outstanding,
                    generations,
                    buffers,
                    scopes,
                );
                return TaskMutexPath {
                    exit,
                    schedule,
                    events,
                    spans,
                    writes,
                };
            }
            Step::Spawn { span, .. } if exit == PathExit::SpawnFailed(*span) => {
                release(
                    &mut events,
                    &mut push,
                    *span,
                    schedule,
                    outstanding,
                    generations,
                    buffers,
                    scopes,
                );
                return TaskMutexPath {
                    exit,
                    schedule,
                    events,
                    spans,
                    writes,
                };
            }
            Step::Alloc { buffer, span } => {
                push(
                    &mut events,
                    ComposedEvent::Acquire { buffer: *buffer },
                    None,
                    *span,
                );
                buffers.push(*buffer);
            }
            Step::Spawn {
                scope,
                child,
                shares,
                body,
                span,
            } => {
                push(
                    &mut events,
                    ComposedEvent::Spawn {
                        parent: ROOT,
                        scope: *scope,
                        child: *child,
                        shares: shares.clone(),
                    },
                    None,
                    *span,
                );
                if schedule == ChildSchedule::AfterSpawn {
                    for (event, value, span) in body {
                        push(&mut events, event.clone(), *value, *span);
                    }
                }
                outstanding.push((*child, body.as_slice()));
            }
            Step::Join { child, span } => {
                if let Some(position) = outstanding.iter().position(|(id, _)| id == child) {
                    let (_, body) = outstanding.remove(position);
                    if schedule == ChildSchedule::BeforeJoin {
                        for (event, value, span) in body {
                            push(&mut events, event.clone(), *value, *span);
                        }
                    }
                }
                push(
                    &mut events,
                    ComposedEvent::Join {
                        parent: ROOT,
                        child: *child,
                    },
                    None,
                    *span,
                );
            }
            Step::Event(event, value, span) => {
                match event {
                    ComposedEvent::Protect { mutex, buffer, .. } => {
                        generations.push((*mutex, *buffer));
                    }
                    ComposedEvent::Unprotect { mutex, .. } => {
                        generations.retain(|(live, _)| live != mutex);
                    }
                    ComposedEvent::Drop { buffer, .. } => buffers.retain(|live| live != buffer),
                    ComposedEvent::EnterScope { scope, .. } => scopes.push(*scope),
                    ComposedEvent::ExitScope { scope, .. } => scopes.retain(|open| open != scope),
                    _ => {}
                }
                push(&mut events, event.clone(), *value, *span);
            }
        }
    }
    TaskMutexPath {
        exit,
        schedule,
        events,
        spans,
        writes,
    }
}

/// The failure edge's release of the frame, at the failing site's span.
type OutstandingChild<'a> = (ComposedTask, &'a [(ComposedEvent, Option<i32>, Span)]);

#[allow(clippy::too_many_arguments)]
fn release(
    events: &mut Vec<ComposedEvent>,
    push: &mut impl FnMut(&mut Vec<ComposedEvent>, ComposedEvent, Option<i32>, Span),
    span: Span,
    schedule: ChildSchedule,
    outstanding: Vec<OutstandingChild<'_>>,
    generations: Vec<(MutexId, BufferId)>,
    buffers: Vec<BufferId>,
    scopes: Vec<ComposedScope>,
) {
    for (child, body) in outstanding {
        if schedule == ChildSchedule::BeforeJoin {
            for (event, value, at) in body {
                push(events, event.clone(), *value, *at);
            }
        }
        push(
            events,
            ComposedEvent::Join {
                parent: ROOT,
                child,
            },
            None,
            span,
        );
    }
    for (mutex, _) in generations.into_iter().rev() {
        push(
            events,
            ComposedEvent::Unprotect { task: ROOT, mutex },
            None,
            span,
        );
    }
    for buffer in buffers.into_iter().rev() {
        push(
            events,
            ComposedEvent::Drop { task: ROOT, buffer },
            None,
            span,
        );
    }
    for scope in scopes.into_iter().rev() {
        push(
            events,
            ComposedEvent::ExitScope { task: ROOT, scope },
            None,
            span,
        );
    }
}
