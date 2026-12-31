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

//! Card `MUTEX-SHARE-CROSS-EMISSION-CHILD-ERROR-EXIT`:
//! Giving a child segment's typed-error exit (`MutexInvariantEvent::ErrorExit`)
//! a well-defined meaning at the fork/join boundary:
//! - releasing held mutex guards cleanly before exit,
//! - propagating/recording the child's error exit status at the join point in
//!   both the reference checker/interpreter and C11 emission,
//! - compiling and running cleanly under Clang ASan/UBSan/LSan (and TSan on
//!   Linux), and
//! - refusing invalid lock-held-on-error-exit, open-invariant-on-error-exit,
//!   double-unlock, and nested fork/join traces fail-closed.

#[cfg(target_os = "windows")]
#[path = "../../tests/support/windows_c.rs"]
mod windows_c;

#[cfg(not(target_os = "windows"))]
use std::fs;
#[cfg(not(target_os = "windows"))]
use std::process::Command;
#[cfg(not(target_os = "windows"))]
use std::sync::atomic::{AtomicU64, Ordering};

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::mutex_c_emit::{
    ChildSegment, MutexEmissionRefusal, TraceShape, classify_trace, emit_mutex_c11,
    interpret_mutex_program,
};
use qcore_core::mutex_invariant::{
    AccessFootprint, AccessKind, AdmittedChildErrorExit, FULL_ACCESS, InvariantWitness,
    MutexInvariantDiagnostic, MutexInvariantEvent, MutexInvariantProgram, ShareGrant,
    check_mutex_invariant_program, recheck_mutex_invariant_certificate,
};

#[cfg(not(target_os = "windows"))]
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn grant(resource: u32, end: u32) -> ShareGrant {
    ShareGrant {
        task: 0,
        footprint: AccessFootprint::new(resource, 0, end),
        share: FULL_ACCESS,
    }
}

/// Child segment performing lock -> open -> write -> close -> ErrorExit(exit),
/// followed by parent Join, parent lock -> read -> unlock, DestroyMutex, Destroy.
fn child_error_exit_trace(exit_code: u32) -> MutexInvariantProgram {
    let footprint = AccessFootprint::new(1, 0, 4);
    MutexInvariantProgram {
        initial_shares: vec![grant(1, 4)],
        initial_custody: [(1, 0)].into_iter().collect(),
        events: vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![footprint],
                invariant: 1,
            },
            MutexInvariantEvent::Spawn {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Lock {
                task: 1,
                mutex: 1,
                guard: 1,
            },
            MutexInvariantEvent::OpenInvariant { task: 1, guard: 1 },
            MutexInvariantEvent::Access {
                task: 1,
                footprint,
                kind: AccessKind::Write,
                guard: Some(1),
            },
            MutexInvariantEvent::CloseInvariant {
                task: 1,
                guard: 1,
                witness: InvariantWitness::Declared { invariant: 1 },
            },
            MutexInvariantEvent::ErrorExit {
                task: 1,
                guard: 1,
                exit: exit_code,
            },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Lock {
                task: 0,
                mutex: 1,
                guard: 2,
            },
            MutexInvariantEvent::Access {
                task: 0,
                footprint,
                kind: AccessKind::Read,
                guard: Some(2),
            },
            MutexInvariantEvent::Unlock { task: 0, guard: 2 },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
        ..Default::default()
    }
}

/// The Windows runner supplies the thread library and the runtime's DLL path.
#[cfg(target_os = "windows")]
fn compile_and_run_expect_exit(source: &str, expected_exit: i32) {
    let output = windows_c::run(source, None, &[]);
    assert_eq!(output.status.code(), Some(expected_exit), "{output:?}");
    assert!(
        output.stdout.is_empty() && output.stderr.is_empty(),
        "{output:?}"
    );
}

