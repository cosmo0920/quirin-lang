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

//! Card `CONF-NESTED-WORKERS-STD-IO`: a line written by a worker that another
//! worker created, compared under the order its chain of creators gives it.
//!
//! A nested worker's creation and join do not end the root's window, so the v1
//! relation alone would let a grandchild's line move past its creator's earlier
//! or later lines. These tests pin the derived order, run the programs natively
//! under it, and show that a line outside its window is caught where v1 alone
//! would admit it.
//!
//! Accepting a run says that run's stream is admitted. Neither the loops nor the
//! delayed schedules below are a coverage claim.

use super::*;
use qcore_core::obs_reordering::{AdmittedReordering, CreatorInterval};

const HEAD: &str = "#import std.concurrency;
#import std.io;
#import std.logger;
#import std.fmt;
concurrency checked;
";

/// Depth two, with a root sibling. `outer` writes before it creates `inner`,
/// while `inner` is live, after joining it, and after joining a second child
/// that only starts once the first is joined.
const TWO_LEVELS: &str = r#"
fn inner(x: i32) -> i32 effects { io } { log info dec 200; log warn dec 200; return x; }
fn second(x: i32) -> i32 effects { io } { log info dec 300; return x; }
fn sibling(x: i32) -> i32 effects { io } { log info dec 900; log warn dec 900; return x; }
fn outer(x: i32) -> i32 effects { io, spawn, join, may_block } {
    log info dec 100;
    thread scope t {
        match spawn t inner(copy x) {
            Result::Ok { value: h } => {
                log info dec 101;
                let v = join move h?;
                match spawn t second(copy v) {
                    Result::Ok { value: g } => {
                        let w = join move g?;
                        log info dec 102;
                        return w;
                    }
                    Result::Err { error: e } => { log info dec 104; return v; }
                }
            }
            Result::Err { error: refused } => { log info dec 103; return 0; }
        }
    }
}
fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    log info dec 1;
    thread scope s {
        let a = spawn s outer(copy x)?;
        match spawn s sibling(copy x) {
            Result::Ok { value: b } => {
                log info dec 2;
                let r = join move a?;
                let q = join move b?;
                log info dec 3;
                return r;
            }
            Result::Err { error: e } => { let r = join move a?; return r; }
        }
    }
}
"#;

/// Four levels, the profile's limit. The two middle workers write nothing after
/// their creation, so the order between `w1`'s and `w4`'s lines passes through
/// creators that are silent.
const FOUR_LEVELS: &str = r#"
fn w4(x: i32) -> i32 effects { io } { log info dec 40; return x; }
fn w3(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t { match spawn t w4(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return 0; } } }
}
fn w2(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t { match spawn t w3(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return 0; } } }
}
fn w1(x: i32) -> i32 effects { io, spawn, join, may_block } {
    log info dec 10;
    thread scope t { match spawn t w2(copy x) { Result::Ok { value: h } => { log info dec 11; let v = join move h?; log info dec 12; return v; } Result::Err { error: e } => { return 0; } } }
}
fn main() -> i32 effects { io, throws<SpawnError>, spawn, join, may_block } {
    let x = 5;
    thread scope s { let h = spawn s w1(copy x)?; let r = join move h?; log info dec 1; return r; }
}
"#;

fn compiled(body: &str) -> CompiledModule {
    compile(&format!("{HEAD}{body}"))
}

fn stderr_order(observation: &ComposedTaskObservation) -> AdmittedReordering {
    observation.admitted_reordering(Stream::Err).unwrap()
}

/// The same declaration with every address dropped: the v1 relation.
fn v1_of(order: &AdmittedReordering) -> AdmittedReordering {
    AdmittedReordering::declare(order.records().to_vec()).unwrap()
}

fn lines(texts: &[&str]) -> String {
    texts.iter().map(|text| format!("{text}\n")).collect()
}

fn moved(text: &str, line: &str, before: &str) -> String {
    let mut all: Vec<&str> = text.lines().collect();
    let from = all.iter().position(|l| *l == line).unwrap();
    let taken = all.remove(from);
    let to = all.iter().position(|l| *l == before).unwrap();
    all.insert(to, taken);
    lines(&all)
}

