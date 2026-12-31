//! Card TASK-TRACE-FAILURE-SCRIPTS: the scoped-task route's scripted runs bound
//! to the Lean lowering `QCore.SourceTaskFailures.lower`.
//!
//! Each row of `source_task_failure.vectors.json` is a program with its failure
//! arms written out and a script of refused allocations and creations. The Lean
//! side decides every row in `QCore.Vectors.SourceTaskFailuresVectors`; this
//! test renders the same row to source text, compiles it through
//! `compile_files`, runs the reference execution under the same script, and
//! requires
//!
//! * the same acceptance decision;
//! * the same refusal of a script with a decision the run never asks for;
//! * the same trace, event for event, failures included;
//! * the class `scripted_trace_class` states: `declare` admits the trace unless
//!   two of its events are equal.
//!
//! Card TASK-TRACE-LOANS-WRITES adds `source_task_sharing.vectors.json`: rows
//! that write a Buffer or lend it to borrowing workers, decided in
//! `QCore.Vectors.SourceTaskSharingVectors` and compared here in the same way.
//!
//! Card TASK-TRACE-LEDGER-ACCEPTANCE adds `task_ledger_paths.vectors.json`: the
//! ledger steps the checker takes on every path of every function, decided in
//! `QCore.Vectors.TaskLedgerPathsVectors`.
//!
//! `source_task_leases.vectors.json` has the programs with range write leases,
//! decided in `QCore.Vectors.SourceTaskLeasesVectors`. Such a run has no trace
//! (constraint 15n), so its rows compare the reference run's own events and the
//! position at which `reference_trace` refuses them.
//!
//! What this does **not** establish: that the Rust route computes `lower` on
//! programs or scripts outside these rows (a sample, not a proof), or anything
//! about the emitted C. The renderer is part of the comparison.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile, VectorRow};
use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::scoped_tasks::{
    Custodian, LedgerStep, ResourceState, ScopedTaskLedger, TaskOutcome,
};
use qcore_core::task_execution::{
    TaskEvent, TaskExecutionObservation, TaskExecutionScript,
    execute_task_module_with_worker_allocations, task_ledger_paths,
};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, ReferenceTraceError, TraceDeriveError,
    reference_trace,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The cells of a `cons`/`nil` constructor list.
fn cells<'a>(mut list: CtorValue<'a>, id: &str) -> Vec<CtorValue<'a>> {
    let mut out = Vec::new();
    while list.ctor == "cons" {
        let tail = list.arg_ctor(1, id);
        out.push(std::mem::replace(&mut list, tail));
    }
    assert_eq!(list.ctor, "nil", "{id}");
    out
}

/// The elements of a list of constructors.
fn elements<'a>(list: CtorValue<'a>, id: &str) -> Vec<CtorValue<'a>> {
    cells(list, id)
        .into_iter()
        .map(|cell| cell.arg_ctor(0, id))
        .collect()
}

/// `QCore.TaskTraceFailures`'s canonical tag numbers.
fn tag(number: i128) -> &'static str {
    match number {
        1 => "AllocError",
        2 => "SpawnError",
        3 => "WorkerError::Failed",
        4 => "Recovery::Failed",
        other => panic!("unknown error tag {other}"),
    }
}

/// How a worker ends; the last three only borrow their parameter.
fn worker_end(finish: &str, borrows: bool) -> &'static str {
    match finish {
        "done" => "return;",
        "value" => "let last = qcore_buffer_read(buffer); return last;",
        "raise" if borrows => "raise WorkerError::Failed;",
        "keep" => "return move buffer;",
        "release" => "drop buffer; return;",
        "yield" => "let last = qcore_buffer_read(buffer); drop buffer; return last;",
        "raise" => "drop buffer; raise WorkerError::Failed;",
        "surrender" => "raise Recovery::Failed(buffer);",
        other => panic!("unknown finish {other}"),
    }
}

/// A worker with a `lend<Buffer>` parameter: its byte accesses, then its reply.
fn render_lease_holder(index: usize, worker: CtorValue<'_>, id: &str) -> String {
    let replies = match worker.ctor {
        "writer" => vec![worker.arg_str(1, id)],
        "writerAttempt" => vec![worker.arg_str(2, id), worker.arg_str(3, id)],
        other => panic!("{id}: unknown worker {other}"),
    };
    let reply = |reply: &str| match reply {
        "done" => "return;",
        "value" => "let last = qcore_buffer_read(part, 0); return last;",
        "raise" => "raise WorkerError::Failed;",
        other => panic!("{id}: unknown reply {other}"),
    };
    let result = if replies.contains(&"value") {
        "i32"
    } else {
        "unit"
    };
    let effects = match (replies.len() == 2, replies.contains(&"raise")) {
        (false, false) => "",
        (true, false) => " effects { alloc }",
        (false, true) => " effects { throws<WorkerError> }",
        (true, true) => " effects { alloc, throws<WorkerError> }",
    };
    let mut text = format!("fn w{index}(part: lend<Buffer>) -> {result}{effects} {{ ");
    for (at, op) in elements(worker.arg_ctor(0, id), id).into_iter().enumerate() {
        let byte = op.arg_int(0, id);
        match op.ctor {
            "read" => write!(text, "let v{at} = qcore_buffer_read(part, {byte}); "),
            "write" => write!(
                text,
                "let v{at} = qcore_buffer_write(part, {byte}, {}); ",
                op.arg_int(1, id)
            ),
            other => panic!("{id}: unknown access {other}"),
        }
        .unwrap();
    }
    if replies.len() == 2 {
        writeln!(
            text,
            "match qcore_buffer_new({}) {{ Result::Ok {{ value: scratch }} => {{ drop scratch; {} \
             }} Result::Err {{ error: refused }} => {{ {} }} }} }}",
            worker.arg_int(1, id),
            reply(replies[0]),
            reply(replies[1])
        )
    } else {
        writeln!(text, "{} }}", reply(replies[0]))
    }
    .unwrap();
    text
}

