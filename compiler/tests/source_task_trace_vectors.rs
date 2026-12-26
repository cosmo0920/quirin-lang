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

//! Card CONF-SOURCE-TRACE-REFINEMENT, first slice: the scoped-task route bound
//! to the Lean lowering `QCore.SourceTaskTrace.lower`.
//!
//! Each row of `source_task_trace.vectors.json` is a program of the Lean
//! fragment. The Lean side decides every row in
//! `QCore.Vectors.SourceTaskTraceVectors`; this test renders the same row to
//! source text, compiles it through `compile_files`, and requires
//!
//! * the same decision: accepted exactly when `lower` gives a trace;
//! * the same trace: the all-success reference run, event for event;
//! * the F02 class `accepted_program_class` states: `declare` admits the trace
//!   unless two of its events are equal.
//!
//! What this does **not** establish: that the Rust route computes `lower` on
//! programs outside these rows (a sample, not a proof), or anything about the
//! emitted C. The refused-allocation and refused-creation arms the renderer
//! writes are checked by the compiler but are not part of the Lean fragment.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile, VectorRow};
use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::task_execution::{TaskExecutionScript, execute_task_module};
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, ObservedOutcome, TraceDeriveError, reference_trace,
};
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

#[derive(Clone, Copy)]
enum Live {
    Buffer,
    /// Whether the worker returns its Buffer.
    Handle(bool),
}

struct Renderer {
    live: BTreeMap<i128, Live>,
    recoveries: usize,
}

impl Renderer {
    /// A failure arm: settle everything live, then return.
    fn recovery(&mut self) -> String {
        let mut text = String::new();
        for (name, live) in &self.live {
            match live {
                Live::Buffer => write!(text, "drop n{name}; ").unwrap(),
                Live::Handle(returns) => {
                    self.recoveries += 1;
                    let back = self.recoveries;
                    write!(text, "let r{back} = join move n{name}?; ").unwrap();
                    if *returns {
                        write!(text, "drop r{back}; ").unwrap();
                    }
                }
            }
        }
        text + "return 0;"
    }
}

/// The row's program as source text. Allocation and creation use `match`, so
/// the rest of the body is the success arm; the failure arm is `recovery`.
fn render(row: &VectorRow) -> String {
    let id = row.id.as_str();
    let mut text = String::from("#import std.concurrency;\nconcurrency checked;\n");
    let mut returns = Vec::new();
    for (index, worker) in elements(row.ctor("workers"), id).into_iter().enumerate() {
        let finish = worker.arg_str(1, id);
        let (result, end, extra) = match finish {
            "keep" => ("own<Buffer>", "return move buffer;", 0),
            "release" => ("unit", "drop buffer; return;", 0),
            "yield" => ("i32", "drop buffer; return VALUE;", 1),
            other => panic!("{id}: unknown finish {other}"),
        };
        returns.push(finish == "keep");
        let reads = worker.arg_int(0, id) + extra;
        write!(
            text,
            "fn w{index}(buffer: own<Buffer> use one) -> {result} {{ "
        )
        .unwrap();
        for read in 0..reads {
            write!(text, "let v{read} = qcore_buffer_read(buffer); ").unwrap();
        }
        let end = end.replace("VALUE", &format!("v{}", reads - 1));
        writeln!(text, "{end} }}").unwrap();
    }
    text.push_str(
        "fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, \
         may_block } {\nthread scope s {\n",
    );
    let mut state = Renderer {
        live: BTreeMap::new(),
        recoveries: 0,
    };
    let mut closing = Vec::new();
    for stmt in elements(row.ctor("body"), id) {
        let arg = |index| stmt.arg_int(index, id);
        match stmt.ctor {
            "alloc" => {
                let x = arg(0);
                closing.push((x, state.recovery()));
                writeln!(
                    text,
                    "match qcore_buffer_new({}) {{ Result::Ok {{ value: n{x} }} => {{",
                    arg(1)
                )
                .unwrap();
                state.live.insert(x, Live::Buffer);
            }
            "spawn" => {
                let (h, worker, x) = (arg(0), arg(1), arg(2));
                // The failure arm still owns `x`: creation restores it.
                closing.push((h, state.recovery()));
                writeln!(
                    text,
                    "match spawn s w{worker}(move n{x}) {{ Result::Ok {{ value: n{h} }} => {{"
                )
                .unwrap();
                state.live.remove(&x);
                let returned = usize::try_from(worker)
                    .ok()
                    .and_then(|worker| returns.get(worker).copied())
                    .unwrap_or(false);
                state.live.insert(h, Live::Handle(returned));
            }
            "join" => {
                let (y, h) = (arg(0), arg(1));
                writeln!(text, "let n{y} = join move n{h}?;").unwrap();
                if let Some(Live::Handle(true)) = state.live.remove(&h) {
                    state.live.insert(y, Live::Buffer);
                }
            }
            "read" => writeln!(text, "let n{} = qcore_buffer_read(n{});", arg(0), arg(1)).unwrap(),
            "drop" => {
                writeln!(text, "drop n{};", arg(0)).unwrap();
                state.live.remove(&arg(0));
            }
            other => panic!("{id}: unknown statement {other}"),
        }
    }
    let result = row.ctor("result");
    match result.ctor {
        "lit" => writeln!(text, "return {};", result.arg_int(0, id)).unwrap(),
        "var" => writeln!(text, "return n{};", result.arg_int(0, id)).unwrap(),
        other => panic!("{id}: unknown result {other}"),
    }
    for (name, recovery) in closing.into_iter().rev() {
        writeln!(
            text,
            "}} Result::Err {{ error: e{name} }} => {{ {recovery} }} }}"
        )
        .unwrap();
    }
    text.push_str("}\n}\n");
    text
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
        "spawned" => ObservedEvent::Spawned {
            child: nat(0),
            worker: nat(1),
        },
        "read" => ObservedEvent::Read {
            task: nat(0),
            buffer: nat(1),
            value: value(2),
        },
        "dropped" => ObservedEvent::Dropped {
            task: nat(0),
            buffer: nat(1),
        },
        "joined" => ObservedEvent::Joined { child: nat(0) },
        "completed" => {
            let outcome = event.arg_ctor(1, id);
            ObservedEvent::Completed {
                task: nat(0),
                outcome: match outcome.ctor {
                    "unit" => ObservedOutcome::Unit,
                    "i32" => ObservedOutcome::I32(
                        i32::try_from(outcome.arg_int(0, id)).expect("an i32 outcome"),
                    ),
                    "buffer" => ObservedOutcome::Buffer(natural(outcome.arg_int(0, id))),
                    other => panic!("{id}: unknown outcome {other}"),
                },
            }
        }
        other => panic!("{id}: unknown event {other}"),
    }
}

