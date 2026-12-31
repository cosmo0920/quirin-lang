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

//! Card `W48-QRLIB-HEADER-DECLARATIONS`: a manifest header (even for
//! scalar-only callees without `struct!`) is read by the recorded compiler's
//! typed AST, and `.qrlib` generation refuses fail-closed whenever a bound
//! function is absent from the header or its C parameter count, parameter
//! types, return type, or variadic status disagrees with the contract.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qcore_c_gateway::ffi_layout::HeaderDeclRefusal;
use qcore_c_gateway::linkage::generate::{GenerationInputs, GenerationRefusal, generate};
use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_core::native_library::{LinkageKind, load_native_library_manifest};

#[path = "../../tests/support/qrlib.rs"]
mod qrlib;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-w48-hdr-decls-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn host_target() -> RecordedTarget {
    let (compiler, triple) = qcore_c_gateway::ffi_layout::running_compiler()
        .expect("Clang is required for the FFI header declaration probe");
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

fn contract(name: &str, parameters: &[(&str, &str)], result: &str) -> String {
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

fn module(contracts: &[String]) -> String {
    format!("module contract;\n\n{}", contracts.join("\n"))
}

// Windows LLP64-safe C implementation: fixed-width `int32_t`, `double`, and
// `size_t` (never plain `long`).
const SCALAR_C: &str = "\
#include <stddef.h>
#include <stdint.h>
double my_add(double a, double b) { return a + b; }
int32_t my_inc(int32_t x) { return x + 1; }
size_t my_id_size(size_t n) { return n; }
";

fn scalar_contracts() -> BTreeMap<String, String> {
    BTreeMap::from([(
        "scalar.qv".to_owned(),
        module(&[
            contract("my_add", &[("a", "f64"), ("b", "f64")], "f64"),
            contract("my_inc", &[("x", "i32")], "i32"),
            contract("my_id_size", &[("n", "usize")], "usize"),
        ]),
    )])
}

fn build_scalar_archive(dir: &Path) -> PathBuf {
    let c_path = dir.join("scalar.c");
    std::fs::write(&c_path, SCALAR_C).unwrap();
    qrlib::static_library(dir, "qr_scalar", &[c_path], &[dir])
}

fn generate_with_header(
    archive: &Path,
    header_path: &Path,
    contracts: &BTreeMap<String, String>,
) -> Result<qcore_c_gateway::linkage::generate::GeneratedManifest, GenerationRefusal> {
    let artifact_ref = archive.display().to_string();
    let header_ref = header_path.display().to_string();
    let header_bytes = std::fs::read(header_path).unwrap();
    let target = host_target();
    let inputs = GenerationInputs {
        library: "qr_scalar",
        version: "0.1.0",
        linkage: LinkageKind::Static,
        artifact: &artifact_ref,
        header: Some((&header_ref, &header_bytes)),
        target: &target,
        unwinding: "abort",
        allocator_custody: "closed",
        thread_posture: "single_caller",
        contracts,
        os_build: None,
    };
    let loader = |reference: &str| std::fs::read(reference).map_err(|e| e.to_string());
    generate(&inputs, &loader, None)
}

#[test]
fn matching_scalar_only_header_succeeds_and_generates_valid_manifest() {
    let scratch = Scratch::new("matching");
    let archive = build_scalar_archive(scratch.path());
    let header = scratch.path().join("scalar.h");
    std::fs::write(
        &header,
        "#ifndef SCALAR_H\n#define SCALAR_H\n#include <stddef.h>\n#include <stdint.h>\ndouble my_add(double a, double b);\nint32_t my_inc(int32_t x);\nsize_t my_id_size(size_t n);\n#endif\n",
    )
    .unwrap();
    let generated = generate_with_header(&archive, &header, &scalar_contracts())
        .expect("matching scalar-only header must generate a valid manifest");
    let parsed = load_native_library_manifest(&generated.text).unwrap();
    assert_eq!(parsed, generated.manifest);
    assert!(parsed.header.is_some());
    assert!(parsed.contracted.contains_key("my_add"));
    assert!(parsed.contracted.contains_key("my_inc"));
    assert!(parsed.contracted.contains_key("my_id_size"));
}

#[test]
fn mismatched_return_type_refuses_fail_closed() {
    let scratch = Scratch::new("ret-mismatch");
    let archive = build_scalar_archive(scratch.path());
    let header = scratch.path().join("scalar.h");
    // Header says `float`, contract says `f64` (`double`).
    std::fs::write(
        &header,
        "#include <stddef.h>\n#include <stdint.h>\nfloat my_add(double a, double b);\nint32_t my_inc(int32_t x);\nsize_t my_id_size(size_t n);\n",
    )
    .unwrap();
    let err = generate_with_header(&archive, &header, &scalar_contracts()).unwrap_err();
    assert!(
        matches!(
            &err,
            GenerationRefusal::HeaderDeclaration(HeaderDeclRefusal::ReturnTypeMismatch {
                symbol,
                ..
            }) if symbol == "my_add"
        ),
        "expected ReturnTypeMismatch for my_add, got: {err}"
    );
}

#[test]
fn mismatched_parameter_type_refuses_fail_closed() {
    let scratch = Scratch::new("param-type-mismatch");
    let archive = build_scalar_archive(scratch.path());
    let header = scratch.path().join("scalar.h");
    // Header says `int64_t`, contract says `i32` (`int32_t`).
    std::fs::write(
        &header,
        "#include <stddef.h>\n#include <stdint.h>\ndouble my_add(double a, double b);\nint32_t my_inc(int64_t x);\nsize_t my_id_size(size_t n);\n",
    )
    .unwrap();
    let err = generate_with_header(&archive, &header, &scalar_contracts()).unwrap_err();
    assert!(
        matches!(
            &err,
            GenerationRefusal::HeaderDeclaration(HeaderDeclRefusal::ParameterTypeMismatch {
                symbol,
                index: 0,
                ..
            }) if symbol == "my_inc"
        ),
        "expected ParameterTypeMismatch at index 0 for my_inc, got: {err}"
    );
}

#[test]
fn mismatched_parameter_count_refuses_fail_closed() {
    let scratch = Scratch::new("param-count-mismatch");
    let archive = build_scalar_archive(scratch.path());
    let header = scratch.path().join("scalar.h");
    // Header declares 2 parameters for `my_inc`; contract declares 1.
    std::fs::write(
        &header,
        "#include <stddef.h>\n#include <stdint.h>\ndouble my_add(double a, double b);\nint32_t my_inc(int32_t x, int32_t y);\nsize_t my_id_size(size_t n);\n",
    )
    .unwrap();
    let err = generate_with_header(&archive, &header, &scalar_contracts()).unwrap_err();
    assert!(
        matches!(
            &err,
            GenerationRefusal::HeaderDeclaration(HeaderDeclRefusal::ParameterCountMismatch {
                symbol,
                header_count: 2,
                contract_count: 1,
                ..
            }) if symbol == "my_inc"
        ),
        "expected ParameterCountMismatch for my_inc, got: {err}"
    );
}

#[test]
fn missing_declaration_in_header_refuses_fail_closed() {
    let scratch = Scratch::new("missing-decl");
    let archive = build_scalar_archive(scratch.path());
    let header = scratch.path().join("scalar.h");
    // Omits `my_inc`.
    std::fs::write(
        &header,
        "#include <stddef.h>\n#include <stdint.h>\ndouble my_add(double a, double b);\nsize_t my_id_size(size_t n);\n",
    )
    .unwrap();
    let err = generate_with_header(&archive, &header, &scalar_contracts()).unwrap_err();
    assert!(
        matches!(
            &err,
            GenerationRefusal::HeaderDeclaration(HeaderDeclRefusal::MissingDeclaration {
                symbol,
                ..
            }) if symbol == "my_inc"
        ),
        "expected MissingDeclaration for my_inc, got: {err}"
    );
}

#[test]
fn variadic_declaration_in_header_refuses_fail_closed() {
    let scratch = Scratch::new("variadic-decl");
    let archive = build_scalar_archive(scratch.path());
    let header = scratch.path().join("scalar.h");
    std::fs::write(
        &header,
        "#include <stddef.h>\n#include <stdint.h>\ndouble my_add(double a, double b);\nint32_t my_inc(int32_t x, ...);\nsize_t my_id_size(size_t n);\n",
    )
    .unwrap();
    let err = generate_with_header(&archive, &header, &scalar_contracts()).unwrap_err();
    assert!(
        matches!(
            &err,
            GenerationRefusal::HeaderDeclaration(HeaderDeclRefusal::VariadicMismatch {
                symbol,
                ..
            }) if symbol == "my_inc"
        ),
        "expected VariadicMismatch for my_inc, got: {err}"
    );
}

#[test]
fn malformed_header_refuses_fail_closed() {
    let scratch = Scratch::new("malformed-header");
    let archive = build_scalar_archive(scratch.path());
    let header = scratch.path().join("scalar.h");
    std::fs::write(&header, "int32_t my_inc(int32_t x\n").unwrap();
    let err = generate_with_header(&archive, &header, &scalar_contracts()).unwrap_err();
    assert!(
        matches!(
            &err,
            GenerationRefusal::HeaderDeclaration(HeaderDeclRefusal::UnreadableHeader { .. })
        ),
        "expected UnreadableHeader for malformed header, got: {err}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn system_math_header_checks_libm_declarations_and_rejects_mismatch() {
    let out =
        std::process::Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into()))
            .arg("-print-file-name=libm.so")
            .output()
            .unwrap();
    let libm = PathBuf::from(String::from_utf8(out.stdout).unwrap().trim());
    assert!(libm.is_absolute() && libm.is_file());
    let artifact_ref = libm.display().to_string();
    let target = host_target();
    let loader = |reference: &str| std::fs::read(reference).map_err(|e| e.to_string());

    // Matching `<math.h>` declarations: `sqrt`, `ilogb`, `fmax`.
    let good_contracts = BTreeMap::from([(
        "libm.qv".to_owned(),
        module(&[
            contract("sqrt", &[("x", "f64")], "f64"),
            contract("ilogb", &[("x", "f64")], "i32"),
            contract("fmax", &[("x", "f64"), ("y", "f64")], "f64"),
        ]),
    )]);
    let inputs = GenerationInputs {
        library: "libm",
        version: "system",
        linkage: LinkageKind::Dynamic,
        artifact: &artifact_ref,
        header: Some(("<math.h>", b"/* system <math.h> */")),
        target: &target,
        unwinding: "abort",
        allocator_custody: "closed",
        thread_posture: "single_caller",
        contracts: &good_contracts,
        os_build: None,
    };
    let generated =
        generate(&inputs, &loader, None).expect("matching <math.h> declarations must succeed");
    assert_eq!(
        generated.manifest.header.as_ref().unwrap().reference,
        "<math.h>"
    );

    // Mismatched contract against `<math.h>`: `sqrt` declared returning `f32`.
    let bad_contracts = BTreeMap::from([(
        "libm.qv".to_owned(),
        module(&[contract("sqrt", &[("x", "f64")], "f32")]),
    )]);
    let bad_inputs = GenerationInputs {
        contracts: &bad_contracts,
        ..inputs
    };
    let err = generate(&bad_inputs, &loader, None).unwrap_err();
    assert!(
        matches!(
            &err,
            GenerationRefusal::HeaderDeclaration(HeaderDeclRefusal::ReturnTypeMismatch {
                symbol,
                ..
            }) if symbol == "sqrt"
        ),
        "expected ReturnTypeMismatch for sqrt against <math.h>, got: {err}"
    );
}