fn render_worker(index: usize, worker: CtorValue<'_>, id: &str) -> String {
    // `QCore.SourceTaskLeases` wraps the earlier workers.
    if worker.ctor == "plain" {
        return render_worker(index, worker.arg_ctor(0, id), id);
    }
    if worker.ctor.starts_with("writer") {
        return render_lease_holder(index, worker, id);
    }
    let (attempts, borrows) = match worker.ctor {
        "leaf" => (false, false),
        "attempt" => (true, false),
        "reader" => (false, true),
        "readerAttempt" => (true, true),
        other => panic!("{id}: unknown worker {other}"),
    };
    let finishes = if attempts {
        vec![worker.arg_str(2, id), worker.arg_str(3, id)]
    } else {
        vec![worker.arg_str(1, id)]
    };
    let result = if finishes.contains(&"keep") {
        "own<Buffer>"
    } else if finishes.contains(&"yield") || finishes.contains(&"value") {
        "i32"
    } else {
        "unit"
    };
    let effects = [
        (attempts, "alloc"),
        (finishes.contains(&"raise"), "throws<WorkerError>"),
        (finishes.contains(&"surrender"), "throws<Recovery>"),
    ]
    .into_iter()
    .filter_map(|(present, effect)| present.then_some(effect))
    .collect::<Vec<_>>();
    let effects = if effects.is_empty() {
        String::new()
    } else {
        format!(" effects {{ {} }}", effects.join(", "))
    };
    let parameter = if borrows {
        "borrow<Buffer>"
    } else {
        "own<Buffer> use one"
    };
    let mut text = format!("fn w{index}(buffer: {parameter}) -> {result}{effects} {{ ");
    for read in 0..worker.arg_int(0, id) {
        write!(text, "let v{read} = qcore_buffer_read(buffer); ").unwrap();
    }
    if attempts {
        writeln!(
            text,
            "match qcore_buffer_new({}) {{ Result::Ok {{ value: scratch }} => {{ drop scratch; {} \
             }} Result::Err {{ error: refused }} => {{ {} }} }} }}",
            worker.arg_int(1, id),
            worker_end(finishes[0], borrows),
            worker_end(finishes[1], borrows)
        )
        .unwrap();
    } else {
        writeln!(text, "{} }}", worker_end(finishes[0], borrows)).unwrap();
    }
    text
}

/// How a root failure arm is written.
#[derive(Clone, Copy, PartialEq)]
enum Spelling {
    /// Always `match`.
    Match,
    /// `?` for an allocation or creation whose arm only raises the error again.
    Propagate,
}

/// Whether the arm is exactly `raise e;` for its own binder.
fn only_raises(arm: CtorValue<'_>, binder: i128, id: &str) -> bool {
    arm.ctor == "ret" && {
        let result = arm.arg_ctor(0, id);
        result.ctor == "raise" && result.arg_int(0, id) == binder
    }
}

fn render_code(text: &mut String, code: CtorValue<'_>, spelling: Spelling, id: &str) {
    let arg = |index| code.arg_int(index, id);
    let (scrutinee, ok, error, failed, rest) = match code.ctor {
        "ret" => {
            let result = code.arg_ctor(0, id);
            let value = result.arg_int(0, id);
            match result.ctor {
                "lit" => writeln!(text, "return {value};"),
                "var" => writeln!(text, "return n{value};"),
                "raise" => writeln!(text, "raise n{value};"),
                other => panic!("{id}: unknown result {other}"),
            }
            .unwrap();
            return;
        }
        "read" => {
            writeln!(text, "let n{} = qcore_buffer_read(n{});", arg(0), arg(1)).unwrap();
            return render_code(text, code.arg_ctor(2, id), spelling, id);
        }
        "readByte" => {
            let (name, buffer, index) = (arg(0), arg(1), arg(2));
            writeln!(text, "let n{name} = qcore_buffer_read(n{buffer}, {index});").unwrap();
            return render_code(text, code.arg_ctor(3, id), spelling, id);
        }
        "take" => {
            writeln!(text, "let n{} = qcore_error_payload(n{});", arg(0), arg(1)).unwrap();
            return render_code(text, code.arg_ctor(2, id), spelling, id);
        }
        "write" => {
            let value = code.arg_ctor(2, id);
            let name = match value.ctor {
                "lit" => "",
                "var" => "n",
                other => panic!("{id}: unknown operand {other}"),
            };
            writeln!(
                text,
                "let n{} = qcore_buffer_write(n{}, {name}{});",
                arg(0),
                arg(1),
                value.arg_int(0, id)
            )
            .unwrap();
            return render_code(text, code.arg_ctor(3, id), spelling, id);
        }
        "drop" => {
            writeln!(text, "drop n{};", arg(0)).unwrap();
            return render_code(text, code.arg_ctor(1, id), spelling, id);
        }
        "join" => {
            writeln!(text, "let n{} = join move n{}?;", arg(0), arg(1)).unwrap();
            return render_code(text, code.arg_ctor(2, id), spelling, id);
        }
        "alloc" => (
            format!("qcore_buffer_new({})", arg(1)),
            arg(0),
            arg(2),
            3,
            4,
        ),
        "spawn" => (
            format!("spawn s w{}(move n{})", arg(1), arg(2)),
            arg(0),
            arg(3),
            4,
            5,
        ),
        "share" => (
            format!("spawn s w{}(read n{} share {})", arg(1), arg(2), arg(3)),
            arg(0),
            arg(4),
            5,
            6,
        ),
        "lease" => (
            format!(
                "spawn s w{}(lend n{} {}..{})",
                arg(1),
                arg(2),
                arg(3),
                arg(4)
            ),
            arg(0),
            arg(5),
            6,
            7,
        ),
        "collect" => (format!("join move n{}", arg(1)), arg(0), arg(2), 3, 4),
        other => panic!("{id}: unknown statement {other}"),
    };
    let failed = code.arg_ctor(failed, id);
    let rest = code.arg_ctor(rest, id);
    if spelling == Spelling::Propagate && code.ctor != "collect" && only_raises(failed, error, id) {
        writeln!(text, "let n{ok} = {scrutinee}?;").unwrap();
        return render_code(text, rest, spelling, id);
    }
    writeln!(
        text,
        "match {scrutinee} {{ Result::Ok {{ value: n{ok} }} => {{"
    )
    .unwrap();
    render_code(text, rest, spelling, id);
    writeln!(text, "}} Result::Err {{ error: n{error} }} => {{").unwrap();
    render_code(text, failed, spelling, id);
    writeln!(text, "}} }}").unwrap();
}