#[test]
fn a_nested_line_is_addressed_by_its_chain_of_creators() {
    let module = compiled(TWO_LEVELS);
    assert_eq!(
        module.execution_profile,
        qcore_compiler::SourceExecutionProfile::ComposedStdIoTasksV1
    );
    let observation = reference(&module);
    // `outer`'s steps: line 100, create inner, line 101, join inner, create
    // second, join second, line 102.
    let nested: Vec<_> = observation
        .nested_collects
        .iter()
        .map(|c| (c.creator, c.child, c.opened, c.collected))
        .collect();
    assert_eq!(nested, [(1, 257, 2, 4), (1, 258, 5, 6)]);
    let order = stderr_order(&observation);
    let at = |text: &str| {
        let index = order.records().iter().position(|r| r.text == text).unwrap();
        (
            order.records()[index].emitter,
            order.addresses()[index].clone(),
        )
    };
    let step = |creator, opens, closes| CreatorInterval {
        creator,
        opens,
        closes,
    };
    // The root's steps: line 1, create `outer` and log it, create `sibling` and
    // log it, line 2, join `outer`, replay its nine records, log its result and
    // its join, join `sibling`, log twice, line 3 (card
    // OBS-REORDERING-SPAWN-RECORD).
    let (outer, sibling) = (step(0, 2, 7), step(0, 4, 16));
    assert_eq!(at("[INFO] 1"), (Emitter::Parent, vec![step(0, 1, 1)]));
    assert_eq!(at("[INFO] 2"), (Emitter::Parent, vec![step(0, 6, 6)]));
    assert_eq!(at("[INFO] 3"), (Emitter::Parent, vec![step(0, 19, 19)]));
    assert_eq!(
        at("[INFO] 101"),
        (Emitter::Worker(1), vec![step(1, 3, 3), outer])
    );
    assert_eq!(
        at("[WARN] 200"),
        (
            Emitter::Worker(257),
            vec![step(257, 2, 2), step(1, 2, 4), outer]
        )
    );
    assert_eq!(
        at("[INFO] 300"),
        (
            Emitter::Worker(258),
            vec![step(258, 1, 1), step(1, 5, 6), outer]
        )
    );
    assert_eq!(
        at("[INFO] 900"),
        (Emitter::Worker(2), vec![step(2, 1, 1), sibling])
    );

    // The nested lines stay in the root's one window, and that window closes at
    // the root's last join although the trace replays nested creations after it.
    assert_eq!(order.window_sizes(), [1, 9, 1]);
    assert_eq!(
        order
            .barriers()
            .into_iter()
            .map(|r| r.text.as_str())
            .collect::<Vec<_>>(),
        ["[INFO] 1", "[INFO] 3"]
    );
    // The replayed trace is still one writer's.
    assert!(
        observation
            .admitted_reordering(Stream::Out)
            .unwrap()
            .is_strict()
    );

    let deep = reference(&compiled(FOUR_LEVELS));
    let order = stderr_order(&deep);
    let index = order
        .records()
        .iter()
        .position(|r| r.text == "[INFO] 40")
        .unwrap();
    assert_eq!(order.addresses()[index].len(), 5, "w4, w3, w2, w1, root");
    // Only `w4`'s line and `w1`'s concurrent one are unordered.
    assert_eq!(order.admitted_streams(64).unwrap().len(), 2);
    assert_eq!(v1_of(&order).admitted_streams(64).unwrap().len(), 4);
}

