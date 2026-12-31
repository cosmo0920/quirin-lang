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

//! Card `W48-QRLIB-LONG-SPELLING`: data-model-aware `c_long` / `c_ulong`
//! spelling across QCore contracts, `.qrlib` manifests, header declaration
//! checking, and emitted C11 (`long` / `unsigned long`).
//!
//! Covers:
//! * LP64 (64-bit) vs LLP64 (32-bit Windows) vs ILP32 (32-bit) width
//!   projection, value ranges, hex rendering, and `_Static_assert` emission.
//! * Fail-closed refusal when no `RecordedTarget` is supplied or when the
//!   recorded target's triple does not name a recognized C data model.
//! * `.qrlib` manifest rendering and round-trip parsing of `long` and
//!   `unsigned long`, plus C header declaration verification (accepting
//!   `long`/`unsigned long` and rejecting `long long`/`int32_t` mismatches).
//! * Linking and natively executing `libm`'s `lrint(double) -> c_long` on
//!   Linux under `-O0` UBSan, `-O2` UBSan, and `-O2` with
//!   `-Wall -Wextra -Werror -pedantic -ffp-contract=off`.

use std::collections::{BTreeMap, BTreeSet};
#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;

use qcore_compiler::scalar_types::{
    self as st, CDataModel, PointerWidth, RecordedTarget, ScalarType, WidthError,
};
#[cfg(unix)]
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceFile, compile_files_for_target,
};
use qcore_core::extern_call::{
    AbiType, CallParameter, CallResult, ExternArgument, ExternCall, ExternCallee, ExternEvent,
    ExternProgram, ExternTrust, ScalarBinding, check_extern_program,
};
#[cfg(unix)]
use qcore_core::native_library::LinkageKind;
use qcore_core::native_library::{
    EntryType, load_native_library_manifest, parse_c_declaration_type,
};

#[cfg(unix)]
#[path = "../../tests/support/qrlib.rs"]
mod qrlib;

fn lp64_linux_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: PointerWidth::W64,
        triple: "x86_64-unknown-linux-gnu".into(),
        compiler: "clang version 21.0.0".into(),
    }
}

fn lp64_macos_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: PointerWidth::W64,
        triple: "arm64-apple-darwin24.0.0".into(),
        compiler: "Apple clang version 16.0.0".into(),
    }
}

fn llp64_windows_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: PointerWidth::W64,
        triple: "x86_64-pc-windows-msvc".into(),
        compiler: "clang version 21.0.0".into(),
    }
}

fn ilp32_linux_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: PointerWidth::W32,
        triple: "i686-unknown-linux-gnu".into(),
        compiler: "clang version 21.0.0".into(),
    }
}

fn unknown_triple_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: PointerWidth::W64,
        triple: "custom-unknown-mysteryos".into(),
        compiler: "clang version 21.0.0".into(),
    }
}

// ---------------------------------------------------------------------------
// Data-model width projection and fail-closed refusal (platform-independent)
// ---------------------------------------------------------------------------