fn render(row: &VectorRow, spelling: Spelling) -> String {
    let id = row.id.as_str();
    let mut text = String::from("#import std.concurrency;\nconcurrency checked;\n");
    for (index, worker) in elements(row.ctor("workers"), id).into_iter().enumerate() {
        text.push_str(&render_worker(index, worker, id));
    }
    // After the workers: a declaration takes an item number, and a worker's
    // number is part of the trace.
    text.push_str(
        "error WorkerError { Failed; }\nerror Recovery { Failed(own<Buffer>); }\n\
         fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, \
         throws<WorkerError>, spawn, join, may_block } {\nthread scope s {\n",
    );
    render_code(&mut text, row.ctor("body"), spelling, id);
    text.push_str("}\n}\n");
    text
}

/// The row's script: the entry's decisions, and the children whose own
/// allocation is refused.
fn script(row: &VectorRow) -> (TaskExecutionScript, BTreeMap<u64, Vec<bool>>) {
    let id = row.id.as_str();
    let value = row.ctor("script");
    let flags = |index| {
        elements(value.arg_ctor(index, id), id)
            .into_iter()
            .map(|flag| match flag.ctor {
                "true" => true,
                "false" => false,
                other => panic!("{id}: unknown decision {other}"),
            })
            .collect()
    };
    let (join_outcomes, refused_index) = if value.args.len() == 4 {
        (flags(2), 3)
    } else {
        (Vec::new(), 2)
    };
    let script = TaskExecutionScript {
        allocation_outcomes: flags(0),
        spawn_outcomes: flags(1),
        join_outcomes,
    };
    let refused = cells(value.arg_ctor(refused_index, id), id)
        .into_iter()
        .map(|cell| (natural(cell.arg_int(0, id)), vec![false]))
        .collect();
    (script, refused)
}

fn natural(value: i128) -> u64 {
    u64::try_from(value).expect("the fragment's numbers are natural")
}

fn expected_event(event: CtorValue<'_>, id: &str) -> ObservedEvent {
    let nat = |index| natural(event.arg_int(index, id));
    let value = |index| i32::try_from(event.arg_int(index, id)).expect("an i32 payload");
    match event.ctor {
        "allocated" => ObservedEvent::Allocated {
            task: nat(0),
            buffer: nat(1),
            payload: value(2),
        },
        "allocationFailed" => ObservedEvent::AllocationFailed { task: nat(0) },
        "spawned" => ObservedEvent::Spawned {
            child: nat(0),
            worker: nat(1),
        },
        "creationFailed" => ObservedEvent::CreationFailed { worker: nat(0) },
        "read" => ObservedEvent::Read {
            task: nat(0),
            buffer: nat(1),
            value: value(2),
        },
        "dropped" => ObservedEvent::Dropped {
            task: nat(0),
            buffer: nat(1),
        },
        "written" => ObservedEvent::Written {
            task: nat(0),
            buffer: nat(1),
            value: value(2),
        },
        "loaned" => ObservedEvent::Loaned {
            borrower: nat(0),
            buffer: nat(1),
        },
        "returned" => ObservedEvent::Returned {
            borrower: nat(0),
            buffer: nat(1),
        },
        "joined" => ObservedEvent::Joined { child: nat(0) },
        "joinFailed" => ObservedEvent::JoinFailed { child: nat(0) },
        "completed" => {
            let outcome = event.arg_ctor(1, id);
            let number = |index| outcome.arg_int(index, id);
            ObservedEvent::Completed {
                task: nat(0),
                outcome: match outcome.ctor {
                    "unit" => ObservedOutcome::Unit,
                    "i32" => {
                        ObservedOutcome::I32(i32::try_from(number(0)).expect("an i32 outcome"))
                    }
                    "buffer" => ObservedOutcome::Buffer(natural(number(0))),
                    "error" => ObservedOutcome::Error(tag(number(0)).to_owned()),
                    "errorWithBuffer" => ObservedOutcome::ErrorWithBuffer {
                        tag: tag(number(0)).to_owned(),
                        buffer: natural(number(1)),
                    },
                    other => panic!("{id}: unknown outcome {other}"),
                },
            }
        }
        other => panic!("{id}: unknown event {other}"),
    }
}

