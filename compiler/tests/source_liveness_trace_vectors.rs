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

//! Card LIVENESS-SOURCE-TRACE-FRAGMENT: the generation-liveness obligation of
//! the scoped-task route bound to the Lean lowering
//! `QCore.SourceLivenessTrace.lower`.
//!
//! Each program row of `source_liveness_trace.vectors.json` is a program of the
//! Lean fragment. The Lean side decides every row in
//! `QCore.Vectors.SourceLivenessTraceVectors`; this test renders the same row
//! to source text and requires
//!
//! * the same lowering: `lower_source_tasks` takes the program exactly when
//!   `lower` does, and `check_module` finds the same paths in the same order,
//!   fact for fact, on the module no other checker has seen;
//! * the same lifetime decision: `check_module` refuses exactly the programs
//!   with an unsound path, at the first such path, and `check_facts` agrees on
//!   every path;
//! * the same acceptance: `compile_files` takes exactly the programs `lower`
//!   accepts, share and join-Result rules included.
//!
//! The `phases_*` rows bind `QCore.LivenessPhases.program` to `lower_facts`:
//! the events and the shares the event checker is given.
//!
//! What this does **not** establish: that the Rust route computes `lower` on
//! programs outside these rows (a sample, not a proof), or anything about the
//! emitted C.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile, VectorRow};
use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::concurrency::{AccessKind, ConcurrentEvent};
use qcore_core::generation_liveness::{
    GenerationLiveness, LivenessFact, LivenessPath, PathChoice, ShapeBoundary, check_facts,
    check_module, lower_facts,
};
use qcore_core::task_execution::TaskModule;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_tasks::lower_source_tasks;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The elements of a `cons`/`nil` constructor list.
fn elements<'a>(mut list: CtorValue<'a>, id: &str) -> Vec<CtorValue<'a>> {
    let mut out = Vec::new();
    while list.ctor == "cons" {
        out.push(list.arg_ctor(0, id));
        list = list.arg_ctor(1, id);
    }
    assert_eq!(list.ctor, "nil", "{id}");
    out
}

fn nat(value: CtorValue<'_>, index: usize, id: &str) -> u64 {
    u64::try_from(value.arg_int(index, id)).expect("a natural number")
}

/* ----------------------------------------------------------- the renderer */

