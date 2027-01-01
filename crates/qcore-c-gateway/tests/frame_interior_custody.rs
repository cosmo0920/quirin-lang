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

//! Frame-interior custody tests (`QCore.FrameInteriorCustody`):
//! stack-allocated containers owning an interior heap member (`mp_sbuf.data`)
//! across `resource_interior_limited_{init,owned,released}`, registered
//! frame-interior writer callbacks, and move-out into `*out_buf`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = r#"
module contract;

extern fn sbuf_init(sbuf: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(sbuf);
    ensures normal resource_interior_limited_init(sbuf, data);
    ensures normal resource_return_none();
};

extern fn sbuf_destroy(sbuf: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(sbuf);
    ensures normal resource_interior_limited_released(sbuf, data);
    ensures normal resource_return_none();
};

extern fn sbuf_write(data: ptr<mut, u8>, buf: ptr<const, u8>, len: usize) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(data);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(len);
    ensures normal resource_interior_limited_owned(data, data);
    ensures normal resource_return_none();
};

extern fn packer_init(pk: ptr<mut, u8>, data: ptr<mut, u8>, callback: fnptr) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pk);
    ensures normal resource_borrowed(data);
    ensures normal resource_borrowed(callback);
    ensures normal resource_retained_by(data, pk);
    ensures normal resource_callback_registered(callback, pk);
    ensures normal resource_return_none();
};

extern fn pack_object(pk: ptr<mut, u8>, d: record) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pk);
    ensures normal resource_borrowed(d);
    ensures normal resource_callback_registry_invoked(pk, _, _, _);
    ensures normal resource_return_none();
};

extern fn format_msgpack(log_event: ptr<mut, u8>, out_buf: ptr<mut, ptr<mut, u8>>, out_size: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(log_event);
    ensures normal resource_out(out_buf, nullable);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_return_none();
};

extern fn copy_bytes(dest: ptr<mut, u8>, src: ptr<const, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dest);
    ensures normal resource_borrowed(src);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_alias(dest, nonnull);
};

extern fn helper_pack(pk: ptr<mut, u8>, d: record) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pk);
    ensures normal resource_borrowed(d);
    ensures normal resource_callback_registry_invoked(pk, _, _, _);
    ensures normal resource_return_none();
};
"#;

const HEADER: &str = r#"
typedef __SIZE_TYPE__ size_t;
typedef int (*packer_write_cb)(void *data, const char *buf, size_t len);
typedef struct msgpack_packer {
    void *data;
    packer_write_cb callback;
} msgpack_packer;
typedef struct msgpack_sbuffer {
    size_t size;
    char *data;
    size_t alloc;
} msgpack_sbuffer;
typedef struct msgpack_object {
    int type;
} msgpack_object;
struct log_event {
    msgpack_object *body;
};
void sbuf_init(msgpack_sbuffer *sbuf);
void sbuf_destroy(msgpack_sbuffer *sbuf);
int sbuf_write(void *data, const char *buf, size_t len);
void packer_init(msgpack_packer *pk, void *data, packer_write_cb cb);
int pack_object(msgpack_packer *pk, msgpack_object d);
void *copy_bytes(void *dest, const void *src, size_t n);
"#;