#[test]
fn c_long_and_c_ulong_project_64_bits_on_lp64_and_32_bits_on_llp64_and_ilp32() {
    let linux = lp64_linux_target();
    let macos = lp64_macos_target();
    let win64 = llp64_windows_target();
    let lin32 = ilp32_linux_target();

    assert_eq!(linux.c_data_model(), Some(CDataModel::Lp64));
    assert_eq!(macos.c_data_model(), Some(CDataModel::Lp64));
    assert_eq!(win64.c_data_model(), Some(CDataModel::Llp64));
    assert_eq!(lin32.c_data_model(), Some(CDataModel::Ilp32));

    for lp64 in [&linux, &macos] {
        assert_eq!(ScalarType::CLong.bits(Some(lp64)), Ok(64));
        assert_eq!(ScalarType::CULong.bits(Some(lp64)), Ok(64));
        assert_eq!(
            ScalarType::CLong.range(Some(lp64)),
            Ok((i128::from(i64::MIN), i128::from(i64::MAX)))
        );
        assert_eq!(
            ScalarType::CULong.range(Some(lp64)),
            Ok((0, i128::from(u64::MAX)))
        );
        assert_eq!(ScalarType::CLong.size_bytes(Some(lp64)), Ok(8));
        assert_eq!(ScalarType::CULong.size_bytes(Some(lp64)), Ok(8));
        assert!(ScalarType::CLong.contains(i128::from(i32::MAX) + 1, Some(lp64)));
        assert!(ScalarType::CULong.contains(i128::from(u32::MAX) + 1, Some(lp64)));
        assert_eq!(
            st::render(true, ScalarType::CLong, 42, Some(lp64)),
            Some("0x000000000000002A".into())
        );
        let assertions = st::c_long_assertions(lp64).unwrap();
        assert!(assertions.contains("LONG_MAX == INT64_MAX"), "{assertions}");
        assert!(
            assertions.contains("ULONG_MAX == UINT64_MAX"),
            "{assertions}"
        );
    }

    for narrow in [&win64, &lin32] {
        assert_eq!(ScalarType::CLong.bits(Some(narrow)), Ok(32));
        assert_eq!(ScalarType::CULong.bits(Some(narrow)), Ok(32));
        assert_eq!(
            ScalarType::CLong.range(Some(narrow)),
            Ok((i128::from(i32::MIN), i128::from(i32::MAX)))
        );
        assert_eq!(
            ScalarType::CULong.range(Some(narrow)),
            Ok((0, i128::from(u32::MAX)))
        );
        assert_eq!(ScalarType::CLong.size_bytes(Some(narrow)), Ok(4));
        assert_eq!(ScalarType::CULong.size_bytes(Some(narrow)), Ok(4));
        // Values that fit 64-bit long on LP64 must be rejected on LLP64/ILP32.
        assert!(!ScalarType::CLong.contains(i128::from(i32::MAX) + 1, Some(narrow)));
        assert!(!ScalarType::CULong.contains(i128::from(u32::MAX) + 1, Some(narrow)));
        assert!(ScalarType::CLong.contains(i128::from(i32::MAX), Some(narrow)));
        assert!(ScalarType::CULong.contains(i128::from(u32::MAX), Some(narrow)));
        assert_eq!(
            st::render(true, ScalarType::CLong, 42, Some(narrow)),
            Some("0x0000002A".into())
        );
        let assertions = st::c_long_assertions(narrow).unwrap();
        assert!(assertions.contains("LONG_MAX == INT32_MAX"), "{assertions}");
        assert!(
            assertions.contains("ULONG_MAX == UINT32_MAX"),
            "{assertions}"
        );
    }
}