fn expected_trace(row: &VectorRow) -> Option<Vec<ObservedEvent>> {
    let expected = row.expected_ctor();
    match expected.ctor {
        "none" => None,
        "some" => Some(
            elements(expected.arg_ctor(0, &row.id), &row.id)
                .into_iter()
                .map(|event| expected_event(event, &row.id))
                .collect(),
        ),
        other => panic!("{}: unknown decision {other}", row.id),
    }
}

/// The compiled route's decision: the reference trace, or the refusal codes.
/// An accepted program's F02 class is checked on the way.
fn compiled_trace(id: &str, source: &str) -> Result<Vec<ObservedEvent>, BTreeSet<String>> {
    let module = compile_files(
        &[SourceFile::new("fragment.qr", source)],
        &CompileOptions::default(),
    )
    .map_err(|errors| {
        errors
            .iter()
            .map(|error| error.code.to_string())
            .collect::<BTreeSet<_>>()
    })?;
    let checked = module
        .checked
        .as_scoped_tasks()
        .unwrap_or_else(|| panic!("{id}: not the scoped-task route"));
    let run = execute_task_module(checked, &TaskExecutionScript::default())
        .unwrap_or_else(|error| panic!("{id}: {error}"));
    let trace = reference_trace(&run).unwrap_or_else(|error| panic!("{id}: {error:?}"));
    // `QCore.SourceTaskTrace.accepted_program_class`.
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
    Ok(trace)
}

/// The refusals the fragment's defects reach. A parse refusal (`Q000`) is not
/// one of them: it would mean the renderer wrote a program outside the grammar.
const REFUSALS: [&str; 5] = ["Q012", "Q013", "Q020", "Q500", "Q600"];

#[test]
fn compiled_scoped_task_route_matches_the_lean_lowering() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_task_trace.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceTaskTrace");
    let (mut accepted, mut refused, mut ambiguous) = (0, 0, 0);
    let mut codes = BTreeSet::new();
    let mut mismatches = Vec::new();
    for table in &file.tables {
        for row in &table.vectors {
            let source = render(row);
            let compiled = compiled_trace(&row.id, &source);
            if compiled.as_ref().ok() != expected_trace(row).as_ref() {
                mismatches.push(format!("{}: {compiled:?}\n{source}", row.id));
                continue;
            }
            match compiled {
                Ok(trace) => {
                    accepted += 1;
                    let distinct = trace.iter().collect::<BTreeSet<_>>().len();
                    ambiguous += usize::from(distinct != trace.len());
                }
                Err(found) => {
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
        accepted + refused + mismatches.len(),
        mismatches[0]
    );
    assert_eq!((accepted, refused), (69, 361));
    assert!(ambiguous > 0, "no row exercises the single-read hypothesis");
    assert_eq!(codes, REFUSALS.map(str::to_owned).into());
}

/// `QCore.SourceTaskTrace.name_reuse_is_refused`'s boundary: a name bound again
/// in a nested success arm is a program the compiler admits and the Lean
/// fragment does not cover. Its trace is the one `lower` gives the program with
/// distinct names.
#[test]
fn shadowing_in_a_nested_arm_is_outside_the_fragment() {
    let program = |second: &str| {
        format!(
            "#import std.concurrency;\nconcurrency checked;\n\
             fn main() -> i32 effects {{ alloc }} {{ thread scope s {{\n\
             match qcore_buffer_new(5) {{ Result::Ok {{ value: n0 }} => {{ drop n0;\n\
             match qcore_buffer_new(6) {{ Result::Ok {{ value: {second} }} => {{ drop {second};\n\
             return 1; }} Result::Err {{ error: e1 }} => {{ return 0; }} }}\n\
             }} Result::Err {{ error: e0 }} => {{ return 0; }} }} }} }}\n"
        )
    };
    let shadowed = compiled_trace("shadowed", &program("n0")).unwrap();
    assert_eq!(shadowed.len(), 5);
    assert_eq!(
        shadowed,
        compiled_trace("distinct", &program("n1")).unwrap()
    );
}