/// Every line moved past the creation or join that orders it is refused by
/// name, and each of these streams is one the v1 relation admits.
#[test]
fn a_line_outside_its_window_is_caught() {
    let observation = reference(&compiled(TWO_LEVELS));
    let order = stderr_order(&observation);
    let declared = order.declared_text();
    for (line, before, why) in [
        ("[INFO] 200", "[INFO] 100", "before its creation"),
        ("[INFO] 102", "[INFO] 300", "past its own join"),
        ("[INFO] 300", "[INFO] 200", "before its elder sibling"),
        (
            "[INFO] 300",
            "[INFO] 101",
            "before the line its creation follows",
        ),
    ] {
        let stream = moved(&declared, line, before);
        let refusal = order.compare_text(&stream).unwrap_err();
        assert_eq!(refusal.code(), 6, "{why}: {refusal}");
        v1_of(&order)
            .compare_text(&stream)
            .unwrap_or_else(|e| panic!("v1 alone admits {why}: {e}"));
    }
    // The pair that really is concurrent stays free, both ways round.
    for stream in [
        declared.clone(),
        moved(&declared, "[INFO] 101", "[INFO] 200"),
        moved(&declared, "[INFO] 101", "[WARN] 200"),
    ] {
        order.compare_text(&stream).unwrap();
    }
    // A nested line that leaves the root's window is refused as before.
    let escaped = moved(&declared, "[INFO] 3", "[INFO] 102");
    assert_eq!(order.compare_text(&escaped).unwrap_err().code(), 4);

    // Through two silent creators.
    let deep = stderr_order(&reference(&compiled(FOUR_LEVELS)));
    let text = deep.declared_text();
    for (line, before) in [("[INFO] 40", "[INFO] 10"), ("[INFO] 12", "[INFO] 40")] {
        let stream = moved(&text, line, before);
        // Moving 12 above 40 also moves it above 11, its own emitter's line,
        // unless 11 goes first too.
        let stream = if line == "[INFO] 12" {
            moved(&stream, "[INFO] 11", "[INFO] 12")
        } else {
            stream
        };
        assert_eq!(deep.compare_text(&stream).unwrap_err().code(), 6);
        v1_of(&deep).compare_text(&stream).unwrap();
    }
}

/// Every program here, many sanitized runs, under the free schedule and two
/// delayed ones: `stdout` byte for byte, `stderr` under the nested relation.
#[test]
fn nested_native_streams_are_admitted_under_their_creators_order() {
    // A delay before the child's body, or after the creator's `thrd_create`,
    // for nested tasks only. It changes the schedule, never the program.
    // Uses `thrd_yield` rather than `thrd_sleep` because the Apple Clang
    // compatibility header (`c11_threads_compat.h`) defines `thrd_yield` and
    // omits `thrd_sleep` (card `NESTED-DELAY-THRD-SLEEP-MACOS`).
    const CHILD_LATE: &str = r#"
#include <threads.h>
static int qcore_task_trampoline(void *);
static int qcore_late(void *record) {
    for (int i = 0; i < 2000; ++i) thrd_yield();
    return qcore_task_trampoline(record);
}
#define QCORE_TASK_CREATE(thread, start, record) \
    thrd_create((thread), (record)->identity > 255 ? qcore_late : (start), (record))
"#;
    const CREATOR_LATE: &str = r#"
#include <threads.h>
static int qcore_then_yield(int status, int nested) {
    if (nested) {
        for (int i = 0; i < 2000; ++i) thrd_yield();
    }
    return status;
}
#define QCORE_TASK_CREATE(thread, start, record) \
    qcore_then_yield(thrd_create((thread), (start), (record)), (record)->identity > 255)
"#;
    for (name, body) in [("two", TWO_LEVELS), ("four", FOUR_LEVELS)] {
        let module = compiled(body);
        let observation = reference(&module);
        let (declared_out, _) = observation.projections();
        for (schedule, prelude, runs) in [
            ("free", "", 64),
            ("child-late", CHILD_LATE, 8),
            ("creator-late", CREATOR_LATE, 8),
        ] {
            let built = build_text(
                &format!("nested-{name}-{schedule}"),
                &format!("{prelude}{}", native_text(&module)),
            );
            let mut distinct = BTreeSet::new();
            for index in 0..runs {
                let (out, err) = run(&built);
                assert_eq!(out, declared_out, "{name} {schedule} run {index}");
                observation
                    .compare_stream(Stream::Err, &err)
                    .unwrap_or_else(|e| panic!("{name} {schedule} run {index}: {e}\n{err}"));
                distinct.insert(err);
            }
            // Reported, never asserted.
            println!(
                "nested {name} {schedule}: {runs} runs, {} orders",
                distinct.len()
            );
        }
    }
}