#[test]
fn c_long_and_c_ulong_fail_closed_without_recorded_target_or_known_data_model() {
    assert_eq!(
        ScalarType::CLong.bits(None),
        Err(WidthError::NoRecordedTarget)
    );
    assert_eq!(
        ScalarType::CULong.bits(None),
        Err(WidthError::NoRecordedTarget)
    );
    assert_eq!(
        ScalarType::CLong.range(None),
        Err(WidthError::NoRecordedTarget)
    );
    assert_eq!(
        ScalarType::CULong.size_bytes(None),
        Err(WidthError::NoRecordedTarget)
    );
    assert!(!ScalarType::CLong.contains(0, None));
    assert_eq!(st::render(true, ScalarType::CLong, 0, None), None);
    assert_eq!(st::c_rendering(true, ScalarType::CLong, "x", None), None);

    let unknown = unknown_triple_target();
    assert_eq!(unknown.c_data_model(), None);
    assert_eq!(unknown.long_bits(), None);
    assert_eq!(
        ScalarType::CLong.bits(Some(&unknown)),
        Err(WidthError::UnknownDataModel)
    );
    assert_eq!(
        ScalarType::CULong.bits(Some(&unknown)),
        Err(WidthError::UnknownDataModel)
    );
    assert_eq!(st::c_long_assertions(&unknown), None);

    // Extern call checker fails closed when `c_long` is called with `target: None`,
    // even for a small literal that fits every C data model.
    let callee = ExternCallee {
        name: "lrint".into(),
        trust: ExternTrust::Contracted,
        parameters: vec![CallParameter::Data(AbiType::F64)],
        result: CallResult::Data(AbiType::CLong),
        result_abi: AbiType::CLong,
        out_parameter: None,
        realloc_parameter: None,
        residence: None,
    };
    let mut callees = BTreeMap::new();
    callees.insert("lrint".into(), callee);
    let program = ExternProgram {
        entry: "main".into(),
        callees,
        errors: BTreeSet::new(),
        libraries: Vec::new(),
        events: vec![
            ExternEvent::Call(ExternCall {
                callee: "lrint".into(),
                arguments: vec![ExternArgument::Float {
                    ty: ScalarType::F64,
                    bits: i128::from(2.0f64.to_bits()),
                }],
                adapter: None,
                binding: Some(ScalarBinding {
                    value: 0,
                    outcome: Some(2),
                }),
            }),
            ExternEvent::Return,
        ],
        target: None,
        raises: false,
        float_effects: Default::default(),
    };
    let errors = check_extern_program(&program).expect_err("must refuse without RecordedTarget");
    assert!(
        errors
            .iter()
            .any(|err| err.to_string().contains("recorded target")),
        "expected recorded-target refusal, got {errors:#?}"
    );

    // With an LP64 recorded target, the same program is admitted and emits
    // `long lrint(double p0);` plus `<limits.h>` and `LONG_MAX == INT64_MAX`.
    let mut lp64_program = program.clone();
    lp64_program.target = Some(lp64_linux_target());
    let cert = check_extern_program(&lp64_program).expect("admitted on LP64");
    let emitted = qcore_core::extern_c_emit::emit_extern_c11(&lp64_program, &cert).unwrap();
    assert!(
        emitted.source.contains("long lrint(double p0);"),
        "{}",
        emitted.source
    );
    assert!(
        emitted.source.contains("#include <limits.h>"),
        "{}",
        emitted.source
    );
    assert!(
        emitted.source.contains("LONG_MAX == INT64_MAX"),
        "{}",
        emitted.source
    );

    // On LLP64 (Windows x64), a 64-bit outcome exceeding i32::MAX is refused,
    // while a 32-bit outcome is admitted and asserts `LONG_MAX == INT32_MAX`.
    let mut llp64_overflow = program.clone();
    llp64_overflow.target = Some(llp64_windows_target());
    if let ExternEvent::Call(call) = &mut llp64_overflow.events[0] {
        call.binding = Some(ScalarBinding {
            value: 0,
            outcome: Some(i128::from(i32::MAX) + 1),
        });
    }
    assert!(
        check_extern_program(&llp64_overflow).is_err(),
        "LLP64 must refuse 64-bit c_long outcome"
    );

    let mut llp64_ok = program;
    llp64_ok.target = Some(llp64_windows_target());
    let llp64_cert = check_extern_program(&llp64_ok).expect("32-bit outcome admitted on LLP64");
    let llp64_c = qcore_core::extern_c_emit::emit_extern_c11(&llp64_ok, &llp64_cert).unwrap();
    assert!(
        llp64_c.source.contains("LONG_MAX == INT32_MAX"),
        "{}",
        llp64_c.source
    );
}

#[test]
fn manifest_and_abi_spellings_round_trip_long_and_unsigned_long() {
    assert_eq!(AbiType::parse("c_long"), Some(AbiType::CLong));
    assert_eq!(AbiType::parse("c_ulong"), Some(AbiType::CULong));
    assert_eq!(AbiType::CLong.c_spelling(), "long");
    assert_eq!(AbiType::CULong.c_spelling(), "unsigned long");
    assert_eq!(parse_c_declaration_type("long"), Some(AbiType::CLong));
    assert_eq!(
        parse_c_declaration_type("unsigned long"),
        Some(AbiType::CULong)
    );
    assert_eq!(
        ScalarType::parse_admitting_c_long("c_long"),
        Some(ScalarType::CLong)
    );
    assert_eq!(
        ScalarType::parse_admitting_c_long("c_ulong"),
        Some(ScalarType::CULong)
    );
    // `ScalarType::parse` and `parse_admitting_floats` stay narrow so non-FFI
    // routes do not accidentally accept `c_long`/`c_ulong`.
    assert_eq!(ScalarType::parse("c_long"), None);
    assert_eq!(ScalarType::parse_admitting_floats("c_long"), None);

    let v1 = format!(
        "native_library manifest v1;\n\
         library libm_demo;\n\
         version 1.0.0;\n\
         artifact libm.a;\n\
         hash sha256:{};\n\
         data_model lp64;\n\
         unwinding abort;\n\
         allocator_custody closed;\n\
         thread_posture single_caller;\n\
         contract fn lrint(double) -> long from libm.qv;\n\
         contract fn u_inc(unsigned long) -> unsigned long from libm.qv;\n",
        "0".repeat(64)
    );
    let manifest = load_native_library_manifest(&v1).expect("v1 manifest with long parses");
    assert_eq!(
        manifest.contracted["lrint"].result,
        EntryType::Abi(AbiType::CLong)
    );
    assert_eq!(
        manifest.contracted["u_inc"].parameters,
        vec![EntryType::Abi(AbiType::CULong)]
    );
    assert_eq!(
        manifest.contracted["u_inc"].result,
        EntryType::Abi(AbiType::CULong)
    );
}