#[derive(Debug, PartialEq)]
enum Decision {
    Refused(BTreeSet<String>),
    Unused,
    Trace(Vec<ObservedEvent>),
}

impl Decision {
    /// Lean's decision carries no refusal code.
    fn agrees(&self, expected: &Self) -> bool {
        match (self, expected) {
            (Self::Refused(_), Self::Refused(_)) => true,
            _ => self == expected,
        }
    }
}

fn expected_decision(row: &VectorRow) -> Decision {
    let expected = row.expected_ctor();
    match expected.ctor {
        "refused" => Decision::Refused(BTreeSet::new()),
        "unused" => Decision::Unused,
        "trace" => Decision::Trace(
            elements(expected.arg_ctor(0, &row.id), &row.id)
                .into_iter()
                .map(|event| expected_event(event, &row.id))
                .collect(),
        ),
        other => panic!("{}: unknown decision {other}", row.id),
    }
}

/// The compiled route's answer, before any crossing into the trace alphabet.
enum Ran {
    /// The refusal codes, and the messages beside them.
    Refused(BTreeSet<String>, String),
    Unused,
    Observed(TaskExecutionObservation),
}

fn compiled_run(row: &VectorRow, source: &str) -> Ran {
    let id = row.id.as_str();
    let module = match compile_files(
        &[SourceFile::new("fragment.qr", source)],
        &CompileOptions::default(),
    ) {
        Ok(module) => module,
        Err(errors) => {
            return Ran::Refused(
                errors.iter().map(|error| error.code.to_string()).collect(),
                errors
                    .iter()
                    .map(|error| error.message.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
    };
    let checked = module
        .checked
        .as_scoped_tasks()
        .unwrap_or_else(|| panic!("{id}: not the scoped-task route"));
    let (script, refused) = script(row);
    match execute_task_module_with_worker_allocations(checked, &script, &refused) {
        Ok(run) => Ran::Observed(run),
        // The one refusal a script may meet. Any other means that an accepted
        // program had no run, which `accepted_program_runs` excludes in Lean.
        Err(error) => {
            assert!(error.to_string().contains("unused"), "{id}: {error}");
            Ran::Unused
        }
    }
}

/// The compiled route's decision. A trace's class is checked on the way.
fn compiled_decision(row: &VectorRow, source: &str) -> Decision {
    let id = row.id.as_str();
    let run = match compiled_run(row, source) {
        Ran::Refused(codes, _) => return Decision::Refused(codes),
        Ran::Unused => return Decision::Unused,
        Ran::Observed(run) => run,
    };
    let trace = reference_trace(&run).unwrap_or_else(|error| panic!("{id}: {error:?}"));
    // `QCore.SourceTaskFailures.scripted_trace_class`.
    let distinct = trace.iter().collect::<BTreeSet<_>>().len() == trace.len();
    match AdmittedCausalOrder::derive(&run) {
        Ok(order) => {
            assert!(distinct, "{id}: an ambiguous trace was admitted");
            assert_eq!(order.events(), trace, "{id}");
        }
        Err(TraceDeriveError::Violation(violation)) => {
            assert_eq!(violation.code(), 2, "{id}: {violation}");
            assert!(!distinct, "{id}: a distinct trace was refused");
        }
        Err(error) => panic!("{id}: {error:?}"),
    }
    Decision::Trace(trace)
}

/// The failures, writes and loans of one trace, so that a regenerated file cannot quietly stop
/// covering one.
fn kinds(trace: &[ObservedEvent]) -> impl Iterator<Item = &'static str> {
    trace.iter().filter_map(|event| match event {
        ObservedEvent::AllocationFailed { task: 0 } => Some("entry allocation refused"),
        ObservedEvent::AllocationFailed { .. } => Some("worker allocation refused"),
        ObservedEvent::CreationFailed { .. } => Some("creation refused"),
        ObservedEvent::Completed { task, outcome } => match (task, outcome) {
            (0, ObservedOutcome::Error(_)) => Some("entry raises"),
            (_, ObservedOutcome::Error(_)) => Some("worker raises"),
            (_, ObservedOutcome::ErrorWithBuffer { .. }) => Some("worker raises its Buffer"),
            _ => None,
        },
        ObservedEvent::Written { .. } => Some("creator writes"),
        ObservedEvent::Loaned { .. } => Some("loan opens"),
        ObservedEvent::Returned { .. } => Some("loan returns"),
        ObservedEvent::JoinFailed { .. } => Some("join failed"),
        _ => None,
    })
}

/// What one vector file measures.
#[derive(Debug, PartialEq)]
struct Measured {
    traced: usize,
    unused: usize,
    refused: usize,
    /// Rows with a `?` spelling, compared under both.
    propagated: usize,
    /// Refusal codes. A parse refusal (`Q000`) is not one of them: it would mean
    /// the renderer wrote a program outside the grammar.
    codes: BTreeSet<String>,
    seen: BTreeSet<&'static str>,
}

/// Rows in the historical `source_task_sharing.vectors.json` table whose
/// pre-`W48-QR-TASK-LEAF-SHARE-BOUNDS` Lean lowering expected a refusal solely
/// for lending two *distinct* buffers concurrently; card
/// `W48-QR-TASK-LEAF-SHARE-BOUNDS` lifted that bound per resource (modeled in
/// `QCore.TaskLeafShareBounds`), so these rows are now admitted and traced.
const LIFTED_TWO_RESOURCE_SHARE_ROWS: &[&str] = &["shares_34"];

fn measure(file: &VectorFile) -> Measured {
    let (mut traced, mut unused, mut refused, mut ambiguous) = (0, 0, 0, 0);
    let (mut codes, mut seen) = (BTreeSet::new(), BTreeSet::new());
    let mut propagated = 0;
    let mut mismatches = Vec::new();
    for table in &file.tables {
        for row in &table.vectors {
            let source = render(row, Spelling::Match);
            let compiled = compiled_decision(row, &source);
            let expected = expected_decision(row);
            let lifted = LIFTED_TWO_RESOURCE_SHARE_ROWS.contains(&row.id.as_str());
            if lifted {
                assert!(
                    matches!(expected, Decision::Refused(_)),
                    "{}: lifted row must have been refused in historical vectors",
                    row.id
                );
                if !matches!(compiled, Decision::Trace(_)) {
                    mismatches.push(format!(
                        "{}: expected lifted Trace, got {compiled:?}\n{source}",
                        row.id
                    ));
                    continue;
                }
            } else if !compiled.agrees(&expected) {
                mismatches.push(format!("{}: {compiled:?}\n{source}", row.id));
                continue;
            }
            // `?` is the same program as the arm it stands for.
            let short = render(row, Spelling::Propagate);
            if short != source {
                propagated += 1;
                let compiled = compiled_decision(row, &short);
                if lifted {
                    if !matches!(compiled, Decision::Trace(_)) {
                        mismatches.push(format!(
                            "{}: expected lifted Trace, got {compiled:?}\n{short}",
                            row.id
                        ));
                        continue;
                    }
                } else if !compiled.agrees(&expected) {
                    mismatches.push(format!("{}: {compiled:?}\n{short}", row.id));
                    continue;
                }
            }
            match compiled {
                Decision::Trace(trace) => {
                    traced += 1;
                    seen.extend(kinds(&trace));
                    let distinct = trace.iter().collect::<BTreeSet<_>>().len();
                    ambiguous += usize::from(distinct != trace.len());
                }
                Decision::Unused => unused += 1,
                Decision::Refused(found) => {
                    refused += 1;
                    codes.extend(found);
                }
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} rows differ from the Lean lowering; first:\n{}",
        mismatches.len(),
        traced + unused + refused + mismatches.len(),
        mismatches[0]
    );
    assert!(
        ambiguous > 0,
        "no row exercises the single-event hypothesis"
    );
    Measured {
        traced,
        unused,
        refused,
        propagated,
        codes,
        seen,
    }
}

#[test]
fn compiled_scripted_runs_match_the_lean_lowering() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_task_failure.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceTaskFailures");
    let expected = Measured {
        traced: 247,
        unused: 27,
        refused: 231,
        propagated: 400,
        codes: ["Q013", "Q020", "Q300", "Q500", "Q600"]
            .map(str::to_owned)
            .into(),
        seen: [
            "creation refused",
            "entry allocation refused",
            "entry raises",
            "worker allocation refused",
            "worker raises",
            "worker raises its Buffer",
        ]
        .into(),
    };
    assert_eq!(measure(&file), expected);
}

#[test]
fn compiled_writes_and_read_loans_match_the_lean_lowering() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_task_sharing.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceTaskSharing");
    // Pin updated deliberately (card `W48-QR-TASK-LEAF-SHARE-BOUNDS`):
    // `shares_34` (two distinct buffers read-lent concurrently) moved from
    // `refused` (120 -> 119) to `traced` (236 -> 237).
    let expected = Measured {
        traced: 237,
        unused: 24,
        refused: 119,
        propagated: 298,
        codes: ["Q012", "Q013", "Q020", "Q500", "Q600"]
            .map(str::to_owned)
            .into(),
        seen: [
            "creation refused",
            "creator writes",
            "entry allocation refused",
            "entry raises",
            "loan opens",
            "loan returns",
            "worker allocation refused",
            "worker raises",
            "worker raises its Buffer",
        ]
        .into(),
    };
    assert_eq!(measure(&file), expected);
}

#[test]
fn compiled_aborted_joins_match_the_lean_lowering() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_task_aborted_join.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceTaskAbortedJoin");
    let measured = measure(&file);
    assert_eq!(measured.traced, 24);
    assert_eq!(measured.unused, 11);
    assert_eq!(measured.refused, 2);
    assert_eq!(measured.propagated, 37);
    assert!(!measured.codes.is_empty());
    assert!(!measured.codes.contains("Q000"));
    assert_eq!(
        measured.seen,
        [
            "creation refused",
            "creator writes",
            "entry raises",
            "join failed",
            "loan opens",
            "loan returns",
            "worker allocation refused",
            "worker raises",
            "worker raises its Buffer",
        ]
        .into()
    );
}

