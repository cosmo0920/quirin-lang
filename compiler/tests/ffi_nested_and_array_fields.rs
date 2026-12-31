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

//! Card `W48-QR-FFI-NESTED-AND-ARRAY-FIELDS`:
//! - Nested imported struct fields (`field: ImportedStructName`) verified
//!   recursively against the recorded C struct tag, size, and `offsetof`.
//! - Fixed-length scalar array fields (`field: [ScalarType; N]`, `N > 0`)
//!   verified against the recorded C element type, length `N`, `sizeof`, and
//!   `offsetof`.
//! - Emitted C11 `_Static_assert`s (`sizeof`, `offsetof`, `_Generic`) compile
//!   cleanly under `-std=c11 -Wall -Wextra -Werror -pedantic`.
//! - Fail-closed `Q063` refusals for mismatched array length, mismatched array
//!   element type, mismatched nested struct tag, zero-length array, pointer
//!   fields, union fields, unknown nested structs, and cyclic struct nesting.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};
use qcore_core::ffi::{
    CFieldFact, CFieldShape, CStructFacts, ImportedFieldType, ImportedStruct, ListedFieldType,
    check_layouts,
};
#[cfg(unix)]
use qcore_core::std_io::Stream;

fn host_target() -> RecordedTarget {
    let (compiler, triple) = qcore_c_gateway::ffi_layout::running_compiler()
        .expect("Clang is required for the FFI route");
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple,
        compiler,
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str, header_name: &str, header: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-w48-ffi-nested-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(header_name), header).unwrap();
        Self(dir)
    }

    fn compile(&self, source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
        compile_files_for_target(
            &[SourceFile::new(
                self.0.join("main.qr").display().to_string(),
                source,
            )],
            &CompileOptions::default(),
            Some(&host_target()),
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn refused_with(result: Result<CompiledModule, Vec<FileDiagnostic>>, code: &str, needle: &str) {
    match result {
        Ok(module) => panic!(
            "expected {code} mentioning `{needle}`, but admitted with profile {:?}",
            module.execution_profile
        ),
        Err(errors) => {
            let found: Vec<(String, String)> =
                errors.into_iter().map(|e| (e.code, e.message)).collect();
            assert!(
                found
                    .iter()
                    .any(|(c, m)| c == code && m.to_lowercase().contains(&needle.to_lowercase())),
                "expected {code} mentioning `{needle}`, got {found:#?}"
            );
        }
    }
}

#[cfg(unix)]
fn compile_and_run_c11(c_source: &str, include_dir: &std::path::Path) -> (String, String, i32) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "qcore-w48-ffi-nested-run-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let c_path = dir.join("main.c");
    let bin_path = dir.join("main");
    std::fs::write(&c_path, c_source).unwrap();
    let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".to_owned());
    let build = std::process::Command::new(compiler)
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic",
            "-O2",
        ])
        .arg("-I")
        .arg(include_dir)
        .arg(&c_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("Clang is required to compile emitted C11");
    assert!(
        build.status.success(),
        "emitted C11 failed to compile:\n{}\n--- source ---\n{c_source}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = std::process::Command::new(&bin_path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (
        String::from_utf8(run.stdout).unwrap(),
        String::from_utf8(run.stderr).unwrap(),
        run.status.code().unwrap_or(-1),
    )
}

const NESTED_AND_ARRAY_HEADER: &str = r#"#ifndef NESTED_H
#define NESTED_H

#include <stdbool.h>
#include <stdint.h>

struct qr_inner {
    uint32_t a;
    uint8_t b;
};

struct qr_other {
    uint32_t x;
    uint8_t y;
};

struct qr_outer {
    struct qr_inner inner;
    uint8_t buf[4];
    int32_t vals[3];
    int64_t tail;
    const char *opaque_label;
};

struct qr_with_ptr_and_union {
    uint32_t id;
    uint8_t *ptr_field;
    union {
        uint32_t as_u32;
        uint8_t as_bytes[4];
    } u_field;
};

