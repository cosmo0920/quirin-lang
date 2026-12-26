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

//! Card CONF-12: CT46's composed shape on the task route, and its proof leg.
//!
//! CT46 asks that a payload which is sendable but not freely shareable be
//! accepted across a task boundary *only* through a verified mutex protocol.
//! Its mapped case (`fixtures/ct/CT46`, `source.mutex.guard.v1`) answers with
//! the checked-mutex route's `protected N` payload. This leg answers with the
//! task route's own `own<Buffer>` — CT46-SENDSYNC's original subject — shared
//! under a checked mutex through `share buffer under m` into a
//! `shared<Buffer>` worker parameter (`fixtures/task_mutex_share/
//! ct46_task_buffer.qr`), lowered by `qcore_frontend::source_task_mutex` into
//! one composed trace per CFG path and admitted by
//! `qcore_core::task_mutex_share::check_task_mutex_share` on every one.
//!
//! The binding to Lean: the normal path's trace, rendered in the Lean
//! `QCore.TaskMutexShare.CEvent` vocabulary, must equal the literal
//! `QCore.TaskMutexShareSource.ct46TaskBufferTrace` read out of the proof
//! file, over which Lean decides that the custody kernel admits it and that
//! every reach in it is guarded; the reach theorem for every admitted
//! schedule is `aTaskBufferShareIsReachableOnlyThroughTheProtocol`. The two
//! controls each differ from the case by one statement and are refused by the
//! party that decides them.
//!
//! Card `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE` makes the case a compile route,
//! `source.task-mutex.v1`; its native and sanitized runs are
//! `compiler/tests/task_mutex_route.rs`. Here the two failure edges are bound
//! to Lean as the normal path is, and CT46's record is required to name this
//! leg and its proof leg.
//!
//! What this leg is **not**: a remapping of CT46's pinned case or stages,
//! which are untouched and stay on `source.mutex.guard.v1`.

use qcore_core::mutex_invariant::InvariantWitness;
use qcore_core::task_mutex_share::{BufferAccess, ComposedEvent};
use qcore_core::transfer::{
    AdmittedTransfer, MUTEX_SHARING_GAP, ShareProtocol, TransferKind, TransferMode, admits_capture,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_task_mutex::{
    CheckedTaskMutexModule, ChildSchedule, PathExit, check_source_task_mutex, has_source_task_mutex,
};

const CASE: &str = include_str!("fixtures/task_mutex_share/ct46_task_buffer.qr");
const PROOF: &str = include_str!("../../proof/QCore/TaskMutexShareSource.lean");
const AUDIT: &str = include_str!("../../proof/AuditTaskMutexShareSource.lean");

fn check(source: &str) -> Result<CheckedTaskMutexModule, Vec<(String, String)>> {
    let parsed = parse_source_program(source).expect("parses");
    assert!(has_source_task_mutex(&parsed));
    elaborate_source(&parsed).expect("elaborates");
    check_source_task_mutex(&parsed, "main").map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .map(|d| (d.code.to_owned(), d.message))
            .collect()
    })
}

