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

//! Card MUTEX-SOURCE-TRACE-FRAGMENT: `source.mutex.guard.v1` bound to the Lean
//! lowering `QCore.SourceMutexTrace.lower`.
//!
//! Each row of `source_mutex_trace.vectors.json` is a program of the Lean
//! fragment. The Lean side decides every row in
//! `QCore.Vectors.SourceMutexTraceVectors`; this test renders the same row to
//! source text and requires
//!
//! * the same lowering: `lower_source_mutex` states a trace exactly when `lower`
//!   does, and it is the same trace, event for event, also for a program the
//!   checker then refuses;
//! * the same decision: `check_mutex_invariant_program` and `compile_files`
//!   accept exactly the programs `lower` accepts;
//! * the same starting authority as `QCore.SourceMutexTrace.start`.
//!
//! What this does **not** establish: that the Rust route computes `lower` on
//! programs outside these rows (a sample, not a proof), or anything about the
//! emitted C.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile, VectorRow};
use qcore_compiler::{CompileOptions, SourceExecutionProfile, SourceFile, compile_files};
use qcore_core::mutex_invariant::{
    AccessFootprint, AccessKind, FULL_ACCESS, InvariantWitness, MutexInvariantEvent as Event,
    MutexInvariantProgram, ShareGrant, check_mutex_invariant_program,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_mutex::lower_source_mutex;
use std::collections::BTreeSet;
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

/// One task statement. Guard names repeat across sections: they are lexical.
fn render_item(item: CtorValue<'_>, id: &str) -> String {
    match item.ctor {
        "bare" => format!("{} buf;", item.arg_str(0, id)),
        "locked" => {
            let mut text = String::from("with lock m as g { ");
            for act in elements(item.arg_ctor(0, id), id) {
                match act.ctor {
                    "openRegion" => text.push_str("open g; "),
                    "closeRegion" => text.push_str("close g; "),
                    "closeUnchanged" => text.push_str("close g unchanged; "),
                    "touch" => write!(text, "{} buf with g; ", act.arg_str(0, id)).unwrap(),
                    "borrow" => {
                        write!(text, "let b{} = borrow buf with g; ", act.arg_int(0, id)).unwrap();
                    }
                    "drop" => write!(text, "drop b{}; ", act.arg_int(0, id)).unwrap(),
                    other => panic!("{id}: unknown section statement {other}"),
                }
            }
            if item.arg_bool(1, id) {
                text.push_str("raise Fault::Broken; ");
            }
            text + "}"
        }
        other => panic!("{id}: unknown item {other}"),
    }
}

/// The row's program as source text.
fn render(row: &VectorRow) -> String {
    let id = row.id.as_str();
    let mut text = format!(
        "#import std.concurrency;\nerror Fault {{ Broken; }}\n\
         fn main() -> unit {{\nthread scope s {{\nlet buf = protected {};\n",
        row.int("bytes")
    );
    for kind in elements(row.ctor("before"), id) {
        writeln!(text, "{} buf;", kind.ctor).unwrap();
    }
    text.push_str("let m = mutex guards buf;\n");
    for (index, stmt) in elements(row.ctor("body"), id).into_iter().enumerate() {
        match stmt.ctor {
            "own" => writeln!(text, "{}", render_item(stmt.arg_ctor(0, id), id)).unwrap(),
            "worker" => {
                let share = if stmt.arg_bool(0, id) {
                    " share buf under m"
                } else {
                    ""
                };
                writeln!(text, "thread scope c{index}{share} {{").unwrap();
                for item in elements(stmt.arg_ctor(1, id), id) {
                    writeln!(text, "{}", render_item(item, id)).unwrap();
                }
                text.push_str("}\n");
            }
            other => panic!("{id}: unknown statement {other}"),
        }
    }
    text.push_str("}\n}\n");
    text
}

/// Lean's acceptance and trace for the row. `errorExit` carries no exit
/// identity in the model; the lowering numbers the exits in trace order.
fn expected(row: &VectorRow) -> Option<(bool, Vec<Event>)> {
    let id = row.id.as_str();
    let decision = row.expected_ctor();
    if decision.ctor == "none" {
        return None;
    }
    assert_eq!(decision.ctor, "some", "{id}");
    let lowered = decision.arg_ctor(0, id);
    let mut exits = 0;
    let trace = elements(lowered.arg_ctor(1, id), id)
        .into_iter()
        .map(|event| expected_event(event, &mut exits, id))
        .collect();
    Some((lowered.arg_bool(0, id), trace))
}

fn expected_footprint(value: CtorValue<'_>, id: &str) -> AccessFootprint {
    let nat = |index| u32::try_from(value.arg_int(index, id)).expect("a natural bound");
    AccessFootprint::new(nat(0), nat(1), nat(2))
}

fn expected_event(event: CtorValue<'_>, exits: &mut u32, id: &str) -> Event {
    let nat = |index| u32::try_from(event.arg_int(index, id)).expect("a natural identity");
    match event.ctor {
        "spawn" => Event::Spawn {
            parent: nat(0),
            child: nat(1),
        },
        "join" => Event::Join {
            parent: nat(0),
            child: nat(1),
        },
        "createMutex" => Event::CreateMutex {
            task: nat(0),
            mutex: nat(1),
            protects: elements(event.arg_ctor(2, id), id)
                .into_iter()
                .map(|declared| expected_footprint(declared, id))
                .collect(),
            invariant: nat(3),
        },
        "destroyMutex" => Event::DestroyMutex {
            task: nat(0),
            mutex: nat(1),
        },
        "destroy" => Event::Destroy {
            task: nat(0),
            resource: nat(1),
        },
        "lock" => Event::Lock {
            task: nat(0),
            mutex: nat(1),
            guard: nat(2),
        },
        "unlock" => Event::Unlock {
            task: nat(0),
            guard: nat(1),
        },
        "errorExit" => {
            *exits += 1;
            Event::ErrorExit {
                task: nat(0),
                guard: nat(1),
                exit: *exits,
            }
        }
        "openInvariant" => Event::OpenInvariant {
            task: nat(0),
            guard: nat(1),
        },
        "closeInvariant" => Event::CloseInvariant {
            task: nat(0),
            guard: nat(1),
            witness: InvariantWitness::Declared { invariant: nat(2) },
        },
        "closeUnwritten" => Event::CloseInvariant {
            task: nat(0),
            guard: nat(1),
            witness: InvariantWitness::NoWriteOccurred,
        },
        "access" => {
            let guard = event.arg_ctor(3, id);
            Event::Access {
                task: nat(0),
                footprint: expected_footprint(event.arg_ctor(1, id), id),
                kind: match event.arg_str(2, id) {
                    "read" => AccessKind::Read,
                    "write" => AccessKind::Write,
                    other => panic!("{id}: unknown access {other}"),
                },
                guard: (guard.ctor == "some")
                    .then(|| u32::try_from(guard.arg_int(0, id)).expect("a guard identity")),
            }
        }
        "borrowUnderGuard" => Event::BorrowUnderGuard {
            task: nat(0),
            guard: nat(1),
            footprint: expected_footprint(event.arg_ctor(2, id), id),
            borrow: nat(3),
        },
        "endBorrow" => Event::EndBorrow {
            task: nat(0),
            borrow: nat(1),
        },
        other => panic!("{id}: unknown event {other}"),
    }
}

/// The compiled lowering of the row, or the codes it is refused with.
fn compiled_lowering(id: &str, source: &str) -> Result<MutexInvariantProgram, BTreeSet<String>> {
    let parsed = parse_source_program(source).unwrap_or_else(|error| {
        panic!("{id}: the renderer left the grammar: {error}\n{source}");
    });
    elaborate_source(&parsed)
        .and_then(|typed| lower_source_mutex(&parsed, &typed, "main"))
        .map(|module| module.program)
        .map_err(|errors| errors.iter().map(|error| error.code.to_owned()).collect())
}

/// `compile_files` reaches the same decision over the same trace.
fn whole_route_accepts(id: &str, source: &str, lowered: Option<&MutexInvariantProgram>) -> bool {
    let Ok(module) = compile_files(
        &[SourceFile::new("fragment.qr", source)],
        &CompileOptions::default(),
    ) else {
        return false;
    };
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::CheckedMutexGuardsV1,
        "{id}"
    );
    let checked = module
        .checked
        .as_checked_mutex_guards()
        .unwrap_or_else(|| panic!("{id}: not the checked mutex route"));
    assert_eq!(Some(&checked.lowered.program), lowered, "{id}");
    true
}

