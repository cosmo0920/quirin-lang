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

//! Conformance suite for card `W48-QR-FFI-ROUTE-SCOPE`:
//! `source.ffi.v1` enforces its flat single-entry scope and helper discipline
//! fail-closed — refusing missing `#import std.ffi.unsafe;` (`Q032`),
//! uncalled/cyclic/unmodeled helper functions (`Q026`), and foreign-route
//! statements from task, mutex, epoch, buffer, branch, loop, and value routes
//! (`Q026`) — while admitting a single flat entry FFI module under the
//! `unsafe-ffi` assumption.

use std::collections::BTreeMap;

use qcore_core::ffi::{
    CFieldFact, CFieldShape, CStructFacts, CheckedStruct, FfiAssumption, ListedField,
    ListedFieldType, PROFILE as FFI_PROFILE, check_ffi_program,
};
use qcore_core::scalar_types::{PointerWidth, RecordedTarget, ScalarType};
use qcore_frontend::frontend::{SemanticPass, elaborate_source, parse_source_program};
use qcore_frontend::module_imports::check_source_imports;
use qcore_frontend::source_ffi::{has_source_ffi, imported_structs, lower_source_ffi};

const FFI_HEADER_DECL: &str = r#"
struct! {
    type QrHeader = c"struct qr_header" from "qr_header.h";
    fields { len: u32, flags: u8 }
}
"#;

fn recorded_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: PointerWidth::W64,
        triple: "x86_64-unknown-linux-gnu".to_owned(),
        compiler: "clang-test".to_owned(),
    }
}

fn checked_qr_header() -> CheckedStruct {
    CheckedStruct {
        name: "QrHeader".to_owned(),
        tag: "qr_header".to_owned(),
        header: "qr_header.h".to_owned(),
        listed: vec![
            ListedField {
                name: "len".to_owned(),
                ty: ListedFieldType::Scalar(ScalarType::U32),
                offset: 0,
                canonical_type: "unsigned int".to_owned(),
            },
            ListedField {
                name: "flags".to_owned(),
                ty: ListedFieldType::Scalar(ScalarType::U8),
                offset: 4,
                canonical_type: "unsigned char".to_owned(),
            },
        ],
        opaque: vec!["reserved".to_owned()],
        facts: CStructFacts {
            tag: "qr_header".to_owned(),
            size: 8,
            align: 4,
            fields: vec![
                CFieldFact {
                    name: "len".to_owned(),
                    offset: 0,
                    written_type: "uint32_t".to_owned(),
                    canonical_type: "unsigned int".to_owned(),
                    scalars: vec![ScalarType::U32],
                    shape: CFieldShape::ScalarOrOpaque,
                },
                CFieldFact {
                    name: "flags".to_owned(),
                    offset: 4,
                    written_type: "uint8_t".to_owned(),
                    canonical_type: "unsigned char".to_owned(),
                    scalars: vec![ScalarType::U8],
                    shape: CFieldShape::ScalarOrOpaque,
                },
            ],
            header: "qr_header.h".to_owned(),
            header_path: "qr_header.h".to_owned(),
            header_directory: ".".to_owned(),
            header_sha256: "0000000000000000000000000000000000000000000000000000000000000000"
                .to_owned(),
            compiler: "clang-test".to_owned(),
            triple: "x86_64-unknown-linux-gnu".to_owned(),
            packed: false,
        },
    }
}

// ============================================================================
// Negative fail-closed controls: import gate, helpers, and foreign-route forms
// ============================================================================

