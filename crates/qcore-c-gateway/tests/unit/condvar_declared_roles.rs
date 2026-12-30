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

//! Card RUST-SIDE-CONTRACT-MIGRATION: the condvar census's thread-sync roles
//! bound from their declarations (rule 10q as amended).

use std::collections::BTreeMap;

use qcore_contract::contract_loader::{ThreadSyncOperation, thread_sync_obligations};

use super::{BINDING_VECTORS, ThreadSyncRoles, bind};
use crate::condvar_census::{FLUENT_BIT_PROGRAM_SYNC, SyncTables};

const PTHREAD_SYNC: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv"
));

const THREADS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../providers/quirin-provider-libc/contracts/libc/threads.qv"
));

fn provider_roles() -> ThreadSyncRoles {
    let declared = thread_sync_obligations(&BTreeMap::from([(
        "libc/pthread_sync.qv".to_owned(),
        PTHREAD_SYNC.to_owned(),
    )]))
    .expect("pthread_sync.qv loads");
    ThreadSyncRoles::from_declared(&declared).expect("the six roles are declared")
}

#[test]
fn binding_vectors() {
    for (case, rows, expected) in BINDING_VECTORS {
        let rows = rows
            .iter()
            .map(|(f, op, p, m)| ((*f).to_owned(), *op, *p, *m))
            .collect::<Vec<_>>();
        let got = match bind(&rows) {
            Ok(bound) => format!("{} {}", bound[0].join(","), bound[1][0]),
            Err(refusal) => refusal.key().to_owned(),
        };
        assert_eq!(&got, expected, "{case}");
    }
}

const LEAN: &str = include_str!("../../../../proof/QCore/ThreadSyncRoleBinding.lean");

fn lean_operation(operation: ThreadSyncOperation) -> &'static str {
    match operation {
        ThreadSyncOperation::Join => "join",
        ThreadSyncOperation::CondWait => "cond_wait",
        ThreadSyncOperation::CondTimedWait => "cond_timedwait",
        ThreadSyncOperation::CondSignal => "cond_signal",
        ThreadSyncOperation::CondInit => "cond_init",
        ThreadSyncOperation::CondDestroy => "cond_destroy",
    }
}

