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

//! Card `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`: `source.task-mutex.v1` through
//! `compile_files`.
//!
//! * A module inside the grammar compiles, publishes one certificate per path
//!   and schedule that rechecks, and emits C. The emitted program is run
//!   plainly, under ASan/UBSan (LSan on Linux) and under ThreadSanitizer, on
//!   the normal path and with each fallible site made to fail, and every
//!   run's output equals the reference execution of that path.
//! * A module without a spawn, and a module with a spawn and anything outside
//!   the grammar, keeps `source.mutex.guard.v1` and its refusal.
//!
//! * The concurrent option (card `TASK-MUTEX-CONCURRENT-EMISSION-REACH`)
//!   replaces the program, publishes its coverage, and refuses by name.
//!
//! The runs realise one order by construction and say nothing about
//! contention.
#[cfg(target_os = "linux")]
#[path = "../../tests/support/thread_sanitizer.rs"]
mod thread_sanitizer;

#[path = "../../tests/support/task_mutex_observation.rs"]
mod task_mutex_observation;

#[path = "../../tests/support/task_mutex_native.rs"]
mod task_mutex_native;

use qcore_compiler::{
    CheckedSourceModule, CompileOptions, CompiledModule, SourceExecutionProfile, SourceFile,
    compile_files, compile_files_with_concurrent_tasks,
};
use qcore_core::task_mutex_c_emit::{TaskMutexOutcome, emit_task_mutex_c11, interpret_task_mutex};
use qcore_core::task_mutex_interleaving::{Ground, emit_task_mutex_disciplined_c11};
use qcore_core::task_mutex_share::{ComposedEvent, check_task_mutex_share};
use qcore_frontend::source_task_mutex::TaskMutexModuleRecheckError;
use qcore_verification::driver::selected_source_route;
#[cfg(target_os = "linux")]
use task_mutex_native::MUTEX_BINDING;
use task_mutex_native::{Failing, injected, native};

const ROUTE: &str = "source.task-mutex.v1";
const MUTEX_ROUTE: &str = "source.mutex.guard.v1";
const CT46: &str = include_str!("fixtures/task_mutex_share/ct46_task_buffer.qr");

/// Two Buffers, two generations, one worker spawned twice (the second time
/// over both Buffers through another worker), sections in every task and a
/// `unit` entry: five fallible sites are reached with children outstanding.
const WIDE: &str = "#import std.concurrency;
concurrency checked;

fn painter(cell: shared<Buffer>) -> unit {
    with lock cell as g { open g; write cell with g; close g; }
    with lock cell as h { read cell with h; }
    return;
}

fn mixer(left: shared<Buffer>, right: shared<Buffer>) -> unit {
    with lock left as g { read left with g; }
    with lock right as g { open g; write right with g; close g; }
}

fn main() -> unit effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let a = qcore_buffer_new(2147483647)?;
    let m = mutex guards a;
    thread scope s {
        let first = spawn s painter(share a under m)?;
        let b = qcore_buffer_new(0)?;
        let n = mutex guards b;
        let second = spawn s painter(share b under n)?;
        let third = spawn s mixer(share a under m, share b under n)?;
        with lock n as g { read b with g; open g; write b with g; close g; }
        join move second;
        join move first;
        join move third;
        drop b;
    }
    drop a;
    return;
}
";

fn files(source: &str) -> [SourceFile; 1] {
    [SourceFile {
        path: "task_mutex.qr".into(),
        source: source.into(),
    }]
}

fn compile(source: &str) -> Result<CompiledModule, Vec<(String, String)>> {
    compile_files(&files(source), &CompileOptions::default()).map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .map(|d| (d.code.to_owned(), d.message))
            .collect()
    })
}

