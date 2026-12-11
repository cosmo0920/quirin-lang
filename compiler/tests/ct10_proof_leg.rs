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

//! Card `CTP-4` — CT10 case-bound proof leg (route (b): bit-field concurrency
//! footprint binding).
//!
//! Lean side: `proof/QCore/Ct10BitfieldWrites.lean` (over
//! `QCore.BitfieldSourceConcurrency` and `QCore.DisjointFootprint`), audited by
//! `proof/AuditCt10BitfieldWrites.lean`.
//!
//! **Explicit premises.** Conditional on `SuccessfulTaskWindow` (all spawns and
//! joins succeed — `CT10-TASK-FAILURE-LIFETIME`) and `DeclaredRecordLayout`.

use qcore_compiler::{CompileOptions, SourceFile, compile_files};
use qcore_core::disjoint_footprint::{
    FieldStorage, FootprintEvent, check_disjoint_footprint_program,
};
use qcore_frontend::frontend::parse_source_program;
use qcore_frontend::source_bitfield_concurrency::lower_source_bitfield_tasks;

const CT10_SOURCE: &str = include_str!("fixtures/ct/CT10/case.qr");
const CT10_ADDRESSABLE: &str = include_str!("fixtures/ct/CT10/addressable.qr");
const CT10_DISTINCT_UNITS: &str = include_str!("fixtures/ct/CT10/distinct_units.qr");

