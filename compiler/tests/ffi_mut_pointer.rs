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

//! Card `W48-QR-FFI-MUT-POINTER`: `ptr<mut, c"struct TAG">` / `ptr<mut, T>` on
//! `source.ffi.v1` with mutable-binding enforcement (`Q024`), post-call havoc
//! of listed fields, preservation of unrelated bindings and the opaque-bytes
//! rule, and non-const pointer C emission (`&r_NAME`).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};
use qcore_core::ffi::UNSAFE_FFI_ASSUMPTION;

#[path = "../../tests/support/qrlib.rs"]
mod qrlib;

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

const HEADER_H: &str = r#"#pragma once
#include <stdint.h>

struct qr_mut_rec {
    uint32_t len;
    uint8_t flags;
    uint32_t opaque_tag;
};

struct qr_other_rec {
    uint32_t count;
};

void qr_mut_bump(struct qr_mut_rec *rec, uint32_t delta);
void qr_mut_pair(struct qr_mut_rec *a, struct qr_mut_rec *b);
uint32_t qr_mut_read(const struct qr_mut_rec *rec);
"#;

const HEADER_C: &str = r#"#include "qr_mut_rec.h"

void qr_mut_bump(struct qr_mut_rec *rec, uint32_t delta) {
    rec->len += delta;
    rec->flags = (uint8_t)(rec->flags + 1u);
}

void qr_mut_pair(struct qr_mut_rec *a, struct qr_mut_rec *b) {
    uint32_t tmp = a->len;
    a->len = b->len;
    b->len = tmp;
}

uint32_t qr_mut_read(const struct qr_mut_rec *rec) {
    return rec->len + (uint32_t)rec->flags;
}
"#;

const CONTRACTS: &str = r#"module contract;

[| quant #c_ffi |]
extern fn qr_mut_bump(rec: ptr<mut, c"struct qr_mut_rec">, delta: u32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rec);
    ensures normal resource_borrowed(delta);
    ensures normal resource_return_none();
};

[| quant #c_ffi |]
extern fn qr_mut_pair(a: ptr<mut, c"struct qr_mut_rec">, b: ptr<mut, c"struct qr_mut_rec">) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};

[| quant #c_ffi |]
extern fn qr_mut_read(rec: ptr<const, c"struct qr_mut_rec">) -> u32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rec);
    ensures normal resource_return_none();
};
"#;

struct Fixture {
    dir: PathBuf,
    contracts: BTreeMap<String, String>,
    library: qrlib::Generated,
}

fn fixture() -> &'static Fixture {
    static FIXTURE: std::sync::OnceLock<Fixture> = std::sync::OnceLock::new();
    FIXTURE.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("qcore-w48-ffi-mut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let header = dir.join("qr_mut_rec.h");
        let source_c = dir.join("qr_mut_rec.c");
        std::fs::write(&header, HEADER_H).unwrap();
        std::fs::write(&source_c, HEADER_C).unwrap();
        let contracts = BTreeMap::from([("qr_mut_rec.qv".to_owned(), CONTRACTS.to_owned())]);
        let archive = qrlib::static_library(&dir, "qr_mut_rec", &[source_c], &[&dir]);
        let library = qrlib::manifest(
            "qr_mut_rec",
            qcore_core::native_library::LinkageKind::Static,
            &archive,
            Some(&header),
            &host_target(),
            &contracts,
        );
        Fixture {
            dir,
            contracts,
            library,
        }
    })
}