#[test]
fn missing_ffi_unsafe_import_rejected_with_q032() {
    let source = format!(
        "{FFI_HEADER_DECL}
         fn main() -> unit {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             let n = h.len;
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses as valid syntax");
    assert!(
        has_source_ffi(&parsed),
        "module declaring `struct!` must select `source.ffi.v1`"
    );
    let errors = check_source_imports(&parsed)
        .expect_err("declaring `struct!` without `#import std.ffi.unsafe;` must refuse");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q032" && d.pass == SemanticPass::UncheckedLinkage),
        "expected Q032 UncheckedLinkage refusal, got {errors:?}"
    );
}

#[test]
fn uncalled_helper_function_rejected_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; {FFI_HEADER_DECL}
         fn orphan_helper(h: QrHeader) -> u32 {{
             let n = h.len;
             return n;
         }}
         fn main() -> unit {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             let n = h.len;
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let lowered = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect("lowers with uncalled helper");
    let errors = check_ffi_program(&lowered.program)
        .expect_err("uncalled helper function must be rejected fail-closed");
    assert!(
        errors
            .iter()
            .any(|e| e.code == "Q026" && e.message.contains("never called")),
        "expected Q026 uncalled-helper refusal, got {errors:?}"
    );
}

#[test]
fn recursive_helper_function_rejected_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; {FFI_HEADER_DECL}
         fn spin(h: QrHeader) -> QrHeader {{
             let next = spin(h);
             return next;
         }}
         fn main() -> unit {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             let out = spin(h);
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let lowered = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect("lowers");
    let errors = check_ffi_program(&lowered.program)
        .expect_err("recursive helper function must be rejected fail-closed");
    assert!(
        errors
            .iter()
            .any(|e| e.code == "Q026" && e.message.contains("acyclic")),
        "expected Q026 cyclic-helper refusal, got {errors:?}"
    );
}

#[test]
fn helper_with_pointer_parameter_rejected_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; {FFI_HEADER_DECL}
         fn bad_helper(p: ptr<const, QrHeader>) -> unit {{
             return;
         }}
         fn main() -> unit {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("helper with pointer parameter must be rejected fail-closed");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal, got {errors:?}"
    );
}

#[test]
fn parameterized_or_non_unit_entry_rejected_fail_closed() {
    let with_param = format!(
        "#import std.ffi.unsafe; {FFI_HEADER_DECL}
         fn main(x: u32) -> unit {{
             return;
         }}"
    );
    let parsed = parse_source_program(&with_param).expect("parses");
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("entry with parameter must be rejected fail-closed");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 refusal for parameterized entry, got {errors:?}"
    );

    let non_unit = format!(
        "#import std.ffi.unsafe; {FFI_HEADER_DECL}
         fn main() -> u32 {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             let n = h.len;
             return n;
         }}"
    );
    let parsed = parse_source_program(&non_unit).expect("parses");
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("entry returning non-unit must be rejected fail-closed");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 refusal for non-unit entry, got {errors:?}"
    );
}

#[test]
fn task_statements_in_ffi_module_rejected_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.concurrency; concurrency checked; {FFI_HEADER_DECL}
         fn worker() -> unit {{ return; }}
         fn main() -> unit effects {{ throws<SpawnError>, spawn, join, may_block }} {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope s {{
                 let handle = spawn s worker()?;
                 join move handle?;
             }}
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("task statements and concurrency profile must be rejected on source.ffi.v1");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal for task statements, got {errors:?}"
    );
}

#[test]
fn mutex_statements_in_ffi_module_rejected_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.concurrency; {FFI_HEADER_DECL}
         fn main() -> unit {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope s {{
                 let buf = protected 4;
                 let m = mutex guards buf;
                 with lock m as g {{ open g; write buf with g; close g; }}
             }}
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("mutex lock/close statements must be rejected on source.ffi.v1");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal for mutex statements, got {errors:?}"
    );
}

#[test]
fn epoch_statements_in_ffi_module_rejected_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.concurrency; {FFI_HEADER_DECL}
         fn main() -> unit {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope e epoch {{
                 let page = share 4096;
                 bound 65536 effort 1000;
                 overhead scope 512 thread 128;
                 thread scope reader {{
                     read page;
                     peak 3072;
                     effort 10;
                     credit 8192 effort 100;
                     retained 256;
                     join(move);
                 }}
             }}
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("epoch statements must be rejected on source.ffi.v1");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal for epoch statements, got {errors:?}"
    );
}

#[test]
fn buffer_statements_in_ffi_module_rejected_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.buffer; {FFI_HEADER_DECL}
         fn main() -> unit {{
             let b = bytes(8);
             let v = b[0];
             drop b;
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("buffer indexing and drop statements must be rejected on source.ffi.v1");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal for buffer statements, got {errors:?}"
    );
}