fn analyze(entry: &str, body: &str) -> BTreeMap<String, LegacyFunctionSummary> {
    let mut sources = BTreeMap::new();
    sources.insert("frame_interior.qv".to_owned(), CONTRACTS.to_owned());
    let contracts = load_resource_contract_sources(&sources).expect("contracts load");
    let source = format!("{HEADER}\n{body}");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, entry, &contracts).expect("analysis completes");
    match result {
        UnrestrictedLegacyResult::Safe(cert) => cert.summary.functions,
        UnrestrictedLegacyResult::Unsafe(summary) => summary.functions,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions,
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn init_pack_move_out_certifies_safe() {
    let report = analyze(
        "format_msgpack",
        "int format_msgpack(struct log_event *ev, void **out_buf, size_t *out_size) {\n\
             msgpack_packer mp_pck;\n\
             msgpack_sbuffer mp_sbuf;\n\
             sbuf_init(&mp_sbuf);\n\
             packer_init(&mp_pck, &mp_sbuf, sbuf_write);\n\
             pack_object(&mp_pck, *ev->body);\n\
             *out_buf = mp_sbuf.data;\n\
             *out_size = mp_sbuf.size;\n\
             return 0;\n\
         }\n",
    );
    let func = &report["format_msgpack"];
    assert_eq!(func.status, AnalysisStatus::Safe, "{:?}", func.diagnostics);
}

#[test]
fn init_pack_destroy_certifies_safe() {
    let report = analyze(
        "subject",
        "int subject(struct log_event *ev) {\n\
             msgpack_packer mp_pck;\n\
             msgpack_sbuffer mp_sbuf;\n\
             sbuf_init(&mp_sbuf);\n\
             packer_init(&mp_pck, &mp_sbuf, sbuf_write);\n\
             pack_object(&mp_pck, *ev->body);\n\
             sbuf_destroy(&mp_sbuf);\n\
             return 0;\n\
         }\n",
    );
    let func = &report["subject"];
    assert_eq!(func.status, AnalysisStatus::Safe, "{:?}", func.diagnostics);
}

#[test]
fn init_pack_without_move_or_destroy_reports_leak() {
    let report = analyze(
        "subject",
        "int subject(struct log_event *ev) {\n\
             msgpack_packer mp_pck;\n\
             msgpack_sbuffer mp_sbuf;\n\
             sbuf_init(&mp_sbuf);\n\
             packer_init(&mp_pck, &mp_sbuf, sbuf_write);\n\
             pack_object(&mp_pck, *ev->body);\n\
             return 0;\n\
         }\n",
    );
    let func = &report["subject"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        func.diagnostics
    );
    assert!(
        func.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "{:?}",
        func.diagnostics
    );
}

#[test]
fn destroy_after_move_out_reports_double_release() {
    let report = analyze(
        "format_msgpack",
        "int format_msgpack(struct log_event *ev, void **out_buf, size_t *out_size) {\n\
             msgpack_packer mp_pck;\n\
             msgpack_sbuffer mp_sbuf;\n\
             sbuf_init(&mp_sbuf);\n\
             packer_init(&mp_pck, &mp_sbuf, sbuf_write);\n\
             pack_object(&mp_pck, *ev->body);\n\
             *out_buf = mp_sbuf.data;\n\
             *out_size = mp_sbuf.size;\n\
             sbuf_destroy(&mp_sbuf);\n\
             return 0;\n\
         }\n",
    );
    let func = &report["format_msgpack"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        func.diagnostics
    );
    assert!(
        func.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "{:?}",
        func.diagnostics
    );
}

/// The body of `format_msgpack` with its buffer filled, then `tail`.
fn filled_then(tail: &str) -> String {
    format!(
        "int format_msgpack(struct log_event *ev, void **out_buf, size_t *out_size) {{\n\
             msgpack_packer mp_pck;\n\
             msgpack_sbuffer mp_sbuf;\n\
             sbuf_init(&mp_sbuf);\n\
             packer_init(&mp_pck, &mp_sbuf, sbuf_write);\n\
             pack_object(&mp_pck, *ev->body);\n\
             {tail}\n\
             return 0;\n\
         }}\n"
    )
}

/// C-08/C-10 (card FP-PLUG-OUT-PARAM-OVERWRITE-AND-LOOP-TURNOVER): the storage
/// is moved into `*out_buf`, `*out_buf` is overwritten, and only then is the
/// buffer destroyed. The storage is no longer the caller's, so the report is
/// not validated.
#[test]
fn destroy_after_an_overwritten_move_out_is_downgraded() {
    let report = analyze(
        "format_msgpack",
        &filled_then("*out_buf = mp_sbuf.data;\n*out_buf = 0;\nsbuf_destroy(&mp_sbuf);"),
    );
    let func = &report["format_msgpack"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unknown,
        "{:?}",
        func.diagnostics
    );
    assert!(
        func.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("fp-downgrade(uncontracted-out-param-store)")
        )),
        "{:?}",
        func.diagnostics
    );
}

/// User decision 2027-01-02: a store no later store of the same place follows
/// on the path hides nothing: the stores in two branches, the overwrite after
/// the release, and an overwrite of another place keep the report.
#[test]
fn destroy_no_overwrite_precedes_reports_double_release() {
    for tail in [
        "if (ev) {\n*out_buf = 0;\n} else {\n*out_buf = mp_sbuf.data;\nsbuf_destroy(&mp_sbuf);\n}",
        "*out_buf = mp_sbuf.data;\nsbuf_destroy(&mp_sbuf);\n*out_buf = 0;",
        "*out_buf = mp_sbuf.data;\n*out_size = 0;\n*out_size = 1;\nsbuf_destroy(&mp_sbuf);",
    ] {
        let report = analyze("format_msgpack", &filled_then(tail));
        let func = &report["format_msgpack"];
        assert_eq!(
            func.status,
            AnalysisStatus::Unsafe,
            "{tail}: {:?}",
            func.diagnostics
        );
    }
}