/// One composed event in the Lean `CEvent` constructor syntax.
fn lean(event: &ComposedEvent) -> String {
    use ComposedEvent::*;
    match event {
        Acquire { buffer } => format!(".acquire {buffer}"),
        EnterScope { task, scope } => format!(".enterScope {task} {scope}"),
        ExitScope { task, scope } => format!(".exitScope {task} {scope}"),
        Protect {
            task,
            mutex,
            buffer,
            invariant,
        } => format!(".protect {task} {mutex} {buffer} {invariant}"),
        Spawn {
            parent,
            scope,
            child,
            shares,
        } => format!(
            ".spawn {parent} {scope} {child} [{}]",
            shares
                .iter()
                .map(|share| format!("⟨{}, {}⟩", share.buffer, share.mutex))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Lock { task, mutex, guard } => format!(".lock {task} {mutex} {guard}"),
        OpenInvariant { task, guard } => format!(".openInvariant {task} {guard}"),
        CloseInvariant {
            task,
            guard,
            witness: InvariantWitness::Declared { invariant },
        } => format!(".closeInvariant {task} {guard} {invariant}"),
        CloseInvariant {
            task,
            guard,
            witness: InvariantWitness::NoWriteOccurred,
        } => format!(".closeUnwritten {task} {guard}"),
        Unlock { task, guard } => format!(".unlock {task} {guard}"),
        Access {
            task,
            buffer,
            access,
            guard,
        } => format!(
            ".access {task} {buffer} {} {}",
            match access {
                BufferAccess::Read => ".read",
                BufferAccess::Write => ".write",
            },
            match guard {
                Some(guard) => format!("(some {guard})"),
                None => "none".to_owned(),
            }
        ),
        Complete { child } => format!(".complete {child}"),
        Join { parent, child } => format!(".join {parent} {child}"),
        Unprotect { task, mutex } => format!(".unprotect {task} {mutex}"),
        Drop { task, buffer } => format!(".drop {task} {buffer}"),
    }
}

/// The literal `name` between a proof file's markers, one event per line.
fn lean_literal(proof: &str, name: &str) -> Vec<String> {
    let start = proof
        .find(&format!("-- BEGIN {name}"))
        .expect("the proof file carries the trace literal");
    let end = proof
        .find(&format!("-- END {name}"))
        .expect("the literal is closed");
    proof[start..end]
        .lines()
        .skip(1)
        .map(|line| line.trim().trim_end_matches(','))
        .filter(|line| line.starts_with('.'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn ct46s_task_buffer_crosses_only_through_the_verified_protocol() {
    // The classification half: the payload is the task route's Buffer, the
    // mode requests the checked mutex, and the gap CT46-SENDSYNC recorded is
    // requestable.
    assert_eq!(
        admits_capture(
            TransferKind::OwnedBuffer,
            TransferMode::ShareUnderMutex,
            TransferKind::MutexShare
        ),
        Ok(AdmittedTransfer::ShareUnderMutex(
            ShareProtocol::CheckedMutex
        ))
    );
    assert_eq!(MUTEX_SHARING_GAP.kind, TransferKind::OwnedBuffer);
    const { assert!(MUTEX_SHARING_GAP.requestable) };

    // The verification half: every CFG path admitted by the composed check.
    let checked = check(CASE).expect("the case is admitted on every path");
    assert_eq!(checked.lowered.paths.len(), 6);
    for (path, certificate) in checked.lowered.paths.iter().zip(&checked.certificates) {
        let spawned = path
            .events
            .iter()
            .any(|event| matches!(event, ComposedEvent::Spawn { .. }));
        assert_eq!(certificate.shares.len(), usize::from(spawned), "{path:?}");
        // Every reach of the Buffer, by either task, names a guard.
        for event in &path.events {
            if let ComposedEvent::Access { guard, .. } = event {
                assert!(guard.is_some(), "{path:?}");
            }
        }
        // The child's reach is mediated: the ledger never saw it.
        if spawned {
            assert_eq!(certificate.mediated_reaches.len(), 1);
            assert_eq!(certificate.mediated_reaches[0].task, 1);
        }
    }

    // The binding: the normal path, children after their spawns, is the Lean
    // literal the kernel theorems are decided over.
    let normal = checked
        .lowered
        .paths
        .iter()
        .find(|path| path.exit == PathExit::Normal && path.schedule == ChildSchedule::AfterSpawn)
        .expect("the normal path");
    let rendered: Vec<String> = normal.events.iter().map(lean).collect();
    assert_eq!(rendered, lean_literal(PROOF, "ct46TaskBufferTrace"));

    // The proof leg is audited.
    for theorem in [
        "QCore.TaskMutexShareSource.aTaskBufferShareIsReachableOnlyThroughTheProtocol",
        "QCore.TaskMutexShareSource.ct46TaskBufferKernelAdmits",
        "QCore.TaskMutexShareSource.ct46TaskBufferEveryReachIsGuarded",
        "QCore.TaskMutexShareSource.theFailureCleanupPassesTheReleaseGate",
    ] {
        assert!(
            AUDIT.contains(&format!("#print axioms {theorem}")),
            "{theorem} must be audited"
        );
    }
}

/// The `only` half, first way: the worker reaches the Buffer with no guard.
/// Refused by the unedited mutex model, `Q611`.
#[test]
fn ct46s_task_buffer_unguarded_child_reach_is_refused() {
    let control = CASE.replace(
        "    with lock cell as g {\n        open g;\n        write cell with g;\n        close g;\n    }\n",
        "    write cell;\n",
    );
    assert_ne!(control, CASE);
    let refusal = check(&control).expect_err("refused");
    assert_eq!(refusal[0].0, "Q611", "{}", refusal[0].1);
    assert!(refusal[0].1.contains("UnguardedProtectedAccess"));
}

/// The `only` half, second way: the creator releases the Buffer while the
/// share is outstanding. The mutex checker's quiescence is relative to the
/// recorded interleaving; rule 3 of the composition is not, and refuses.
#[test]
fn ct46s_task_buffer_release_before_join_is_refused() {
    let control = CASE.replace(
        "        join move h;\n    }\n    drop buffer;\n",
        "        drop buffer;\n        join move h;\n    }\n",
    );
    assert_ne!(control, CASE);
    let refusal = check(&control).expect_err("refused");
    assert_eq!(refusal[0].0, "Q600", "{}", refusal[0].1);
    assert!(
        refusal[0].1.contains("UnprotectWhileShared"),
        "{}",
        refusal[0].1
    );
}

/// The emission model's failure traces are this lowering's: the allocation's
/// failure edge performs nothing, and the spawn's is the Lean literal
/// `QCore.TaskMutexEmission.ct46SpawnFailsTrace`, over which Lean decides that
/// every execution of the emitted program is kernel-admitted.
#[test]
fn ct46s_failure_edges_are_the_traces_the_emission_model_decides() {
    const EMISSION: &str = include_str!("../../proof/QCore/TaskMutexEmission.lean");
    const EMISSION_AUDIT: &str = include_str!("../../proof/AuditTaskMutexEmission.lean");
    let program = check(CASE).expect("admitted").program().expect("a program");
    let failures: Vec<Vec<String>> = program
        .failures
        .iter()
        .map(|trace| trace.events.iter().map(lean).collect())
        .collect();
    assert_eq!(
        failures,
        [vec![], lean_literal(EMISSION, "ct46SpawnFailsTrace")]
    );
    for theorem in [
        "QCore.TaskMutexEmission.ct46HasTheRenderedShape",
        "QCore.TaskMutexEmission.ct46EveryExecutionIsKernelAdmitted",
        "QCore.TaskMutexEmission.everyExecutionIsACheckedTrace",
    ] {
        assert!(EMISSION_AUDIT.contains(&format!("#print axioms {theorem}")));
    }
}

/// The case is a compile route: `compile_files` selects the task-mutex
/// lowering, publishes the certificates and emits C.
#[test]
fn ct46s_task_buffer_is_a_compile_route() {
    let module = qcore_compiler::compile_files(
        &[qcore_compiler::SourceFile {
            path: "ct46_task_buffer.qr".into(),
            source: CASE.into(),
        }],
        &qcore_compiler::CompileOptions::default(),
    )
    .expect("the driver selects the task-mutex lowering");
    assert_eq!(
        module.execution_profile,
        qcore_compiler::SourceExecutionProfile::TaskMutexShareV1
    );
    assert_eq!(
        module.checked.as_task_mutex_share().unwrap().recheck(),
        Ok(())
    );
    assert!(module.c_source.is_some());
}

/// CT46's record names the composed leg and its proof leg, in the fixture's
/// notes and in the manifest's profile. It cites them and moves no stage.
#[test]
fn ct46s_record_names_the_composed_leg_and_its_proof_leg() {
    for record in [
        include_str!("fixtures/ct/CT46/expected.json"),
        include_str!("../../docs/reevaluation/ct_manifest.json"),
    ] {
        for named in [
            "source.task-mutex.v1",
            "compiler/tests/ct46_task_buffer_composed_leg.rs",
            "compiler/tests/task_mutex_route.rs",
            "QCore.TaskMutexShareSource.aTaskBufferShareIsReachableOnlyThroughTheProtocol",
        ] {
            assert!(record.contains(named), "{named}");
        }
    }
}