/// Every path of `source`, run plainly and sanitized, against the reference.
fn every_path_matches_its_reference(source: &str) -> usize {
    let module = compile(source).expect("admitted");
    let c = module.c_source.as_deref().expect("C is emitted");
    let checked = module.checked.as_task_mutex_share().expect("this route");
    let program = checked.program().expect("a normal path");
    // The ordinal of each fallible site among the attempts of its own kind.
    let (mut allocations, mut creations) = (0, 0);
    let mut runs = vec![(TaskMutexOutcome::Normal, Failing::Nothing)];
    for (site, exit) in checked.lowered.fallible_sites.iter().enumerate() {
        let failing = match exit {
            qcore_frontend::source_task_mutex::PathExit::AllocationFailed(_) => {
                allocations += 1;
                Failing::Allocation(allocations)
            }
            qcore_frontend::source_task_mutex::PathExit::SpawnFailed(_) => {
                creations += 1;
                Failing::Creation(creations)
            }
            qcore_frontend::source_task_mutex::PathExit::Normal => unreachable!("not a site"),
        };
        runs.push((TaskMutexOutcome::SiteFails(site), failing));
    }
    for (outcome, failing) in &runs {
        let reference = interpret_task_mutex(&program, *outcome).expect("a reference execution");
        let instrumented = injected(&task_mutex_observation::instrument(c), *failing);
        for sanitized in [false, true] {
            assert_eq!(
                native(&instrumented, sanitized),
                reference,
                "{outcome:?}, {failing:?}, sanitized: {sanitized}"
            );
        }
    }
    runs.len()
}

#[test]
fn the_ct46_module_is_compiled_on_the_task_mutex_route() {
    assert_eq!(selected_source_route(&files(CT46)), Some(ROUTE));
    let module = compile(CT46).expect("admitted");
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::TaskMutexShareV1
    );
    assert_eq!(module.entry.as_deref(), Some("main"));
    assert_eq!(module.checked.function_count(), 2);
    assert!(module.checked.as_checked_mutex_guards().is_none());
    assert!(module.checked.as_scoped_tasks().is_none());
    // Three CFG paths under two schedules, each certified, each rechecked.
    let checked = module.checked.as_task_mutex_share().expect("this route");
    assert_eq!(checked.certificates.len(), 6);
    assert_eq!(checked.recheck(), Ok(()));
}

/// The published evidence is rechecked as a whole: a dropped path, a dropped
/// certificate and an edited certificate are each refused.
#[test]
fn incomplete_or_edited_evidence_does_not_recheck() {
    let module = compile(CT46).expect("admitted");
    let checked = module.checked.as_task_mutex_share().expect("this route");
    let mut dropped = checked.clone();
    dropped.lowered.paths.pop();
    dropped.certificates.pop();
    assert_eq!(
        dropped.recheck(),
        Err(TaskMutexModuleRecheckError::PathPlan)
    );
    let mut uncertified = checked.clone();
    uncertified.certificates.pop();
    assert_eq!(
        uncertified.recheck(),
        Err(TaskMutexModuleRecheckError::PathPlan)
    );
    let mut edited = checked.clone();
    edited.certificates[1].ledger_acts += 1;
    assert!(matches!(
        edited.recheck(),
        Err(TaskMutexModuleRecheckError::Path { index: 1, .. })
    ));
}

#[test]
fn every_path_of_the_ct46_module_runs_as_its_reference() {
    assert_eq!(every_path_matches_its_reference(CT46), 3);
}

/// Failure edges with children outstanding, a Buffer allocated inside the
/// scope, a worker spawned twice, and joins out of creation order.
#[test]
fn every_path_of_a_wider_module_runs_as_its_reference() {
    assert_eq!(selected_source_route(&files(WIDE)), Some(ROUTE));
    assert_eq!(every_path_matches_its_reference(WIDE), 6);
}