/// The control on a native run: the emitted C is edited so `second`'s line is
/// written by `outer` after `second` was joined and after `outer`'s own last
/// line. The bytes are the same lines; only the window is wrong. The nested
/// relation refuses every run, and v1 alone admits them all.
#[test]
fn a_native_line_moved_past_its_join_is_refused() {
    let module = compiled(TWO_LEVELS);
    let observation = reference(&module);
    let order = stderr_order(&observation);
    let text = native_text(&module);
    let write_of = |value: &str| {
        let found: Vec<&str> = text
            .lines()
            .filter(|l| l.contains("QCORE_IO_WRITE(") && l.contains(value))
            .collect();
        assert_eq!(found.len(), 1, "{value}: {found:?}");
        found[0]
    };
    let nested = write_of("INT32_C(300)");
    let last = write_of("INT32_C(102)");
    let edited = text
        .replacen(nested, "", 1)
        .replacen(last, &format!("{last}\n{nested}"), 1);
    let built = build_text("nested-escaped", &edited);
    for _ in 0..8 {
        let (_, err) = run(&built);
        assert_eq!(
            observation
                .compare_stream(Stream::Err, &err)
                .unwrap_err()
                .code(),
            6,
            "{err}"
        );
        v1_of(&order).compare_text(&err).unwrap();
    }
}

/// A nested creation that fails takes the worker's own error edge, and the
/// reference run of that script orders what is written.
#[test]
fn a_failed_nested_creation_keeps_the_order_of_what_ran() {
    const FAILS: &str = r#"
#include <threads.h>
#define QCORE_TASK_CREATE(thread, start, record) \
    ((record)->identity > 255 ? thrd_error : thrd_create((thread), (start), (record)))
"#;
    let module = compiled(TWO_LEVELS);
    let composed = module.checked.as_composed_tasks().unwrap();
    let observation = execute_with_source_lines(
        composed.tasks(),
        &TaskExecutionScript {
            // outer, outer's inner, sibling: the reference runs a worker whole
            // at its creation.
            spawn_outcomes: vec![true, false, true],
            ..TaskExecutionScript::default()
        },
        &BTreeMap::new(),
        composed.sites(),
    )
    .unwrap();
    assert!(observation.nested_collects.is_empty());
    let built = build_text(
        "nested-refused",
        &format!("{FAILS}{}", native_text(&module)),
    );
    for _ in 0..8 {
        let (out, err) = run(&built);
        assert_eq!(out, observation.projections().0);
        observation.compare_stream(Stream::Err, &err).unwrap();
        assert!(err.contains("[INFO] 103\n"), "{err}");
    }
}

/// One unforced schedule per program, no race reported.
#[cfg(target_os = "linux")]
#[test]
fn nested_lines_run_clean_under_thread_sanitizer() {
    for (name, body) in [("two", TWO_LEVELS), ("four", FOUR_LEVELS)] {
        let module = compiled(body);
        let run =
            thread_sanitizer::run(&format!("nested-lines-{name}"), &native_text(&module), true)
                .unwrap();
        assert!(run.clean, "{}", run.stderr);
        let observation = reference(&module);
        assert_eq!(run.stdout, observation.projections().0);
        observation
            .compare_stream(Stream::Err, &run.stderr)
            .unwrap();
    }
}

fn first_error(body: &str) -> (String, String) {
    let errors = compile_files(
        &[SourceFile::new("probe.qcore", format!("{HEAD}{body}"))],
        &CompileOptions::default(),
    )
    .unwrap_err();
    (errors[0].code.to_string(), errors[0].message.clone())
}

