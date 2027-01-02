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

//! Conformance suite for card `W48-QR-TASK-FFI-STRUCT-WORKER`:
//! an imported C struct (`struct!`, `source.ffi.v1`) is refused fail-closed as
//! a `.qr` task worker parameter, return value, or closure capture, whereas
//! native `.qr` scalar, owned-buffer, and native-record task workers succeed.

use std::collections::BTreeMap;

use qcore_core::ffi::{CFieldFact, CFieldShape, CStructFacts, CheckedStruct, ListedField, ListedFieldType};
use qcore_core::scalar_types::{PointerWidth, RecordedTarget, ScalarType};
use qcore_core::scoped_tasks::TaskOutcome;
use qcore_core::task_execution::{
    CheckedTaskModule, TaskExecutionScript, check_task_module, execute_task_module,
};
use qcore_frontend::frontend::{SemanticPass, elaborate_source, parse_source_program};
use qcore_frontend::module_imports::check_source_imports;
use qcore_frontend::source_ffi::{has_source_ffi, imported_structs, lower_source_ffi};
use qcore_frontend::source_tasks::{has_source_tasks, lower_source_tasks};

const FFI_HEADER_DECL: &str = r#"
struct! {
    type QrHeader = c"struct qr_header" from "qr_header.h";
    fields { len: u32, flags: u8 }
}
"#;

const TASK_EFFECTS: &str = "effects { throws<SpawnError>, spawn, join, may_block }";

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

fn check_native_task_module(source: &str) -> Result<CheckedTaskModule, String> {
    let parsed = parse_source_program(source).map_err(|e| e.to_string())?;
    check_source_imports(&parsed).map_err(|e| format!("{e:?}"))?;
    let typed = elaborate_source(&parsed).map_err(|e| format!("{e:?}"))?;
    let lowered = lower_source_tasks(&parsed, &typed, "main").map_err(|e| format!("{e:?}"))?;
    check_task_module(&lowered).map_err(|e| format!("{e:?}"))
}

// ============================================================================
// Negative fail-closed controls: imported C structs at task worker boundaries
// ============================================================================

#[test]
fn imported_ffi_struct_task_module_selects_ffi_route_ahead_of_tasks() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.concurrency; concurrency checked; {FFI_HEADER_DECL}
         fn worker(h: QrHeader) -> u32 {{ let v = h.len; return v; }}
         fn main() -> u32 {TASK_EFFECTS} {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope s {{
                 let handle = spawn s worker(copy h)?;
                 let r = join move handle?;
                 return r;
             }}
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses as valid syntax");
    assert!(
        has_source_ffi(&parsed),
        "module declaring `struct!` must select `source.ffi.v1` ahead of task routes"
    );
    assert!(
        has_source_tasks(&parsed),
        "module also contains task forms"
    );
    let imports = check_source_imports(&parsed).expect("both required imports are present");
    assert!(imports.ffi());
    assert!(imports.concurrency());
    let structs = imported_structs(&parsed).expect("imported struct declaration parses");
    assert_eq!(structs.len(), 1);
    assert_eq!(structs[0].0.name, "QrHeader");
}