/// Compile `source` under Clang/cc with ASan+UBSan(+LSan on Linux) and run it,
/// asserting that it exits cleanly with `expected_exit` and zero sanitizer
/// errors or leaks.
#[cfg(not(target_os = "windows"))]
fn compile_and_run_expect_exit(source: &str, expected_exit: i32) {
    let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "qcore-child-error-exit-{}-{timestamp}-{sequence}",
        std::process::id()
    ));
    fs::create_dir(&directory).unwrap();
    let source_path = directory.join("generated.c");
    let binary_path = directory.join("generated");
    fs::write(&source_path, source).unwrap();

    let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".to_owned());
    let compile = Command::new(&compiler)
        .current_dir(&directory)
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic",
            "-g",
            "-O0",
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
            "-pthread",
        ])
        .arg(&source_path)
        .arg("-o")
        .arg(&binary_path)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "C compiler ({compiler}) rejected emitted child-error-exit program:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let run = Command::new(&binary_path)
        .env(
            "ASAN_OPTIONS",
            if cfg!(target_os = "macos") {
                "detect_leaks=0:halt_on_error=1"
            } else {
                "detect_leaks=1:halt_on_error=1"
            },
        )
        .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&run.stderr);
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert_eq!(
        run.status.code(),
        Some(expected_exit),
        "expected exit code {expected_exit}, got {:?}\nstderr:\n{stderr}",
        run.status
    );
    assert!(stdout.is_empty(), "quiet emission wrote stdout: {stdout}");
    assert!(stderr.is_empty(), "sanitizer or runtime stderr: {stderr}");
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn child_error_exit_is_admitted_recorded_at_join_and_runs_clean_under_sanitizers() {
    let program = child_error_exit_trace(3);
    assert_eq!(
        classify_trace(&program),
        TraceShape::ForkJoin {
            children: vec![ChildSegment {
                parent: 0,
                child: 1,
                spawn: 1,
                join: 7,
            }]
        }
    );

    let certificate = check_mutex_invariant_program(&program)
        .expect("child error exit with closed invariant must check");
    assert_eq!(
        certificate.child_error_exits,
        vec![AdmittedChildErrorExit {
            event: 7,
            parent: 0,
            child: 1,
            exit: 3,
        }]
    );
    recheck_mutex_invariant_certificate(&program, &certificate)
        .expect("independent recheck must agree");

    // Mutating `child_error_exits` on the certificate must fail recheck.
    let mut forged = certificate.clone();
    forged.child_error_exits[0].exit = 9;
    assert!(recheck_mutex_invariant_certificate(&program, &forged).is_err());

    let reference = interpret_mutex_program(&program, &certificate)
        .expect("reference execution must admit checked child error exit");
    assert!(reference.contains(&"error-exit 1 3".to_owned()));
    assert!(reference.contains(&"join 0 1 exit 3".to_owned()));
    let err_pos = reference
        .iter()
        .position(|line| line == "error-exit 1 3")
        .unwrap();
    let join_pos = reference
        .iter()
        .position(|line| line == "join 0 1 exit 3")
        .unwrap();
    assert!(err_pos < join_pos);

    let emission = emit_mutex_c11(&program, &certificate).expect("C11 emission must succeed");
    assert!(emission.source.contains("int qcore_exit = 0;"));
    assert!(emission.source.contains("qcore_exit = 3;"));
    assert!(emission.source.contains("return qcore_exit;"));
    assert!(
        emission
            .source
            .contains("if (qcore_task_result_1 != 0) qcore_exit = qcore_task_result_1;")
    );
    assert!(
        emission
            .source
            .contains("(int64_t)qcore_task_result_1, (const char *)0);")
    );

    compile_and_run_expect_exit(&emission.source, 3);
}

#[test]
fn child_error_exit_from_source_crossing_emits_and_runs_clean() {
    let source = "\
#import std.concurrency;
error Fault { Broken; }
fn main() -> unit {
    thread scope s {
        let buf = protected 4;
        let m = mutex guards buf;
        thread scope c share buf under m {
            with lock m as gc {
                open gc;
                write buf with gc;
                close gc;
                raise Fault::Broken;
            }
        }
        with lock m as g {
            read buf with g;
        }
    }
}
";
    let compiled = compile_files(
        &[SourceFile::new("child_error_exit.qr", source)],
        &CompileOptions::default(),
    )
    .expect("source crossing with child error exit must compile");
    let c_source = compiled
        .c_source
        .as_deref()
        .expect("child error exit in fork/join crossing must now emit C11");
    compile_and_run_expect_exit(c_source, 1);
}

#[test]
fn child_error_exit_while_holding_another_lock_is_refused_fail_closed() {
    let fp1 = AccessFootprint::new(1, 0, 4);
    let fp2 = AccessFootprint::new(2, 0, 4);
    let program = MutexInvariantProgram {
        initial_shares: vec![grant(1, 4), grant(2, 4)],
        initial_custody: [(1, 0), (2, 0)].into_iter().collect(),
        events: vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![fp1],
                invariant: 1,
            },
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 2,
                protects: vec![fp2],
                invariant: 2,
            },
            MutexInvariantEvent::Spawn {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Lock {
                task: 1,
                mutex: 1,
                guard: 1,
            },
            MutexInvariantEvent::Lock {
                task: 1,
                mutex: 2,
                guard: 2,
            },
            // Releases guard 2 on error exit, but guard 1 is STILL held!
            MutexInvariantEvent::ErrorExit {
                task: 1,
                guard: 2,
                exit: 3,
            },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 2 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 2,
            },
        ],
        ..Default::default()
    };
    let diagnostics =
        check_mutex_invariant_program(&program).expect_err("held lock at join must be refused");
    assert!(
        diagnostics.contains(&MutexInvariantDiagnostic::NonquiescentJoin { event: 6, child: 1 }),
        "expected NonquiescentJoin, got {diagnostics:?}"
    );
    assert!(
        diagnostics.contains(&MutexInvariantDiagnostic::OutstandingGuard { guard: 1 }),
        "expected OutstandingGuard(1), got {diagnostics:?}"
    );
}

