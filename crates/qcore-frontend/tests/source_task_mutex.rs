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

//! Card CONF-12: the task route's `own<Buffer>` shared under a checked mutex,
//! from source. The flagship is admitted on every CFG path under both
//! schedules; every control differs from it by one statement or one token and
//! is refused by the party that decides it — the lowering's grammar, the
//! transferability judgment, the scoped-task ledger, a composition rule, or
//! the checked mutex model — each asserted by its code and a distinguishing
//! fragment.

use qcore_core::task_mutex_share::{BufferAccess, ComposedEvent};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_task_mutex::{
    CheckedTaskMutexModule, ChildSchedule, PathExit, check_source_task_mutex, has_source_task_mutex,
};

const WORKER: &str = "fn painter(cell: shared<Buffer>) -> unit {
    with lock cell as g {
        open g;
        write cell with g;
        close g;
    }
    return;
}
";

const EFFECTS: &str =
    "effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block }";

fn module(worker: &str, body: &str) -> String {
    format!(
        "#import std.concurrency;\nconcurrency checked;\n\n{worker}\nfn main() -> i32 {EFFECTS} {{\n{body}\n    return 0;\n}}\n"
    )
}

const FLAGSHIP_BODY: &str = "    let buffer = qcore_buffer_new(7)?;
    let m = mutex guards buffer;
    thread scope s {
        let h = spawn s painter(share buffer under m)?;
        with lock m as g {
            read buffer with g;
        }
        join move h;
    }
    drop buffer;";

fn flagship() -> String {
    module(WORKER, FLAGSHIP_BODY)
}

fn check(source: &str) -> Result<CheckedTaskMutexModule, Vec<(String, String)>> {
    let parsed = parse_source_program(source).expect("parses");
    assert!(
        has_source_task_mutex(&parsed),
        "a mutex generation beside a spawn selects the task-mutex lowering"
    );
    elaborate_source(&parsed).map_err(|d| {
        d.into_iter()
            .map(|d| (d.code.to_owned(), d.message))
            .collect::<Vec<_>>()
    })?;
    check_source_task_mutex(&parsed, "main").map_err(|d| {
        d.into_iter()
            .map(|d| (d.code.to_owned(), d.message))
            .collect()
    })
}

#[track_caller]
fn refused(source: &str, code: &str, fragment: &str) {
    let diagnostics = check(source).expect_err("this program must be refused");
    let (got, message) = &diagnostics[0];
    assert_eq!(got, code, "{message}");
    assert!(
        message.contains(fragment),
        "expected `{fragment}` in: {message}"
    );
}

/// The flagship: allocate, protect, share with a child that writes under its
/// own section while the creator reads under its own, join, release.
#[test]
fn the_flagship_is_admitted_on_every_path_under_both_schedules() {
    let checked = check(&flagship()).expect("admitted");
    let lowered = &checked.lowered;
    // One allocation and one spawn: three CFG paths, two schedules each.
    assert_eq!(lowered.fallible_sites.len(), 2);
    assert!(matches!(
        lowered.fallible_sites[0],
        PathExit::AllocationFailed(_)
    ));
    assert!(matches!(
        lowered.fallible_sites[1],
        PathExit::SpawnFailed(_)
    ));
    assert_eq!(lowered.paths.len(), 6);
    assert_eq!(checked.certificates.len(), 6);

    for (path, certificate) in lowered.paths.iter().zip(&checked.certificates) {
        assert_eq!(path.events.len(), path.spans.len());
        match path.exit {
            PathExit::Normal => {
                // The share is admitted and the child's reach is mediated: the
                // ledger never saw it, and the mutex certificate says it was
                // guarded.
                assert_eq!(certificate.shares.len(), 1, "{path:?}");
                assert_eq!(certificate.mediated_reaches.len(), 1);
                let reach = certificate.mediated_reaches[0];
                assert_eq!(reach.task, 1);
                assert_eq!(reach.access, BufferAccess::Write);
                assert!(reach.guard.is_some());
            }
            PathExit::AllocationFailed(_) => {
                // No Buffer was minted, so nothing was acquired, shared or
                // released.
                assert!(path.events.is_empty(), "{path:?}");
            }
            PathExit::SpawnFailed(_) => {
                // No child: no Spawn event, and the failure edge releases the
                // generation and the Buffer and exits the scope.
                assert!(
                    !path
                        .events
                        .iter()
                        .any(|e| matches!(e, ComposedEvent::Spawn { .. })),
                    "{path:?}"
                );
                assert!(certificate.shares.is_empty());
                let tail: Vec<_> = path.events.iter().rev().take(3).collect();
                assert!(matches!(tail[0], ComposedEvent::ExitScope { .. }));
                assert!(matches!(tail[1], ComposedEvent::Drop { .. }));
                assert!(matches!(tail[2], ComposedEvent::Unprotect { .. }));
            }
        }
    }
    // The two schedules really differ: after the spawn, or before the join.
    let normal: Vec<_> = lowered
        .paths
        .iter()
        .filter(|path| path.exit == PathExit::Normal)
        .collect();
    assert_eq!(normal.len(), 2);
    let child_lock = |events: &[ComposedEvent]| {
        events
            .iter()
            .position(|e| matches!(e, ComposedEvent::Lock { task: 1, .. }))
            .expect("the child locks")
    };
    let spawn = |events: &[ComposedEvent]| {
        events
            .iter()
            .position(|e| matches!(e, ComposedEvent::Spawn { .. }))
            .expect("spawned")
    };
    let early = normal
        .iter()
        .find(|p| p.schedule == ChildSchedule::AfterSpawn)
        .unwrap();
    let late = normal
        .iter()
        .find(|p| p.schedule == ChildSchedule::BeforeJoin)
        .unwrap();
    assert_eq!(child_lock(&early.events), spawn(&early.events) + 1);
    assert!(child_lock(&late.events) > spawn(&late.events) + 3);
}