/// What one lease row says of the reference run: its events, and where
/// `reference_trace` stops.
#[derive(Debug, PartialEq)]
struct Observation {
    events: Vec<TaskEvent>,
    stopped: Option<usize>,
}

/// A payload is the bits of its `i32` in the model.
fn payload(bits: i128) -> i32 {
    u32::try_from(bits)
        .expect("the bits of an i32")
        .cast_signed()
}

fn expected_observed(event: CtorValue<'_>, id: &str) -> TaskEvent {
    let nat = |index| natural(event.arg_int(index, id));
    let value = |index| payload(event.arg_int(index, id));
    let byte = |index| u8::try_from(event.arg_int(index, id)).expect("a byte");
    let (task, buffer) = (nat(0), || nat(1));
    match event.ctor {
        "bufferAllocated" => TaskEvent::BufferAllocated {
            task,
            buffer: buffer(),
            initial: value(2),
        },
        "bufferAllocationFailed" => TaskEvent::BufferAllocationFailed { task },
        "bufferRead" => TaskEvent::BufferRead {
            task,
            buffer: buffer(),
            value: value(2),
        },
        "bufferWritten" => TaskEvent::BufferWritten {
            task,
            buffer: buffer(),
            value: value(2),
        },
        "bufferDropped" => TaskEvent::BufferDropped {
            task,
            buffer: buffer(),
        },
        "spawn" => TaskEvent::Spawn {
            task,
            worker: event.arg_int(1, id).try_into().expect("a function"),
        },
        "bufferLoaned" => TaskEvent::BufferLoaned {
            borrower: task,
            buffer: buffer(),
        },
        "bufferReturned" => TaskEvent::BufferReturned {
            borrower: task,
            buffer: buffer(),
        },
        "bufferLeased" => TaskEvent::BufferLeased {
            borrower: task,
            buffer: buffer(),
            low: nat(2),
            high: nat(3),
        },
        "bufferLeaseReturned" => TaskEvent::BufferLeaseReturned {
            borrower: task,
            buffer: buffer(),
        },
        "bufferByteWritten" => TaskEvent::BufferByteWritten {
            task,
            buffer: buffer(),
            index: nat(2),
            byte: byte(3),
        },
        "bufferByteRead" => TaskEvent::BufferByteRead {
            task,
            buffer: buffer(),
            index: nat(2),
            byte: byte(3),
        },
        "createFailed" => TaskEvent::CreateFailed {
            worker: event.arg_int(0, id).try_into().expect("a function"),
        },
        "join" => TaskEvent::Join { task },
        "result" => {
            let run_outcome = event.arg_ctor(1, id);
            assert_eq!(run_outcome.ctor, "encodable", "{id}");
            let outcome = run_outcome.arg_ctor(0, id);
            let number = |index| outcome.arg_int(index, id);
            TaskEvent::Result {
                task,
                outcome: match outcome.ctor {
                    "unit" => TaskOutcome::Unit,
                    "i32" => TaskOutcome::I32(payload(number(0))),
                    "buffer" => TaskOutcome::OwnedBuffer(natural(number(0))),
                    "error" => TaskOutcome::Error(tag(number(0)).to_owned()),
                    "errorWithBuffer" => TaskOutcome::ErrorWithBuffer {
                        tag: tag(number(0)).to_owned(),
                        buffer: natural(number(1)),
                    },
                    other => panic!("{id}: unknown outcome {other}"),
                },
            }
        }
        other => panic!("{id}: unknown observation event {other}"),
    }
}