/// The refusals of the lowering itself: a name bound twice, a name never bound,
/// and the statements this profile cannot state.
const LOWERING_REFUSALS: [&str; 3] = ["Q012", "Q013", "Q600"];

#[test]
fn compiled_mutex_route_matches_the_lean_lowering() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_mutex_trace.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceMutexTrace");
    let (mut accepted, mut refused, mut unlowered) = (0, 0, 0);
    let mut codes = BTreeSet::new();
    let mut mismatches = Vec::new();
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let source = render(row);
        let lowered = compiled_lowering(&row.id, &source);
        let checks = lowered
            .as_ref()
            .is_ok_and(|program| check_mutex_invariant_program(program).is_ok());
        let route = whole_route_accepts(&row.id, &source, lowered.as_ref().ok());
        let expected = expected(row);
        let found = lowered.as_ref().ok().map(|p| (checks, p.events.clone()));
        if found != expected || route != checks {
            mismatches.push(format!(
                "{}: check {checks}, route {route}, {lowered:?}\n{source}",
                row.id
            ));
            continue;
        }
        match lowered {
            Ok(program) => {
                // `QCore.SourceMutexTrace.start`.
                let footprint =
                    AccessFootprint::new(1, 0, u32::try_from(row.int("bytes")).unwrap());
                let share = ShareGrant {
                    task: 0,
                    footprint,
                    share: FULL_ACCESS,
                };
                assert_eq!(program.initial_shares, [share], "{}", row.id);
                assert_eq!(program.initial_custody, [(1, 0)].into(), "{}", row.id);
                assert!(program.lock_ranks.is_empty(), "{}", row.id);
                if checks {
                    accepted += 1;
                } else {
                    refused += 1;
                }
            }
            Err(found) => {
                unlowered += 1;
                codes.extend(found);
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} rows differ from the Lean lowering; first:\n{}",
        mismatches.len(),
        accepted + refused + unlowered + mismatches.len(),
        mismatches[0]
    );
    assert_eq!((accepted, refused, unlowered), (95, 208, 250));
    assert_eq!(codes, LOWERING_REFUSALS.map(str::to_owned).into());
}
