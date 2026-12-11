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

//! Card `CTP-4` — CT08 case-bound proof leg (route (b): sequential range-wise
//! loan-overlap binding).
//!
//! Lean side: `proof/QCore/Ct08OverlapWrite.lean` (over `QCore.SlicePermissions`),
//! audited by `proof/AuditCt08OverlapWrite.lean`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::std_buffer::{BufferEvent, BufferOperand};
use qcore_core::std_string::{
    StringEvent, StringOperand, check_string_program, ranges_overlap, view_window_names,
};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_std_string::lower_source_string;
use std::collections::BTreeMap;

const CT08_SOURCE: &str = include_str!("fixtures/ct/CT08/case.qr");
const CT08_DISJOINT: &str = include_str!("fixtures/ct/CT08/disjoint.qr");
const CT08_NO_LOAN: &str = include_str!("fixtures/ct/CT08/no_loan.qr");

/// `QCore.Ct08OverlapWrite.ct08_overlap_digest`, cross-checked against Lean by
/// `compiler/tests/proof_leg_digests.rs`.
const CT08_LEAN_OVERLAP_DIGEST: u64 = 16591810545396600341;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Loan {
    buffer: String,
    view: String,
    from: u64,
    through: u64,
    low: u64,
    high: u64,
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

fn encode_loan(loan: &Loan) -> u64 {
    mix_nats(&[
        mix_str(&loan.buffer),
        mix_str(&loan.view),
        loan.from,
        loan.through,
        loan.low,
        loan.high,
    ])
}

fn mix_ct08(loans: &[Loan], buffer: &str, write_at: u64, byte: u64) -> u64 {
    let mut parts: Vec<u64> = loans.iter().map(encode_loan).collect();
    parts.push(mix_str(buffer));
    parts.push(write_at);
    parts.push(byte);
    mix_nats(&parts)
}

fn live_at(loan: &Loan, i: u64) -> bool {
    loan.from <= i && i <= loan.through
}

fn overlaps(a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> bool {
    a_low.max(b_low) < a_high.min(b_high)
}

/// Transcribes `QCore.SlicePermissions.excludedStore`.
fn excluded_store(loans: &[Loan], buffer: &str, i: u64, byte: u64) -> bool {
    loans.iter().any(|loan| {
        loan.buffer == buffer && live_at(loan, i) && overlaps(loan.low, loan.high, byte, byte + 1)
    })
}

fn str_operand_u64(op: &StringOperand) -> u64 {
    match op {
        StringOperand::Literal(v) => u64::try_from(*v).expect("non-negative bound"),
        StringOperand::Scalar(name) => panic!("unexpected symbolic bound `{name}`"),
    }
}

fn buf_operand_u64(op: &BufferOperand) -> u64 {
    match op {
        BufferOperand::Literal(v) => u64::try_from(*v).expect("non-negative index"),
        BufferOperand::Scalar(name) => panic!("unexpected symbolic index `{name}`"),
    }
}

/// Derive all loans and all stores after the first borrow from a fixture.
fn derive_loans_and_post_borrow_stores(source: &str) -> (Vec<Loan>, Vec<(String, u64, u64)>) {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let typed = elaborate_source(&parsed).expect("fixture must elaborate");
    let lowered =
        lower_source_string(&parsed, &typed, "main").expect("fixture must lower on std.string");
    let events = &lowered.program.events;

    let mut extents: BTreeMap<String, u64> = BTreeMap::new();
    let mut last_use: BTreeMap<String, u64> = BTreeMap::new();
    for (idx, event) in events.iter().enumerate() {
        let (_, reads) = view_window_names(event);
        for name in reads {
            last_use.insert(name.to_owned(), idx as u64);
        }
        if let StringEvent::Buffer(BufferEvent::Acquire { name, extent }) = event {
            extents.insert(name.clone(), u64::from(*extent));
        }
    }

    let mut loans = Vec::new();
    let mut stores_after_borrow = Vec::new();
    let mut seen_borrow = false;

    for (idx, event) in events.iter().enumerate() {
        let i = idx as u64;
        match event {
            StringEvent::Borrow {
                binding,
                buffer,
                range,
            } => {
                seen_borrow = true;
                let (low, high) = match range {
                    None => (0, extents[buffer]),
                    Some((lo, hi)) => (str_operand_u64(lo), str_operand_u64(hi)),
                };
                let through = *last_use.get(binding).unwrap_or(&i);
                loans.push(Loan {
                    buffer: buffer.clone(),
                    view: binding.clone(),
                    from: i,
                    through,
                    low,
                    high,
                });
            }
            StringEvent::Buffer(BufferEvent::Store { name, index, .. }) if seen_borrow => {
                stores_after_borrow.push((name.clone(), i, buf_operand_u64(index)));
            }
            _ => {}
        }
    }

    (loans, stores_after_borrow)
}

#[test]
fn ct08_artifact_is_the_lean_proved_overlap_write_shape() {
    // 1. Derive loans and the post-borrow store from CT08's own fixture.
    let (loans, stores) = derive_loans_and_post_borrow_stores(CT08_SOURCE);
    assert_eq!(loans.len(), 2, "CT08 derives exactly `head` and `tail`");
    assert_eq!(stores.len(), 1, "CT08 has one store while loans are live");
    let (ref buffer, write_at, write_byte) = stores[0];
    assert_eq!(buffer, "store");
    assert_eq!((write_at, write_byte), (9, 1));

    // 2. Pin against the Lean-decided digest.
    let digest = mix_ct08(&loans, buffer, write_at, write_byte);
    assert_eq!(
        digest, CT08_LEAN_OVERLAP_DIGEST,
        "CT08 derived overlap model must match QCore.Ct08OverlapWrite.ct08_overlap_digest"
    );

    // 3. Cross-check transcribed `overlaps` against production `ranges_overlap`.
    for loan in &loans {
        assert_eq!(
            overlaps(loan.low, loan.high, write_byte, write_byte + 1),
            ranges_overlap(
                loan.low as u32,
                loan.high as u32,
                write_byte as u32,
                (write_byte + 1) as u32
            )
        );
    }

    // 4. Transcribed Lean decision: `head` refuses byte 1, `tail` admits it.
    assert!(excluded_store(&loans, buffer, write_at, write_byte));
    assert!(excluded_store(&loans[0..1], buffer, write_at, write_byte));
    assert!(!excluded_store(&loans[1..2], buffer, write_at, write_byte));
    assert!(!excluded_store(&loans, buffer, write_at, 2));

    // 5. Real pipeline agreement (`check_string_program` and `compile_files`).
    let parsed = parse_source_program(CT08_SOURCE).unwrap();
    let typed = elaborate_source(&parsed).unwrap();
    let lowered = lower_source_string(&parsed, &typed, "main").unwrap();
    let core_errs = check_string_program(&lowered.program)
        .expect_err("CT08 must be refused by check_string_program");
    assert_eq!(core_errs[0].code(), "Q078");

    let diagnostics = compile_files(
        &[SourceFile::new("CT08/case.qr", CT08_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT08 must be refused by compile_files");
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        ["Q078"]
    );
    assert!(
        diagnostics[0]
            .message
            .contains("`head` borrows bytes [0, 2) of `store` and this write is inside that range"),
        "unexpected diagnostic: {}",
        diagnostics[0].message
    );

    // 6. Controls: `disjoint.qr` and `no_loan.qr` both admit in Lean model and Rust pipeline.
    for (name, control_source) in [("disjoint.qr", CT08_DISJOINT), ("no_loan.qr", CT08_NO_LOAN)] {
        let (ctrl_loans, ctrl_stores) = derive_loans_and_post_borrow_stores(control_source);
        for (buf, at, byte) in ctrl_stores {
            assert!(
                !excluded_store(&ctrl_loans, &buf, at, byte),
                "CT08 control {name} store at ({at}, {byte}) must be admitted by excludedStore"
            );
        }
        compile_files(
            &[SourceFile::new(name, control_source)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|e| panic!("CT08 control {name} must compile: {e:?}"));
    }
}