#[test]
fn branch_loop_and_value_statements_in_ffi_module_rejected_fail_closed() {
    let cases = [
        (
            "value literal binding",
            format!(
                "#import std.ffi.unsafe; {FFI_HEADER_DECL}
                 fn main() -> unit {{
                     let x = 42;
                     return;
                 }}"
            ),
        ),
        (
            "branch statement",
            format!(
                "#import std.ffi.unsafe; {FFI_HEADER_DECL}
                 fn main() -> unit {{
                     let h = QrHeader {{ len: 4, flags: 1 }};
                     if (true) {{
                         let n = h.len;
                     }}
                     return;
                 }}"
            ),
        ),
        (
            "loop statement",
            format!(
                "#import std.ffi.unsafe; {FFI_HEADER_DECL}
                 fn main() -> unit {{
                     let h = QrHeader {{ len: 4, flags: 1 }};
                     while (false) invariant true bound 1 {{
                         let n = h.len;
                     }}
                     return;
                 }}"
            ),
        ),
        (
            "native record declaration",
            format!(
                "#import std.ffi.unsafe; {FFI_HEADER_DECL}
                 type NativeRec {{ a: u32 }}
                 fn main() -> unit {{
                     let h = QrHeader {{ len: 4, flags: 1 }};
                     return;
                 }}"
            ),
        ),
    ];

    for (label, source) in cases {
        let parsed = parse_source_program(&source).expect("parses");
        assert!(
            has_source_ffi(&parsed),
            "{label}: must select source.ffi.v1"
        );
        check_source_imports(&parsed).expect("imports resolve");
        let typed = elaborate_source(&parsed).expect("elaborates");
        let errors = lower_source_ffi(
            &parsed,
            &typed,
            "main",
            vec![checked_qr_header()],
            BTreeMap::new(),
            &recorded_target(),
        )
        .expect_err(&format!("{label} must be rejected on source.ffi.v1"));
        assert!(
            errors
                .iter()
                .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
            "{label}: expected Q026 ExternCall refusal, got {errors:?}"
        );
    }
}

// ============================================================================
// Positive controls: admitted flat single-entry FFI module under unsafe-ffi
// ============================================================================

#[test]
fn single_flat_entry_ffi_module_succeeds_under_unsafe_ffi_assumption() {
    let source = format!(
        "#import std.ffi.unsafe; {FFI_HEADER_DECL}
         fn main() -> unit effects {{ mut }} {{
             let mut h = QrHeader {{ len: 4, flags: 1 }};
             let n = h.len;
             h.len = n;
             let copy_h = h;
             let f = copy_h.flags;
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    let imports = check_source_imports(&parsed).expect("imports resolve");
    assert!(imports.ffi());
    let structs = imported_structs(&parsed).expect("imported struct parses");
    assert_eq!(structs.len(), 1);
    assert_eq!(structs[0].0.name, "QrHeader");

    let typed = elaborate_source(&parsed).expect("elaborates");
    let lowered = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect("single flat entry FFI module must lower");
    assert!(lowered.program.functions.is_empty());

    let cert = check_ffi_program(&lowered.program)
        .expect("single flat entry FFI module must pass check_ffi_program");
    assert_eq!(cert.profile, FFI_PROFILE);
    assert_eq!(cert.entry, "main");
    assert!(cert.helpers.is_empty());
    assert!(
        cert.assumptions
            .iter()
            .any(|a| matches!(a, FfiAssumption::UnsafeFfi { .. })),
        "FFI certificate must carry the unsafe-ffi assumption, got {:?}",
        cert.assumptions
    );
}

#[test]
fn called_acyclic_value_helper_succeeds_under_unsafe_ffi_assumption() {
    let source = format!(
        "#import std.ffi.unsafe; {FFI_HEADER_DECL}
         fn read_len(h: QrHeader) -> u32 {{
             let n = h.len;
             return n;
         }}
         fn main() -> unit {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             let n = read_len(h);
             return;
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");
    let lowered = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect("called acyclic value helper must lower");
    assert_eq!(lowered.program.functions.len(), 1);

    let cert = check_ffi_program(&lowered.program)
        .expect("called acyclic value helper must pass check_ffi_program");
    assert_eq!(cert.profile, FFI_PROFILE);
    assert_eq!(cert.helpers.len(), 1);
    assert!(
        cert.assumptions
            .iter()
            .any(|a| matches!(a, FfiAssumption::UnsafeFfi { .. })),
        "FFI certificate must carry the unsafe-ffi assumption, got {:?}",
        cert.assumptions
    );
}
