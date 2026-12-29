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

//! Cards MUTEX-SOURCE-TRACE-FRAGMENT, MUTEX-SOURCE-TRACE-WIDER-FRAGMENT,
//! MUTEX-SOURCE-TRACE-NESTED-FORMS and MUTEX-SOURCE-TRACE-REMAINING-FORMS:
//! `source.mutex.guard.v1` bound to the Lean lowering
//! `QCore.SourceMutexTrace.lower`.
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
//!   accept exactly the programs `lower` accepts. A program that declares no
//!   mutex does not select this route, so `compile_files` is not asked there;
//! * the same starting authority as `QCore.SourceMutexTrace.start`, and the same
//!   declared lock ranks as `Program.ranks`.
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
use qcore_core::mutex_sync_kinds::SourceRefusalForm;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_mutex::lower_source_mutex;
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

/// The lines of one critical section, and its `raise` if it ends in one. Every
/// section calls its guard `g`: the names are lexical, and the model has no form
/// that names an enclosing section's guard.
fn render_section(section: CtorValue<'_>, id: &str) -> String {
    let mut text = format!("with lock m{} as g {{ ", section.arg_int(0, id));
    for line in elements(section.arg_ctor(1, id), id) {
        let act = match line.ctor {
            "nested" => {
                text.push_str(&render_section(line, id));
                text.push(' ');
                continue;
            }
            "act" => line.arg_ctor(0, id),
            other => panic!("{id}: unknown section line {other}"),
        };
        let name = |index| act.arg_int(index, id);
        match act.ctor {
            "openRegion" => text.push_str("open g; "),
            "closeRegion" => text.push_str("close g; "),
            "closeUnchanged" => text.push_str("close g unchanged; "),
            "touch" => write!(text, "{} p{} with g; ", act.arg_str(1, id), name(0)).unwrap(),
            "borrow" => {
                write!(text, "let b{} = borrow p{} with g; ", name(0), name(1)).unwrap();
            }
            "drop" => write!(text, "drop b{}; ", name(0)).unwrap(),
            "assertFact" => write!(text, "assert f{} with g; ", name(0)).unwrap(),
            "useFact" => write!(text, "use f{}; ", name(0)).unwrap(),
            "grow" => write!(text, "grow g guards p{}; ", name(0)).unwrap(),
            "wait" => write!(text, "wait m{}; ", name(0)).unwrap(),
            "waitWith" => write!(text, "wait m{} with g; ", name(0)).unwrap(),
            other => panic!("{id}: unknown section statement {other}"),
        }
    }
    if section.arg_bool(2, id) {
        text.push_str("raise Fault::Broken; ");
    }
    text + "}"
}

/// One task statement. Payloads, mutexes and facts are named by declaration number.
/// `scopes` numbers the worker blocks, so that no two share a name.
fn render_item(item: CtorValue<'_>, scopes: &mut u32, id: &str) -> String {
    match item.ctor {
        "bare" => format!("{} p{};", item.arg_str(1, id), item.arg_int(0, id)),
        "useFact" => format!("use f{};", item.arg_int(0, id)),
        "wait" => format!("wait m{};", item.arg_int(0, id)),
        "locked" => render_section(item, id),
        "worker" => {
            let crossing = item.arg_ctor(0, id);
            let share = match crossing.ctor {
                "plain" => String::new(),
                "share" => format!(
                    " share p{} under m{}",
                    crossing.arg_int(0, id),
                    crossing.arg_int(1, id)
                ),
                other => panic!("{id}: unknown crossing {other}"),
            };
            *scopes += 1;
            let mut text = format!("thread scope c{scopes}{share} {{\n");
            for inner in elements(item.arg_ctor(1, id), id) {
                text.push_str(&render_item(inner, scopes, id));
                text.push('\n');
            }
            text + "}"
        }
        other => panic!("{id}: unknown item {other}"),
    }
}

/// The byte lengths the row declares payloads with, in declaration order: the
/// Lean `Program.sizes`.
fn sizes(row: &VectorRow) -> Vec<u32> {
    let id = row.id.as_str();
    elements(row.ctor("body"), id)
        .into_iter()
        .filter(|stmt| stmt.ctor == "payload")
        .map(|stmt| u32::try_from(stmt.arg_int(0, id)).expect("a lowered byte length"))
        .collect()
}

/// The declared lock ranks by mutex: the Lean `Program.ranks`.
fn ranks(row: &VectorRow) -> BTreeMap<u32, u32> {
    let id = row.id.as_str();
    (1..)
        .zip(
            elements(row.ctor("body"), id)
                .into_iter()
                .filter(|stmt| stmt.ctor == "mutex")
                .map(|stmt| stmt.arg_ctor(1, id)),
        )
        .filter(|(_, rank)| rank.ctor == "some")
        .map(|(mutex, rank)| {
            let rank = u32::try_from(rank.arg_int(0, id)).expect("a lowered rank");
            (mutex, rank)
        })
        .collect()
}