/// The logged sequence is what the runs compare, so each logged lock and
/// unlock must directly follow its own operation in the emitted text.
#[test]
fn every_logged_mutex_event_follows_its_operation() {
    let module = compile(WIDE).expect("admitted");
    let lines: Vec<&str> = module.c_source.as_deref().unwrap().lines().collect();
    let mut logged = 0;
    for (index, line) in lines.iter().enumerate() {
        for (kind, operation) in [
            ("QCORE_DIAG_MUTEX_LOCK,", "mtx_lock(&m"),
            ("QCORE_DIAG_MUTEX_UNLOCK,", "mtx_unlock(&m"),
            ("QCORE_DIAG_MUTEX_DESTROY,", "mtx_destroy(&m"),
            ("QCORE_DIAG_TASK_JOIN,", "QCORE_TASK_JOIN("),
        ] {
            if line.contains("qcore_diagnostic_log(") && line.contains(kind) {
                logged += 1;
                assert!(lines[index - 1].contains(operation), "line {}", index + 1);
            }
        }
    }
    assert!(logged > 20, "{logged}");
}

/// The turn protocol is this backend's own synchronisation, so ThreadSanitizer
/// reads it. One serial order: a clean run is not evidence about contention.
/// The control removes the turn lock and nothing else, and the race it leaves
/// must be reported.
#[cfg(target_os = "linux")]
#[test]
fn the_turn_protocol_runs_clean_under_thread_sanitizer() {
    let module = compile(WIDE).expect("admitted");
    let checked = module.checked.as_task_mutex_share().expect("this route");
    let reference = interpret_task_mutex(&checked.program().unwrap(), TaskMutexOutcome::Normal)
        .unwrap()
        .iter()
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    let instrumented = task_mutex_observation::instrument(module.c_source.as_deref().unwrap());
    let program = format!("{MUTEX_BINDING}{instrumented}");
    let run = thread_sanitizer::run("task-mutex-wide", &program, true).unwrap();
    assert_eq!(run.races, 0, "{}", run.stderr);
    assert!(run.clean, "{:?}\n{}", run.signal, run.stderr);
    assert_eq!(run.stdout, reference);

    let mut unlocked = program.clone();
    for operation in ["mtx_lock", "mtx_unlock"] {
        unlocked = unlocked.replace(
            &format!("if ({operation}(&qcore_turn_lock) != thrd_success)"),
            "if (0)",
        );
    }
    assert_ne!(unlocked, program);
    let race = thread_sanitizer::run("task-mutex-unlocked-turn", &unlocked, true).unwrap();
    assert!(race.races > 0, "the removed lock was not reported");
}

/// Inside the grammar, a checker's refusal is published at that checker's own
/// code, and nothing is emitted.
#[test]
fn a_checkers_refusal_is_published_on_this_route() {
    for (from, to, code, fragment) in [
        (
            "write cell with g;",
            "write cell;",
            "Q611",
            "UnguardedProtectedAccess",
        ),
        (
            "        open g;\n        write cell with g;\n        close g;\n",
            "        write cell with g;\n",
            "Q613",
            "WriteWithClosedInvariant",
        ),
        (
            "        join move h;\n    }\n    drop buffer;\n",
            "        drop buffer;\n        join move h;\n    }\n",
            "Q600",
            "UnprotectWhileShared",
        ),
        ("    drop buffer;\n", "", "Q600", "Unfinished"),
        ("        join move h;\n", "", "Q600", "ScopeBusy"),
    ] {
        let control = CT46.replace(from, to);
        assert_ne!(control, CT46);
        assert_eq!(selected_source_route(&files(&control)), Some(ROUTE));
        let refusal = compile(&control).expect_err("refused");
        assert_eq!(refusal[0].0, code, "{}", refusal[0].1);
        assert!(refusal[0].1.contains(fragment), "{}", refusal[0].1);
    }
}

