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

//! Card `CTP-4` — CT11 case-bound proof leg (route (b): sequential whole-extent
//! shared-alias exclusion binding).
//!
//! Lean side: `proof/QCore/Ct11SharedAliasWrite.lean` (over
//! `QCore.SlicePermissions` and `QCore.StringConcat`), audited by
//! `proof/AuditCt11SharedAliasWrite.lean`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::std_buffer::{BufferEvent, BufferOperand};
use qcore_core::std_string::{StringEvent, StringOperand, check_string_program, view_window_names};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_std_string::lower_source_string;
use std::collections::BTreeMap;

const CT11_SOURCE: &str = include_str!("fixtures/ct/CT11/case.qr");
const CT11_WRITE_BEFORE_ALIAS: &str = include_str!("fixtures/ct/CT11/write_before_alias.qr");
const CT11_WRITE_AFTER_ALIAS: &str = include_str!("fixtures/ct/CT11/write_after_alias.qr");

/// `QCore.Ct11SharedAliasWrite.ct11_alias_write_digest`, cross-checked against
/// Lean by `compiler/tests/proof_leg_digests.rs`.
const CT11_LEAN_ALIAS_WRITE_DIGEST: u64 = 4479618397913269662;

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

fn mix_ct11(loans: &[Loan], buffer: &str, write_at: u64, byte: u64) -> u64 {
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

/// Transcribes `QCore.StringConcat.excluded`.
fn excluded_whole(loans: &[Loan], buffer: &str, i: u64) -> bool {
    loans
        .iter()
        .any(|loan| loan.buffer == buffer && live_at(loan, i))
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

fn derive_loans_and_stores(source: &str) -> (Vec<Loan>, Vec<(String, u64, u64)>) {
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
    let mut stores = Vec::new();
    for (idx, event) in events.iter().enumerate() {
        let i = idx as u64;
        match event {
            StringEvent::Borrow {
                binding,
                buffer,
                range,
            } => {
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
            StringEvent::Buffer(BufferEvent::Store { name, index, .. }) => {
                stores.push((name.clone(), i, buf_operand_u64(index)));
            }
            _ => {}
        }
    }

    (loans, stores)
}

#[test]
fn ct11_artifact_is_the_lean_proved_shared_alias_write_shape() {
    // 1. Derive loans and stores directly from CT11's own fixture.
    let (loans, stores) = derive_loans_and_stores(CT11_SOURCE);
    assert_eq!(loans.len(), 1, "CT11 derives one whole-extent loan `view`");
    // The third store (`store[0] = 106;`) is at index 4, inside `view`'s window [3, 5].
    let offending: Vec<_> = stores
        .iter()
        .filter(|(buf, at, byte)| excluded_store(&loans, buf, *at, *byte))
        .cloned()
        .collect();
    assert_eq!(offending.len(), 1, "CT11 has exactly one conflicting store");
    let (ref buffer, write_at, write_byte) = offending[0];
    assert_eq!(buffer, "store");
    assert_eq!((write_at, write_byte), (4, 0));

    // 2. Pin against the Lean-decided digest.
    let digest = mix_ct11(&loans, buffer, write_at, write_byte);
    assert_eq!(
        digest, CT11_LEAN_ALIAS_WRITE_DIGEST,
        "CT11 derived model must match QCore.Ct11SharedAliasWrite.ct11_alias_write_digest"
    );

    // 3. Transcribed Lean decisions: range-wise and whole-extent rules agree and refuse.
    assert!(excluded_store(&loans, buffer, write_at, write_byte));
    assert_eq!(
        excluded_store(&loans, buffer, write_at, write_byte),
        excluded_whole(&loans, buffer, write_at)
    );
    assert!(!excluded_store(&loans, "other", write_at, write_byte));

    // 4. Real pipeline agreement (`check_string_program` and `compile_files`).
    let parsed = parse_source_program(CT11_SOURCE).unwrap();
    let typed = elaborate_source(&parsed).unwrap();
    let lowered = lower_source_string(&parsed, &typed, "main").unwrap();
    let core_errs = check_string_program(&lowered.program)
        .expect_err("CT11 must be refused by check_string_program");
    assert_eq!(core_errs[0].code(), "Q078");

    let diagnostics = compile_files(
        &[SourceFile::new("CT11/case.qr", CT11_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT11 must be refused by compile_files");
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
            .contains("this statement would write a byte of `store` while `view` borrows it"),
        "unexpected diagnostic: {}",
        diagnostics[0].message
    );

    // 5. Controls: `write_before_alias.qr` and `write_after_alias.qr` both admit.
    for (name, control_source) in [
        ("write_before_alias.qr", CT11_WRITE_BEFORE_ALIAS),
        ("write_after_alias.qr", CT11_WRITE_AFTER_ALIAS),
    ] {
        let (ctrl_loans, ctrl_stores) = derive_loans_and_stores(control_source);
        for (buf, at, byte) in ctrl_stores {
            assert!(
                !excluded_store(&ctrl_loans, &buf, at, byte),
                "CT11 control {name} store at ({at}, {byte}) must be admitted by excludedStore"
            );
        }
        compile_files(
            &[SourceFile::new(name, control_source)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|e| panic!("CT11 control {name} must compile: {e:?}"));
    }
}