#[test]
fn child_error_exit_with_open_invariant_is_refused_fail_closed() {
    let mut program = child_error_exit_trace(3);
    // Remove CloseInvariant so the child hits ErrorExit with an open invariant.
    program.events.remove(5);
    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("error exit with open invariant must be refused");
    assert!(
        diagnostics
            .contains(&MutexInvariantDiagnostic::InvariantOpenAtErrorExit { event: 5, guard: 1 }),
        "expected InvariantOpenAtErrorExit, got {diagnostics:?}"
    );
    assert!(
        diagnostics.contains(&MutexInvariantDiagnostic::NonquiescentJoin { event: 6, child: 1 }),
        "expected NonquiescentJoin, got {diagnostics:?}"
    );
}

#[test]
fn child_error_exit_after_double_unlock_is_refused_fail_closed() {
    let footprint = AccessFootprint::new(1, 0, 4);
    let program = MutexInvariantProgram {
        initial_shares: vec![grant(1, 4)],
        initial_custody: [(1, 0)].into_iter().collect(),
        events: vec![
            MutexInvariantEvent::CreateMutex {
                task: 0,
                mutex: 1,
                protects: vec![footprint],
                invariant: 1,
            },
            MutexInvariantEvent::Spawn {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::Lock {
                task: 1,
                mutex: 1,
                guard: 1,
            },
            MutexInvariantEvent::Access {
                task: 1,
                footprint,
                kind: AccessKind::Read,
                guard: Some(1),
            },
            MutexInvariantEvent::Unlock { task: 1, guard: 1 },
            MutexInvariantEvent::Unlock { task: 1, guard: 1 },
            MutexInvariantEvent::ErrorExit {
                task: 1,
                guard: 1,
                exit: 3,
            },
            MutexInvariantEvent::Join {
                parent: 0,
                child: 1,
            },
            MutexInvariantEvent::DestroyMutex { task: 0, mutex: 1 },
            MutexInvariantEvent::Destroy {
                task: 0,
                resource: 1,
            },
        ],
        ..Default::default()
    };
    let diagnostics = check_mutex_invariant_program(&program)
        .expect_err("error exit after double unlock must be refused");
    assert!(
        diagnostics.contains(&MutexInvariantDiagnostic::DeadGuard { event: 5, guard: 1 }),
        "expected DeadGuard on second unlock, got {diagnostics:?}"
    );
    assert!(
        diagnostics.contains(&MutexInvariantDiagnostic::DeadGuard { event: 6, guard: 1 }),
        "expected DeadGuard on error exit, got {diagnostics:?}"
    );
}

#[test]
fn nested_fork_join_with_child_error_exit_is_still_refused_fail_closed() {
    let mut program = child_error_exit_trace(3);
    program.events.insert(
        2,
        MutexInvariantEvent::Spawn {
            parent: 1,
            child: 2,
        },
    );
    assert_eq!(
        classify_trace(&program),
        TraceShape::Outside { event: 1 },
        "nested spawn inside child must remain Outside"
    );
    let cert = check_mutex_invariant_program(&child_error_exit_trace(3)).unwrap();
    assert_eq!(
        emit_mutex_c11(&program, &cert),
        Err(MutexEmissionRefusal::UnsupportedEvent { event: 1 })
    );
}

#[cfg(target_os = "linux")]
#[path = "../../tests/support/thread_sanitizer.rs"]
mod thread_sanitizer;

#[cfg(target_os = "linux")]
#[test]
fn child_error_exit_runs_clean_under_thread_sanitizer() {
    let program = child_error_exit_trace(0);
    let certificate = check_mutex_invariant_program(&program).unwrap();
    let emission = emit_mutex_c11(&program, &certificate).unwrap();
    let bound = thread_sanitizer::run("child-error-exit-tsan", &emission.source, true).unwrap();
    assert_eq!(
        bound.races, 0,
        "ThreadSanitizer reported a race in child error exit:\n{}",
        bound.stderr
    );
    assert!(
        bound.clean,
        "child error exit did not run clean under TSan (signal {:?}):\n{}",
        bound.signal, bound.stderr
    );
}