/// The row's program as source text.
fn render(row: &VectorRow) -> String {
    let id = row.id.as_str();
    let mut text = String::from(
        "#import std.concurrency;\nerror Fault { Broken; }\n\
         fn main() -> unit {\nthread scope s {\n",
    );
    let (mut payloads, mut mutexes, mut facts, mut scopes) = (0, 0, 0, 0);
    for stmt in elements(row.ctor("body"), id) {
        match stmt.ctor {
            "payload" => {
                payloads += 1;
                writeln!(text, "let p{payloads} = protected {};", stmt.arg_int(0, id)).unwrap();
            }
            "mutex" => {
                mutexes += 1;
                let rank = stmt.arg_ctor(1, id);
                let rank = match rank.ctor {
                    "none" => String::new(),
                    _ => format!("rank {} ", rank.arg_int(0, id)),
                };
                writeln!(
                    text,
                    "let m{mutexes} = mutex {rank}guards p{};",
                    stmt.arg_int(0, id)
                )
                .unwrap();
            }
            "fact" => {
                facts += 1;
                writeln!(text, "let f{facts} = fact p{};", stmt.arg_int(0, id)).unwrap();
            }
            "own" => {
                let item = render_item(stmt.arg_ctor(0, id), &mut scopes, id);
                writeln!(text, "{item}").unwrap();
            }
            "worker" => {
                writeln!(text, "{}", render_item(stmt, &mut scopes, id)).unwrap();
            }
            other => panic!("{id}: unknown statement {other}"),
        }
    }
    text.push_str("}\n}\n");
    text
}

/// The refused construct of each `unsupportedConstruct` event, in trace order.
/// The model's event does not name it, so it is read off the source: a nested
/// section of a program without ranks, which is not entered, or a wait under a
/// guard.
fn refused_constructs(row: &VectorRow) -> Vec<SourceRefusalForm> {
    let id = row.id.as_str();
    let ranked = !ranks(row).is_empty();
    let mut out = Vec::new();
    for stmt in elements(row.ctor("body"), id) {
        match stmt.ctor {
            "own" => refused_by(stmt.arg_ctor(0, id), ranked, id, &mut out),
            "worker" => refused_by(stmt, ranked, id, &mut out),
            _ => {}
        }
    }
    out
}

fn refused_by(item: CtorValue<'_>, ranked: bool, id: &str, out: &mut Vec<SourceRefusalForm>) {
    match item.ctor {
        "locked" => refused_in(item, ranked, id, out),
        "worker" => {
            for inner in elements(item.arg_ctor(1, id), id) {
                refused_by(inner, ranked, id, out);
            }
        }
        _ => {}
    }
}

fn refused_in(section: CtorValue<'_>, ranked: bool, id: &str, out: &mut Vec<SourceRefusalForm>) {
    for line in elements(section.arg_ctor(1, id), id) {
        if line.ctor == "nested" && ranked {
            refused_in(line, ranked, id, out);
        } else if line.ctor == "nested" {
            out.push(SourceRefusalForm::UnrankedNestedSection);
        } else if line.arg_ctor(0, id).ctor == "waitWith" {
            out.push(SourceRefusalForm::WaitWithGuard);
        }
    }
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
    let mut refused = refused_constructs(row).into_iter();
    let trace = elements(lowered.arg_ctor(1, id), id)
        .into_iter()
        .map(|event| expected_event(event, &mut exits, &mut refused, id))
        .collect();
    Some((lowered.arg_bool(0, id), trace))
}

fn expected_footprint(value: CtorValue<'_>, id: &str) -> AccessFootprint {
    let nat = |index| u32::try_from(value.arg_int(index, id)).expect("a natural bound");
    AccessFootprint::new(nat(0), nat(1), nat(2))
}

fn expected_event(
    event: CtorValue<'_>,
    exits: &mut u32,
    refused: &mut impl Iterator<Item = SourceRefusalForm>,
    id: &str,
) -> Event {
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
        "assertFact" => Event::AssertFact {
            task: nat(0),
            guard: nat(1),
            footprint: expected_footprint(event.arg_ctor(2, id), id),
            fact: nat(3),
        },
        "growProtection" => Event::GrowProtection {
            task: nat(0),
            guard: nat(1),
            footprint: expected_footprint(event.arg_ctor(2, id), id),
            invariant: nat(3),
        },
        "registerWaiter" => Event::RegisterWaiter {
            task: nat(0),
            mutex: nat(1),
        },
        "unsupportedConstruct" => Event::UnsupportedConstruct {
            task: nat(0),
            construct: refused.next().expect("a refused construct").kind(),
        },
        "useFact" => Event::UseFact {
            task: nat(0),
            fact: nat(1),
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
    let (mut accepted, mut refused, mut unlowered, mut unrouted) = (0, 0, 0, 0);
    let mut codes = BTreeSet::new();
    let mut mismatches = Vec::new();
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let source = render(row);
        let lowered = compiled_lowering(&row.id, &source);
        let checks = lowered
            .as_ref()
            .is_ok_and(|program| check_mutex_invariant_program(program).is_ok());
        // Without a mutex the module selects another route.
        let route = if source.contains(" = mutex ") {
            whole_route_accepts(&row.id, &source, lowered.as_ref().ok())
        } else {
            unrouted += 1;
            checks
        };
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
                let (shares, custody): (Vec<_>, BTreeMap<_, _>) = (1..)
                    .zip(sizes(row))
                    .map(|(resource, bytes)| {
                        let footprint = AccessFootprint::new(resource, 0, bytes);
                        let share = ShareGrant {
                            task: 0,
                            footprint,
                            share: FULL_ACCESS,
                        };
                        (share, (resource, 0))
                    })
                    .unzip();
                assert_eq!(program.initial_shares, shares, "{}", row.id);
                assert_eq!(program.initial_custody, custody, "{}", row.id);
                assert_eq!(program.lock_ranks, ranks(row), "{}", row.id);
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
    assert_eq!((accepted, refused, unlowered), (729, 954, 630));
    assert_eq!(unrouted, 2);
    assert_eq!(codes, LOWERING_REFUSALS.map(str::to_owned).into());
}