// ---------------------------------------------------------------------------
// Native Unix + Linux libm `lrint` and header declaration verification
// ---------------------------------------------------------------------------

#[cfg(unix)]
mod unix {
    use super::*;

    pub struct Scratch(PathBuf);

    impl Scratch {
        pub fn new(label: &str) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "qcore-w48-long-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub fn host_target() -> RecordedTarget {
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

    pub fn clang() -> String {
        std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into())
    }

    pub const BUILDS: [(&str, &[&str]); 3] = [
        (
            "O0-ubsan",
            &[
                "-O0",
                "-fsanitize=undefined,integer",
                "-fno-sanitize=float-divide-by-zero",
                "-fno-sanitize-recover=all",
            ],
        ),
        (
            "O2-ubsan",
            &[
                "-O2",
                "-fsanitize=undefined,integer",
                "-fno-sanitize=float-divide-by-zero",
                "-fno-sanitize-recover=all",
            ],
        ),
        ("O2", &["-O2"]),
    ];

    pub fn contract(name: &str, parameters: &[(&str, &str)], result: &str) -> String {
        let mut text = format!(
            "[| quant #c_ffi |]\nextern fn {name}({}) -> {result}\ncontract {{\n    requires resource_contract_v1;\n",
            parameters
                .iter()
                .map(|(p, ty)| format!("{p}: {ty}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        for (p, _) in parameters {
            text.push_str(&format!("    ensures normal resource_borrowed({p});\n"));
        }
        text.push_str("    ensures normal resource_return_none();\n};\n");
        text
    }

    pub fn compile(
        path: &Path,
        source: &str,
        contracts: &BTreeMap<String, String>,
        manifests: Option<BTreeMap<String, String>>,
        target: Option<&RecordedTarget>,
    ) -> Result<CompiledModule, Vec<FileDiagnostic>> {
        compile_files_for_target(
            &[SourceFile::new(path.display().to_string(), source)],
            &CompileOptions {
                extern_contracts: Some(contracts.clone()),
                native_libraries: manifests,
                ..CompileOptions::default()
            },
            target,
        )
    }

    pub fn build_and_run(
        dir: &Path,
        c: &str,
        includes: &[&Path],
        libraries: &[&Path],
        flags: &[&str],
    ) -> Result<(String, String, Option<i32>), String> {
        std::fs::write(dir.join("main.c"), c).unwrap();
        let mut command = Command::new(clang());
        command
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic",
                "-ffp-contract=off",
            ])
            .args(flags);
        for include in includes {
            command.arg("-I").arg(include);
        }
        command.arg(dir.join("main.c"));
        command.args(libraries);
        let out = command
            .arg("-o")
            .arg(dir.join("main"))
            .output()
            .expect("Clang is required for this native row");
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        let run = Command::new(dir.join("main"))
            .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
            .output()
            .unwrap();
        Ok((
            String::from_utf8(run.stdout).unwrap(),
            String::from_utf8(run.stderr).unwrap(),
            run.status.code(),
        ))
    }
}

#[cfg(target_os = "linux")]
fn libm_path(file: &str) -> PathBuf {
    let out = Command::new(unix::clang())
        .arg(format!("-print-file-name={file}"))
        .output()
        .unwrap();
    let path = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim());
    assert!(
        path.is_absolute() && path.is_file(),
        "`{file}` is not installed where Clang links it from: {}",
        path.display()
    );
    path
}