/// A second child outstanding when a later spawn fails: the failure edge
/// joins it before it releases anything, and the release gate admits.
#[test]
fn a_failure_edge_joins_every_outstanding_child_before_it_releases() {
    let source = module(
        WORKER,
        "    let buffer = qcore_buffer_new(7)?;
    let m = mutex guards buffer;
    thread scope s {
        let h1 = spawn s painter(share buffer under m)?;
        let h2 = spawn s painter(share buffer under m)?;
        join move h1;
        join move h2;
    }
    drop buffer;",
    );
    let checked = check(&source).expect("admitted");
    let second = checked.lowered.fallible_sites[2];
    assert!(matches!(second, PathExit::SpawnFailed(_)));
    for path in checked
        .lowered
        .paths
        .iter()
        .filter(|path| path.exit == second)
    {
        let join = path
            .events
            .iter()
            .position(|e| matches!(e, ComposedEvent::Join { child: 1, .. }))
            .expect("the outstanding child is joined on the failure edge");
        let release = path
            .events
            .iter()
            .position(|e| matches!(e, ComposedEvent::Unprotect { .. }))
            .expect("the generation is destroyed on the failure edge");
        assert!(join < release, "{path:?}");
    }
}

// ---------------------------------------------------------------------------
// The mutex model's refusals.
// ---------------------------------------------------------------------------

#[test]
fn the_childs_unguarded_write_is_refused_by_the_mutex_model() {
    let worker = WORKER.replace(
        "    with lock cell as g {\n        open g;\n        write cell with g;\n        close g;\n    }\n",
        "    write cell;\n",
    );
    refused(
        &module(&worker, FLAGSHIP_BODY),
        "Q611",
        "UnguardedProtectedAccess",
    );
}

#[test]
fn the_creators_unguarded_read_is_refused_by_the_mutex_model() {
    let body = FLAGSHIP_BODY.replace(
        "        with lock m as g {\n            read buffer with g;\n        }\n",
        "        read buffer;\n",
    );
    refused(&module(WORKER, &body), "Q611", "UnguardedProtectedAccess");
}

#[test]
fn the_childs_write_without_opening_the_invariant_is_refused() {
    let worker = WORKER
        .replace("        open g;\n", "")
        .replace("        close g;\n", "");
    refused(
        &module(&worker, FLAGSHIP_BODY),
        "Q613",
        "WriteWithClosedInvariant",
    );
}

// ---------------------------------------------------------------------------
// The composition's refusals: what neither checker sees.
// ---------------------------------------------------------------------------

/// Rule 3: the creator releases the Buffer while the child may still reach it.
#[test]
fn a_drop_before_the_join_is_refused_by_the_release_gate() {
    let body = "    let buffer = qcore_buffer_new(7)?;
    let m = mutex guards buffer;
    thread scope s {
        let h = spawn s painter(share buffer under m)?;
        drop buffer;
        join move h;
    }";
    refused(&module(WORKER, body), "Q600", "UnprotectWhileShared");
}

/// Rule 1, mismatched: the generation named protects another Buffer.
#[test]
fn a_share_under_another_buffers_generation_is_refused() {
    let body = "    let buffer = qcore_buffer_new(7)?;
    let other = qcore_buffer_new(8)?;
    let m = mutex guards buffer;
    let n = mutex guards other;
    thread scope s {
        let h = spawn s painter(share buffer under n)?;
        join move h;
    }
    drop other;
    drop buffer;";
    refused(&module(WORKER, body), "Q600", "ShareProtocolMismatched");
}