/// A module without a spawn keeps the mutex route: its own admitted module
/// with its own profile, and its own refusals.
#[test]
fn a_module_without_a_spawn_keeps_the_mutex_route() {
    let guarded = "#import std.concurrency; fn main() -> unit {\n\
         thread scope s {\n\
         let buf = protected 4;\n\
         let m = mutex guards buf;\n\
         with lock m as g { read buf with g; }\n\
         }\n\
         }\n";
    assert_eq!(selected_source_route(&files(guarded)), Some(MUTEX_ROUTE));
    assert_eq!(
        compile(guarded).unwrap().execution_profile,
        SourceExecutionProfile::CheckedMutexGuardsV1
    );
    let unguarded = guarded.replace("read buf with g;", "").replace(
        "         }\n         }\n",
        "         read buf;\n         }\n         }\n",
    );
    let unguarded = unguarded.replacen("with lock m as g {  }\n", "read buf;\n", 1);
    assert_eq!(selected_source_route(&files(&unguarded)), Some(MUTEX_ROUTE));
    assert_eq!(compile(&unguarded).expect_err("refused")[0].0, "Q611");
    // The task-mutex spelling with its spawn, handle and join removed.
    let no_spawn = CT46
        .replace(
            "        let h = spawn s painter(share buffer under m)?;\n",
            "",
        )
        .replace("        join move h;\n", "");
    assert_ne!(no_spawn, CT46);
    assert_eq!(selected_source_route(&files(&no_spawn)), Some(MUTEX_ROUTE));
    assert_eq!(compile(&no_spawn).expect_err("refused")[0].0, "Q600");
}

/// Nothing in a selected module goes unchecked: a function no path contains,
/// a missing or repeated profile marker, and anything extra in a function's
/// header are each outside the grammar, so the module keeps the mutex route.
#[test]
fn an_unchecked_part_of_a_module_keeps_the_mutex_route() {
    let mut admitted = Vec::new();
    for (what, from, to) in [
        (
            "a function no path contains",
            "fn main()",
            "fn idle(cell: shared<Buffer>) -> unit {\n    write cell;\n}\n\nfn main()",
        ),
        (
            "an unspawned function that returns a value",
            "fn main()",
            "fn helper(x: i32) -> i32 { return x; }\n\nfn main()",
        ),
        ("no profile marker", "concurrency checked;", ""),
        (
            "a repeated profile marker",
            "concurrency checked;",
            "concurrency checked;\nconcurrency checked;",
        ),
        ("a generic worker", "fn painter(", "fn painter<T>("),
        ("a generic entry", "fn main(", "fn main<T>("),
        ("a reserved worker name", "painter", "qcore_stack_read"),
        (
            "a platform-scoped worker",
            "fn painter(",
            "[[quant #platform linux]]\nfn painter(",
        ),
        (
            "a worker contract",
            "fn painter(cell: shared<Buffer>) -> unit {",
            "fn painter(cell: shared<Buffer>) -> unit\n    requires true\n{",
        ),
        (
            "an entry contract",
            "throws<SpawnError>, spawn, join, may_block } {",
            "throws<SpawnError>, spawn, join, may_block }\n    ensures true\n{",
        ),
    ] {
        let control = CT46.replace(from, to);
        assert_ne!(control, CT46, "{what}");
        let outcome = compile(&control);
        println!(
            "{what}: {:?}",
            outcome.as_ref().map(|m| m.execution_profile)
        );
        if outcome.is_ok() || selected_source_route(&files(&control)) == Some(ROUTE) {
            admitted.push(what);
        }
    }
    assert!(admitted.is_empty(), "{admitted:?}");
}

/// A module with a spawn and one thing outside the grammar keeps the mutex
/// route and that route's refusal.
#[test]
fn a_shape_outside_the_grammar_keeps_the_mutex_route_and_its_refusal() {
    for (what, from, to) in [
        ("a move capture", "share buffer under m", "move buffer"),
        (
            "a ranked mutex",
            "mutex guards buffer",
            "mutex rank 1 guards buffer",
        ),
        (
            "an owned worker parameter",
            "shared<Buffer>",
            "own<Buffer> use one",
        ),
        ("a missing effect", "throws<SpawnError>, ", ""),
        ("an unresolved generation", "under m)", "under q)"),
        (
            "a non-literal size",
            "qcore_buffer_new(7)",
            "qcore_buffer_new(7 + 1)",
        ),
        (
            "a literal wider than i32",
            "qcore_buffer_new(7)",
            "qcore_buffer_new(2147483648)",
        ),
        ("a result wider than i32", "return 0;", "return 2147483648;"),
        (
            "a worker that computes",
            "    return;\n}",
            "    let x = 1;\n    return;\n}",
        ),
        ("an entry parameter", "fn main()", "fn main(x: i32)"),
    ] {
        let control = CT46.replace(from, to);
        assert_ne!(control, CT46, "{what}");
        assert_eq!(
            selected_source_route(&files(&control)),
            Some(MUTEX_ROUTE),
            "{what}"
        );
        let refusal = compile(&control).expect_err(what);
        println!("{what}: {refusal:?}");
        assert!(
            !refusal
                .iter()
                .any(|(_, message)| message.contains("task-mutex")),
            "{what}: {refusal:?}"
        );
    }
}