#[cfg(target_os = "linux")]
#[test]
fn libm_lrint_links_and_runs_natively_as_c_long_under_three_builds() {
    use unix::*;
    let target = host_target();
    let scratch = Scratch::new("libm-lrint");
    let artifact = libm_path("libm.so");
    let contracts = BTreeMap::from([(
        "libm.qv".to_owned(),
        format!(
            "module contract;\n\n{}",
            contract("lrint", &[("x", "f64")], "c_long")
        ),
    )]);
    let generated = qrlib::manifest(
        "libm",
        LinkageKind::Dynamic,
        &artifact,
        None,
        &target,
        &contracts,
    );
    // The generated `.qrlib` spells the C signature with `long`, not `int64_t`.
    assert!(
        generated
            .text
            .contains("contract fn lrint(double) -> long from libm.qv"),
        "{}",
        generated.text
    );
    let manifest = load_native_library_manifest(&generated.text).unwrap();
    assert_eq!(
        manifest.contracted["lrint"].result,
        EntryType::Abi(AbiType::CLong)
    );

    // Header declaration verification against system `<math.h>` accepts
    // `long lrint(double)`.
    let expected = [qcore_c_gateway::ffi_layout::ExpectedCFunction {
        symbol: "lrint",
        parameters: vec!["double".into()],
        result: "long".into(),
    }];
    qcore_c_gateway::ffi_layout::verify_header_declarations(
        "<math.h>",
        b"",
        &target.compiler,
        &target.triple,
        &expected,
    )
    .expect("<math.h> must verify `long lrint(double)`");

    let source = "\
#import std.ffi.unsafe;
#import std.extern;
#import std.fmt;
#import std.io;
extern library libm;
extern fn lrint(x: f64) -> c_long;
fn main() -> unit effects { io } {
    let a = lrint(2.5) succeeds 2;
    print dec a;
    let b = lrint(3.5) succeeds 4;
    print dec b;
    let c = lrint(-3.5) succeeds -4;
    print dec c;
    print hex b;
    return;
}
";
    // Without a recorded target, compilation fails closed.
    let no_target = compile(
        &scratch.path().join("main.qr"),
        source,
        &contracts,
        Some(generated.selection()),
        None,
    );
    assert!(
        no_target.is_err(),
        "FFI program using c_long must refuse without a RecordedTarget"
    );

    let compiled = compile(
        &scratch.path().join("main.qr"),
        source,
        &contracts,
        Some(generated.selection()),
        Some(&target),
    )
    .expect("libm lrint compiles on Linux LP64");

    let c_source = compiled.c_source.as_deref().unwrap();
    assert!(
        c_source.contains("long lrint(double x);"),
        "expected `long lrint(double x);` in emitted C:\n{c_source}"
    );
    assert!(
        c_source.contains("#include <limits.h>"),
        "expected `#include <limits.h>` in emitted C:\n{c_source}"
    );
    assert!(
        c_source.contains("LONG_MAX == INT64_MAX"),
        "expected LP64 LONG_MAX static assert in emitted C:\n{c_source}"
    );

    let qcore_compiler::CheckedSourceModule::Ffi(checked) = &compiled.checked else {
        panic!("not the FFI route");
    };
    let expected_stdout =
        qcore_core::ffi::reference_stream(&checked.certificate, qcore_core::std_io::Stream::Out);
    let expected_stderr =
        qcore_core::ffi::reference_stream(&checked.certificate, qcore_core::std_io::Stream::Err);
    assert_eq!(expected_stdout, "2\n4\n-4\n0x0000000000000004\n");

    let plan = generated.link_plan();
    for (label, flags) in BUILDS {
        let (stdout, stderr, status) =
            build_and_run(scratch.path(), c_source, &[], &[&plan.input], flags)
                .unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_eq!(status, Some(0), "{label}: {stderr}");
        assert_eq!(stdout, expected_stdout, "{label}");
        assert_eq!(stderr, expected_stderr, "{label}");
    }
}