/// The lease rules that refuse a program, by the words of the refusal, so that
/// the loss of one is seen even where another still refuses the same row.
const LEASE_RULES: [(&str, &str); 7] = [
    ("empty range", "must cover at least one byte"),
    ("past the payload", "must stay inside the payload's 4 bytes"),
    ("overlap", "OverlappingLeases"),
    ("third writer", "TooManyWriters"),
    ("used while leased", "LeaseOutstanding"),
    ("footprint", "does not fit the leased range"),
    (
        "loan beside a lease",
        "does not mix outstanding read loans and write",
    ),
];

/// Card TASK-TRACE-LOANS-WRITES, range write leases: acceptance, every event of
/// the scripted run, and the refusal of the crossing, against
/// `QCore.SourceTaskLeases.lowerCase`.
#[test]
fn compiled_lease_runs_match_the_lean_lowering() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_task_leases.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceTaskLeases");
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut rules = BTreeMap::<&str, usize>::new();
    let mut codes = BTreeSet::new();
    let mut mismatches = Vec::new();
    let mut rows = 0;
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        rows += 1;
        let id = row.id.as_str();
        let expected = row.expected_ctor();
        let expected_run = matches!(expected.ctor, "stopped" | "encoded").then(|| Observation {
            events: elements(expected.arg_ctor(0, id), id)
                .into_iter()
                .map(|event| expected_observed(event, id))
                .collect(),
            stopped: (expected.ctor == "stopped")
                .then(|| expected.arg_int(1, id).try_into().expect("a position")),
        });
        let source = render(row, Spelling::Match);
        let short = render(row, Spelling::Propagate);
        let spellings = if short == source {
            vec![source]
        } else {
            *counts.entry("propagated").or_default() += 1;
            vec![source, short]
        };
        for (spelling, source) in spellings.iter().enumerate() {
            let (kind, run) = match compiled_run(row, source) {
                Ran::Refused(found, messages) => {
                    if spelling == 0 {
                        codes.extend(found);
                        for (rule, words) in LEASE_RULES {
                            if messages.contains(words) {
                                *rules.entry(rule).or_default() += 1;
                            }
                        }
                    }
                    ("refused", None)
                }
                Ran::Unused => ("unused", None),
                Ran::Observed(run) => {
                    // The crossing refuses by name, and `derive` passes that on.
                    let stopped = match reference_trace(&run) {
                        Ok(trace) => {
                            assert_eq!(trace.len(), run.events.len(), "{id}");
                            None
                        }
                        Err(error) => {
                            assert_eq!(
                                AdmittedCausalOrder::derive(&run),
                                Err(TraceDeriveError::Unsupported(error.clone())),
                                "{id}"
                            );
                            let ReferenceTraceError::UnsupportedObservedEvent { index } = error
                            else {
                                panic!("{id}: {error:?}");
                            };
                            Some(index)
                        }
                    };
                    let kind = if stopped.is_some() {
                        "stopped"
                    } else {
                        "encoded"
                    };
                    let events = run.events;
                    (kind, Some(Observation { events, stopped }))
                }
            };
            // Card `W48-QR-TASK-LEAF-SHARE-BOUNDS`: `under_24` and `under_26`
            // mix a write lease of one buffer with a read share of a *different*
            // buffer, which the lifted per-resource rule now admits (modeled in
            // `QCore.TaskLeafShareBounds`). Same-buffer mixing remains refused.
            let lifted_distinct_mix = matches!(id, "under_24" | "under_26");
            if lifted_distinct_mix {
                assert_eq!(expected.ctor, "refused", "{id}");
                if kind != "stopped" {
                    mismatches.push(format!(
                        "{id}: expected lifted stopped, got {kind} {run:?}\n{source}"
                    ));
                    break;
                }
            } else if kind != expected.ctor || run != expected_run {
                mismatches.push(format!("{id}: {kind} {run:?}\n{source}"));
                break;
            }
            if spelling == 0 {
                *counts.entry(kind).or_default() += 1;
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {rows} rows differ from the Lean lowering; first:\n{}",
        mismatches.len(),
        mismatches[0]
    );
    // Pin updated deliberately (card `W48-QR-TASK-LEAF-SHARE-BOUNDS`):
    // `under_24` and `under_26` (read share + write lease on distinct buffers)
    // moved from `refused` (212 -> 210) to `stopped` (223 -> 225), and
    // `loan beside a lease` counts the 3 same-buffer refusals (5 -> 3).
    let expected_counts = [
        ("encoded", 47),
        ("propagated", 446),
        ("refused", 210),
        ("stopped", 225),
        ("unused", 30),
    ];
    assert_eq!(counts, expected_counts.into());
    let expected_rules = [
        ("empty range", 11),
        ("footprint", 14),
        ("loan beside a lease", 3),
        ("overlap", 44),
        ("past the payload", 7),
        ("third writer", 1),
        ("used while leased", 13),
    ];
    assert_eq!(rules, expected_rules.into());
    assert_eq!(
        codes,
        ["Q013", "Q020", "Q500", "Q600"].map(str::to_owned).into()
    );
}