/// The concurrent option replaces the program and publishes its coverage
/// beside the certificates; everything else, and the default, stay as they
/// were.
#[test]
fn the_concurrent_option_publishes_its_coverage() {
    for source in [CT46, WIDE] {
        let serial = compile(source).expect("admitted");
        let checked = serial.checked.as_task_mutex_share().expect("this route");
        let program = checked.program().expect("a normal path");
        assert_eq!(checked.concurrent, None);
        assert_eq!(
            serial.c_source.as_deref(),
            Some(emit_task_mutex_c11(&program).unwrap().as_str())
        );

        let selected =
            compile_files_with_concurrent_tasks(&files(source), &CompileOptions::default())
                .expect("disciplined");
        let concurrent = selected.checked.as_task_mutex_share().expect("this route");
        let coverage = concurrent.concurrent.as_ref().expect("published");
        assert_eq!(coverage.len(), concurrent.lowered.fallible_sites.len() + 1);
        for path in coverage {
            println!("{path}");
            assert!(matches!(path.ground, Ground::Discipline { .. }));
        }
        assert_eq!(concurrent.certificates, checked.certificates);
        assert_eq!(concurrent.lowered, checked.lowered);
        assert_eq!(concurrent.recheck(), Ok(()));
        let c = selected.c_source.as_deref().expect("C is emitted");
        assert_eq!(
            c,
            emit_task_mutex_disciplined_c11(&program).unwrap().c_source
        );
        assert!(!c.contains("qcore_turn"));
        assert!(serial.c_source.unwrap().contains("qcore_turn"));

        // The coverage is evidence: an edited or a missing path is refused.
        let mut edited = concurrent.clone();
        edited.concurrent.as_mut().unwrap()[0].events += 1;
        assert_eq!(edited.recheck(), Err(TaskMutexModuleRecheckError::Coverage));
        edited = concurrent.clone();
        edited.concurrent.as_mut().unwrap().pop();
        assert_eq!(edited.recheck(), Err(TaskMutexModuleRecheckError::Coverage));
    }
}