#[cfg(unix)]
#[test]
fn card_built_c_library_verifies_long_and_unsigned_long_headers_and_refuses_mismatches() {
    use unix::*;
    let target = host_target();
    let scratch = Scratch::new("c-long-lib");
    let header = "\
#ifndef QR_LONG_H
#define QR_LONG_H
long qr_neg_long(long x);
unsigned long qr_inc_ulong(unsigned long x);
long long qr_ll(long long x);
#endif
";
    let c_impl = "\
#include \"qr_long.h\"
long qr_neg_long(long x) { return -x; }
unsigned long qr_inc_ulong(unsigned long x) { return x + 1UL; }
long long qr_ll(long long x) { return x; }
";
    let header_path = scratch.path().join("qr_long.h");
    let c_path = scratch.path().join("qr_long.c");
    std::fs::write(&header_path, header).unwrap();
    std::fs::write(&c_path, c_impl).unwrap();
    let archive = qrlib::static_library(scratch.path(), "qr_long", &[c_path], &[scratch.path()]);

    let contracts = BTreeMap::from([(
        "qr_long.qv".to_owned(),
        format!(
            "module contract;\n\n{}\n{}",
            contract("qr_neg_long", &[("x", "c_long")], "c_long"),
            contract("qr_inc_ulong", &[("x", "c_ulong")], "c_ulong"),
        ),
    )]);
    let generated = qrlib::manifest(
        "qr_long",
        LinkageKind::Static,
        &archive,
        Some(&header_path),
        &target,
        &contracts,
    );
    assert!(
        generated
            .text
            .contains("contract fn qr_neg_long(long) -> long from qr_long.qv"),
        "{}",
        generated.text
    );
    assert!(
        generated
            .text
            .contains("contract fn qr_inc_ulong(unsigned long) -> unsigned long from qr_long.qv"),
        "{}",
        generated.text
    );

    // Negative control: `long long` in the C header must NOT match `c_long`!
    let mismatch = [qcore_c_gateway::ffi_layout::ExpectedCFunction {
        symbol: "qr_ll",
        parameters: vec!["long".into()],
        result: "long".into(),
    }];
    let err = qcore_c_gateway::ffi_layout::verify_header_declarations(
        &header_path.display().to_string(),
        header.as_bytes(),
        &target.compiler,
        &target.triple,
        &mismatch,
    )
    .expect_err("`long long` must not match `long`");
    assert!(
        matches!(
            err,
            qcore_c_gateway::ffi_layout::HeaderDeclRefusal::ReturnTypeMismatch { .. }
                | qcore_c_gateway::ffi_layout::HeaderDeclRefusal::ParameterTypeMismatch { .. }
                | qcore_c_gateway::ffi_layout::HeaderDeclRefusal::SignatureMismatch { .. }
        ),
        "unexpected refusal: {err:?}"
    );

    let source = "\
#import std.ffi.unsafe;
#import std.extern;
#import std.fmt;
#import std.io;
extern library qr_long;
extern fn qr_neg_long(x: c_long) -> c_long;
extern fn qr_inc_ulong(x: c_ulong) -> c_ulong;
fn main() -> unit effects { io } {
    let a = qr_neg_long(42) succeeds -42;
    print dec a;
    let b = qr_inc_ulong(99) succeeds 100;
    print dec b;
    return;
}
";
    let compiled = compile(
        &scratch.path().join("main.qr"),
        source,
        &contracts,
        Some(generated.selection()),
        Some(&target),
    )
    .expect("card-built c_long/c_ulong library compiles");
    let c_source = compiled.c_source.as_deref().unwrap();
    assert!(c_source.contains("long qr_neg_long(long x);"), "{c_source}");
    assert!(
        c_source.contains("unsigned long qr_inc_ulong(unsigned long x);"),
        "{c_source}"
    );
    let plan = generated.link_plan();
    for (label, flags) in BUILDS {
        let (stdout, stderr, status) = build_and_run(
            scratch.path(),
            c_source,
            &[scratch.path()],
            &[&plan.input],
            flags,
        )
        .unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_eq!(status, Some(0), "{label}: {stderr}");
        assert_eq!(stdout, "-42\n100\n", "{label}");
        assert_eq!(stderr, "", "{label}");
    }
}