fn ty(value: CtorValue<'_>, id: &str) -> &'static str {
    match (value.ctor, value.args.len()) {
        ("unit", 0) => "unit",
        ("i32", 0) => "i32",
        ("fixed", 1) => ["bool", "u8"][usize::try_from(value.arg_int(0, id)).unwrap()],
        other => panic!("{id}: unknown type {other:?}"),
    }
}

fn value(value: CtorValue<'_>, id: &str) -> String {
    match value.ctor {
        "var" => format!("n{}", nat(value, 0, id)),
        "lit" if ty(value.arg_ctor(0, id), id) == "bool" => "true".to_owned(),
        "lit" => "7".to_owned(),
        other => panic!("{id}: unknown value {other}"),
    }
}

fn returned(result: CtorValue<'_>, id: &str) -> String {
    match result.ctor {
        "none" => "return;".to_owned(),
        _ => format!("return {};", value(result.arg_ctor(0, id), id)),
    }
}

/// `let y = v;`. A literal states its type: `7` alone would be an `i32`.
fn copied(y: u64, operand: CtorValue<'_>, id: &str) -> String {
    let written = value(operand, id);
    if operand.ctor == "lit" {
        format!("let n{y}: {} = {written};", ty(operand.arg_ctor(0, id), id))
    } else {
        format!("let n{y} = {written};")
    }
}

fn worker(index: usize, worker: CtorValue<'_>, id: &str) -> String {
    let params = elements(worker.arg_ctor(0, id), id)
        .into_iter()
        .map(|param| {
            let kind = param.arg_ctor(1, id);
            let kind = match kind.ctor {
                "loan" => "borrow<Buffer>",
                _ => ty(kind.arg_ctor(0, id), id),
            };
            format!("n{}: {kind}", nat(param, 0, id))
        })
        .collect::<Vec<_>>();
    let mut text = format!(
        "fn w{index}({}) -> {} {{ ",
        params.join(", "),
        ty(worker.arg_ctor(2, id), id)
    );
    for step in elements(worker.arg_ctor(1, id), id) {
        let y = nat(step, 0, id);
        text += &match step.ctor {
            "read" => format!("let n{y} = qcore_buffer_read(n{});", nat(step, 1, id)),
            "copy" => copied(y, step.arg_ctor(1, id), id),
            other => panic!("{id}: unknown worker statement {other}"),
        };
        text.push(' ');
    }
    text + &returned(worker.arg_ctor(3, id), id) + " }\n"
}

/// `spawn s w(..)`, from the scope name at `at`.
fn creation(stmt: CtorValue<'_>, at: usize, id: &str) -> String {
    let args = elements(stmt.arg_ctor(at + 2, id), id)
        .into_iter()
        .map(|arg| match arg.ctor {
            "copy" => format!("copy n{}", nat(arg, 0, id)),
            "loan" => format!("read n{} share {}", nat(arg, 0, id), nat(arg, 1, id)),
            other => panic!("{id}: unknown argument {other}"),
        })
        .collect::<Vec<_>>();
    format!(
        "spawn n{} w{}({})",
        nat(stmt, at, id),
        nat(stmt, at + 1, id),
        args.join(", ")
    )
}

/// Both arms. The error arm is written first when the binder is odd: the order
/// of the arms must not change the order of the paths.
fn arms(stmt: CtorValue<'_>, ok: usize, id: &str) -> String {
    let (x, e) = (nat(stmt, 0, id), nat(stmt, 1, id));
    let taken = format!(
        "Result::Ok {{ value: n{x} }} => {{\n{}}}\n",
        block(stmt.arg_ctor(ok, id), id)
    );
    let failed = format!(
        "Result::Err {{ error: n{e} }} => {{\n{}}}\n",
        block(stmt.arg_ctor(ok + 1, id), id)
    );
    if x % 2 == 1 {
        failed + &taken
    } else {
        taken + &failed
    }
}

fn block(mut code: CtorValue<'_>, id: &str) -> String {
    let mut text = String::new();
    loop {
        let name = |index| format!("n{}", nat(code, index, id));
        let line = match code.ctor {
            "done" => return text,
            "ret" => returned(code.arg_ctor(0, id), id),
            "raise" => format!("raise {};", name(0)),
            "raiseNew" => "raise Fault::Broken;".to_owned(),
            "copy" => copied(nat(code, 0, id), code.arg_ctor(1, id), id),
            "read" => format!("let {} = qcore_buffer_read({});", name(0), name(1)),
            "write" => format!(
                "let {} = qcore_buffer_write({}, {});",
                name(0),
                name(1),
                value(code.arg_ctor(2, id), id)
            ),
            "drop" => format!("drop {};", name(0)),
            "alloc" => format!("let {} = qcore_buffer_new(1)?;", name(0)),
            "allocMatch" => format!("match qcore_buffer_new(1) {{\n{}}}", arms(code, 2, id)),
            "spawn" => format!("let {} = {}?;", name(0), creation(code, 1, id)),
            "spawnMatch" => format!(
                "match {} {{\n{}}}",
                creation(code, 2, id),
                arms(code, 5, id)
            ),
            "join" => {
                let form = code.arg_ctor(0, id);
                match form.ctor {
                    "take" => format!("let n{} = join move {}?;", nat(form, 0, id), name(1)),
                    "hold" => format!("let n{} = join move {};", nat(form, 0, id), name(1)),
                    _ => format!("join move {};", name(1)),
                }
            }
            "unwrap" => format!("let {} = {}?;", name(0), name(1)),
            "scope" => format!(
                "thread scope {} {{\n{}}}",
                name(0),
                block(code.arg_ctor(1, id), id)
            ),
            other => panic!("{id}: unknown statement {other}"),
        };
        writeln!(text, "{line}").unwrap();
        if matches!(code.ctor, "ret" | "raise" | "raiseNew") {
            return text;
        }
        code = code.arg_ctor(code.args.len() - 1, id);
    }
}

/// The row's program as source text.
fn render(row: &VectorRow) -> String {
    let id = row.id.as_str();
    let mut text =
        String::from("#import std.concurrency;\nconcurrency checked;\nerror Fault { Broken; }\n");
    for (index, one) in elements(row.ctor("workers"), id).into_iter().enumerate() {
        text += &worker(index, one, id);
    }
    let body = block(row.ctor("body"), id);
    // A body without a task takes the sequential route, whose effect rows admit
    // no task effect (card W48-SEQUENTIAL-UNREAD-EFFECT-NAMES).
    let tasks = if ["thread scope", "spawn", "join"]
        .iter()
        .any(|word| body.contains(word))
    {
        ", spawn, join, may_block"
    } else {
        ""
    };
    writeln!(
        text,
        "fn main() -> {} effects {{ alloc, throws<AllocError>, throws<SpawnError>, \
         throws<Fault>{tasks} }} {{\n{body}}}",
        ty(row.ctor("result"), id)
    )
    .unwrap();
    text
}

/* ----------------------------------------------------- the Lean side's answer */

fn fact(value: CtorValue<'_>, id: &str) -> LivenessFact {
    let nat = |index| nat(value, index, id);
    match value.ctor {
        "create" => LivenessFact::Create {
            task: 0,
            generation: nat(0),
        },
        "write" => LivenessFact::Write {
            task: 0,
            generation: nat(0),
        },
        "spawn" => LivenessFact::Spawn { child: nat(0) },
        "join" => LivenessFact::Join { child: nat(0) },
        "lend" => LivenessFact::Lend {
            borrower: nat(0),
            generation: nat(1),
        },
        "giveBack" => LivenessFact::Return {
            borrower: nat(0),
            generation: nat(1),
        },
        "access" => LivenessFact::Access {
            task: nat(0),
            generation: nat(1),
        },
        "destroy" => LivenessFact::Destroy {
            task: nat(0),
            generation: nat(1),
        },
        other => panic!("{id}: unknown fact {other}"),
    }
}

fn facts(list: CtorValue<'_>, id: &str) -> Vec<LivenessFact> {
    let list = elements(list, id);
    list.into_iter().map(|one| fact(one, id)).collect()
}

struct Expected {
    claimed: bool,
    paths: Vec<LivenessPath>,
    sound: Vec<bool>,
    within: Vec<bool>,
}

fn expected(row: &VectorRow) -> Option<Expected> {
    let id = row.id.as_str();
    let decision = row.expected_ctor();
    if decision.ctor == "none" {
        return None;
    }
    let outcome = decision.arg_ctor(0, id);
    let mut out = Expected {
        claimed: outcome.arg_bool(0, id),
        paths: Vec::new(),
        sound: Vec::new(),
        within: Vec::new(),
    };
    for path in elements(outcome.arg_ctor(1, id), id) {
        let choices = elements(path.arg_ctor(0, id), id)
            .into_iter()
            .map(|choice| match choice.ctor {
                "allocation" => PathChoice::Allocation(choice.arg_bool(0, id)),
                "creation" => PathChoice::Creation(choice.arg_bool(0, id)),
                other => panic!("{id}: unknown choice {other}"),
            })
            .collect();
        out.paths.push(LivenessPath {
            choices,
            facts: facts(path.arg_ctor(1, id), id),
        });
        out.sound.push(path.arg_bool(2, id));
        out.within.push(path.arg_bool(3, id));
    }
    Some(out)
}

/* -------------------------------------------------------- the compiled route */

/// The route's own lowering, before any checker, or its refusal codes.
fn compiled_lowering(id: &str, source: &str) -> Result<TaskModule, BTreeSet<String>> {
    let parsed = parse_source_program(source).unwrap_or_else(|error| {
        panic!("{id}: the renderer left the grammar: {error}\n{source}");
    });
    elaborate_source(&parsed)
        .and_then(|typed| lower_source_tasks(&parsed, &typed, "main"))
        .map_err(|errors| errors.iter().map(|error| error.code.to_owned()).collect())
}

fn paths_of(liveness: &GenerationLiveness) -> Option<Vec<LivenessPath>> {
    match liveness {
        GenerationLiveness::Checked(evidence) => {
            let checked = evidence.paths().iter();
            Some(checked.map(|one| one.path.clone()).collect())
        }
        GenerationLiveness::NotClaimed(_) => None,
    }
}

/// Where the compiled route and the row part, if they do.
fn difference(row: &VectorRow, source: &str, tally: &mut Tally) -> Option<String> {
    let id = row.id.as_str();
    let lowered = compiled_lowering(id, source);
    let compiled = compile_files(
        &[SourceFile::new("fragment.qr", source)],
        &CompileOptions::default(),
    );
    let (module, expected) = match (lowered, expected(row)) {
        (Err(codes), None) => {
            if compiled.is_ok() {
                return Some("the whole route takes what its lowering refuses".to_owned());
            }
            tally.unlowered += 1;
            tally.codes.extend(codes);
            return None;
        }
        (Err(codes), Some(_)) => return Some(format!("the frontend refuses it: {codes:?}")),
        (Ok(_), None) => return Some("the frontend takes it".to_owned()),
        (Ok(module), Some(expected)) => (module, expected),
    };

    // Every path on its own, by the checker the obligation runs.
    for (path, &sound) in expected.paths.iter().zip(&expected.sound) {
        if check_facts(&path.facts).is_ok() != sound {
            return Some(format!("the checker disagrees about {path:?}"));
        }
    }
    let first_unsound = expected.sound.iter().position(|sound| !sound);
    match (check_module(&module), first_unsound) {
        (Err(refused), Some(index)) => {
            if !expected.claimed || refused.path != expected.paths[index] {
                return Some(format!("another path is refused first: {refused:?}"));
            }
        }
        (Ok(GenerationLiveness::NotClaimed(ShapeBoundary::NoGeneration)), _)
            if !expected.claimed => {}
        (Ok(liveness), None) if expected.claimed => {
            if paths_of(&liveness).as_ref() != Some(&expected.paths) {
                return Some(format!("other paths: {liveness:?}"));
            }
        }
        (other, _) => return Some(format!("another liveness decision: {other:?}")),
    }

    let accepted = first_unsound.is_none() && expected.within.iter().all(|within| *within);
    if compiled.is_ok() != accepted {
        return Some(format!("whole route: {:?}", compiled.map(|_| "accepted")));
    }
    if let Ok(whole) = &compiled {
        // Without a Buffer or a scope the program may take another route.
        let checked = whole.checked.as_scoped_tasks();
        let paths = checked.and_then(|tasks| paths_of(tasks.generation_liveness()));
        if paths != expected.claimed.then_some(expected.paths) {
            return Some(format!("other evidence: {paths:?}"));
        }
        tally.accepted += 1;
    } else if first_unsound.is_some() {
        tally.unsound += 1;
    } else {
        tally.ledger_only += 1;
    }
    None
}

#[derive(Debug, Default)]
struct Tally {
    accepted: usize,
    unsound: usize,
    ledger_only: usize,
    unlowered: usize,
    codes: BTreeSet<String>,
}

fn vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_liveness_trace.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceLivenessTrace");
    file
}

