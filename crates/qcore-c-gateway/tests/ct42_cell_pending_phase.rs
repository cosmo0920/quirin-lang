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

//! Card `CT42-CELL-PENDING-PHASE` conformance tests.
//!
//! Verifies the fail-closed boundary for surviving pending-connect phases at
//! both the `source.socket.v1` protocol-cell derivation layer and the C11
//! gateway socket custody layer:
//!
//! - Negative fail-closed controls:
//!   1. `derive_cells_of_admitted` refuses a program with a surviving pending
//!      `connect` (never accepted) with `SocketCellError::SurvivingPendingConnect`
//!      (`Q085`) rather than assigning distinct singleton cells.
//!   2. `derive_socket_cells` refuses a program with an unaccepted `connect`
//!      via the transport checker (`SocketCellError::Transport`).
//!   3. C11 gateway: a socket left open on a non-blocking `connect`
//!      (`EINPROGRESS`) branch without closing stays non-`Safe` (`Unsafe` with
//!      `LegacyDiagnosticKind::Leak`).
//!   4. C11 gateway: an uncontracted `connect` call stays fail-closed
//!      (`Unknown`, never `Safe`), even when `close(fd)` is called on all branches.
//!   5. C11 gateway: a socket leaked on the hard-failure branch of `connect`
//!      stays non-`Safe` (`Unsafe` with `LegacyDiagnosticKind::Leak`).
//! - Positive controls:
//!   6. Completed `source.socket.v1` stream connection (`connect` + `accept` +
//!   `close` on all sockets) succeeds in `derive_socket_cells` and
//!   `check_socket_cells`, shares one cell for `(client, server)` (refusing
//!   `disjoint client server` at `Q664`), and admits `disjoint client listener`.
//!   7. C11 gateway: a socket opened, checked `>= 0` (early return on `< 0`),
//!   passed to contracted `connect`, and closed on every branch (connected,
//!   `EINPROGRESS`, and hard error) certifies `Safe` and passes independent
//!   certificate recheck.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of `size_t` / plain `long`, no `typedef enum`, and no hosted `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::disjoint_footprint::FootprintDiagnostic;
use qcore_core::socket_address::Endpoint;
use qcore_core::socket_footprint::{
    SocketCellError, check_socket_cells, derive_cells_of_admitted, derive_socket_cells,
};
use qcore_core::std_socket::{SocketKind, SocketProgram, SocketStatement, resolve_addresses};
use qcore_core::typed_errors::{Effect, EffectRow};

fn socket_program(statements: Vec<SocketStatement>) -> SocketProgram {
    SocketProgram {
        entry: "main".to_owned(),
        declared_effects: EffectRow::new([Effect::Alloc, Effect::Io]),
        statements,
    }
}

fn completed_stream_statements() -> Vec<SocketStatement> {
    vec![
        SocketStatement::Create {
            name: "listener".to_owned(),
            kind: SocketKind::Tcp,
        },
        SocketStatement::Bind {
            name: "listener".to_owned(),
            address: None,
        },
        SocketStatement::Listen {
            name: "listener".to_owned(),
        },
        SocketStatement::Create {
            name: "client".to_owned(),
            kind: SocketKind::Tcp,
        },
        SocketStatement::Connect {
            client: "client".to_owned(),
            listener: Endpoint::Named("listener".to_owned()),
        },
        SocketStatement::Accept {
            binding: "server".to_owned(),
            listener: "listener".to_owned(),
        },
        SocketStatement::Close {
            name: "server".to_owned(),
        },
        SocketStatement::Close {
            name: "client".to_owned(),
        },
        SocketStatement::Close {
            name: "listener".to_owned(),
        },
        SocketStatement::Return,
    ]
}

// ---------------------------------------------------------------------------
// 1. Protocol-cell derivation controls (`qcore_core::socket_footprint`)
// ---------------------------------------------------------------------------