/// The option refuses what it cannot admit, by name, and never answers with
/// the serial program.
#[test]
fn the_concurrent_option_refuses_what_the_discipline_does_not_admit() {
    // Modules of other routes: no task, owned tasks, a mutex.
    let sequential = "fn main() -> i32 { return 0; }\n";
    let owned = include_str!("fixtures/ct/CT01/case.qr");
    let mutex_only = include_str!("fixtures/ct/CT26/case.qr");
    let mut profiles = std::collections::BTreeSet::new();
    for source in [sequential, owned, mutex_only] {
        let module = compile(source).expect("admitted on its own route");
        assert!(module.checked.as_task_mutex_share().is_none());
        let profile = format!("{:?}", module.execution_profile);
        let refusal = module.with_concurrent_tasks().unwrap_err();
        assert_eq!(refusal.len(), 1);
        assert_eq!(refusal[0].code, "Q600");
        assert!(
            refusal[0].message.contains("only source.task-mutex.v1")
                && refusal[0].message.contains(&profile),
            "{}",
            refusal[0].message
        );
        profiles.insert(profile);
    }
    assert_eq!(profiles.len(), 3, "{profiles:?}");

    // The grammar has no nested sections, so the evidence is edited: the
    // mixer's two sections overlap, on every path that has them. The checkers
    // admit each path, and the serial program would be emitted.
    let mut module = compile(WIDE).expect("admitted");
    let CheckedSourceModule::TaskMutexShare(checked) = &mut module.checked else {
        panic!("this route");
    };
    let mut nested = 0;
    for (path, certificate) in checked
        .lowered
        .paths
        .iter_mut()
        .zip(&mut checked.certificates)
    {
        let own: Vec<usize> = (0..path.events.len())
            .filter(|at| path.events[*at].actor() == 3)
            .collect();
        let unlocks: Vec<usize> = own
            .iter()
            .copied()
            .filter(|at| matches!(path.events[*at], ComposedEvent::Unlock { .. }))
            .collect();
        if let [first, second] = unlocks[..] {
            let unlock = path.events.remove(first);
            path.events.insert(second, unlock);
            *certificate = check_task_mutex_share(&path.events).expect("an admitted order");
            nested += 1;
        }
    }
    assert!(nested > 0);
    assert!(emit_task_mutex_c11(&checked.program().unwrap()).is_ok());
    let refusal = module.with_concurrent_tasks().unwrap_err();
    assert_eq!(refusal[0].code, "Q600");
    for part in [
        "the normal path breaks the task-mutex discipline",
        "task 3, event",
        "NestedInSection",
    ] {
        assert!(refusal[0].message.contains(part), "{}", refusal[0].message);
    }
}

/// Card `TASK-MUTEX-CONCURRENT-EMISSION-REACH` (part 3): a source `write`
/// may spell an explicit `i32` literal (`write NAME with GUARD = INT;`),
/// carried to both the serial and concurrent C11 programs and to the reference
/// execution; omitted writes keep the positional fill.
#[test]
fn source_spelled_write_values_flow_through_serial_and_concurrent_routes() {
    let source = "#import std.concurrency;
concurrency checked;

fn writer(cell: shared<Buffer>) -> unit {
    with lock cell as g {
        open g;
        write cell with g = -2147483648;
        close g;
    }
    return;
}

fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let buffer = qcore_buffer_new(7)?;
    let m = mutex guards buffer;
    thread scope s {
        let h = spawn s writer(share buffer under m)?;
        with lock m as g {
            read buffer with g;
            open g;
            write buffer with g = 2147483647;
            close g;
        }
        join move h;
    }
    drop buffer;
    return 0;
}
";
    assert_eq!(selected_source_route(&files(source)), Some(ROUTE));
    // Serial route: every path matches the reference execution plainly and
    // under ASan/UBSan.
    assert_eq!(every_path_matches_its_reference(source), 3);

    let serial = compile(source).expect("admitted");
    let serial_c = serial.c_source.as_deref().expect("serial C");
    assert!(serial_c.contains("*b1 = INT32_MIN;"), "{serial_c}");
    assert!(
        serial_c.contains("*b1 = INT32_C(2147483647);"),
        "{serial_c}"
    );

    let checked = serial.checked.as_task_mutex_share().expect("this route");
    let program = checked.program().expect("a normal path");
    let reference = interpret_task_mutex(&program, TaskMutexOutcome::Normal).expect("reference");
    assert!(
        reference.contains(&"write 1 1 -2147483648".to_owned()),
        "{reference:?}"
    );
    assert!(
        reference.contains(&"read 0 1 -2147483648".to_owned()),
        "{reference:?}"
    );
    assert!(
        reference.contains(&"write 0 1 2147483647".to_owned()),
        "{reference:?}"
    );

    // Concurrent route: emits the exact same source-spelled write values
    // without the turn protocol and rechecks cleanly.
    let concurrent =
        compile_files_with_concurrent_tasks(&files(source), &CompileOptions::default())
            .expect("concurrent admitted");
    let concurrent_c = concurrent.c_source.as_deref().expect("concurrent C");
    assert!(!concurrent_c.contains("qcore_turn"));
    assert!(concurrent_c.contains("*b1 = INT32_MIN;"), "{concurrent_c}");
    assert!(
        concurrent_c.contains("*b1 = INT32_C(2147483647);"),
        "{concurrent_c}"
    );
    assert_eq!(
        concurrent.checked.as_task_mutex_share().unwrap().recheck(),
        Ok(())
    );

    // Recheck fails closed if a path's `writes` map is tampered to point to a
    // non-write event.
    let mut tampered = checked.clone();
    tampered.lowered.paths[0].writes.insert(0, 99);
    assert_eq!(
        tampered.recheck(),
        Err(TaskMutexModuleRecheckError::WriteValue { path: 0, event: 0 })
    );
}