#[test]
fn pack_after_move_out_reports_use_after_release() {
    let report = analyze(
        "format_msgpack",
        "int format_msgpack(struct log_event *ev, void **out_buf, size_t *out_size) {\n\
             msgpack_packer mp_pck;\n\
             msgpack_sbuffer mp_sbuf;\n\
             sbuf_init(&mp_sbuf);\n\
             packer_init(&mp_pck, &mp_sbuf, sbuf_write);\n\
             pack_object(&mp_pck, *ev->body);\n\
             *out_buf = mp_sbuf.data;\n\
             *out_size = mp_sbuf.size;\n\
             pack_object(&mp_pck, *ev->body);\n\
             return 0;\n\
         }\n",
    );
    let func = &report["format_msgpack"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unsafe,
        "{:?}",
        func.diagnostics
    );
    assert!(
        func.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "{:?}",
        func.diagnostics
    );
}

#[test]
fn move_out_of_untracked_container_refuses_fail_closed() {
    let report = analyze(
        "format_msgpack",
        "int format_msgpack(struct log_event *ev, void **out_buf, size_t *out_size) {\n\
             msgpack_sbuffer mp_sbuf;\n\
             *out_buf = mp_sbuf.data;\n\
             *out_size = mp_sbuf.size;\n\
             return 0;\n\
         }\n",
    );
    let func = &report["format_msgpack"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unknown,
        "{:?}",
        func.diagnostics
    );
}

#[test]
fn formal_callback_registry_delegation_certifies_safe() {
    let report = analyze(
        "helper_pack",
        "int helper_pack(msgpack_packer *pk, msgpack_object d) {\n\
             return pack_object(pk, d);\n\
         }\n",
    );
    let func = &report["helper_pack"];
    assert_eq!(func.status, AnalysisStatus::Safe, "{:?}", func.diagnostics);
}

#[test]
fn borrowed_pointer_offset_with_scalar_deref_certifies_safe() {
    let report = analyze(
        "try_write",
        "int try_write(char *buf, int *off, unsigned int left, const char *str, unsigned int str_len) {\n\
             if (left < str_len) {\n\
                 return 0;\n\
             }\n\
             copy_bytes(buf + *off, str, str_len);\n\
             return 1;\n\
         }\n",
    );
    let func = &report["try_write"];
    assert_eq!(func.status, AnalysisStatus::Safe, "{:?}", func.diagnostics);
}

#[test]
fn overwrite_out_buf_before_destroy_refuses_unknown_instead_of_double_release() {
    let report = analyze(
        "format_msgpack_retract",
        "int format_msgpack_retract(struct log_event *ev, void **out_buf, size_t *out_size, void *replacement) {\n\
             msgpack_packer mp_pck;\n\
             msgpack_sbuffer mp_sbuf;\n\
             sbuf_init(&mp_sbuf);\n\
             packer_init(&mp_pck, &mp_sbuf, sbuf_write);\n\
             pack_object(&mp_pck, *ev->body);\n\
             *out_buf = mp_sbuf.data;\n\
             *out_size = mp_sbuf.size;\n\
             *out_buf = replacement;\n\
             sbuf_destroy(&mp_sbuf);\n\
             return 0;\n\
         }\n",
    );
    let func = &report["format_msgpack_retract"];
    assert_eq!(
        func.status,
        AnalysisStatus::Unknown,
        "{:?}",
        func.diagnostics
    );
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "{:?}",
        func.diagnostics
    );
}

#[test]
fn flag_guarded_loop_reinit_and_destroy_avoids_false_interior_leak() {
    // Shape of `flb_parser_decoder.c::flb_parser_decoder_do`: `extra_keys = 1`
    // is set before `sbuf_init(&extra)` and `pack_object`, and both loop
    // re-init and exit cleanup are guarded by `if (extra_keys == 1)`.
    let report = analyze(
        "decode_loop",
        "int decode_loop(struct log_event *ev, int n, int add_extra) {\n\
             int i;\n\
             int extra_keys = 0;\n\
             msgpack_packer pck;\n\
             msgpack_sbuffer extra;\n\
             for (i = 0; i < n; i++) {\n\
                 if (add_extra) {\n\
                     if (extra_keys == 1) {\n\
                         sbuf_destroy(&extra);\n\
                     }\n\
                     extra_keys = 1;\n\
                     sbuf_init(&extra);\n\
                     packer_init(&pck, &extra, sbuf_write);\n\
                     pack_object(&pck, *ev->body);\n\
                 }\n\
             }\n\
             if (extra_keys == 1) {\n\
                 sbuf_destroy(&extra);\n\
             }\n\
             return 0;\n\
         }\n",
    );
    let func = &report["decode_loop"];
    assert!(
        !func
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "flag-guarded loop re-init/destroy must not report false Leak: {:?}",
        func.diagnostics
    );
}