#[test]
fn surviving_pending_connect_is_refused_by_cell_derivation() {
    let program = socket_program(vec![
        SocketStatement::Create {
            name: "listener".to_owned(),
            kind: SocketKind::Tcp,
        },
        SocketStatement::Bind {
            name: "listener".to_owned(),
            address: None,
        },
        SocketStatement::Listen {
            name: "listener".to_owned(),
        },
        SocketStatement::Create {
            name: "client".to_owned(),
            kind: SocketKind::Tcp,
        },
        SocketStatement::Connect {
            client: "client".to_owned(),
            listener: Endpoint::Named("listener".to_owned()),
        },
        // No matching `Accept`: the pending connect survives to program exit.
        SocketStatement::Return,
    ]);

    let resolution = resolve_addresses(&program);
    let error = derive_cells_of_admitted(&program, &resolution)
        .expect_err("a surviving pending connect must refuse rather than emit singleton cells");
    assert_eq!(
        error,
        SocketCellError::SurvivingPendingConnect {
            event: 4,
            client: "client".to_owned(),
            listener: "listener".to_owned(),
        }
    );
    assert_eq!(error.code(), "Q085");
    assert_eq!(error.event(), 4);
    assert!(!error.is_footprint_refusal());

    // The guarded route also refuses the same program via the transport checker.
    let route_err = derive_socket_cells(&program)
        .expect_err("derive_socket_cells must refuse a program with a surviving pending connect");
    assert!(
        matches!(route_err, SocketCellError::Transport(_)),
        "expected transport refusal, got {route_err:?}"
    );
}

#[test]
fn accepted_connection_derives_shared_cell_and_admits_listener_disjointness() {
    let mut shared_query = completed_stream_statements();
    shared_query.insert(
        6,
        SocketStatement::Disjoint {
            left: "client".to_owned(),
            right: "server".to_owned(),
        },
    );
    let errors = check_socket_cells(&socket_program(shared_query))
        .expect_err("accepted pair shares one protocol cell and must refuse disjoint");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code(), "Q664");
    assert!(matches!(
        errors[0],
        SocketCellError::Footprint {
            diagnostic: FootprintDiagnostic::SharedProtocolCell { .. },
            ..
        }
    ));

    let mut listener_query = completed_stream_statements();
    listener_query.insert(
        6,
        SocketStatement::Disjoint {
            left: "client".to_owned(),
            right: "listener".to_owned(),
        },
    );
    let cert = check_socket_cells(&socket_program(listener_query))
        .expect("after accept drains pending queue, client and listener hold distinct cells");
    assert_eq!(cert.questions.len(), 1);
    assert_eq!(
        cert.cells.connections,
        vec![("client".to_owned(), "server".to_owned())]
    );
}

// ---------------------------------------------------------------------------
// 2. C11 gateway non-blocking connect / EINPROGRESS custody controls
// ---------------------------------------------------------------------------

const SOCKET_AND_CLOSE_QV: &str = "\
module contract;\n\
extern fn socket(domain: i32, kind: i32, protocol: i32) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(domain);\n\
    ensures normal resource_borrowed(kind);\n\
    ensures normal resource_borrowed(protocol);\n\
    ensures normal resource_return_owned(sentinel);\n\
    ensures normal resource_return_kind(descriptor);\n\
};\n\
extern fn close(fd: i32) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(fd, valid);\n\
    ensures normal resource_kind(fd, descriptor);\n\
    ensures normal resource_return_none();\n\
};\n";

const CONNECT_QV: &str = "\
module contract;\n\
extern fn connect(fd: i32, addr: ptr<const, u8>, len: u32) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(fd);\n\
    ensures normal resource_borrowed(addr);\n\
    ensures normal resource_borrowed(len);\n\
    ensures normal resource_return_none();\n\
};\n";

const C_PRELUDE: &str = "\
typedef __SIZE_TYPE__ qcore_size_t;\n\
int socket(int domain, int type, int protocol);\n\
int connect(int fd, const unsigned char *addr, unsigned int len);\n\
int close(int fd);\n";

fn contracts_with_connect(include_connect: bool) -> ResourceContracts {
    let mut sources = BTreeMap::from([(
        "ct42_pending_socket.qv".to_owned(),
        SOCKET_AND_CLOSE_QV.to_owned(),
    )]);
    if include_connect {
        sources.insert("ct42_pending_connect.qv".to_owned(), CONNECT_QV.to_owned());
    }
    load_resource_contract_sources(&sources).expect("socket/connect contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CT42-CELL-PENDING-PHASE test: {reason}");
            false
        }
    }
}

fn analyze_fixture(
    contracts: &ResourceContracts,
    entry: &str,
    body: &str,
) -> UnrestrictedLegacyResult {
    let source = format!("{C_PRELUDE}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
        &format!("entry: {entry}; contracts: the case's own set"),
    )
    .expect("gateway analysis returns a verdict")
}