/// Fail-closed negative controls for source-spelled write values: overflow,
/// non-literal RHS, `= INT` on `read`, unguarded writes, closed invariants,
/// `unchanged` after a valued write, and `source.mutex.guard.v1`.
#[test]
fn source_spelled_write_values_fail_closed_on_invalid_shapes_and_checker_rules() {
    let with_worker_body = |body: &str| {
        format!(
            "#import std.concurrency;
concurrency checked;

fn writer(cell: shared<Buffer>) -> unit {{
    {body}
    return;
}}

fn main() -> i32 effects {{ alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block }} {{
    let buffer = qcore_buffer_new(7)?;
    let m = mutex guards buffer;
    thread scope s {{
        let h = spawn s writer(share buffer under m)?;
        join move h;
    }}
    drop buffer;
    return 0;
}}
"
        )
    };

    // Out-of-range literals, non-literal RHS, and `= INT` on `read` stay
    // outside the task-mutex grammar and keep the mutex route's Q600 refusal.
    for bad in [
        "with lock cell as g { open g; write cell with g = 2147483648; close g; }",
        "with lock cell as g { open g; write cell with g = -2147483649; close g; }",
        "with lock cell as g { open g; write cell with g = cell; close g; }",
        "with lock cell as g { read cell with g = 1; }",
    ] {
        let source = with_worker_body(bad);
        assert_eq!(selected_source_route(&files(&source)), Some(MUTEX_ROUTE));
        let refusal = compile(&source).expect_err("must refuse");
        assert_eq!(refusal[0].0, "Q600", "{bad}: {:?}", refusal[0]);
    }

    // Unguarded write with value is still refused by the mutex checker (Q611).
    let unguarded = with_worker_body("write cell = 42;");
    assert_eq!(selected_source_route(&files(&unguarded)), Some(ROUTE));
    let refusal = compile(&unguarded).expect_err("unguarded write refused");
    assert_eq!(refusal[0].0, "Q611", "{:?}", refusal[0]);

    // Write with value under a closed invariant is still refused (Q613).
    let closed = with_worker_body("with lock cell as g { write cell with g = 42; }");
    assert_eq!(selected_source_route(&files(&closed)), Some(ROUTE));
    let refusal = compile(&closed).expect_err("closed invariant write refused");
    assert_eq!(refusal[0].0, "Q613", "{:?}", refusal[0]);

    // `close g unchanged;` after a valued write is still refused (`Q613`
    // InvalidInvariantWitness).
    let unchanged = with_worker_body(
        "with lock cell as g { open g; write cell with g = 42; close g unchanged; }",
    );
    assert_eq!(selected_source_route(&files(&unchanged)), Some(ROUTE));
    let refusal = compile(&unchanged).expect_err("unchanged after write refused");
    assert_eq!(refusal[0].0, "Q613", "{:?}", refusal[0]);

    // `source.mutex.guard.v1` (no spawn) refuses `write buf with g = 42;`.
    let mutex_only = "#import std.concurrency;
fn main() -> unit {
    let buf = protected 4;
    let m = mutex guards buf;
    with lock m as g {
        open g;
        write buf with g = 42;
        close g;
    }
}
";
    assert_eq!(selected_source_route(&files(mutex_only)), Some(MUTEX_ROUTE));
    let refusal = compile(mutex_only).expect_err("mutex route refuses valued write");
    assert_eq!(refusal[0].0, "Q600", "{:?}", refusal[0]);
}