/// One path of one function: the ledger calls it makes, what each join collects,
/// and what is still live at the exit.
#[derive(Debug, PartialEq)]
struct Path {
    steps: Vec<LedgerStep>,
    collected: Vec<Vec<u64>>,
    kept: Vec<u64>,
}

fn numbers(list: CtorValue<'_>, id: &str) -> Vec<u64> {
    cells(list, id)
        .into_iter()
        .map(|cell| natural(cell.arg_int(0, id)))
        .collect()
}

fn expected_step(step: CtorValue<'_>, id: &str) -> LedgerStep {
    let nat = |index| natural(step.arg_int(index, id));
    match step.ctor {
        "use" => LedgerStep::Use {
            task: nat(0),
            resource: nat(1),
        },
        "read" => LedgerStep::Read {
            task: nat(0),
            resource: nat(1),
        },
        "acquire" => LedgerStep::Acquire {
            task: nat(0),
            resource: nat(1),
        },
        "drop" => LedgerStep::Drop {
            task: nat(0),
            resource: nat(1),
        },
        "enterScope" => LedgerStep::EnterScope {
            task: nat(0),
            scope: nat(1),
        },
        "exitScope" => LedgerStep::ExitScope {
            task: nat(0),
            scope: nat(1),
        },
        "reserve" => {
            assert_eq!(step.arg_ctor(5, id).ctor, "nil", "{id}: no range lease");
            LedgerStep::Reserve {
                creator: nat(0),
                scope: nat(1),
                reservation: nat(2),
                resources: numbers(step.arg_ctor(3, id), id),
                loans: elements(step.arg_ctor(4, id), id)
                    .into_iter()
                    .map(|loan| {
                        let share = u32::try_from(loan.arg_int(1, id)).expect("a share");
                        (natural(loan.arg_int(0, id)), share)
                    })
                    .collect(),
                leases: Vec::new(),
            }
        }
        "rollback" => LedgerStep::Rollback {
            creator: nat(0),
            reservation: nat(1),
        },
        "commit" => LedgerStep::Commit {
            creator: nat(0),
            reservation: nat(1),
            child: nat(2),
            handle: nat(3),
        },
        "complete" => {
            let outcome = step.arg_ctor(1, id);
            let number = |index| outcome.arg_int(index, id);
            let outcome = match outcome.ctor {
                "unit" => TaskOutcome::Unit,
                "scalar" => TaskOutcome::I32(i32::try_from(number(0)).unwrap()),
                "buffer" => TaskOutcome::OwnedBuffer(natural(number(0))),
                "error" => TaskOutcome::Error(tag(number(0)).to_owned()),
                "errorWithBuffer" => TaskOutcome::ErrorWithBuffer {
                    tag: tag(number(0)).to_owned(),
                    buffer: natural(number(1)),
                },
                other => panic!("{id}: unknown outcome {other}"),
            };
            LedgerStep::Complete {
                child: nat(0),
                outcome,
                resources: numbers(step.arg_ctor(2, id), id),
            }
        }
        "join" => LedgerStep::Join {
            creator: nat(0),
            handle: nat(1),
        },
        other => panic!("{id}: unknown ledger step {other}"),
    }
}