#endif
"#;

#[test]
fn valid_nested_struct_field_and_emitted_c11_assertions() {
    let scratch = Scratch::new("nested-ok", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
#import std.fmt;
#import std.io;

struct! {
    type Inner = c"struct qr_inner" from "nested.h";
    fields { a: u32, b: u8 }
}

struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { inner: Inner, tail: i64 }
}

fn main() -> unit effects { io } {
    let i = Inner { a: 42, b: 7 };
    let o = Outer { inner: i, tail: 99 };
    let got = o.inner;
    let a = got.a;
    let t = o.tail;
    print dec a;
    print dec t;
    return;
}
"#;
    let module = scratch
        .compile(source)
        .unwrap_or_else(|e| panic!("valid nested struct import refused: {e:#?}"));
    assert_eq!(module.execution_profile, SourceExecutionProfile::FfiV1);

    let qcore_compiler::CheckedSourceModule::Ffi(checked) = &module.checked else {
        panic!("expected FFI checked module");
    };
    let outer = checked
        .certificate
        .structs
        .iter()
        .find(|s| s.name == "Outer")
        .expect("Outer struct in certificate");
    assert!(matches!(
        outer.field("inner").map(|f| &f.ty),
        Some(ListedFieldType::NestedStruct { name, tag, .. })
            if name == "Inner" && tag == "qr_inner"
    ));

    let c = module.c_source.as_deref().expect("emitted C11 source");
    assert!(
        c.contains("_Static_assert(sizeof(struct qr_outer) == "),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(offsetof(struct qr_outer, inner) == 0"),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(sizeof(((struct qr_outer *) 0)->inner) == "),
        "{c}"
    );
    assert!(
        c.contains(
            "_Static_assert(_Generic(((struct qr_outer *) 0)->inner, struct qr_inner: 1, default: 0)"
        ),
        "{c}"
    );
    assert!(
        !c.contains("opaque_label"),
        "unlisted opaque member must not appear in emitted C"
    );

    #[cfg(unix)]
    {
        let (stdout, stderr, code) = compile_and_run_c11(c, &scratch.0);
        assert_eq!(code, 0, "stderr: {stderr}");
        assert_eq!(
            stdout,
            qcore_core::ffi::reference_stream(&checked.certificate, Stream::Out)
        );
        assert_eq!(stdout, "42\n99\n");
    }
}