/// Rule 1, absent: the generation named was destroyed with its Buffer.
#[test]
fn a_share_under_a_destroyed_generation_is_refused() {
    let body = "    let first = qcore_buffer_new(7)?;
    let m = mutex guards first;
    drop first;
    let buffer = qcore_buffer_new(8)?;
    let n = mutex guards buffer;
    thread scope s {
        let h = spawn s painter(share buffer under m)?;
        join move h;
    }
    drop buffer;";
    refused(&module(WORKER, body), "Q600", "ShareProtocolAbsent");
}

/// Rule 4: a normal exit with the child never joined.
#[test]
fn an_unjoined_child_is_refused() {
    let body = FLAGSHIP_BODY.replace("        join move h;\n", "");
    refused(&module(WORKER, &body), "Q600", "ScopeBusy");
}

/// Rule 4: a normal exit with the Buffer and its generation never released.
#[test]
fn an_unreleased_buffer_is_refused_at_the_normal_exit() {
    let body = FLAGSHIP_BODY.replace("    drop buffer;", "");
    refused(&module(WORKER, &body), "Q600", "Unfinished");
}

// ---------------------------------------------------------------------------
// The judgment's and the lowering's refusals.
// ---------------------------------------------------------------------------

/// The judgment's received-kind gate: a mutex share delivers `shared<Buffer>`.
#[test]
fn a_share_into_an_owned_parameter_is_refused_by_the_judgment() {
    let worker = WORKER.replace("cell: shared<Buffer>", "cell: own<Buffer> use one");
    refused(
        &module(&worker, FLAGSHIP_BODY),
        "Q600",
        "ReceivedKindMismatch",
    );
}

/// Only `share … under …` crosses on this route.
#[test]
fn a_move_capture_is_outside_the_lowering() {
    let body = FLAGSHIP_BODY.replace("share buffer under m", "move buffer");
    refused(
        &module(WORKER, &body),
        "Q600",
        "admits `share BUFFER under MUTEX` captures only",
    );
}

/// A mutex name that resolves to nothing is the name resolver's (`Q013`); one
/// that resolves to a Buffer is the lowering's, by name.
#[test]
fn a_share_naming_no_generation_is_refused() {
    let body = FLAGSHIP_BODY.replace("share buffer under m", "share buffer under q");
    refused(&module(WORKER, &body), "Q013", "unknown name `q`");
    let body = FLAGSHIP_BODY.replace("share buffer under m", "share buffer under buffer");
    refused(
        &module(WORKER, &body),
        "Q600",
        "is not a mutex generation of this entry",
    );
}

#[test]
fn a_spawn_without_its_failure_effect_is_refused() {
    let source = flagship().replace("throws<SpawnError>, ", "");
    refused(&source, "Q600", "throws<SpawnError>");
}

/// The task route itself still refuses a mutex share where no generation is
/// declared: it has nothing for the capture to name.
#[test]
fn the_task_route_refuses_a_share_capture_by_name() {
    let source = "#import std.concurrency;\nconcurrency checked;\n\
        fn reader(cell: borrow<Buffer>) -> i32 { let v = qcore_buffer_read(cell); return v; }\n\
        fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {\n\
            let buffer = qcore_buffer_new(7)?;\n\
            thread scope s {\n\
                let h = spawn s reader(share buffer under buffer)?;\n\
                let v = join move h?;\n\
                drop buffer;\n\
                return v;\n\
            }\n\
        }\n";
    let parsed = parse_source_program(source).expect("parses");
    assert!(!has_source_task_mutex(&parsed));
    let typed = elaborate_source(&parsed).expect("elaborates");
    let diagnostics = qcore_frontend::source_tasks::lower_source_tasks(&parsed, &typed, "main")
        .expect_err("refused");
    assert_eq!(diagnostics[0].code, "Q600");
    assert!(
        diagnostics[0]
            .message
            .contains("checked only on the task-mutex route"),
        "{}",
        diagnostics[0].message
    );
}

/// The parser: `share` heads a capture, and `under MUTEX` is required.
#[test]
fn a_share_capture_without_its_mutex_does_not_parse() {
    let source = flagship().replace("share buffer under m", "share buffer");
    let error = parse_source_program(&source).expect_err("must not parse");
    assert!(
        error.message.contains("share PLACE under MUTEX"),
        "{}",
        error.message
    );
}