#[test]
fn imported_ffi_struct_without_unsafe_import_refused_by_import_gate() {
    let source = format!(
        "#import std.concurrency; concurrency checked; {FFI_HEADER_DECL}
         fn worker(h: QrHeader) -> u32 {{ let v = h.len; return v; }}
         fn main() -> u32 {TASK_EFFECTS} {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope s {{
                 let handle = spawn s worker(copy h)?;
                 let r = join move handle?;
                 return r;
             }}
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    let errors = check_source_imports(&parsed).expect_err("missing std.ffi.unsafe must refuse");
    assert!(
        errors
            .iter()
            .any(|d| d.code == "Q032" && d.pass == SemanticPass::UncheckedLinkage),
        "expected Q032 UncheckedLinkage refusal, got {errors:?}"
    );
}

#[test]
fn imported_ffi_struct_passed_to_task_worker_refused_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.concurrency; concurrency checked; {FFI_HEADER_DECL}
         fn worker(h: QrHeader) -> u32 {{ let v = h.len; return v; }}
         fn main() -> u32 {TASK_EFFECTS} {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope s {{
                 let handle = spawn s worker(copy h)?;
                 let r = join move handle?;
                 return r;
             }}
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");

    // 1. `source.ffi.v1` refuses tasks (`Q026`).
    let ffi_errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("source.ffi.v1 must refuse task statements and concurrency profile");
    assert!(
        ffi_errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal on source.ffi.v1, got {ffi_errors:?}"
    );

    // 2. Direct `lower_source_tasks` also refuses `DeclarationKind::ImportedStruct` (`Q500`).
    let task_error = lower_source_tasks(&parsed, &typed, "main")
        .expect_err("source_tasks must refuse imported C struct declaration fail-closed");
    assert_eq!(task_error[0].code, "Q500");
    assert_eq!(task_error[0].pass, SemanticPass::CEmission);
}

#[test]
fn imported_ffi_struct_returned_from_task_worker_refused_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.concurrency; concurrency checked; {FFI_HEADER_DECL}
         fn worker(x: u32) -> QrHeader {{
             let h = QrHeader {{ len: x, flags: 1 }};
             return h;
         }}
         fn main() -> u32 {TASK_EFFECTS} {{
             let x: u32 = 4;
             thread scope s {{
                 let handle = spawn s worker(copy x)?;
                 let h = join move handle?;
                 let v = h.len;
                 return v;
             }}
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");

    // 1. `source.ffi.v1` refuses tasks (`Q026`).
    let ffi_errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("source.ffi.v1 must refuse returning imported C struct from task worker");
    assert!(
        ffi_errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal on source.ffi.v1, got {ffi_errors:?}"
    );

    // 2. Direct `lower_source_tasks` also refuses `DeclarationKind::ImportedStruct` (`Q500`).
    let task_error = lower_source_tasks(&parsed, &typed, "main")
        .expect_err("source_tasks must refuse returning imported C struct fail-closed");
    assert_eq!(task_error[0].code, "Q500");
    assert_eq!(task_error[0].pass, SemanticPass::CEmission);
}

#[test]
fn closure_capturing_imported_ffi_struct_refused_fail_closed() {
    let source = format!(
        "#import std.ffi.unsafe; #import std.concurrency; concurrency checked; {FFI_HEADER_DECL}
         fn main() -> u32 {TASK_EFFECTS} {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope s {{
                 let handle = spawn s |copy h| -> u32 {{
                     let v = h.len;
                     return v;
                 }}?;
                 let r = join move handle?;
                 return r;
             }}
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(has_source_ffi(&parsed));
    assert_eq!(
        parsed.closures().len(),
        1,
        "closure spawn must be recognized so the driver refuses it with Q600 on source.ffi.v1"
    );
    check_source_imports(&parsed).expect("imports resolve");
    let typed = elaborate_source(&parsed).expect("elaborates");

    let ffi_errors = lower_source_ffi(
        &parsed,
        &typed,
        "main",
        vec![checked_qr_header()],
        BTreeMap::new(),
        &recorded_target(),
    )
    .expect_err("source.ffi.v1 must refuse closure capturing imported C struct");
    assert!(
        ffi_errors
            .iter()
            .any(|d| d.code == "Q026" && d.pass == SemanticPass::ExternCall),
        "expected Q026 ExternCall refusal, got {ffi_errors:?}"
    );

    let task_error = lower_source_tasks(&parsed, &typed, "main")
        .expect_err("source_tasks must refuse closure over imported C struct fail-closed");
    assert_eq!(task_error[0].code, "Q500");
    assert_eq!(task_error[0].pass, SemanticPass::CEmission);
}

#[test]
fn undeclared_ffi_struct_type_at_worker_boundary_refused_fail_closed() {
    let param_source = format!(
        "#import std.concurrency; concurrency checked;
         fn worker(h: QrHeader) -> i32 {{ return 0; }}
         fn main() -> i32 {TASK_EFFECTS} {{
             let x: i32 = 1;
             thread scope s {{
                 let handle = spawn s worker(copy x)?;
                 let r = join move handle?;
                 return r;
             }}
         }}"
    );
    let return_source = format!(
        "#import std.concurrency; concurrency checked;
         fn worker(x: i32) -> QrHeader {{ return x; }}
         fn main() -> i32 {TASK_EFFECTS} {{
             let x: i32 = 1;
             thread scope s {{
                 let handle = spawn s worker(copy x)?;
                 let _r = join move handle?;
                 return 0;
             }}
         }}"
    );
    assert!(
        check_native_task_module(&param_source).is_err(),
        "undeclared C struct type at worker parameter must refuse fail-closed"
    );
    assert!(
        check_native_task_module(&return_source).is_err(),
        "undeclared C struct type at worker return must refuse fail-closed"
    );
}

// ============================================================================
// Positive controls: native `.qr` scalar, owned-buffer, and record task workers
// ============================================================================

#[test]
fn native_qr_scalar_task_worker_succeeds() {
    let source = format!(
        "#import std.concurrency; concurrency checked;
         fn worker(x: i32) -> i32 {{ return x; }}
         fn main() -> i32 {TASK_EFFECTS} {{
             let x: i32 = -7;
             thread scope s {{
                 let handle = spawn s worker(copy x)?;
                 let r = join move handle?;
                 return r;
             }}
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(!has_source_ffi(&parsed));
    assert!(has_source_tasks(&parsed));

    let module = check_native_task_module(&source).expect("native scalar task worker checks");
    let result = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true],
            allocation_outcomes: vec![],
            join_outcomes: vec![],
        },
    )
    .expect("native scalar task worker executes");
    assert_eq!(result.root_outcome, TaskOutcome::I32(-7));
}

#[test]
fn native_qr_owned_buffer_task_worker_succeeds() {
    let source = "#import std.concurrency; concurrency checked;
         fn worker(buf: own<Buffer> use one) -> own<Buffer> { return move buf; }
         fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
             let buf = qcore_buffer_new(42)?;
             thread scope s {
                 match spawn s worker(move buf) {
                     Result::Ok { value: handle } => {
                         let returned = join move handle?;
                         let v = qcore_buffer_read(returned);
                         drop returned;
                         return v;
                     }
                     Result::Err { error: e } => {
                         let v = qcore_buffer_read(buf);
                         drop buf;
                         return v;
                     }
                 }
             }
         }";
    let parsed = parse_source_program(source).expect("parses");
    assert!(!has_source_ffi(&parsed));
    assert!(has_source_tasks(&parsed));

    let module = check_native_task_module(source).expect("native owned-buffer task worker checks");
    for spawn_ok in [true, false] {
        let result = execute_task_module(
            &module,
            &TaskExecutionScript {
                spawn_outcomes: vec![spawn_ok],
                allocation_outcomes: vec![true],
                join_outcomes: vec![],
            },
        )
        .expect("native owned-buffer task worker executes");
        assert_eq!(result.root_outcome, TaskOutcome::I32(42));
    }
}

#[test]
fn native_qr_record_task_worker_succeeds_in_contrast_to_imported_struct() {
    let source = format!(
        "#import std.concurrency; concurrency checked;
         type QrHeader {{ len: i32, flags: i32 }}
         fn worker(h: QrHeader) -> i32 {{
             let v = h.len;
             return v;
         }}
         fn main() -> i32 {TASK_EFFECTS} {{
             let h = QrHeader {{ len: 4, flags: 1 }};
             thread scope s {{
                 let handle = spawn s worker(copy h)?;
                 let r = join move handle?;
                 return r;
             }}
         }}"
    );
    let parsed = parse_source_program(&source).expect("parses");
    assert!(
        !has_source_ffi(&parsed),
        "native `.qr` record must not select `source.ffi.v1`"
    );
    assert!(has_source_tasks(&parsed));

    let module = check_native_task_module(&source).expect("native record task worker checks");
    let result = execute_task_module(
        &module,
        &TaskExecutionScript {
            spawn_outcomes: vec![true],
            allocation_outcomes: vec![],
            join_outcomes: vec![],
        },
    )
    .expect("native record task worker executes");
    assert_eq!(result.root_outcome, TaskOutcome::I32(4));
}