#[test]
fn valid_fixed_length_scalar_array_field_and_emitted_c11_assertions() {
    let scratch = Scratch::new("array-ok", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
#import std.fmt;
#import std.io;

struct! {
    type Inner = c"struct qr_inner" from "nested.h";
    fields { a: u32, b: u8 }
}

struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { inner: Inner, buf: [u8; 4], vals: [i32; 3], tail: i64 }
}

fn main() -> unit effects { io } {
    let i = Inner { a: 11, b: 2 };
    let a = i.a;
    print dec a;
    return;
}
"#;
    let module = scratch
        .compile(source)
        .unwrap_or_else(|e| panic!("valid fixed-length array import refused: {e:#?}"));
    assert_eq!(module.execution_profile, SourceExecutionProfile::FfiV1);

    let qcore_compiler::CheckedSourceModule::Ffi(checked) = &module.checked else {
        panic!("expected FFI checked module");
    };
    let outer = checked
        .certificate
        .structs
        .iter()
        .find(|s| s.name == "Outer")
        .expect("Outer struct in certificate");
    assert!(matches!(
        outer.field("buf").map(|f| &f.ty),
        Some(ListedFieldType::ScalarArray {
            element: qcore_core::scalar_types::ScalarType::U8,
            length: 4,
            size: 4,
        })
    ));
    assert!(matches!(
        outer.field("vals").map(|f| &f.ty),
        Some(ListedFieldType::ScalarArray {
            element: qcore_core::scalar_types::ScalarType::I32,
            length: 3,
            size: 12,
        })
    ));

    let c = module.c_source.as_deref().expect("emitted C11 source");
    assert!(
        c.contains("_Static_assert(offsetof(struct qr_outer, buf) == "),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(sizeof(((struct qr_outer *) 0)->buf) == 4"),
        "{c}"
    );
    assert!(
        c.contains(
            "_Static_assert(sizeof(((struct qr_outer *) 0)->buf) / sizeof(((struct qr_outer *) 0)->buf[0]) == 4"
        ),
        "{c}"
    );
    assert!(
        c.contains(
            "_Static_assert(_Generic(((struct qr_outer *) 0)->buf[0], uint8_t: 1, default: 0)"
        ),
        "{c}"
    );
    assert!(
        c.contains(
            "_Static_assert(_Generic(&((struct qr_outer *) 0)->buf, uint8_t (*)[4]: 1, default: 0)"
        ),
        "{c}"
    );
    assert!(
        c.contains(
            "_Static_assert(_Generic(&((struct qr_outer *) 0)->vals, int32_t (*)[3]: 1, default: 0)"
        ),
        "{c}"
    );

    #[cfg(unix)]
    {
        let (stdout, stderr, code) = compile_and_run_c11(c, &scratch.0);
        assert_eq!(code, 0, "stderr: {stderr}");
        assert_eq!(stdout, "11\n");
    }
}

#[test]
fn nested_struct_declared_after_parent_resolves_topologically() {
    let scratch = Scratch::new("topo", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
#import std.fmt;
#import std.io;

struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { inner: Inner, buf: [u8; 4] }
}

struct! {
    type Inner = c"struct qr_inner" from "nested.h";
    fields { a: u32, b: u8 }
}

fn main() -> unit effects { io } {
    return;
}
"#;
    let module = scratch
        .compile(source)
        .unwrap_or_else(|e| panic!("topological nested struct import refused: {e:#?}"));
    assert_eq!(module.execution_profile, SourceExecutionProfile::FfiV1);
}

#[test]
fn mismatched_array_length_refuses_q063() {
    let scratch = Scratch::new("arr-len", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { buf: [u8; 8] }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(source), "Q063", "array length 8");
}

#[test]
fn mismatched_array_element_type_refuses_q063() {
    let scratch = Scratch::new("arr-elem", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { buf: [u16; 4] }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(source), "Q063", "[u16; 4]");
}

#[test]
fn mismatched_nested_struct_tag_refuses_q063() {
    let scratch = Scratch::new("nested-tag", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
struct! {
    type Other = c"struct qr_other" from "nested.h";
    fields { x: u32, y: u8 }
}
struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { inner: Other }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(source), "Q063", "struct qr_other");
}

#[test]
fn zero_length_array_refuses_q063() {
    let scratch = Scratch::new("zero-arr", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { buf: [u8; 0] }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(source), "Q063", "zero-length array");
}

#[test]
fn pointer_and_union_fields_refuse_q063() {
    let scratch = Scratch::new("ptr-union", "nested.h", NESTED_AND_ARRAY_HEADER);

    // Listing a C pointer member as a scalar or array refuses at Q063.
    let ptr_as_scalar = r#"#import std.ffi.unsafe;
struct! {
    type Bad = c"struct qr_with_ptr_and_union" from "nested.h";
    fields { id: u32, ptr_field: u64 }
}
fn main() -> unit { return; }
"#;
    refused_with(
        scratch.compile(ptr_as_scalar),
        "Q063",
        "no §G02t equivalent",
    );

    let ptr_as_array = r#"#import std.ffi.unsafe;
struct! {
    type Bad = c"struct qr_with_ptr_and_union" from "nested.h";
    fields { id: u32, ptr_field: [u8; 1] }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(ptr_as_array), "Q063", "[u8; 1]");

    let ptr_syntax = r#"#import std.ffi.unsafe;
struct! {
    type Inner = c"struct qr_inner" from "nested.h";
    fields { a: u32 }
}
struct! {
    type Bad = c"struct qr_with_ptr_and_union" from "nested.h";
    fields { id: u32, ptr_field: ptr<const, Inner> }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(ptr_syntax), "Q063", "pointer");

    // Listing a C union member refuses at Q063.
    let union_as_scalar = r#"#import std.ffi.unsafe;
struct! {
    type Bad = c"struct qr_with_ptr_and_union" from "nested.h";
    fields { id: u32, u_field: u32 }
}
fn main() -> unit { return; }
"#;
    refused_with(
        scratch.compile(union_as_scalar),
        "Q063",
        "no §G02t equivalent",
    );

    let union_as_nested = r#"#import std.ffi.unsafe;
struct! {
    type Inner = c"struct qr_inner" from "nested.h";
    fields { a: u32 }
}
struct! {
    type Bad = c"struct qr_with_ptr_and_union" from "nested.h";
    fields { id: u32, u_field: Inner }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(union_as_nested), "Q063", "union");
}

#[test]
fn unknown_nested_struct_refuses_q063() {
    let scratch = Scratch::new("unknown-nested", "nested.h", NESTED_AND_ARRAY_HEADER);
    let source = r#"#import std.ffi.unsafe;
struct! {
    type Outer = c"struct qr_outer" from "nested.h";
    fields { inner: NotImported }
}
fn main() -> unit { return; }
"#;
    refused_with(scratch.compile(source), "Q063", "not an imported struct");
}

#[test]
fn cyclic_struct_nesting_refuses_q063() {
    let make_facts = |tag: &str, field: &str| CStructFacts {
        tag: tag.to_owned(),
        size: 8,
        align: 4,
        fields: vec![CFieldFact {
            name: field.to_owned(),
            offset: 0,
            written_type: format!("struct {tag}"),
            canonical_type: format!("struct {tag}"),
            scalars: Vec::new(),
            shape: CFieldShape::NestedStruct {
                tag: tag.to_owned(),
                size: 8,
            },
        }],
        header: "cycle.h".to_owned(),
        header_path: "cycle.h".to_owned(),
        header_directory: ".".to_owned(),
        header_sha256: "0".repeat(64),
        compiler: "clang".to_owned(),
        triple: "x86_64-pc-linux-gnu".to_owned(),
        packed: false,
    };

    // Mutual cycle: A -> B -> A.
    let imp_a = ImportedStruct {
        name: "A".to_owned(),
        tag: "c_a".to_owned(),
        header: "cycle.h".to_owned(),
        fields: vec![(
            "b".to_owned(),
            ImportedFieldType::NestedStruct("B".to_owned()),
        )],
    };
    let imp_b = ImportedStruct {
        name: "B".to_owned(),
        tag: "c_b".to_owned(),
        header: "cycle.h".to_owned(),
        fields: vec![(
            "a".to_owned(),
            ImportedFieldType::NestedStruct("A".to_owned()),
        )],
    };
    let err = check_layouts(
        &[
            (imp_a, make_facts("c_a", "b")),
            (imp_b, make_facts("c_b", "a")),
        ],
        None,
    )
    .expect_err("cyclic struct nesting must be refused");
    assert!(
        err.iter()
            .any(|(_, r)| r.code() == "Q063" && r.to_string().contains("cyclic")),
        "expected Q063 cyclic refusal, got {err:#?}"
    );

    // Direct self-cycle: SelfRec -> SelfRec.
    let imp_self = ImportedStruct {
        name: "SelfRec".to_owned(),
        tag: "c_self".to_owned(),
        header: "cycle.h".to_owned(),
        fields: vec![(
            "next".to_owned(),
            ImportedFieldType::NestedStruct("SelfRec".to_owned()),
        )],
    };
    let err_self = check_layouts(&[(imp_self, make_facts("c_self", "next"))], None)
        .expect_err("self-cyclic struct nesting must be refused");
    assert!(
        err_self
            .iter()
            .any(|(_, r)| r.code() == "Q063" && r.to_string().contains("cyclic")),
        "expected Q063 self-cycle refusal, got {err_self:#?}"
    );
}