/// `None` for a refused program, else the paths of every function, the entry
/// last.
fn expected_paths(row: &VectorRow) -> Option<Vec<Vec<Path>>> {
    let id = row.id.as_str();
    let expected = row.expected_ctor();
    if expected.ctor == "refused" {
        return None;
    }
    assert_eq!(expected.ctor, "paths", "{id}");
    let function = |paths| {
        elements(paths, id)
            .into_iter()
            .map(|path| Path {
                steps: elements(path.arg_ctor(0, id), id)
                    .into_iter()
                    .map(|step| expected_step(step, id))
                    .collect(),
                collected: elements(path.arg_ctor(1, id), id)
                    .into_iter()
                    .map(|resources| numbers(resources, id))
                    .collect(),
                kept: numbers(path.arg_ctor(2, id), id),
            })
            .collect::<Vec<_>>()
    };
    let mut functions = elements(expected.arg_ctor(0, id), id)
        .into_iter()
        .map(function)
        .collect::<Vec<_>>();
    functions.push(function(expected.arg_ctor(1, id)));
    Some(functions)
}

/// The recorded steps with the scope numbered 0, as the Lean paths number it,
/// admitted again one by one by a new ledger, which says what each join collects
/// and what is still live at the end. Nothing else may be outstanding there.
fn replayed(recorded: Vec<LedgerStep>, id: &str) -> Path {
    let mut ledger = ScopedTaskLedger::default();
    let (mut steps, mut collected, mut acquired) = (Vec::new(), Vec::new(), Vec::new());
    for mut step in recorded {
        if let LedgerStep::EnterScope { scope, .. }
        | LedgerStep::ExitScope { scope, .. }
        | LedgerStep::Reserve { scope, .. } = &mut step
        {
            *scope = 0;
        }
        if let LedgerStep::Acquire { resource, .. } = step {
            acquired.push(resource);
        }
        let capsule = ledger
            .apply(&step)
            .unwrap_or_else(|error| panic!("{id}: {step:?} is refused on replay: {error:?}"));
        collected.extend(capsule.map(|capsule| capsule.resources));
        steps.push(step);
    }
    let kept = acquired
        .into_iter()
        .filter(|&resource| match ledger.resource_state(resource) {
            Some(ResourceState::Dropped) => false,
            Some(ResourceState::Live(Custodian::Task(0))) => true,
            other => panic!("{id}: {other:?} at the exit"),
        })
        .collect();
    Path {
        steps,
        collected,
        kept,
    }
}

/// The ledger steps the checker takes on every path of every function, against
/// `QCore.TaskLedgerPaths.decideCase`.
#[test]
fn checked_ledger_steps_match_the_lean_paths() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/task_ledger_paths.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.TaskLedgerPaths");
    let (mut accepted, mut refused, mut paths, mut steps) = (0, 0, 0, 0);
    let mut mismatches = Vec::new();
    for table in &file.tables {
        for row in &table.vectors {
            let id = row.id.as_str();
            let source = render(row, Spelling::Match);
            let compiled = compile_files(
                &[SourceFile::new("fragment.qr", &source)],
                &CompileOptions::default(),
            )
            .ok()
            .map(|module| {
                let checked = module
                    .checked
                    .as_scoped_tasks()
                    .unwrap_or_else(|| panic!("{id}: not the scoped-task route"));
                task_ledger_paths(checked.module())
                    .unwrap_or_else(|errors| panic!("{id}: {errors:?}"))
                    .into_values()
                    .map(|function| {
                        function
                            .into_iter()
                            .map(|recorded| replayed(recorded, id))
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            });
            match &compiled {
                Some(functions) => {
                    accepted += 1;
                    paths += functions.iter().map(Vec::len).sum::<usize>();
                    steps += functions
                        .iter()
                        .flatten()
                        .map(|path| path.steps.len())
                        .sum::<usize>();
                }
                None => refused += 1,
            }
            // Card `W48-QR-TASK-LEAF-SHARE-BOUNDS`: `refused_67_of_shares_34`
            // read-lends two distinct buffers concurrently, now admitted by the
            // lifted per-resource rule and verified by `replayed(...)` above.
            if id == "refused_67_of_shares_34" {
                assert!(expected_paths(row).is_none(), "{id}");
                if compiled.is_none() {
                    mismatches.push(format!("{id}: expected lifted acceptance\n{source}"));
                }
            } else if compiled != expected_paths(row) {
                mismatches.push(format!("{id}: {compiled:#?}\n{source}"));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} rows differ from the Lean paths; first:\n{}",
        mismatches.len(),
        accepted + refused,
        mismatches[0]
    );
    // Pin updated deliberately (card `W48-QR-TASK-LEAF-SHARE-BOUNDS`):
    // `refused_67_of_shares_34` moved from refused (87 -> 86) to accepted
    // (179 -> 180), adding its 7 replayed paths (1464 -> 1471) and 50 steps.
    assert_eq!((accepted, refused, paths, steps), (180, 86, 1471, 10908));
}