fn rows<'a>(file: &'a VectorFile, lean_fn: &str) -> Vec<&'a VectorRow> {
    file.tables
        .iter()
        .filter(|table| table.lean_fn.as_deref() == Some(lean_fn))
        .flat_map(|table| &table.vectors)
        .collect()
}

/// The refusals of the frontend: a name bound twice, a name never bound, a type
/// that does not match, a statement the task route cannot state, and a share
/// that is none (Q600).
const FRONTEND_REFUSALS: [&str; 6] = ["Q011", "Q012", "Q013", "Q020", "Q500", "Q600"];

#[test]
fn compiled_liveness_route_matches_the_lean_lowering() {
    let file = vectors();
    let rows = rows(&file, "outcome");
    let mut tally = Tally::default();
    let mut mismatches = Vec::new();
    for row in rows.iter().copied() {
        let source = render(row);
        if let Some(why) = difference(row, &source, &mut tally) {
            mismatches.push(format!("{}: {why}\n{source}", row.id));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} rows differ from the Lean lowering; first:\n{}",
        mismatches.len(),
        rows.len(),
        mismatches[..mismatches.len().min(5)].join("\n")
    );
    assert_eq!(tally.codes, FRONTEND_REFUSALS.map(str::to_owned).into());
    assert_eq!(
        (
            tally.accepted,
            tally.unsound,
            tally.ledger_only,
            tally.unlowered
        ),
        (168, 251, 27, 157)
    );
}

