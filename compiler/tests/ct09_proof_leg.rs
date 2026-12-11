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

//! Card `CTP-4` — CT09 case-bound proof leg (route (b): sequential record
//! access-proof binding).
//!
//! Lean side: `proof/QCore/Ct09RecordFields.lean` (over `QCore.SourceRecord`),
//! audited by `proof/AuditCt09RecordFields.lean`.
//!
//! **Scope boundary (`AGGREGATE-CT09-LAYOUT`).** This leg binds the **access
//! proof** only (type formation, total construction, distinct field projection)
//! to `compiler/tests/fixtures/ct/CT09/case.qr`. The C struct **layout** leg
//! remains an executed sanitized native observation, not a proof.

use qcore_compiler::{CheckedSourceModule, CompileOptions, SourceFile, compile_files};
use qcore_core::source_record::{self, FieldType, FieldValue, RecordField, RecordType};
use qcore_core::std_buffer::{BufferEvent, FieldOperand};
use std::collections::BTreeMap;

const CT09_SOURCE: &str = include_str!("fixtures/ct/CT09/case.qr");
const CT09_BAD_FIELD: &str = include_str!("fixtures/ct/CT09/bad_field.qr");

/// `QCore.Ct09RecordFields.ct09_record_digest`, cross-checked against Lean by
/// `compiler/tests/proof_leg_digests.rs`.
const CT09_LEAN_RECORD_DIGEST: u64 = 280867379245354406;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

fn mix_nats(xs: &[u64]) -> u64 {
    xs.iter().fold(DIGEST_SEED, |acc, &x| {
        acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
    })
}

fn mix_str(s: &str) -> u64 {
    let bytes: Vec<u64> = s.bytes().map(u64::from).collect();
    mix_nats(&bytes)
}

fn encode_assignment(assign: &[(String, i32)]) -> u64 {
    let parts: Vec<u64> = assign
        .iter()
        .map(|(k, v)| mix_nats(&[mix_str(k), u64::try_from(*v).expect("non-negative field")]))
        .collect();
    mix_nats(&parts)
}

fn mix_ct09(
    type_name: &str,
    field_names: &[String],
    p_assign: &[(String, i32)],
    q_assign: &[(String, i32)],
) -> u64 {
    let field_hashes: Vec<u64> = field_names.iter().map(|f| mix_str(f)).collect();
    mix_nats(&[
        mix_str(type_name),
        mix_nats(&field_hashes),
        encode_assignment(p_assign),
        encode_assignment(q_assign),
    ])
}

#[test]
fn ct09_artifact_is_the_lean_proved_record_access_shape() {
    // 1. Compile CT09's own fixture through the real pipeline.
    let module = compile_files(
        &[SourceFile::new("CT09/case.qr", CT09_SOURCE)],
        &CompileOptions::default(),
    )
    .expect("CT09 must compile");

    let CheckedSourceModule::StandardBuffer(checked) = &module.checked else {
        panic!("CT09 must check under StandardBuffer");
    };
    let program = &checked.lowered.program;

    // 2. Extract the declared `Point` type and both constructions (`p`, `q`).
    assert_eq!(program.records.len(), 1, "CT09 declares one record type");
    let point = &program.records[0];
    assert_eq!(point.name, "Point");
    let field_names: Vec<String> = point.field_names().map(str::to_owned).collect();
    assert_eq!(field_names, ["x", "y", "weight"]);

    let mut scalars: BTreeMap<String, i32> = BTreeMap::new();
    let mut constructions: BTreeMap<String, Vec<(String, i32)>> = BTreeMap::new();
    let mut projections: Vec<(String, String, String)> = Vec::new();

    for event in &program.events {
        match event {
            BufferEvent::Bind { binding, value } => {
                scalars.insert(binding.clone(), *value);
            }
            BufferEvent::Construct {
                binding,
                type_name,
                fields,
            } => {
                assert_eq!(type_name, "Point");
                let resolved: Vec<(String, i32)> = fields
                    .iter()
                    .map(|(fname, op)| {
                        let v = match op {
                            FieldOperand::Literal(n) => i32::try_from(*n).expect("i32 literal"),
                            FieldOperand::Name(name) => scalars[name],
                            other => panic!("unexpected field operand {other:?}"),
                        };
                        (fname.clone(), v)
                    })
                    .collect();
                constructions.insert(binding.clone(), resolved);
            }
            BufferEvent::Field {
                binding,
                record,
                path,
            } => {
                assert_eq!(path.len(), 1);
                projections.push((binding.clone(), record.clone(), path[0].clone()));
            }
            _ => {}
        }
    }

    let p_assign = &constructions["p"];
    let q_assign = &constructions["q"];

    // 3. Pin the derived record declaration and assignments against Lean.
    let digest = mix_ct09(&point.name, &field_names, p_assign, q_assign);
    assert_eq!(
        digest, CT09_LEAN_RECORD_DIGEST,
        "CT09 derived record model must match QCore.Ct09RecordFields.ct09_record_digest"
    );

    // 4. Drive the production `source_record` checker (`admit_type`, `construct`, `project`)
    //    and verify exact agreement with the Lean theorems.
    source_record::admit_type(point).expect("Point must satisfy admit_type");

    let build = |assign: &[(String, i32)]| {
        let supplied: Vec<(String, FieldValue)> = assign
            .iter()
            .map(|(k, v)| (k.clone(), FieldValue::Scalar(*v)))
            .collect();
        source_record::construct(point, &supplied).expect("construction must succeed")
    };
    let vp = build(p_assign);
    let vq = build(q_assign);

    assert_eq!(vp.scalar("x"), Some(65));
    assert_eq!(vp.scalar("y"), Some(66));
    assert_eq!(vp.scalar("weight"), Some(40));
    assert_eq!(vq.scalar("weight"), Some(9));
    assert_eq!(vq.scalar("x"), Some(1));
    assert_eq!(vq.scalar("y"), Some(2));
    assert_eq!(
        projections,
        vec![
            ("a".into(), "p".into(), "x".into()),
            ("b".into(), "p".into(), "y".into()),
            ("w".into(), "p".into(), "weight".into()),
            ("qw".into(), "q".into(), "weight".into()),
            ("qx".into(), "q".into(), "x".into()),
        ]
    );

    // 5. Controls: undeclared field (`bad_field.qr`), duplicate field type, incomplete construction.
    assert_eq!(vp.scalar("z"), None);
    let bad_diags = compile_files(
        &[SourceFile::new("CT09/bad_field.qr", CT09_BAD_FIELD)],
        &CompileOptions::default(),
    )
    .expect_err("CT09 bad_field.qr must be refused");
    assert_eq!(
        bad_diags
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>(),
        ["Q052", "Q052"]
    );

    let duplicate_point = RecordType {
        name: "Point".into(),
        fields: vec![
            RecordField {
                name: "x".into(),
                field_type: FieldType::I32,
            },
            RecordField {
                name: "x".into(),
                field_type: FieldType::I32,
            },
            RecordField {
                name: "weight".into(),
                field_type: FieldType::I32,
            },
        ],
    };
    assert!(
        source_record::admit_type(&duplicate_point).is_err(),
        "duplicate field name must fail admit_type"
    );
    assert!(
        source_record::construct(
            point,
            &[
                ("x".into(), FieldValue::Scalar(65)),
                ("y".into(), FieldValue::Scalar(66)),
            ]
        )
        .is_err(),
        "incomplete construction must fail construct"
    );
}
