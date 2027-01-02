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

//! Conformance suite for card `NATIVE-HEADER-ABI-ENUM-CONST-PP`.
//!
//! Verifies that `qcore_core::native_library_header` (the raw exported-header
//! reader without Clang):
//! - admits plain scalar, `T *`, `const T *`, and `T **` signatures;
//! - refuses enumeration values fail-closed (no Clang target integer type);
//! - refuses pointers to pointers to `const` (`const T **`, `T const **`,
//!   `T * const *`, `const T * const *`) and multi-hop typedef chains carrying
//!   `const` on the pointee or slot fail-closed;
//! - refuses GNU `transparent_union` parameters and leading `__extension__`
//!   declarations fail-closed.

use std::collections::BTreeMap;

use qcore_core::native_library::NativeLibraries;
use qcore_core::native_library_header::{
    HeaderDisagreement, HeaderFailure, HeaderRefusal, HeaderSource, check_header_bindings,
};

const ARTIFACT_HASH: &str =
    "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const HEADER_DIGEST: &str =
    "sha256:1111111111111111111111111111111111111111111111111111111111111111";

fn guarded(body: &str) -> String {
    format!("#ifndef DEMO_H\n#define DEMO_H\n{body}\n#endif /* DEMO_H */\n")
}

fn check(entries: &str, header: &str) -> Result<(), HeaderFailure> {
    let entries: String = entries
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.contains('*') && trimmed.starts_with("unchecked fn ") && trimmed.ends_with(';')
            {
                let rest = trimmed
                    .strip_prefix("unchecked fn ")
                    .unwrap()
                    .strip_suffix(';')
                    .unwrap();
                format!("contract fn {rest} from contracts/demo.qv;")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let manifest = format!(
        "native_library manifest v1;\n\
         library demo;\n\
         version 0.1.0;\n\
         artifact libdemo.a;\n\
         hash {ARTIFACT_HASH};\n\
         data_model lp64;\n\
         unwinding abort;\n\
         allocator_custody closed;\n\
         thread_posture single_caller;\n\
         header include/demo.h;\n\
         header_hash {HEADER_DIGEST};\n\
         {entries}\n"
    );
    let mut manifests = BTreeMap::new();
    manifests.insert("demo.qrlib".to_owned(), manifest);
    let libraries = NativeLibraries::load(&manifests).expect("manifest loads");
    let mut sources = BTreeMap::new();
    sources.insert(
        "include/demo.h".to_owned(),
        HeaderSource {
            reference: "include/demo.h",
            text: header,
            measured_digest: HEADER_DIGEST,
        },
    );
    check_header_bindings(&libraries, &sources)
}

fn refusal(failure: HeaderFailure) -> HeaderRefusal {
    match failure {
        HeaderFailure::Unreadable(refusal) => refusal,
        other => panic!("expected an unreadable-header refusal, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Positive controls: plain scalar, T *, const T *, and T **
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_scalar_and_single_or_mut_double_pointers_agree() {
    let header = guarded(
        "int32_t demo_scalar(int32_t a, uint32_t b);\n\
         uint8_t *demo_mut_ptr(uint8_t *buf, uint32_t n);\n\
         int32_t demo_const_ptr(const uint8_t *buf, uint32_t n);\n\
         int32_t demo_mut_pp(uint8_t **out);\n",
    );
    let entries = "\
        unchecked fn demo_scalar(int32_t, uint32_t) -> int32_t;\n\
        unchecked fn demo_mut_ptr(uint8_t *, uint32_t) -> uint8_t *;\n\
        unchecked fn demo_const_ptr(const uint8_t *, uint32_t) -> int32_t;\n\
        unchecked fn demo_mut_pp(uint8_t **) -> int32_t;";
    assert_eq!(check(entries, &header), Ok(()));
}

#[test]
fn positive_control_multihop_const_pointee_typedef_preserves_const() {
    let header = guarded(
        "typedef uint8_t byte_t;\n\
         typedef const byte_t *cbyte_ptr_t;\n\
         int32_t demo_read(cbyte_ptr_t buf);\n",
    );
    assert_eq!(
        check(
            "unchecked fn demo_read(const uint8_t *) -> int32_t;",
            &header,
        ),
        Ok(())
    );
    // Must NOT fail open to mutable `uint8_t *`.
    let err = check("unchecked fn demo_read(uint8_t *) -> int32_t;", &header).unwrap_err();
    assert!(matches!(
        err,
        HeaderFailure::Disagreement {
            disagreement: HeaderDisagreement::Parameter { parameter: 0, .. },
            ..
        }
    ));
}

// ---------------------------------------------------------------------------
// Fail-closed refusal of enumeration parameters and results (no Clang)
// ---------------------------------------------------------------------------

#[test]
fn enumeration_parameter_refuses_fail_closed() {
    let header = guarded("int32_t demo_set_mode(enum demo_mode mode);");
    let err = check("unchecked fn demo_set_mode(int32_t) -> int32_t;", &header).unwrap_err();
    assert_eq!(
        refusal(err),
        HeaderRefusal::UnreadableParameter {
            manifest: "demo.qrlib".to_owned(),
            reference: "include/demo.h".to_owned(),
            symbol: "demo_set_mode".to_owned(),
            parameter: 0,
            spelling: "enum demo_mode mode".to_owned(),
        }
    );
}

#[test]
fn enumeration_result_refuses_fail_closed() {
    let header = guarded("enum demo_mode demo_get_mode(void);");
    let err = check("unchecked fn demo_get_mode() -> uint32_t;", &header).unwrap_err();
    assert_eq!(
        refusal(err),
        HeaderRefusal::UnreadableResult {
            manifest: "demo.qrlib".to_owned(),
            reference: "include/demo.h".to_owned(),
            symbol: "demo_get_mode".to_owned(),
            spelling: "enum demo_mode".to_owned(),
        }
    );
}

// ---------------------------------------------------------------------------
// Fail-closed refusal of pointers to pointers to const and qualified slots
// ---------------------------------------------------------------------------

#[test]
fn const_t_double_pointer_parameter_refuses_fail_closed() {
    let header = guarded("int32_t demo_out_const(const uint8_t **out);");
    let err = check(
        "unchecked fn demo_out_const(uint8_t **) -> int32_t;",
        &header,
    )
    .unwrap_err();
    assert_eq!(
        refusal(err),
        HeaderRefusal::UnreadableParameter {
            manifest: "demo.qrlib".to_owned(),
            reference: "include/demo.h".to_owned(),
            symbol: "demo_out_const".to_owned(),
            parameter: 0,
            spelling: "const uint8_t * * out".to_owned(),
        }
    );
}

#[test]
fn t_const_double_pointer_parameter_refuses_fail_closed() {
    let header = guarded("int32_t demo_out_t_const(uint8_t const **out);");
    let err = check(
        "unchecked fn demo_out_t_const(uint8_t **) -> int32_t;",
        &header,
    )
    .unwrap_err();
    assert_eq!(
        refusal(err),
        HeaderRefusal::UnreadableParameter {
            manifest: "demo.qrlib".to_owned(),
            reference: "include/demo.h".to_owned(),
            symbol: "demo_out_t_const".to_owned(),
            parameter: 0,
            spelling: "uint8_t const * * out".to_owned(),
        }
    );
}

#[test]
fn const_t_double_pointer_result_refuses_fail_closed() {
    let header = guarded("const uint8_t **demo_ret_const_pp(void);");
    let err = check("unchecked fn demo_ret_const_pp() -> uint8_t **;", &header).unwrap_err();
    assert_eq!(
        refusal(err),
        HeaderRefusal::UnreadableResult {
            manifest: "demo.qrlib".to_owned(),
            reference: "include/demo.h".to_owned(),
            symbol: "demo_ret_const_pp".to_owned(),
            spelling: "const uint8_t * *".to_owned(),
        }
    );
}

#[test]
fn qualified_slot_double_pointers_refuse_fail_closed() {
    for (sym, decl) in [
        ("demo_slot_const", "int32_t demo_slot_const(uint8_t * const *out);"),
        (
            "demo_both_const",
            "int32_t demo_both_const(const uint8_t * const *out);",
        ),
    ] {
        let header = guarded(decl);
        let entry = format!("unchecked fn {sym}(uint8_t **) -> int32_t;");
        let err = check(&entry, &header).unwrap_err();
        assert!(
            matches!(
                refusal(err),
                HeaderRefusal::UnreadableParameter { parameter: 0, .. }
            ),
            "expected UnreadableParameter for {decl}"
        );
    }
}

#[test]
fn typedef_chain_const_double_pointer_refuses_fail_closed() {
    // Regression guard: multi-hop typedef chains must never drop `const` on
    // the inner pointee and fail open to `uint8_t **`.
    let header = guarded(
        "typedef uint8_t byte_t;\n\
         typedef const byte_t *cbyte_ptr_t;\n\
         int32_t demo_td_const_pp(cbyte_ptr_t *out);\n",
    );
    let err = check(
        "unchecked fn demo_td_const_pp(uint8_t **) -> int32_t;",
        &header,
    )
    .unwrap_err();
    assert!(matches!(
        refusal(err),
        HeaderRefusal::UnreadableParameter { parameter: 0, .. }
    ));
}

#[test]
fn aggregate_typedef_chain_const_double_pointer_refuses_fail_closed() {
    let header = guarded(
        "typedef struct { int32_t x; } obj_t;\n\
         typedef const obj_t *cobj_ptr_t;\n\
         int32_t demo_obj_const_pp(cobj_ptr_t *out);\n",
    );
    let err = check(
        "unchecked fn demo_obj_const_pp(uint8_t **) -> int32_t;",
        &header,
    )
    .unwrap_err();
    assert!(matches!(
        refusal(err),
        HeaderRefusal::UnreadableParameter { parameter: 0, .. }
    ));
}

#[test]
fn typedef_qualified_slot_double_pointer_refuses_fail_closed() {
    let header = guarded(
        "typedef uint8_t *mut_ptr_t;\n\
         int32_t demo_td_slot(const mut_ptr_t *out);\n",
    );
    let err = check(
        "unchecked fn demo_td_slot(uint8_t **) -> int32_t;",
        &header,
    )
    .unwrap_err();
    assert!(matches!(
        refusal(err),
        HeaderRefusal::UnreadableParameter { parameter: 0, .. }
    ));
}

// ---------------------------------------------------------------------------
// Amended W43-LIBC-ABI-READER-SHAPES: transparent_union & __extension__
// ---------------------------------------------------------------------------

#[test]
fn gnu_transparent_union_parameter_refuses_fail_closed() {
    let header = guarded(
        "typedef union { uint8_t *a; void *b; } __attribute__((__transparent_union__)) tu_t;\n\
         int32_t demo_tu(tu_t arg);\n",
    );
    let err = check("unchecked fn demo_tu(uint8_t *) -> int32_t;", &header).unwrap_err();
    assert!(matches!(
        refusal(err),
        HeaderRefusal::UnreadableParameter { parameter: 0, .. }
    ));
}

#[test]
fn leading_extension_declaration_refuses_fail_closed() {
    let header = guarded("__extension__ int32_t demo_ext(int32_t x);");
    let err = check("unchecked fn demo_ext(int32_t) -> int32_t;", &header).unwrap_err();
    assert_eq!(
        refusal(err),
        HeaderRefusal::UnreadableResult {
            manifest: "demo.qrlib".to_owned(),
            reference: "include/demo.h".to_owned(),
            symbol: "demo_ext".to_owned(),
            spelling: "__extension__ int32_t".to_owned(),
        }
    );
}
