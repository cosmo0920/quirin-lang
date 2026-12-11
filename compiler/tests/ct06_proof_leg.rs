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

//! Card `CTP-4` — CT06 case-bound proof leg (route (b): sequential loan-window
//! binding).
//!
//! Lean side: `proof/QCore/Ct06AliasIdentity.lean` (over `QCore.SlicePermissions`),
//! audited by `proof/AuditCt06AliasIdentity.lean`.
//!
//! Binds `compiler/tests/fixtures/ct/CT06/case.qr` through the real frontend
//! lowering (`parse_source_program` -> `lower_source_string`), extracts the
//! loan records (`view` and its slice copy `same`) and release site (`drop
//! store`), recomputes the Lean-proved digest `ct06_loan_digest`, checks the
//! transcribed `excludedRelease` decision procedure, asserts agreement with
//! `compile_files` / `check_string_program` (`Q078` naming `same`), and runs
//! the attribution (`no_copy.qr`) and boundary (`copy_read_first.qr`) controls.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::std_buffer::BufferEvent;
use qcore_core::std_string::{StringEvent, StringOperand, check_string_program, view_window_names};
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_std_string::lower_source_string;
use std::collections::BTreeMap;

const CT06_SOURCE: &str = include_str!("fixtures/ct/CT06/case.qr");
const CT06_NO_COPY: &str = include_str!("fixtures/ct/CT06/no_copy.qr");
const CT06_COPY_READ_FIRST: &str = include_str!("fixtures/ct/CT06/copy_read_first.qr");

/// `QCore.Ct06AliasIdentity.ct06_loan_digest`, cross-checked against Lean by
/// `compiler/tests/proof_leg_digests.rs`.
const CT06_LEAN_LOAN_DIGEST: u64 = 9374005684968226711;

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

fn mix_ct06(loans: &[Loan], buffer: &str, release_at: u64) -> u64 {
    let mut parts: Vec<u64> = loans.iter().map(encode_loan).collect();
    parts.push(mix_str(buffer));
    parts.push(release_at);
    mix_nats(&parts)
}

/// Transcribes `QCore.SlicePermissions.liveAt`.
fn live_at(loan: &Loan, i: u64) -> bool {
    loan.from <= i && i <= loan.through
}

/// Transcribes `QCore.SlicePermissions.excludedRelease`.
fn excluded_release(loans: &[Loan], buffer: &str, i: u64) -> bool {
    loans
        .iter()
        .any(|loan| loan.buffer == buffer && live_at(loan, i))
}

fn operand_u64(op: &StringOperand) -> u64 {
    match op {
        StringOperand::Literal(v) => u64::try_from(*v).expect("non-negative bound"),
        StringOperand::Scalar(name) => panic!("unexpected symbolic bound `{name}`"),
    }
}

/// Derive loan records and the first `drop` site directly from the lowered
/// `StringProgram` of a fixture.
fn derive_loans_and_release(source: &str) -> (Vec<Loan>, (String, u64)) {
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

    let mut view_origin: BTreeMap<String, (String, u64, u64)> = BTreeMap::new();
    let mut loans = Vec::new();
    let mut release = None;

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
                    Some((lo, hi)) => (operand_u64(lo), operand_u64(hi)),
                };
                let through = *last_use.get(binding).unwrap_or(&i);
                view_origin.insert(binding.clone(), (buffer.clone(), low, high));
                loans.push(Loan {
                    buffer: buffer.clone(),
                    view: binding.clone(),
                    from: i,
                    through,
                    low,
                    high,
                });
            }
            StringEvent::Slice {
                binding,
                name,
                low,
                high,
            } => {
                if let Some((buffer, base_low, _)) = view_origin.get(name).cloned() {
                    let slice_low = base_low + operand_u64(low);
                    let slice_high = base_low + operand_u64(high);
                    let through = *last_use.get(binding).unwrap_or(&i);
                    view_origin.insert(binding.clone(), (buffer.clone(), slice_low, slice_high));
                    loans.push(Loan {
                        buffer,
                        view: binding.clone(),
                        from: i,
                        through,
                        low: slice_low,
                        high: slice_high,
                    });
                }
            }
            StringEvent::Buffer(BufferEvent::Release { name }) if release.is_none() => {
                release = Some((name.clone(), i));
            }
            _ => {}
        }
    }

    (loans, release.expect("fixture must contain a buffer drop"))
}

#[test]
fn ct06_artifact_is_the_lean_proved_alias_identity_shape() {
    // 1. Derive loans and release directly from CT06's own fixture.
    let (loans, (buffer, release_at)) = derive_loans_and_release(CT06_SOURCE);
    assert_eq!(loans.len(), 2, "CT06 derives exactly `view` and `same`");
    assert_eq!(buffer, "store");
    assert_eq!(release_at, 6);

    // 2. Pin the derived model object against the Lean-decided digest.
    let digest = mix_ct06(&loans, &buffer, release_at);
    assert_eq!(
        digest, CT06_LEAN_LOAN_DIGEST,
        "CT06 derived loan model must match QCore.Ct06AliasIdentity.ct06_loan_digest"
    );

    // 3. Transcribed Lean decision procedure: `same` blocks release, `view` alone does not.
    assert!(
        excluded_release(&loans, &buffer, release_at),
        "combined loans must refuse drop store"
    );
    assert!(
        excluded_release(&loans[1..2], &buffer, release_at),
        "alias copy `same` alone must refuse drop store"
    );
    assert!(
        !excluded_release(&loans[0..1], &buffer, release_at),
        "original `view` alone already ended before index 6"
    );
    assert!(
        !excluded_release(&loans, "other", release_at),
        "loans constrain only their own buffer"
    );

    // 4. Agreement with the real pipeline (`check_string_program` and `compile_files`).
    let parsed = parse_source_program(CT06_SOURCE).unwrap();
    let typed = elaborate_source(&parsed).unwrap();
    let lowered = lower_source_string(&parsed, &typed, "main").unwrap();
    let core_errs = check_string_program(&lowered.program)
        .expect_err("CT06 must be refused by check_string_program");
    assert_eq!(core_errs[0].code(), "Q078");

    let diagnostics = compile_files(
        &[SourceFile::new("CT06/case.qr", CT06_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT06 must be refused by compile_files");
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
            .contains("this statement would release `store` while `same` borrows it"),
        "refusal must attribute to the alias copy `same`: {}",
        diagnostics[0].message
    );

    // 5. Controls: `no_copy.qr` and `copy_read_first.qr` both admit in Lean model and Rust pipeline.
    for (name, control_source) in [
        ("no_copy.qr", CT06_NO_COPY),
        ("copy_read_first.qr", CT06_COPY_READ_FIRST),
    ] {
        let (ctrl_loans, (ctrl_buf, ctrl_rel)) = derive_loans_and_release(control_source);
        assert!(
            !excluded_release(&ctrl_loans, &ctrl_buf, ctrl_rel),
            "CT06 control {name} must be admitted by excludedRelease"
        );
        compile_files(
            &[SourceFile::new(name, control_source)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|e| panic!("CT06 control {name} must compile: {e:?}"));
    }
}
