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

//! Card `CTP-4` — CT42 case-bound proof leg (route (b): sequential socket
//! protocol-cell derivation binding).
//!
//! Lean side: `proof/QCore/Ct42SharedProtocolCell.lean` (over
//! `QCore.SocketCellRoute` and `QCore.SocketFootprint`), audited by
//! `proof/AuditCt42SharedProtocolCell.lean`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::socket_footprint::{check_socket_cells, derive_socket_cells};
use qcore_core::std_socket::SocketStatement;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_socket::lower_source_socket;

const CT42_SOURCE: &str = include_str!("fixtures/ct/CT42/case.qr");
const CT42_LISTENER_QUESTION: &str = include_str!("fixtures/ct/CT42/listener_question.qr");
const CT42_TWO_CONNECTIONS: &str = include_str!("fixtures/ct/CT42/two_connections.qr");
const CT42_DATAGRAM_PAIR: &str = include_str!("fixtures/ct/CT42/datagram_pair.qr");

/// `QCore.Ct42SharedProtocolCell.ct42_cell_digest`, cross-checked against Lean
/// by `compiler/tests/proof_leg_digests.rs`.
const CT42_LEAN_CELL_DIGEST: u64 = 15347347565149455319;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

#[derive(Clone, Debug, PartialEq, Eq)]
enum CellStatement {
    Create(String),
    Connect(String, Option<String>),
    Accept(String, String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CellState {
    cells: Vec<(String, u64)>,
    pending: Vec<(String, String)>,
    next: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Disjoint,
    RefusedSharedProtocolCell,
}

fn mix_nats(xs: &[u64]) -> u64 {
    xs.iter().fold(DIGEST_SEED, |acc, &x| {
        acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
    })
}

fn mix_str(s: &str) -> u64 {
    let bytes: Vec<u64> = s.bytes().map(u64::from).collect();
    mix_nats(&bytes)
}

fn encode_statement(stmt: &CellStatement) -> u64 {
    match stmt {
        CellStatement::Create(name) => mix_nats(&[1, mix_str(name)]),
        CellStatement::Connect(client, None) => mix_nats(&[2, mix_str(client)]),
        CellStatement::Connect(client, Some(listener)) => {
            mix_nats(&[2, mix_str(client), mix_str(listener)])
        }
        CellStatement::Accept(binding, listener) => {
            mix_nats(&[3, mix_str(binding), mix_str(listener)])
        }
    }
}

fn mix_ct42(program: &[CellStatement], left: &str, right: &str) -> u64 {
    let mut parts: Vec<u64> = program.iter().map(encode_statement).collect();
    parts.push(mix_str(left));
    parts.push(mix_str(right));
    mix_nats(&parts)
}

fn cell_of(state: &CellState, name: &str) -> Option<u64> {
    state.cells.iter().find(|(n, _)| n == name).map(|(_, c)| *c)
}

/// Transcribes `QCore.SocketFootprint.run`.
fn run_cells(program: &[CellStatement]) -> Option<CellState> {
    let mut state = CellState::default();
    for stmt in program {
        match stmt {
            CellStatement::Create(name) => {
                let c = state.next;
                state.cells.insert(0, (name.clone(), c));
                state.next += 1;
            }
            CellStatement::Connect(_, None) => return None,
            CellStatement::Connect(client, Some(listener)) => {
                state.pending.push((listener.clone(), client.clone()));
            }
            CellStatement::Accept(binding, listener) => {
                let pos = state.pending.iter().position(|(l, _)| l == listener)?;
                let (_, connector) = state.pending.remove(pos);
                let cell = cell_of(&state, &connector)?;
                state.cells.insert(0, (binding.clone(), cell));
            }
        }
    }
    Some(state)
}

/// Transcribes `QCore.SocketCellRoute.question`.
fn question(state: &CellState, left: &str, right: &str) -> Option<Decision> {
    let c_left = cell_of(state, left)?;
    let c_right = cell_of(state, right)?;
    if c_left == c_right {
        Some(Decision::RefusedSharedProtocolCell)
    } else {
        Some(Decision::Disjoint)
    }
}

/// Derive `CellStatement`s and `disjoint` questions directly from `lower_source_socket`.
fn derive_cell_program(source: &str) -> (Vec<CellStatement>, Vec<(String, String)>) {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let typed = elaborate_source(&parsed).expect("fixture must elaborate");
    let lowered =
        lower_source_socket(&parsed, &typed, "main").expect("fixture must lower on std.socket");
    let mut stmts = Vec::new();
    let mut questions = Vec::new();
    for stmt in &lowered.program.statements {
        match stmt {
            SocketStatement::Create { name, .. } => {
                stmts.push(CellStatement::Create(name.clone()));
            }
            SocketStatement::Connect { client, listener } => {
                stmts.push(CellStatement::Connect(
                    client.clone(),
                    listener.name().map(str::to_owned),
                ));
            }
            SocketStatement::Accept { binding, listener } => {
                stmts.push(CellStatement::Accept(binding.clone(), listener.clone()));
            }
            SocketStatement::Disjoint { left, right } => {
                questions.push((left.clone(), right.clone()));
            }
            _ => {}
        }
    }
    (stmts, questions)
}

#[test]
fn ct42_artifact_is_the_lean_proved_shared_protocol_cell_shape() {
    // 1. Derive the cell program and disjoint question directly from `CT42/case.qr`.
    let (program, questions) = derive_cell_program(CT42_SOURCE);
    assert_eq!(questions, vec![("client".to_owned(), "server".to_owned())]);
    let (ref left, ref right) = questions[0];

    // 2. Pin against the Lean-decided digest.
    let digest = mix_ct42(&program, left, right);
    assert_eq!(
        digest, CT42_LEAN_CELL_DIGEST,
        "CT42 derived cell program must match QCore.Ct42SharedProtocolCell.ct42_cell_digest"
    );

    // 3. Run the transcribed Lean model and cross-check every cell against production `derive_socket_cells`.
    let state = run_cells(&program).expect("CT42 cell derivation must succeed");
    assert_eq!(
        question(&state, left, right),
        Some(Decision::RefusedSharedProtocolCell)
    );
    assert_eq!(
        question(&state, right, left),
        Some(Decision::RefusedSharedProtocolCell)
    );
    assert_eq!(
        question(&state, "client", "listener"),
        Some(Decision::Disjoint)
    );

    let parsed = parse_source_program(CT42_SOURCE).unwrap();
    let typed = elaborate_source(&parsed).unwrap();
    let lowered = lower_source_socket(&parsed, &typed, "main").unwrap();
    let prod_cells =
        derive_socket_cells(&lowered.program).expect("production derive_socket_cells must succeed");
    assert_eq!(prod_cells.cell("client"), prod_cells.cell("server"));
    assert_ne!(prod_cells.cell("client"), prod_cells.cell("listener"));
    for name in ["listener", "client", "server"] {
        assert_eq!(
            cell_of(&state, name),
            prod_cells.cell(name).map(u64::from),
            "transcribed cell for `{name}` must equal production derive_socket_cells"
        );
    }

    // 4. Real pipeline agreement (`check_socket_cells` and `compile_files`).
    let cell_errs = check_socket_cells(&lowered.program)
        .expect_err("CT42 must be refused by check_socket_cells");
    assert_eq!(cell_errs[0].code(), "Q664");

    let diagnostics = compile_files(
        &[SourceFile::new("CT42/case.qr", CT42_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT42 must be refused by compile_files");
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        ["Q664"]
    );
    assert!(
        diagnostics[0]
            .message
            .contains("`client` and `server` are the two custodians of one accepted connection's protocol cell"),
        "unexpected diagnostic: {}",
        diagnostics[0].message
    );

    // 5. Controls: `listener_question.qr`, `two_connections.qr`, `datagram_pair.qr` all admit.
    for (name, control_source) in [
        ("listener_question.qr", CT42_LISTENER_QUESTION),
        ("two_connections.qr", CT42_TWO_CONNECTIONS),
        ("datagram_pair.qr", CT42_DATAGRAM_PAIR),
    ] {
        let (ctrl_prog, ctrl_qs) = derive_cell_program(control_source);
        let ctrl_state = run_cells(&ctrl_prog)
            .unwrap_or_else(|| panic!("CT42 control {name} cell derivation must succeed"));
        assert!(
            !ctrl_qs.is_empty(),
            "CT42 control {name} must ask a disjoint question"
        );
        for (q_left, q_right) in ctrl_qs {
            assert_eq!(
                question(&ctrl_state, &q_left, &q_right),
                Some(Decision::Disjoint),
                "CT42 control {name} ({q_left}, {q_right}) must decide Disjoint"
            );
        }
        compile_files(
            &[SourceFile::new(name, control_source)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|e| panic!("CT42 control {name} must compile: {e:?}"));
    }
}
