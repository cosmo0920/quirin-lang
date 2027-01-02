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

//! Card `W48-QR-CLOSURE-MUTEX`: fail-closed boundary for closures on the mutex
//! routes (`source.mutex.guard.v1` and `source.task-mutex.v1`) and
//! `share PLACE under MUTEX` captures.
//!
//! Negative controls verify that:
//! 1. Spawning a closure capturing `share PLACE under MUTEX` on a
//!    mutex-declaring module is refused fail-closed (`Q600`) by both
//!    `source_task_mutex` and `source_mutex`, and is never selected for
//!    `source.task-mutex.v1`.
//! 2. Spawning even a zero-capture closure (`||`) on a mutex-declaring module
//!    is refused fail-closed (`Q600`) by `source_task_mutex` (`plain_function`
//!    rejects every parser-lifted closure).
//! 3. Spawning a closure with a scalar capture on `source.mutex.guard.v1` is
//!    refused fail-closed (`Q600`).
//! 4. Spawning a closure capturing `share PLACE under MUTEX` without a
//!    `mutex guards` declaration is refused fail-closed (`Q600`) by
//!    `source_tasks`.
//! 5. At the transferability judgment, identity parameter discovery
//!    (`closureKind k .shareUnderMutex = k`) never admits
//!    `TransferMode::ShareUnderMutex` for any `TransferKind`.
//!
//! Positive controls verify that:
//! 1. A named worker function (`fn painter(cell: shared<Buffer>) -> unit`)
//!    spawned with `share buffer under m` succeeds on `source.task-mutex.v1`
//!    and rechecks cleanly.
//! 2. A lexical `thread scope child share buf under m { ... }` succeeds on
//!    `source.mutex.guard.v1` and rechecks cleanly.

use qcore_core::mutex_invariant::{
    check_mutex_invariant_program, recheck_mutex_invariant_certificate,
};
use qcore_core::transfer::{
    AdmittedTransfer, ShareProtocol, TransferKind, TransferMode, admits_capture,
};
use qcore_frontend::frontend::{SourceCaptureMode, elaborate_source, parse_source_program};
use qcore_frontend::source_mutex::{has_source_mutex, lower_source_mutex};
use qcore_frontend::source_task_mutex::{
    check_source_task_mutex, has_source_task_mutex, lower_source_task_mutex,
    selects_task_mutex_route,
};
use qcore_frontend::source_tasks::{has_source_tasks, lower_source_tasks};