/// The events and shares `lower_facts` gives the checker, against
/// `QCore.LivenessPhases.program`.
#[test]
fn authority_phases_match_the_lean_program() {
    let file = vectors();
    let rows = rows(&file, "phased");
    assert!(rows.len() > 100, "{}", rows.len());
    for row in rows.iter().copied() {
        let id = row.id.as_str();
        let program = lower_facts(&facts(row.ctor("facts"), id)).expect("inside the windows");
        let expected = row.expected_ctor();
        let id32 = |value, index| u32::try_from(nat(value, index, id)).unwrap();
        let end = (program.permissions.first()).map_or(0, |one| one.footprint.end);
        let moves = elements(expected.arg_ctor(0, id), id)
            .into_iter()
            .map(|event| match event.ctor {
                "access" => ConcurrentEvent::Access {
                    task: id32(event, 0),
                    footprint: qcore_core::concurrency::AccessFootprint::new(
                        id32(event, 1),
                        0,
                        end,
                    ),
                    kind: if event.arg_bool(2, id) {
                        AccessKind::Write
                    } else {
                        AccessKind::Read
                    },
                    guarded_by: None,
                },
                "spawn" => ConcurrentEvent::Spawn {
                    parent: 0,
                    child: id32(event, 0),
                },
                "join" => ConcurrentEvent::Join {
                    parent: 0,
                    child: id32(event, 0),
                },
                "destroy" => ConcurrentEvent::Destroy {
                    task: id32(event, 0),
                    resource: id32(event, 1),
                },
                other => panic!("{id}: unknown event {other}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(program.events, moves, "{id}");

        let mut holders = BTreeMap::<u32, BTreeSet<u32>>::new();
        for share in elements(expected.arg_ctor(1, id), id) {
            let phase = holders.entry(id32(share, 0)).or_default();
            assert!(phase.insert(id32(share, 1)), "{id}: one share a task");
        }
        let mut found = BTreeMap::<u32, BTreeSet<u32>>::new();
        for permission in &program.permissions {
            assert!(permission.share > 0, "{id}");
            assert_eq!(
                (permission.footprint.start, permission.footprint.end),
                (0, end)
            );
            found
                .entry(permission.footprint.resource)
                .or_default()
                .insert(permission.task);
        }
        assert_eq!(found, holders, "{id}");
        // The checker's custody: the root over every phase.
        let custody = holders.keys().map(|&phase| (phase, 0)).collect();
        assert_eq!(program.initial_custody, custody, "{id}");
    }
}