/// What the route still refuses, each at its present code.
#[test]
fn refusals_around_nested_lines_are_unchanged() {
    // A nested worker declares `io` in its own row, like any worker.
    let (code, message) = first_error(&TWO_LEVELS.replace(
        "fn second(x: i32) -> i32 effects { io }",
        "fn second(x: i32) -> i32",
    ));
    assert_eq!(code, "Q050", "{message}");
    assert!(message.contains("admit `io`"), "{message}");

    // A function only an unreached function spawns is never run, so its line
    // has no writer, although a `spawn` names it.
    let unreached = format!(
        "fn orphan(x: i32) -> i32 effects {{ io }} {{ log info dec 7; return x; }}
fn nobody(x: i32) -> i32 effects {{ spawn, join, may_block }} {{
    thread scope t {{ match spawn t orphan(copy x) {{ Result::Ok {{ value: h }} => {{ let v = join move h?; return v; }} Result::Err {{ error: e }} => {{ return 0; }} }} }}
}}{TWO_LEVELS}"
    );
    let (code, message) = first_error(&unreached);
    assert_eq!(code, "Q050", "{message}");
    assert!(message.contains("never runs"), "{message}");

    // A child left unjoined has no window at all.
    let (code, message) =
        first_error(&FOUR_LEVELS.replacen("let v = join move h?; return v;", "return 0;", 1));
    assert_eq!(code, "Q600", "{message}");

    // Recursive creation. (`w4` is then unreached, so its line goes too.)
    let (code, message) = first_error(
        &FOUR_LEVELS
            .replace("spawn t w4(copy x)", "spawn t w2(copy x)")
            .replace("log info dec 40; ", ""),
    );
    assert_eq!(code, "Q600", "{message}");
    assert!(message.contains("recursive task"), "{message}");

    // A closure created inside a worker, when it spawns.
    let spawning = "{ log info dec 40; thread scope u { match spawn u w0(copy x) { \
                    Result::Ok { value: h } => { let v = join move h?; return v; } \
                    Result::Err { error: e } => { return 0; } } } }";
    let (code, message) = first_error(
        &closure_at_the_bottom()
            .replace("{ log info dec 40; return x; }", spawning)
            .replace(
                "effects { io } {",
                "effects { io, spawn, join, may_block } {",
            )
            .replacen("fn w3(", "fn w0(x: i32) -> i32 { return x; }\nfn w3(", 1),
    );
    assert_eq!(code, "Q600", "{message}");
    assert!(message.contains("leaf functions"), "{message}");
}

/// [`FOUR_LEVELS`] with its deepest worker written as a closure.
fn closure_at_the_bottom() -> String {
    let worker = "fn w4(x: i32) -> i32 effects { io } { log info dec 40; return x; }\n";
    assert_eq!(FOUR_LEVELS.matches(worker).count(), 1);
    FOUR_LEVELS.replace(worker, "").replace(
        "spawn t w4(copy x)",
        "spawn t |copy x| -> i32 effects { io } { log info dec 40; return x; }",
    )
}

/// Card `CONF-NESTED-WORKERS-CLOSURE-SPAWN`: a nested worker's leaf closure
/// writes its line under the same order as a named worker in its place. The
/// emitted C is the same text, so the native runs above are its runs too.
#[test]
fn a_line_in_a_nested_workers_closure_is_ordered_as_its_twins() {
    let closure = compiled(&closure_at_the_bottom());
    let twin = compiled(FOUR_LEVELS);
    assert!(closure.c_source.is_some());
    assert_eq!(closure.c_source, twin.c_source);
    let (closure, twin) = (reference(&closure), reference(&twin));
    assert_eq!(closure.projections(), twin.projections());
    assert_eq!(
        format!("{:?}", stderr_order(&closure)),
        format!("{:?}", stderr_order(&twin))
    );
}

/// Two nested workers that would write the same bytes in one window refuse the
/// declaration, even where their creators order them: attribution comes first.
#[test]
fn two_nested_writers_of_one_line_refuse_the_declaration() {
    let same = TWO_LEVELS.replace("log info dec 300;", "log info dec 200;");
    let observation = reference(&compiled(&same));
    let refusal = observation.admitted_reordering(Stream::Err).unwrap_err();
    assert_eq!(refusal.code(), 2, "{refusal}");
}
