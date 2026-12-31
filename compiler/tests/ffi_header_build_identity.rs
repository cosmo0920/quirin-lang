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

//! Card `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`:
//! bind every checked FFI header's SHA-256 digest at build time, before
//! invoking the C compiler.
//!
//! * Unmodified header passes build-time header verification and builds/runs
//!   cleanly against the real C library.
//! * Modifying the header AFTER checking in a layout-preserving way (e.g.,
//!   adding a comment or changing a non-listed macro while keeping every listed
//!   field's offset, type, and `sizeof` identical — so the emitted C's
//!   `_Static_assert`s alone would still pass) is REFUSED fail-closed at build
//!   time with `LinkRefusal::HeaderDigestChanged`.
//! * Removing the header after checking is REFUSED fail-closed at build time
//!   with `LinkRefusal::HeaderUnreadable`.
//! * Shadowing the header in an earlier `-I` directory with different bytes is
//!   REFUSED fail-closed with `LinkRefusal::HeaderDigestChanged`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::linkage::link::{
    LinkRefusal, verify_ffi_headers, verify_ffi_headers_with_includes,
};
use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CheckedSourceModule, CompileOptions, CompiledModule, SourceFile, compile_files_for_target,
};
use qcore_core::ffi::FfiCertificate;
use qcore_core::native_library::LinkageKind;

#[path = "../../tests/support/qrlib.rs"]
mod qrlib;

/// Windows LLP64-safe C header: uses only `<stdbool.h>` and `<stdint.h>`
/// fixed-width types (never plain `long`/`unsigned long` at contract positions).
const HEADER_H: &str = "\
#ifndef QR_BUILD_ID_H
#define QR_BUILD_ID_H

#include <stdbool.h>
#include <stdint.h>

#define QR_BUILD_ID_HELPER_MAGIC 1

struct qr_packet {
    uint32_t len;
    uint8_t flags;
    uint8_t reserved[3];
    int64_t id;
    bool valid;
};

uint32_t qr_packet_score(const struct qr_packet *pkt);

#endif
";

const IMPL_C: &str = "\
#include \"qr_packet.h\"

uint32_t qr_packet_score(const struct qr_packet *pkt) {
    return pkt->len + (uint32_t) pkt->flags + (pkt->valid ? 1u : 0u);
}
";

const CONTRACT_QV: &str = "\
module contract;

