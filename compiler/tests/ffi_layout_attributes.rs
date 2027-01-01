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

//! Card `W48-QR-FFI-LAYOUT-ATTRIBUTES`:
//! - Admits `__attribute__((packed))` (`PackedAttr`), `#pragma pack`
//!   (`MaxFieldAlignmentAttr`), and `__attribute__((aligned(N)))` / `_Alignas(N)`
//!   (`AlignedAttr`) on structs and members by reading Clang's reported byte
//!   offsets, size, and alignment.
//! - Emits strictly well-defined unaligned-safe C11 (`memcpy` into/from an
//!   aligned local at `offsetof`, never taking the address of a packed member
//!   or dereferencing a misaligned pointer) verified under Clang
//!   `-std=c11 -Wall -Wextra -Werror -fsanitize=address,undefined`.
//! - Keeps fail-closed `Q063` refusals for flexible array members, anonymous
//!   struct/union members, bit-fields, unions, and unsupported attributes.

use std::collections::BTreeMap;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};
use qcore_core::std_io::Stream;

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

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str, header_name: &str, header: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-w48-ffi-layout-attrs-{label}-{}-{}",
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

    fn compile_with_library(
        &self,
        source: &str,
        contracts: BTreeMap<String, String>,
        library: &qrlib::Generated,
    ) -> Result<CompiledModule, Vec<FileDiagnostic>> {
        compile_files_for_target(
            &[SourceFile::new(
                self.0.join("main.qr").display().to_string(),
                source,
            )],
            &CompileOptions {
                extern_contracts: Some(contracts),
                native_libraries: Some(library.selection()),
                ..CompileOptions::default()
            },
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
fn compile_and_run_sanitized(
    c_source: &str,
    include_dir: &Path,
    extra_c: Option<&Path>,
) -> (String, String, i32) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "qcore-w48-ffi-layout-attrs-run-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let c_path = dir.join("main.c");
    let bin_path = dir.join("main");
    std::fs::write(&c_path, c_source).unwrap();
    let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".to_owned());
    let mut cmd = std::process::Command::new(compiler);
    cmd.args([
        "-std=c11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-fsanitize=address,undefined",
        "-fno-sanitize-recover=all",
        "-O1",
    ])
    .arg("-I")
    .arg(include_dir)
    .arg(&c_path);
    if let Some(lib_c) = extra_c {
        cmd.arg(lib_c);
    }
    let build = cmd
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("Clang is required to compile emitted C11");
    assert!(
        build.status.success(),
        "emitted C11 failed to compile under ASan+UBSan:\n{}\n--- source ---\n{c_source}",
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

// ---------------------------------------------------------------------------
// 1. __attribute__((packed)) across real C + .qr FFI under ASan + UBSan
// ---------------------------------------------------------------------------

// The fixture library is archived with the host compiler. `cl` has no
// `__attribute__`, so it takes the same layout from `#pragma pack`; Clang, which
// reads the header for the checker on every host, always sees the attribute.
const PACKED_HEADER: &str = r#"#ifndef QR_PACKED_H
#define QR_PACKED_H
#include <stdint.h>

#if defined(_MSC_VER) && !defined(__clang__)
#define __attribute__(attributes)
#pragma pack(push, 1)
#endif
struct __attribute__((packed)) qr_packed_frame {
    uint8_t tag;
    uint32_t seq;
    uint64_t payload;
};
#if defined(_MSC_VER) && !defined(__clang__)
#pragma pack(pop)
#endif

uint64_t qr_packed_checksum(const struct qr_packed_frame *frame);
struct qr_packed_frame qr_packed_bump(struct qr_packed_frame frame, uint32_t delta);
#endif
"#;

const PACKED_LIBRARY_C: &str = r#"#include "qr_packed.h"
#include <stddef.h>
#include <string.h>

uint64_t qr_packed_checksum(const struct qr_packed_frame *frame) {
    uint8_t tag;
    uint32_t seq;
    uint64_t payload;
    memcpy(&tag, (const unsigned char *) frame + offsetof(struct qr_packed_frame, tag), sizeof(tag));
    memcpy(&seq, (const unsigned char *) frame + offsetof(struct qr_packed_frame, seq), sizeof(seq));
    memcpy(&payload, (const unsigned char *) frame + offsetof(struct qr_packed_frame, payload), sizeof(payload));
    return (uint64_t) tag + (uint64_t) seq + payload;
}

struct qr_packed_frame qr_packed_bump(struct qr_packed_frame frame, uint32_t delta) {
    uint32_t seq;
    uint64_t payload;
    memcpy(&seq, (const unsigned char *) &frame + offsetof(struct qr_packed_frame, seq), sizeof(seq));
    memcpy(&payload, (const unsigned char *) &frame + offsetof(struct qr_packed_frame, payload), sizeof(payload));
    seq += delta;
    payload += (uint64_t) delta;
    memcpy((unsigned char *) &frame + offsetof(struct qr_packed_frame, seq), &seq, sizeof(seq));
    memcpy((unsigned char *) &frame + offsetof(struct qr_packed_frame, payload), &payload, sizeof(payload));
    return frame;
}
"#;

const PACKED_CONTRACT_QV: &str = r#"module contract;

[| quant #c_ffi |]
extern fn qr_packed_checksum(frame: ptr<const, c"struct qr_packed_frame">) -> u64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(frame);
    ensures normal resource_return_none();
};

[| quant #c_ffi |]
extern fn qr_packed_bump(frame: c"struct qr_packed_frame", delta: u32) -> c"struct qr_packed_frame"
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(frame);
    ensures normal resource_borrowed(delta);
    ensures normal resource_return_none();
};
"#;

#[test]
fn packed_struct_reads_writes_and_ffi_calls_clean_under_asan_ubsan() {
    let scratch = Scratch::new("packed", "qr_packed.h", PACKED_HEADER);
    let lib_c_path = scratch.0.join("qr_packed.c");
    std::fs::write(&lib_c_path, PACKED_LIBRARY_C).unwrap();

    let contracts = BTreeMap::from([(
        "contracts/qr_packed.qv".to_owned(),
        PACKED_CONTRACT_QV.to_owned(),
    )]);
    let archive = qrlib::static_library(
        &scratch.0,
        "qr_packed",
        std::slice::from_ref(&lib_c_path),
        &[&scratch.0],
    );
    let library = qrlib::manifest(
        "qr_packed",
        qcore_core::native_library::LinkageKind::Static,
        &archive,
        Some(&scratch.0.join("qr_packed.h")),
        &host_target(),
        &contracts,
    );

    let source = r#"#import std.ffi.unsafe;
#import std.extern;
#import std.io;
#import std.fmt;

extern library qr_packed;

struct! {
    type PackedFrame = c"struct qr_packed_frame" from "qr_packed.h";
    fields {
        tag: u8,
        seq: u32,
        payload: u64,
    }
}

extern fn qr_packed_checksum(frame: ptr<const, PackedFrame>) -> u64;
extern fn qr_packed_bump(frame: PackedFrame, delta: u32) -> PackedFrame;

fn main() -> unit effects { io, mut } {
    let mut f = PackedFrame { tag: 3, seq: 100, payload: 1000 };
    f.seq = 200;
    f.payload = 2000;
    let s = f.seq;
    let p = f.payload;
    print dec s;
    print dec p;
    let sum = qr_packed_checksum(f) succeeds 2203;
    print dec sum;
    let f2 = qr_packed_bump(f, 5) succeeds PackedFrame { tag: 3, seq: 205, payload: 2005 };
    let s2 = f2.seq;
    let p2 = f2.payload;
    print dec s2;
    print dec p2;
    return;
}
"#;

    let module = scratch
        .compile_with_library(source, contracts, &library)
        .unwrap_or_else(|e| panic!("packed struct FFI program should check: {e:#?}"));
    assert_eq!(module.execution_profile, SourceExecutionProfile::FfiV1);
    let qcore_compiler::CheckedSourceModule::Ffi(checked) = &module.checked else {
        panic!("expected FFI checked module");
    };
    let rec = &checked.certificate.structs[0];
    assert!(rec.facts.packed, "packed struct must record packed = true");
    assert_eq!(rec.facts.size, 13);
    assert_eq!(rec.facts.align, 1);
    let offsets: Vec<(&str, u64)> = rec
        .listed
        .iter()
        .map(|f| (f.name.as_str(), f.offset))
        .collect();
    assert_eq!(offsets, [("tag", 0), ("seq", 1), ("payload", 5)]);

    let c = module.c_source.as_deref().unwrap();
    assert!(
        c.contains("_Static_assert(sizeof(struct qr_packed_frame) == 13"),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(_Alignof(struct qr_packed_frame) == 1"),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(offsetof(struct qr_packed_frame, seq) == 1"),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(offsetof(struct qr_packed_frame, payload) == 5"),
        "{c}"
    );
    assert!(
        c.contains("memcpy((unsigned char *) &r_f + offsetof(struct qr_packed_frame, seq)"),
        "packed writes must use byte-level memcpy:\n{c}"
    );
    assert!(
        c.contains(
            "memcpy(&v_s, (const unsigned char *) &r_f + offsetof(struct qr_packed_frame, seq)"
        ),
        "packed reads must use byte-level memcpy:\n{c}"
    );
    assert!(
        !c.contains("&r_f."),
        "must never take the address of a packed member:\n{c}"
    );

    let expected_stdout = qcore_core::ffi::reference_stream(&checked.certificate, Stream::Out);
    assert_eq!(expected_stdout, "200\n2000\n2203\n205\n2005\n");

    #[cfg(unix)]
    {
        let (stdout, stderr, code) = compile_and_run_sanitized(c, &scratch.0, Some(&lib_c_path));
        assert_eq!(code, 0, "ASan+UBSan run failed (stderr={stderr})");
        assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
        assert_eq!(stdout, expected_stdout);
    }
}

// ---------------------------------------------------------------------------
// 2. #pragma pack(push, 1) / #pragma pack(pop)
// ---------------------------------------------------------------------------

const PRAGMA_PACK_HEADER: &str = r#"#ifndef QR_PRAGMA_PACK_H
#define QR_PRAGMA_PACK_H
#include <stdint.h>

#pragma pack(push, 1)
struct qr_pragma_pkt {
    uint8_t kind;
    uint32_t length;
    uint16_t crc;
};
#pragma pack(pop)
#endif
"#;

#[test]
fn pragma_pack_struct_reads_and_writes_clean_under_asan_ubsan() {
    let scratch = Scratch::new("pragma_pack", "qr_pragma_pack.h", PRAGMA_PACK_HEADER);
    let source = r#"#import std.ffi.unsafe;
#import std.io;
#import std.fmt;

struct! {
    type Pkt = c"struct qr_pragma_pkt" from "qr_pragma_pack.h";
    fields {
        kind: u8,
        length: u32,
        crc: u16,
    }
}

fn main() -> unit effects { io, mut } {
    let mut p = Pkt { kind: 7, length: 4096, crc: 42 };
    p.length = 8192;
    p.crc = 99;
    let k = p.kind;
    let l = p.length;
    let c = p.crc;
    print dec k;
    print dec l;
    print dec c;
    return;
}
"#;

    let module = scratch
        .compile(source)
        .unwrap_or_else(|e| panic!("#pragma pack struct should check: {e:#?}"));
    assert_eq!(module.execution_profile, SourceExecutionProfile::FfiV1);
    let qcore_compiler::CheckedSourceModule::Ffi(checked) = &module.checked else {
        panic!("expected FFI checked module");
    };
    let rec = &checked.certificate.structs[0];
    assert!(rec.facts.packed, "#pragma pack must record packed = true");
    assert_eq!(rec.facts.size, 7);
    assert_eq!(rec.facts.align, 1);
    let offsets: Vec<(&str, u64)> = rec
        .listed
        .iter()
        .map(|f| (f.name.as_str(), f.offset))
        .collect();
    assert_eq!(offsets, [("kind", 0), ("length", 1), ("crc", 5)]);

    let c = module.c_source.as_deref().unwrap();
    assert!(
        c.contains("_Static_assert(sizeof(struct qr_pragma_pkt) == 7"),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(_Alignof(struct qr_pragma_pkt) == 1"),
        "{c}"
    );
    assert!(
        c.contains(
            "memcpy(&v_l, (const unsigned char *) &r_p + offsetof(struct qr_pragma_pkt, length)"
        ),
        "{c}"
    );

    let expected_stdout = qcore_core::ffi::reference_stream(&checked.certificate, Stream::Out);
    assert_eq!(expected_stdout, "7\n8192\n99\n");

    #[cfg(unix)]
    {
        let (stdout, stderr, code) = compile_and_run_sanitized(c, &scratch.0, None);
        assert_eq!(code, 0, "ASan+UBSan run failed (stderr={stderr})");
        assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
        assert_eq!(stdout, expected_stdout);
    }
}

// ---------------------------------------------------------------------------
// 3. __attribute__((aligned(16))) and _Alignas(16) on record and member
// ---------------------------------------------------------------------------

const ALIGNED_HEADER: &str = r#"#ifndef QR_ALIGNED_H
#define QR_ALIGNED_H
#include <stdint.h>

struct __attribute__((aligned(16))) qr_aligned_record {
    uint32_t id;
    uint8_t flags;
};

struct qr_aligned_member {
    uint8_t head;
    _Alignas(16) uint32_t body;
    uint64_t tail;
};
#endif
"#;

#[test]
fn aligned_struct_and_member_read_offsets_and_align_clean_under_asan_ubsan() {
    let scratch = Scratch::new("aligned", "qr_aligned.h", ALIGNED_HEADER);
    let source = r#"#import std.ffi.unsafe;
#import std.io;
#import std.fmt;

struct! {
    type AlignedRec = c"struct qr_aligned_record" from "qr_aligned.h";
    fields {
        id: u32,
        flags: u8,
    }
}

struct! {
    type AlignedMem = c"struct qr_aligned_member" from "qr_aligned.h";
    fields {
        head: u8,
        body: u32,
        tail: u64,
    }
}

fn main() -> unit effects { io, mut } {
    let r = AlignedRec { id: 11, flags: 2 };
    let mut m = AlignedMem { head: 1, body: 22, tail: 333 };
    m.body = 44;
    let rid = r.id;
    let mb = m.body;
    let mt = m.tail;
    print dec rid;
    print dec mb;
    print dec mt;
    return;
}
"#;

    let module = scratch
        .compile(source)
        .unwrap_or_else(|e| panic!("aligned structs should check: {e:#?}"));
    assert_eq!(module.execution_profile, SourceExecutionProfile::FfiV1);
    let qcore_compiler::CheckedSourceModule::Ffi(checked) = &module.checked else {
        panic!("expected FFI checked module");
    };
    let rec = &checked.certificate.structs[0];
    assert!(!rec.facts.packed);
    assert_eq!(rec.facts.size, 16);
    assert_eq!(rec.facts.align, 16);

    let mem = &checked.certificate.structs[1];
    assert!(!mem.facts.packed);
    assert_eq!(mem.facts.size, 32);
    assert_eq!(mem.facts.align, 16);
    let mem_offsets: Vec<(&str, u64)> = mem
        .listed
        .iter()
        .map(|f| (f.name.as_str(), f.offset))
        .collect();
    assert_eq!(mem_offsets, [("head", 0), ("body", 16), ("tail", 24)]);

    let c = module.c_source.as_deref().unwrap();
    assert!(
        c.contains("_Static_assert(_Alignof(struct qr_aligned_record) == 16"),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(_Alignof(struct qr_aligned_member) == 16"),
        "{c}"
    );
    assert!(
        c.contains("_Static_assert(offsetof(struct qr_aligned_member, body) == 16"),
        "{c}"
    );

    let expected_stdout = qcore_core::ffi::reference_stream(&checked.certificate, Stream::Out);
    assert_eq!(expected_stdout, "11\n44\n333\n");

    #[cfg(unix)]
    {
        let (stdout, stderr, code) = compile_and_run_sanitized(c, &scratch.0, None);
        assert_eq!(code, 0, "ASan+UBSan run failed (stderr={stderr})");
        assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
        assert_eq!(stdout, expected_stdout);
    }
}

// ---------------------------------------------------------------------------
// 4. Fail-closed Q063 negative controls
// ---------------------------------------------------------------------------

#[test]
fn unsupported_shapes_remain_refused_at_q063() {
    for (label, header_body, needle) in [
        (
            "flexible_array",
            "struct qr_bad { uint32_t len; uint8_t data[]; };",
            "flexible array",
        ),
        (
            "anonymous_struct",
            "struct qr_bad { uint32_t len; struct { uint32_t a; }; };",
            "anonymous",
        ),
        (
            "anonymous_union",
            "struct qr_bad { uint32_t len; union { uint32_t a; uint8_t b; }; };",
            "anonymous",
        ),
        (
            "bitfield",
            "struct qr_bad { uint32_t len : 5; uint32_t rest : 27; };",
            "bit-field",
        ),
        (
            "unsupported_record_attr",
            "struct __attribute__((deprecated)) qr_bad { uint32_t len; };",
            "attribute",
        ),
        (
            "unsupported_member_attr",
            "struct qr_bad { uint32_t len __attribute__((deprecated)); };",
            "attribute",
        ),
    ] {
        let scratch = Scratch::new(
            label,
            "qr_bad.h",
            &format!("#include <stdint.h>\n{header_body}\n"),
        );
        let source = r#"#import std.ffi.unsafe;

struct! {
    type Bad = c"struct qr_bad" from "qr_bad.h";
    fields {
        len: u32,
    }
}

fn main() -> unit effects { } {
    return;
}
"#;
        refused_with(scratch.compile(source), "Q063", needle);
    }
}