#[test]
fn c_pending_connect_branch_leaving_socket_open_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = contracts_with_connect(true);
    let result = analyze_fixture(
        &contracts,
        "connect_pending_leak",
        "
int connect_pending_leak(const unsigned char *addr, unsigned int addr_len, int err) {
    int fd = socket(2, 1, 0);
    if (fd < 0) {
        return -1;
    }
    int rc = connect(fd, addr, addr_len);
    if (rc < 0) {
        if (err == 115) {
            /* EINPROGRESS: socket left open on pending-connect branch. */
            return 1;
        }
        close(fd);
        return -1;
    }
    close(fd);
    return 0;
}
",
    );

    match result {
        UnrestrictedLegacyResult::Safe(_) => {
            panic!("socket left open on pending-connect branch must NEVER certify Safe")
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let row = &summary.functions["connect_pending_leak"];
            assert!(
                row.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
                "expected Leak diagnostic on pending-connect branch, got {:?}",
                row.diagnostics
            );
        }
        UnrestrictedLegacyResult::Unknown { .. } => {}
    }
}

#[test]
fn c_uncontracted_connect_stays_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = contracts_with_connect(false);
    let result = analyze_fixture(
        &contracts,
        "connect_uncontracted",
        "
int connect_uncontracted(const unsigned char *addr, unsigned int addr_len, int err) {
    int fd = socket(2, 1, 0);
    if (fd < 0) {
        return -1;
    }
    int rc = connect(fd, addr, addr_len);
    if (rc < 0 && err == 115) {
        close(fd);
        return 1;
    }
    close(fd);
    return rc;
}
",
    );

    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "uncontracted connect must fail closed to Unknown, got {result:?}"
    );
}

#[test]
fn c_failed_connect_branch_leaving_socket_open_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = contracts_with_connect(true);
    let result = analyze_fixture(
        &contracts,
        "connect_error_leak",
        "
int connect_error_leak(const unsigned char *addr, unsigned int addr_len, int err) {
    int fd = socket(2, 1, 0);
    if (fd < 0) {
        return -1;
    }
    int rc = connect(fd, addr, addr_len);
    if (rc < 0) {
        if (err == 115) {
            close(fd);
            return 1;
        }
        /* Hard error branch omits close(fd). */
        return -1;
    }
    close(fd);
    return 0;
}
",
    );

    match result {
        UnrestrictedLegacyResult::Safe(_) => {
            panic!("socket leaked on connect error branch must NEVER certify Safe")
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let row = &summary.functions["connect_error_leak"];
            assert!(
                row.diagnostics
                    .iter()
                    .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
                "expected Leak diagnostic on error branch, got {:?}",
                row.diagnostics
            );
        }
        UnrestrictedLegacyResult::Unknown { .. } => {}
    }
}

#[test]
fn c_socket_checked_and_closed_on_all_connect_branches_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = contracts_with_connect(true);
    let result = analyze_fixture(
        &contracts,
        "connect_all_branches_closed",
        "
int connect_all_branches_closed(const unsigned char *addr, unsigned int addr_len, int err) {
    int fd = socket(2, 1, 0);
    if (fd < 0) {
        return -1;
    }
    int rc = connect(fd, addr, addr_len);
    if (rc < 0) {
        if (err == 115) {
            close(fd);
            return 1;
        }
        close(fd);
        return -1;
    }
    close(fd);
    return 0;
}
",
    );

    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate for closed connect branches must pass recheck");
        }
        other => panic!(
            "socket opened, checked >= 0, and closed on all connect branches must certify Safe, got {other:?}"
        ),
    }
}

/// Every case above, replayed and pinned by
/// `locks/ct42_cell_pending_phase.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ct42_cell_pending_phase",
        "per-case",
        "ct42_cell_pending_phase",
        &verdict_lock::canonical_contracts_sha256(&[
            ("ct42_pending_socket.qv", SOCKET_AND_CLOSE_QV),
            ("ct42_pending_connect.qv", CONNECT_QV),
        ]),
        &[
            (
                "surviving_pending_connect_is_refused_by_cell_derivation",
                surviving_pending_connect_is_refused_by_cell_derivation as fn(),
            ),
            (
                "accepted_connection_derives_shared_cell_and_admits_listener_disjointness",
                accepted_connection_derives_shared_cell_and_admits_listener_disjointness as fn(),
            ),
            (
                "c_pending_connect_branch_leaving_socket_open_stays_non_safe",
                c_pending_connect_branch_leaving_socket_open_stays_non_safe as fn(),
            ),
            (
                "c_uncontracted_connect_stays_fail_closed_unknown",
                c_uncontracted_connect_stays_fail_closed_unknown as fn(),
            ),
            (
                "c_failed_connect_branch_leaving_socket_open_stays_non_safe",
                c_failed_connect_branch_leaving_socket_open_stays_non_safe as fn(),
            ),
            (
                "c_socket_checked_and_closed_on_all_connect_branches_certifies_safe",
                c_socket_checked_and_closed_on_all_connect_branches_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ct42_cell_pending_phase.verdicts.lock"));
}