[| quant #c_ffi |]
extern fn qr_packet_score(pkt: ptr<const, c\"struct qr_packet\">) -> u32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pkt);
    ensures normal resource_return_none();
};
";

const PROGRAM_QR: &str = "\
#import std.ffi.unsafe;
#import std.extern;
#import std.fmt;
#import std.io;
extern library qr_packet;
struct! {
    type Packet = c\"struct qr_packet\" from \"qr_packet.h\";
    fields { len: u32, flags: u8, id: i64, valid: bool }
}
extern fn qr_packet_score(pkt: ptr<const, Packet>) -> u32;
fn main() -> unit effects { io } {
    let p = Packet { len: 40, flags: 1, id: 7, valid: true };
    let score = qr_packet_score(p) succeeds 42;
    print dec score;
    return;
}
";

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

struct Workspace {
    dir: PathBuf,
    header: PathBuf,
    program: PathBuf,
    generated: qrlib::Generated,
}

impl Workspace {
    fn new(label: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-w48-ffi-hdr-id-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let header = dir.join("qr_packet.h");
        let impl_c = dir.join("qr_packet.c");
        let program = dir.join("main.qr");
        std::fs::write(&header, HEADER_H).unwrap();
        std::fs::write(&impl_c, IMPL_C).unwrap();
        std::fs::write(&program, PROGRAM_QR).unwrap();

        let archive = qrlib::static_library(&dir, "qr_packet", &[impl_c], &[dir.as_path()]);
        let contracts = Self::contracts();
        let generated = qrlib::manifest(
            "qr_packet",
            LinkageKind::Static,
            &archive,
            Some(&header),
            &host_target(),
            &contracts,
        );
        Self {
            dir,
            header,
            program,
            generated,
        }
    }

    fn contracts() -> BTreeMap<String, String> {
        BTreeMap::from([("contracts/qr_packet.qv".to_owned(), CONTRACT_QV.to_owned())])
    }

    fn check(&self) -> CompiledModule {
        compile_files_for_target(
            &[SourceFile::new(
                self.program.display().to_string(),
                PROGRAM_QR,
            )],
            &CompileOptions {
                extern_contracts: Some(Self::contracts()),
                native_libraries: Some(self.generated.selection()),
                ..CompileOptions::default()
            },
            Some(&host_target()),
        )
        .unwrap_or_else(|errors| panic!("program failed to check: {errors:#?}"))
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn ffi_certificate(module: &CompiledModule) -> &FfiCertificate {
    match &module.checked {
        CheckedSourceModule::Ffi(checked) => &checked.certificate,
        other => panic!("expected Ffi checked module, got {other:?}"),
    }
}

#[cfg(unix)]
fn build_with_header_guard(
    module: &CompiledModule,
    include_dirs: &[PathBuf],
    archive: &std::path::Path,
) -> Result<String, LinkRefusal> {
    let cert = ffi_certificate(module);
    // Card `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`: verify every checked header
    // digest against the on-disk file the C compiler will `#include` BEFORE
    // invoking Clang.
    verify_ffi_headers_with_includes(cert, include_dirs)?;

    let c_source = module.c_source.as_deref().expect("emitted C source");
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let out_dir = std::env::temp_dir().join(format!(
        "qcore-w48-ffi-hdr-id-bin-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&out_dir).unwrap();
    let c_path = out_dir.join("main.c");
    let exe_path = out_dir.join("main");
    std::fs::write(&c_path, c_source).unwrap();

    let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into());
    let mut cmd = std::process::Command::new(&compiler);
    cmd.args([
        "-std=c11",
        "-O2",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-pedantic",
    ]);
    for dir in include_dirs {
        cmd.arg("-I").arg(dir);
    }
    cmd.arg(&c_path).arg(archive).arg("-o").arg(&exe_path);
    let status = cmd.output().expect("Clang is required for native build");
    assert!(
        status.status.success(),
        "Clang failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    let run = std::process::Command::new(&exe_path).output().unwrap();
    let _ = std::fs::remove_dir_all(&out_dir);
    assert_eq!(
        run.status.code(),
        Some(0),
        "native run failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    Ok(String::from_utf8(run.stdout).unwrap())
}

#[test]
fn unmodified_header_passes_verification_and_builds_cleanly() {
    let ws = Workspace::new("unmodified");
    let module = ws.check();
    let cert = ffi_certificate(&module);

    let checked_headers = cert.checked_headers();
    assert_eq!(checked_headers.len(), 1);
    assert_eq!(checked_headers[0].header, "qr_packet.h");
    assert_eq!(checked_headers[0].sha256.len(), 64);

    let verified = verify_ffi_headers(cert).expect("unmodified header must verify");
    assert_eq!(verified.len(), 1);
    assert_eq!(verified[0].header, "qr_packet.h");
    assert_eq!(
        verified[0].digest,
        format!("sha256:{}", checked_headers[0].sha256)
    );

    #[cfg(unix)]
    {
        let expected_stdout =
            qcore_core::ffi::reference_stream(cert, qcore_core::std_io::Stream::Out);
        assert_eq!(expected_stdout, "42\n");
        let plan = ws.generated.link_plan();
        let stdout = build_with_header_guard(&module, std::slice::from_ref(&ws.dir), &plan.input)
            .expect("unmodified header must build and run");
        assert_eq!(stdout, expected_stdout);
    }
}

#[test]
fn layout_preserving_comment_edit_after_check_is_refused_fail_closed() {
    let ws = Workspace::new("comment-edit");
    let module = ws.check();
    let cert = ffi_certificate(&module);
    let original_sha = cert.checked_headers()[0].sha256.clone();

    // Edit the header AFTER checking in a strictly layout-preserving way:
    // add a comment while keeping every listed field's offset, type, and
    // sizeof(struct qr_packet) identical.
    let edited = format!("{HEADER_H}\n/* layout-preserving post-check comment */\n");
    std::fs::write(&ws.header, &edited).unwrap();

    let refusal = verify_ffi_headers(cert)
        .expect_err("layout-preserving comment edit must be refused at build time");
    match refusal {
        LinkRefusal::HeaderDigestChanged {
            header,
            checked,
            measured,
            ..
        } => {
            assert_eq!(header, "qr_packet.h");
            assert_eq!(checked, format!("sha256:{original_sha}"));
            assert_ne!(measured, checked);
        }
        other => panic!("expected HeaderDigestChanged, got {other:?}"),
    }

    #[cfg(unix)]
    {
        let plan = ws.generated.link_plan();
        let build_err =
            build_with_header_guard(&module, std::slice::from_ref(&ws.dir), &plan.input)
                .expect_err("build guard must refuse layout-preserving header edit");
        assert!(matches!(build_err, LinkRefusal::HeaderDigestChanged { .. }));
    }
}

#[test]
fn layout_preserving_macro_edit_after_check_is_refused_fail_closed() {
    let ws = Workspace::new("macro-edit");
    let module = ws.check();
    let cert = ffi_certificate(&module);

    // Change a non-listed macro while keeping the struct layout byte-for-byte
    // identical: static assertions in emitted C would still pass, so only
    // SHA-256 verification catches this.
    let edited = HEADER_H.replace(
        "#define QR_BUILD_ID_HELPER_MAGIC 1",
        "#define QR_BUILD_ID_HELPER_MAGIC 2",
    );
    assert_ne!(edited, HEADER_H);
    std::fs::write(&ws.header, &edited).unwrap();

    let refusal = verify_ffi_headers_with_includes(cert, std::slice::from_ref(&ws.dir))
        .expect_err("layout-preserving macro edit must be refused at build time");
    assert!(
        matches!(
            refusal,
            LinkRefusal::HeaderDigestChanged { ref header, .. } if header == "qr_packet.h"
        ),
        "expected HeaderDigestChanged, got {refusal:?}"
    );
    assert!(
        refusal.to_string().contains("changed after checking"),
        "clear diagnostic message expected: {refusal}"
    );
}

#[test]
fn removed_header_after_check_is_refused_fail_closed() {
    let ws = Workspace::new("removed");
    let module = ws.check();
    let cert = ffi_certificate(&module);

    // Remove the header on disk after checking.
    std::fs::remove_file(&ws.header).unwrap();

    let refusal =
        verify_ffi_headers(cert).expect_err("missing header must be refused at build time");
    assert!(
        matches!(
            refusal,
            LinkRefusal::HeaderUnreadable { ref header, .. } if header == "qr_packet.h"
        ),
        "expected HeaderUnreadable, got {refusal:?}"
    );

    let refusal_inc = verify_ffi_headers_with_includes(cert, std::slice::from_ref(&ws.dir))
        .expect_err("missing header via include dirs must be refused at build time");
    assert!(
        matches!(
            refusal_inc,
            LinkRefusal::HeaderUnreadable { ref header, .. } if header == "qr_packet.h"
        ),
        "expected HeaderUnreadable, got {refusal_inc:?}"
    );
}

#[test]
fn shadowed_header_in_earlier_include_dir_is_refused_fail_closed() {
    let ws = Workspace::new("shadow");
    let module = ws.check();
    let cert = ffi_certificate(&module);

    // Put a layout-preserving modified copy of `qr_packet.h` in an earlier `-I`
    // directory: Clang would `#include` the shadowing file, so build-time
    // verification against the `-I` list must hash that file and refuse.
    let shadow_dir = ws.dir.join("shadow_include");
    std::fs::create_dir_all(&shadow_dir).unwrap();
    std::fs::write(
        shadow_dir.join("qr_packet.h"),
        format!("{HEADER_H}\n/* shadowed copy */\n"),
    )
    .unwrap();

    let refusal = verify_ffi_headers_with_includes(cert, &[shadow_dir, ws.dir.clone()])
        .expect_err("shadowed header with different digest must be refused");
    assert!(
        matches!(
            refusal,
            LinkRefusal::HeaderDigestChanged { ref header, .. } if header == "qr_packet.h"
        ),
        "expected HeaderDigestChanged for shadowed header, got {refusal:?}"
    );

    // Meanwhile, verifying with the original unmodified directory alone succeeds.
    assert!(verify_ffi_headers_with_includes(cert, std::slice::from_ref(&ws.dir)).is_ok());
}