/// `QCore.Ct10BitfieldWrites.ct10_bitfield_digest`, cross-checked against Lean
/// by `compiler/tests/proof_leg_digests.rs`.
const CT10_LEAN_BITFIELD_DIGEST: u64 = 10269183562563513410;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceStorage {
    Field {
        byte_offset: u64,
        byte_size: u64,
    },
    Bits {
        unit: u64,
        bit_offset: u64,
        bit_width: u64,
        byte_offset: u64,
        byte_size: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WorkerWrite {
    spawn: u64,
    join: u64,
    storage: SourceStorage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Disjoint,
    RefusedSharedBitfieldUnit,
    RefusedOverlappingBytes,
}

fn mix_nats(xs: &[u64]) -> u64 {
    xs.iter().fold(DIGEST_SEED, |acc, &x| {
        acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
    })
}

fn encode_write(w: WorkerWrite) -> u64 {
    let mut parts = vec![w.spawn, w.join];
    match w.storage {
        SourceStorage::Field {
            byte_offset,
            byte_size,
        } => {
            parts.extend_from_slice(&[0, byte_offset, byte_size]);
        }
        SourceStorage::Bits {
            unit,
            bit_offset,
            bit_width,
            byte_offset,
            byte_size,
        } => {
            parts.extend_from_slice(&[1, unit, bit_offset, bit_width, byte_offset, byte_size]);
        }
    }
    mix_nats(&parts)
}

fn mix_ct10(left: WorkerWrite, right: WorkerWrite) -> u64 {
    mix_nats(&[encode_write(left), encode_write(right)])
}

/// Transcribes `QCore.BitfieldSourceConcurrency.sourceDecision`.
fn source_decision(left: WorkerWrite, right: WorkerWrite) -> Option<Decision> {
    if !(left.spawn < right.join && right.spawn < left.join) {
        return None;
    }
    let (l_off, l_sz, l_unit) = match left.storage {
        SourceStorage::Field {
            byte_offset,
            byte_size,
        } => (byte_offset, byte_size, None),
        SourceStorage::Bits {
            unit,
            byte_offset,
            byte_size,
            ..
        } => (byte_offset, byte_size, Some(unit)),
    };
    let (r_off, r_sz, r_unit) = match right.storage {
        SourceStorage::Field {
            byte_offset,
            byte_size,
        } => (byte_offset, byte_size, None),
        SourceStorage::Bits {
            unit,
            byte_offset,
            byte_size,
            ..
        } => (byte_offset, byte_size, Some(unit)),
    };
    if let (Some(lu), Some(ru)) = (l_unit, r_unit)
        && lu == ru
    {
        return Some(Decision::RefusedSharedBitfieldUnit);
    }
    if l_off + l_sz <= r_off || r_off + r_sz <= l_off {
        Some(Decision::Disjoint)
    } else {
        Some(Decision::RefusedOverlappingBytes)
    }
}

/// Derive the two `WorkerWrite`s directly from the lowered `FootprintProgram`
/// of a bit-field concurrency fixture.
fn derive_worker_writes(source: &str) -> (WorkerWrite, WorkerWrite) {
    let parsed = parse_source_program(source).expect("fixture must parse");
    let lowered = lower_source_bitfield_tasks(&parsed, "main")
        .expect("fixture must lower on bitfield concurrency");
    assert_eq!(lowered.writes.len(), 2, "two worker writes expected");
    assert_eq!(
        lowered.program.layout_contracts.len(),
        1,
        "one record layout expected"
    );
    let layout = &lowered.program.layout_contracts[0];

    let mut derived_fields = Vec::new();
    for event in &lowered.program.events {
        if let FootprintEvent::DeriveField { field, .. } = event {
            let fl = layout
                .fields
                .iter()
                .find(|entry| entry.field == *field)
                .expect("derived field must exist in layout");
            let storage = match fl.storage {
                FieldStorage::Addressable => SourceStorage::Field {
                    byte_offset: u64::from(fl.byte_offset),
                    byte_size: u64::from(fl.byte_size),
                },
                FieldStorage::BitfieldUnit {
                    unit,
                    bit_offset,
                    bit_width,
                } => SourceStorage::Bits {
                    unit: u64::from(unit),
                    bit_offset: u64::from(bit_offset),
                    bit_width: u64::from(bit_width),
                    byte_offset: u64::from(fl.byte_offset),
                    byte_size: u64::from(fl.byte_size),
                },
            };
            derived_fields.push(storage);
        }
    }
    assert_eq!(derived_fields.len(), 2, "two derived fields expected");
    (
        WorkerWrite {
            spawn: 0,
            join: 2,
            storage: derived_fields[0],
        },
        WorkerWrite {
            spawn: 1,
            join: 3,
            storage: derived_fields[1],
        },
    )
}

#[test]
fn ct10_artifact_is_the_lean_proved_bitfield_conflict_shape() {
    // 1. Derive CT10's two worker writes directly from `CT10/case.qr`.
    let (left, right) = derive_worker_writes(CT10_SOURCE);
    let digest = mix_ct10(left, right);
    assert_eq!(
        digest, CT10_LEAN_BITFIELD_DIGEST,
        "CT10 derived bitfield writes must match QCore.Ct10BitfieldWrites.ct10_bitfield_digest"
    );

    // 2. Transcribed Lean decision: refused as `SharedBitfieldUnit`.
    assert_eq!(
        source_decision(left, right),
        Some(Decision::RefusedSharedBitfieldUnit)
    );

    // 3. Real pipeline agreement (`check_footprint_program` and `compile_files`).
    let parsed = parse_source_program(CT10_SOURCE).unwrap();
    let lowered = lower_source_bitfield_tasks(&parsed, "main").unwrap();
    let fp_errs = check_disjoint_footprint_program(&lowered.program)
        .expect_err("CT10 must be refused by check_disjoint_footprint_program");
    assert_eq!(fp_errs[0].code(), "Q661");

    let diagnostics = compile_files(
        &[SourceFile::new("CT10/case.qr", CT10_SOURCE)],
        &CompileOptions::default(),
    )
    .expect_err("CT10 must be refused by compile_files");
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        ["Q661"]
    );
    assert!(diagnostics[0].message.contains("SharedBitfieldUnit"));

    // 4. Controls: `addressable.qr`, `distinct_units.qr`, and sequentialized window.
    for (name, control_source) in [
        ("addressable.qr", CT10_ADDRESSABLE),
        ("distinct_units.qr", CT10_DISTINCT_UNITS),
    ] {
        let (cl, cr) = derive_worker_writes(control_source);
        assert_eq!(
            source_decision(cl, cr),
            Some(Decision::Disjoint),
            "CT10 control {name} must decide Disjoint in Lean model"
        );
        compile_files(
            &[SourceFile::new(name, control_source)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|e| panic!("CT10 control {name} must compile: {e:?}"));
    }

    assert_eq!(
        source_decision(
            WorkerWrite {
                spawn: 0,
                join: 1,
                storage: left.storage,
            },
            WorkerWrite {
                spawn: 2,
                join: 3,
                storage: right.storage,
            }
        ),
        None,
        "sequentialized writes must not be a concurrent question"
    );
}