fn compile_source(label: &str, source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let f = fixture();
    let path = f.dir.join(format!(
        "{label}_{}.qr",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    compile_files_for_target(
        &[SourceFile::new(path.display().to_string(), source)],
        &CompileOptions {
            extern_contracts: Some(f.contracts.clone()),
            native_libraries: Some(f.library.selection()),
            ..CompileOptions::default()
        },
        Some(&host_target()),
    )
}

fn refused_with(
    result: Result<CompiledModule, Vec<FileDiagnostic>>,
    code: &str,
    needle: &str,
) {
    let errors = result.expect_err("expected refusal");
    assert!(
        errors
            .iter()
            .any(|error| error.code == code && error.message.contains(needle)),
        "expected {code} containing `{needle}`, got: {errors:#?}"
    );
}

const PRELUDE: &str = r#"#import std.ffi.unsafe;
#import std.fmt;
#import std.io;
extern library qr_mut_rec;
struct! {
    type Rec = c"struct qr_mut_rec" from "qr_mut_rec.h";
    fields { len: u32, flags: u8 }
}
struct! {
    type Other = c"struct qr_other_rec" from "qr_mut_rec.h";
    fields { count: u32 }
}
extern fn qr_mut_bump(rec: ptr<mut, Rec>, delta: u32) -> unit;
extern fn qr_mut_pair(a: ptr<mut, Rec>, b: ptr<mut, Rec>) -> unit;
extern fn qr_mut_read(rec: ptr<const, Rec>) -> u32;
"#;

#[test]
fn mut_pointer_contract_loads_and_non_struct_mut_pointer_refuses() {
    let sources = BTreeMap::from([("qr_mut_rec.qv".to_owned(), CONTRACTS.to_owned())]);
    let marked = qcore_contract::contract_loader::ffi_declarations(&sources)
        .expect("ptr<mut, c\"struct ...\"> loads");
    assert!(marked.contains_key("qr_mut_bump"));
    assert_eq!(
        marked["qr_mut_bump"].parameters[0].1,
        qcore_core::ffi::CAbiType::MutStructPointer("qr_mut_rec".to_owned())
    );

    let non_struct = r#"module contract;
[| quant #c_ffi |]
extern fn bad_mut(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;
    let bad = BTreeMap::from([("bad.qv".to_owned(), non_struct.to_owned())]);
    assert!(qcore_contract::contract_loader::load_resource_contract_sources(&bad).is_err());
}

#[test]
fn mut_pointer_call_emits_non_const_pointer_and_preserves_unrelated_binding() {
    let source = format!(
        r#"{PRELUDE}
fn main() -> unit effects {{ io, mut }} {{
    let mut r = Rec {{ len: 10, flags: 1 }};
    let other = Rec {{ len: 42, flags: 2 }};
    qr_mut_bump(&mut r, 5);
    let post_len = r.len;
    let other_len = other.len;
    print dec other_len;
    r.len = 99;
    let updated = r.len;
    print dec updated;
    return;
}}
"#
    );
    let compiled = compile_source("valid_mut_ptr", &source)
        .unwrap_or_else(|errors| panic!("expected valid ptr<mut, Rec> program: {errors:#?}"));
    assert_eq!(compiled.execution_profile, SourceExecutionProfile::FfiV1);
    let verdict = compiled
        .published_verdict()
        .expect("the FFI route publishes a verdict");
    assert!(!verdict.is_plain_safe());
    assert!(verdict.holds_under(UNSAFE_FFI_ASSUMPTION));
    let c_code = compiled.c_source.as_deref().expect("emitted C source");
    // C emission must declare non-const `struct qr_mut_rec *` and pass `&r_r`.
    assert!(
        c_code.contains("struct qr_mut_rec *rec"),
        "expected non-const struct pointer in emitted C:\n{c_code}"
    );
    assert!(
        c_code.contains("qr_mut_bump(&r_r, "),
        "expected &r_r argument in emitted C:\n{c_code}"
    );
}

#[test]
fn post_call_havoc_clears_listed_field_values() {
    // Reading `r.len` after `qr_mut_bump(&mut r, 5)` succeeds, but its model
    // value is havoc'd (unknown), so printing it must refuse at `Q043` rather
    // than reusing the stale pre-call value `10`.
    let source = format!(
        r#"{PRELUDE}
fn main() -> unit effects {{ io, mut }} {{
    let mut r = Rec {{ len: 10, flags: 1 }};
    qr_mut_bump(&mut r, 5);
    let stale = r.len;
    print dec stale;
    return;
}}
"#
    );
    refused_with(
        compile_source("havoc_refuses_stale_print", &source),
        "Q043",
        "models no number for",
    );
}

#[test]
fn immutable_binding_to_mut_pointer_refuses_q024() {
    let source = format!(
        r#"{PRELUDE}
fn main() -> unit effects {{ io, mut }} {{
    let r = Rec {{ len: 10, flags: 1 }};
    qr_mut_bump(&mut r, 5);
    return;
}}
"#
    );
    refused_with(
        compile_source("immutable_binding", &source),
        "Q024",
        "immutable binding",
    );
}

#[test]
fn mismatched_struct_to_mut_pointer_refuses_q024() {
    let source = format!(
        r#"{PRELUDE}
fn main() -> unit effects {{ io, mut }} {{
    let mut o = Other {{ count: 7 }};
    qr_mut_bump(&mut o, 5);
    return;
}}
"#
    );
    refused_with(
        compile_source("mismatched_struct", &source),
        "Q024",
        "not a `Rec` record",
    );
}

#[test]
fn aliased_mut_pointer_arguments_refuse_q024() {
    let source = format!(
        r#"{PRELUDE}
fn main() -> unit effects {{ io, mut }} {{
    let mut r = Rec {{ len: 10, flags: 1 }};
    qr_mut_pair(&mut r, &mut r);
    return;
}}
"#
    );
    refused_with(
        compile_source("aliased_mut_ptr", &source),
        "Q024",
        "more than once or aliased",
    );
}

#[test]
fn opaque_field_remains_refused_after_mut_pointer_call() {
    let source = format!(
        r#"{PRELUDE}
fn main() -> unit effects {{ io, mut }} {{
    let mut r = Rec {{ len: 10, flags: 1 }};
    qr_mut_bump(&mut r, 5);
    let bad = r.opaque_tag;
    return;
}}
"#
    );
    refused_with(
        compile_source("opaque_after_mut_call", &source),
        "Q051",
        "opaque",
    );
}

#[test]
fn mut_pointer_call_requires_mut_effect() {
    let source = format!(
        r#"{PRELUDE}
fn main() -> unit effects {{ io }} {{
    let mut r = Rec {{ len: 10, flags: 1 }};
    qr_mut_bump(&mut r, 5);
    return;
}}
"#
    );
    refused_with(
        compile_source("missing_mut_effect", &source),
        "Q029",
        "Mut",
    );
}

#[test]
fn non_struct_mut_pointer_in_qr_extern_refuses_q024() {
    let source = r#"#import std.ffi.unsafe;
extern library qr_mut_rec;
struct! {
    type Rec = c"struct qr_mut_rec" from "qr_mut_rec.h";
    fields { len: u32, flags: u8 }
}
extern fn raw_mut(p: ptr<mut, u8>) -> unit;
fn main() -> unit effects { io, mut } {
    return;
}
"#;
    refused_with(
        compile_source("non_struct_mut_qr", source),
        "Q024",
        "ptr<mut, u8>",
    );
}
