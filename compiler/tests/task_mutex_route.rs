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
//! The runs realise one order by construction and say nothing about
//! contention.
#[cfg(target_os = "windows")]
#[path = "../../tests/support/windows_c.rs"]
mod windows_c;

#[cfg(target_os = "linux")]
#[path = "../../tests/support/thread_sanitizer.rs"]
#[allow(dead_code)]
mod thread_sanitizer;

#[path = "../../tests/support/task_mutex_observation.rs"]
mod task_mutex_observation;

use qcore_compiler::{
    CompileOptions, CompiledModule, SourceExecutionProfile, SourceFile, compile_files,
};
use qcore_core::task_mutex_c_emit::{TaskMutexOutcome, interpret_task_mutex};
use qcore_frontend::source_task_mutex::TaskMutexModuleRecheckError;
use qcore_verification::driver::selected_source_route;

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

/// One native run. `failing` is the ordinal of the allocation or of the
/// creation that is made to fail.
#[derive(Clone, Copy, Debug)]
enum Failing {
    Nothing,
    Allocation(usize),
    Creation(usize),
}

/// The harness's hooks: counted allocation and creation, each refusing one
/// chosen attempt.
fn injected(c: &str, failing: Failing) -> String {
    let (allocation, creation) = match failing {
        Failing::Nothing => (0, 0),
        Failing::Allocation(n) => (n, 0),
        Failing::Creation(n) => (0, n),
    };
    // The hooks are macros the program's own defaults yield to. The creation
    // hook expands inside the program, where the thread API is declared.
    let hooks = format!(
        "#include <stdlib.h>\n\
         static int harness_allocations;\n\
         static int harness_creations;\n\
         static void *harness_malloc(size_t size) {{\n\
         return ++harness_allocations == {allocation} ? NULL : malloc(size);\n}}\n\
         #define QCORE_BUFFER_MALLOC harness_malloc\n\
         #define QCORE_TASK_CREATE(thread, worker, argument) \\\n\
         (++harness_creations == {creation} ? thrd_error : thrd_create((thread), (worker), (argument)))\n"
    );
    format!("{hooks}{}", task_mutex_observation::instrument(c))
}

#[cfg(not(target_os = "windows"))]
fn native(program: &str, sanitized: bool) -> Vec<String> {
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join(format!(
        "qcore-task-mutex-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).unwrap();
    let (source, binary) = (directory.join("program.c"), directory.join("program"));
    std::fs::write(&source, program).unwrap();
    let mut compiler =
        Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "cc".to_owned()));
    compiler.args([
        "-std=c11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-pedantic",
        "-pthread",
    ]);
    if sanitized {
        compiler.args([
            "-g",
            "-O0",
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
        ]);
    } else {
        compiler.arg("-O2");
    }
    let compiled = compiler
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&binary)
        .env(
            "ASAN_OPTIONS",
            if cfg!(target_os = "linux") {
                "detect_leaks=1:halt_on_error=1"
            } else {
                "detect_leaks=0:halt_on_error=1"
            },
        )
        .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
        .output()
        .unwrap();
    std::fs::remove_dir_all(&directory).unwrap();
    assert!(
        run.status.success() && run.stderr.is_empty(),
        "{:?}\n{}",
        run.status,
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(target_os = "windows")]
fn native(program: &str, sanitized: bool) -> Vec<String> {
    if sanitized {
        eprintln!("no sanitizer run on this host; the plain run stands alone");
    }
    let output = windows_c::run(program, None, &[]);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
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
        let instrumented = injected(c, *failing);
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

/// ThreadSanitizer's runtime intercepts `pthread_mutex_lock` and has no
/// `mtx_lock` interceptor, as `tests/support/thread_sanitizer.rs` records for
/// `thrd_create`. Unbound, it sees no C11 lock and reports every locked access
/// of this program, so the row binds the C11 mutex to the pthread one. The
/// emitted text is unchanged below the binding.
#[cfg(target_os = "linux")]
const MUTEX_BINDING: &str = r#"
#include <pthread.h>
#include <threads.h>
_Static_assert(sizeof(mtx_t) >= sizeof(pthread_mutex_t), "mtx_t holds a pthread mutex");
_Static_assert(_Alignof(mtx_t) >= _Alignof(pthread_mutex_t), "mtx_t aligns a pthread mutex");
#define mtx_init(m, kind) \
    ((void)(kind), pthread_mutex_init((pthread_mutex_t *)(void *)(m), NULL) ? thrd_error : thrd_success)
#define mtx_lock(m) (pthread_mutex_lock((pthread_mutex_t *)(void *)(m)) ? thrd_error : thrd_success)
#define mtx_unlock(m) (pthread_mutex_unlock((pthread_mutex_t *)(void *)(m)) ? thrd_error : thrd_success)
#define mtx_destroy(m) ((void)pthread_mutex_destroy((pthread_mutex_t *)(void *)(m)))
"#;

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