/// The vectors are `QCore.ThreadSyncRoleBinding.bindingVectors`, line for line.
#[test]
fn binding_vectors_are_lean_s() {
    let cases = BINDING_VECTORS
        .iter()
        .map(|(case, rows, expected)| {
            let rows = rows
                .iter()
                .map(|(f, op, p, m)| {
                    let m = m.map_or("none".to_owned(), |m| format!("some {m}"));
                    format!("(\"{f}\", \"{}\", {p}, {m})", lean_operation(*op))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("(\"{case}\", [{rows}], \"{expected}\")")
        })
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def bindingVectors : List (String × List Decl × String) := [{cases}]");
    assert!(LEAN.lines().any(|l| l == line), "no `{line}`");
    // The role order is Lean's `roleOps`.
    let ops = super::ROLE_OPERATIONS
        .iter()
        .map(|(op, waits, multi)| format!("(\"{}\", {waits}, {multi})", lean_operation(*op)))
        .collect::<Vec<_>>()
        .join(", ");
    let flat = LEAN.replace("\n   ", " ");
    assert!(
        flat.contains(&format!(
            "def roleOps : List (String × Bool × Bool) :=\n  [{ops}]"
        )),
        "{ops}"
    );
}

/// Parity: the provider's `pthread_sync.qv` declarations bind exactly the
/// names the Rust table held before the move (the card's probe, `probe_sync_roles.py`).
#[test]
fn provider_declarations_bind_the_names_the_table_held() {
    let roles = provider_roles();
    assert_eq!(
        roles,
        ThreadSyncRoles {
            joins: vec!["pthread_join".into()],
            wait: "pthread_cond_wait".into(),
            timed_wait: "pthread_cond_timedwait".into(),
            signal: "pthread_cond_signal".into(),
            cond_init: "pthread_cond_init".into(),
            cond_destroy: "pthread_cond_destroy".into(),
        }
    );
    assert!(roles.is_join("pthread_join"));
    assert!(!roles.is_join("thrd_join"));
    let tables = SyncTables::new(roles, &FLUENT_BIT_PROGRAM_SYNC);
    assert_eq!(tables.lock, "pthread_mutex_lock");
}

/// Card STD-MODULES-C11-THRD-JOIN: loading both `libc/pthread_sync.qv` and
/// `libc/threads.qv` binds both POSIX `pthread_join` and C11 `thrd_join` to
/// the join role while keeping the five condvar roles single-valued.
#[test]
fn provider_declarations_bind_both_posix_and_c11_joins() {
    let declared = thread_sync_obligations(&BTreeMap::from([
        ("libc/pthread_sync.qv".to_owned(), PTHREAD_SYNC.to_owned()),
        ("libc/threads.qv".to_owned(), THREADS.to_owned()),
    ]))
    .expect("pthread_sync.qv and threads.qv load together");
    assert_eq!(declared["thrd_join"].operation, ThreadSyncOperation::Join);
    assert_eq!(declared["thrd_join"].parameter, 0);
    assert_eq!(declared["thrd_join"].mutex, None);
    let roles = ThreadSyncRoles::from_declared(&declared)
        .expect("both POSIX and C11 join spellings bind together");
    assert_eq!(
        roles.joins,
        vec!["pthread_join".to_owned(), "thrd_join".to_owned()]
    );
    assert!(roles.is_join("pthread_join"));
    assert!(roles.is_join("thrd_join"));
    assert!(!roles.is_join("pthread_detach"));
}

/// A module that is not the thread-sync module declares no role: refused.
#[test]
fn no_declarations_refuse() {
    let refusal = ThreadSyncRoles::from_declared(&BTreeMap::new()).unwrap_err();
    assert_eq!(refusal.key(), "thread-sync-role-undeclared");
}

/// Card RSCM-NO-RETURN-OUTSIDE-CUSTODY: `SyncTables` reads
/// `resource_no_return()` callees from `ResourceContracts`, while
/// `FLUENT_BIT_PROGRAM_SYNC.exits` keeps only the non-contracted exit
/// boundary (`_exit`).
#[test]
fn sync_tables_reads_declared_no_return_and_keeps_boundary_separate() {
    let roles = provider_roles();
    let bare = SyncTables::new(roles.clone(), &FLUENT_BIT_PROGRAM_SYNC);
    assert!(bare.is_exit("_exit"));
    assert!(!bare.is_exit("exit"));
    assert!(!bare.is_exit("abort"));
    assert!(!bare.is_exit("custom_fatal"));

    let stdlib =
        qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
            "libc/stdlib.qv".to_owned(),
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"
            ))
            .to_owned(),
        )]))
        .expect("libc/stdlib.qv loads");
    let with_stdlib =
        SyncTables::new(roles.clone(), &FLUENT_BIT_PROGRAM_SYNC).with_resource_contracts(&stdlib);
    assert!(with_stdlib.is_exit("exit"));
    assert!(with_stdlib.is_exit("abort"));
    assert!(with_stdlib.is_exit("__assert_fail"));
    assert!(with_stdlib.is_exit("_exit"));
    assert!(!with_stdlib.is_exit("free"));

    let custom =
        qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
            "custom.qv".to_owned(),
            "module contract;\n\
             extern fn custom_fatal() -> unit\n\
             contract {\n\
                 requires resource_contract_v1;\n\
                 ensures normal resource_return_none();\n\
                 ensures normal resource_no_return();\n\
             };\n\
             extern fn custom_log() -> unit\n\
             contract {\n\
                 requires resource_contract_v1;\n\
                 ensures normal resource_return_none();\n\
             };\n\
             extern fn custom_non_local() -> unit\n\
             contract {\n\
                 requires resource_contract_v1;\n\
                 ensures normal resource_return_none();\n\
                 ensures normal resource_non_local_exit();\n\
             };\n"
                .to_owned(),
        )]))
        .expect("custom contracts load");
    let with_custom =
        SyncTables::new(roles, &FLUENT_BIT_PROGRAM_SYNC).with_resource_contracts(&custom);
    assert!(with_custom.is_exit("custom_fatal"));
    assert!(!with_custom.is_exit("custom_log"));
    assert!(!with_custom.is_exit("custom_non_local"));
    assert!(!with_custom.is_exit("exit"));
}