const TASK_MUTEX_EFFECTS: &str =
    "effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block }";

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn closure_capturing_share_under_mutex_refused_on_mutex_routes() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn main() -> i32 {TASK_MUTEX_EFFECTS} {{\n\
             let buffer = qcore_buffer_new(7)?;\n\
             let m = mutex guards buffer;\n\
             thread scope s {{\n\
                 let h = spawn s |share buffer under m| -> unit {{\n\
                     return;\n\
                 }}?;\n\
                 with lock m as g {{\n\
                     read buffer with g;\n\
                 }}\n\
                 join move h;\n\
             }}\n\
             drop buffer;\n\
             return 0;\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert_eq!(parsed.closures().len(), 1, "one lifted closure");
    assert!(
        matches!(
            parsed.closures()[0].captures.first().map(|c| &c.value.mode),
            Some(SourceCaptureMode::ShareUnderMutex { .. })
        ),
        "closure capture is `share ... under ...`"
    );
    assert!(has_source_task_mutex(&parsed));
    assert!(has_source_mutex(&parsed));
    assert!(
        !selects_task_mutex_route(&parsed),
        "a module with a closure must never select `source.task-mutex.v1`"
    );

    let task_mutex_err = lower_source_task_mutex(&parsed, "main")
        .expect_err("closure must be refused by task-mutex lowering");
    assert_eq!(task_mutex_err[0].code, "Q600");

    let check_err = check_source_task_mutex(&parsed, "main")
        .expect_err("closure must be refused by task-mutex check");
    assert_eq!(check_err[0].code, "Q600");

    let typed = elaborate_source(&parsed).expect("elaborates");
    let mutex_err = lower_source_mutex(&parsed, &typed, "main")
        .expect_err("closure spawn must be refused by `source.mutex.guard.v1`");
    assert_eq!(mutex_err[0].code, "Q600");
}

#[test]
fn zero_capture_closure_refused_on_task_mutex_route() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn main() -> i32 {TASK_MUTEX_EFFECTS} {{\n\
             let buffer = qcore_buffer_new(7)?;\n\
             let m = mutex guards buffer;\n\
             thread scope s {{\n\
                 let h = spawn s || -> unit {{\n\
                     return;\n\
                 }}?;\n\
                 with lock m as g {{\n\
                     read buffer with g;\n\
                 }}\n\
                 join move h;\n\
             }}\n\
             drop buffer;\n\
             return 0;\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert_eq!(parsed.closures().len(), 1);
    assert!(parsed.closures()[0].captures.is_empty());
    assert!(has_source_task_mutex(&parsed));
    assert!(
        !selects_task_mutex_route(&parsed),
        "even a zero-capture closure must be refused by `selects_task_mutex_route`"
    );

    let err = check_source_task_mutex(&parsed, "main")
        .expect_err("zero-capture closure must be refused fail-closed");
    assert_eq!(err[0].code, "Q600");
}

#[test]
fn closure_with_copy_capture_refused_on_mutex_guard_route() {
    let source = "#import std.concurrency;\n\
                  concurrency checked;\n\
                  fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {\n\
                      let x = 42;\n\
                      thread scope s {\n\
                          let buf = protected 4;\n\
                          let m = mutex guards buf;\n\
                          let h = spawn s |copy x| -> i32 { return x; }?;\n\
                          let r = join move h?;\n\
                          with lock m as g { read buf with g; }\n\
                          return r;\n\
                      }\n\
                  }\n";

    let parsed = parse_source_program(source).expect("parses");
    assert_eq!(parsed.closures().len(), 1);
    assert!(has_source_mutex(&parsed));
    assert!(!selects_task_mutex_route(&parsed));

    let typed = elaborate_source(&parsed).expect("elaborates");
    let err = lower_source_mutex(&parsed, &typed, "main")
        .expect_err("closure spawn must be refused by `source.mutex.guard.v1`");
    assert_eq!(err[0].code, "Q600");
    assert!(
        err[0].message.contains("source.mutex.guard.v1"),
        "expected mutex guard profile refusal, got: {}",
        err[0].message
    );
}

#[test]
fn closure_capturing_share_under_mutex_refused_on_scoped_task_route() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn main() -> i32 {TASK_MUTEX_EFFECTS} {{\n\
             let buffer = qcore_buffer_new(4)?;\n\
             let m = 1;\n\
             thread scope s {{\n\
                 let h = spawn s |share buffer under m| -> i32 {{\n\
                     return 0;\n\
                 }}?;\n\
                 let r = join move h?;\n\
                 drop buffer;\n\
                 return r;\n\
             }}\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert_eq!(parsed.closures().len(), 1);
    assert!(has_source_tasks(&parsed));
    assert!(!has_source_mutex(&parsed));

    let typed = elaborate_source(&parsed).expect("elaborates");
    let err = lower_source_tasks(&parsed, &typed, "main")
        .expect_err("`share ... under ...` closure capture must be refused on scoped-task route");
    assert_eq!(err[0].code, "Q600");
    assert!(
        err[0].message.contains("share PLACE under MUTEX"),
        "expected `share PLACE under MUTEX` refusal, got: {}",
        err[0].message
    );
}

#[test]
fn identity_closure_parameter_never_admits_share_under_mutex() {
    for kind in TransferKind::ALL {
        let outcome = admits_capture(kind, TransferMode::ShareUnderMutex, kind);
        assert!(
            outcome.is_err(),
            "identity closure parameter ({kind:?}) must never admit ShareUnderMutex, got {outcome:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn named_worker_with_share_under_mutex_admitted_on_task_mutex_route() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn painter(cell: shared<Buffer>) -> unit {{\n\
             with lock cell as g {{\n\
                 open g;\n\
                 write cell with g;\n\
                 close g;\n\
             }}\n\
             return;\n\
         }}\n\
         fn main() -> i32 {TASK_MUTEX_EFFECTS} {{\n\
             let buffer = qcore_buffer_new(7)?;\n\
             let m = mutex guards buffer;\n\
             thread scope s {{\n\
                 let h = spawn s painter(share buffer under m)?;\n\
                 with lock m as g {{\n\
                     read buffer with g;\n\
                 }}\n\
                 join move h;\n\
             }}\n\
             drop buffer;\n\
             return 0;\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert!(parsed.closures().is_empty(), "named worker, no closure");
    assert!(has_source_task_mutex(&parsed));
    assert!(
        selects_task_mutex_route(&parsed),
        "named worker with `share ... under ...` selects `source.task-mutex.v1`"
    );

    elaborate_source(&parsed).expect("elaborates");
    let checked = check_source_task_mutex(&parsed, "main")
        .expect("named worker on `source.task-mutex.v1` must succeed");
    assert_eq!(checked.lowered.paths.len(), 6);
    assert_eq!(checked.certificates.len(), 6);
    checked
        .recheck()
        .expect("checked task-mutex module must recheck");

    assert_eq!(
        admits_capture(
            TransferKind::OwnedBuffer,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare,
        ),
        Ok(AdmittedTransfer::ShareUnderMutex(
            ShareProtocol::CheckedMutex
        ))
    );
}

#[test]
fn lexical_thread_scope_with_share_under_mutex_admitted_on_mutex_guard_route() {
    let source = "#import std.concurrency;\n\
                  fn main() -> unit {\n\
                      thread scope s {\n\
                          let buf = protected 4;\n\
                          let m = mutex guards buf;\n\
                          thread scope child share buf under m {\n\
                              with lock m as g {\n\
                                  read buf with g;\n\
                              }\n\
                          }\n\
                      }\n\
                  }\n";

    let parsed = parse_source_program(source).expect("parses");
    assert!(parsed.closures().is_empty(), "lexical scope, no closure");
    assert!(has_source_mutex(&parsed));

    let typed = elaborate_source(&parsed).expect("elaborates");
    let lowered = lower_source_mutex(&parsed, &typed, "main")
        .expect("lexical `thread scope ... share ... under ...` must lower");
    let cert = check_mutex_invariant_program(&lowered.program)
        .expect("lexical mutex share crossing must check");
    recheck_mutex_invariant_certificate(&lowered.program, &cert)
        .expect("lexical mutex share certificate must recheck");
}
