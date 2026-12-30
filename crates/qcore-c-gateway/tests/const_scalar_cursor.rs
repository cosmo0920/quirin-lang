// SPDX-License-Identifier: Apache-2.0

//! Regression tests for `QCore.ConstScalarCursor` (`const char *` read-only
//! cursors with SIMD helpers) and pure-borrowed variadic scalar increments
//! (`printf("[%zd] ", cnt++)`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const CONTRACTS: &str = r#"
module contract;

extern fn flb_vector8_load(v: ptr<mut, u8>, s: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    quant #align 16 multiple;
    ensures normal resource_borrowed(v);
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
};

extern fn flb_vector8_broadcast(c: u8) -> simd_vec
contract {
    requires resource_contract_v1;
    quant #align 16 multiple;
    ensures normal resource_borrowed(c);
    ensures normal resource_return_none();
};

extern fn flb_vector8_eq(v1: simd_vec, v2: simd_vec) -> simd_vec
contract {
    requires resource_contract_v1;
    quant #align 16 multiple;
    ensures normal resource_borrowed(v1);
    ensures normal resource_borrowed(v2);
    ensures normal resource_return_none();
};

extern fn flb_vector8_is_highbit_set(v: simd_vec) -> bool
contract {
    requires resource_contract_v1;
    quant #align 16 multiple;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn is_float(buf: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_none();
};

extern fn json_find_escapable_simd(s: ptr<const, u8>, n: usize) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn my_printf(fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_borrowed_tail();
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "test.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("contracts load")
}

#[test]
fn is_float_and_json_find_escapable_simd_are_decided_by_their_view_spelling() {
    let c_source = r#"
typedef __SIZE_TYPE__ size_t;
typedef unsigned char uint8_t;
typedef long long __m128i __attribute__((__vector_size__(16), __aligned__(16)));
typedef __m128i flb_vector8;

extern void flb_vector8_load(flb_vector8 *v, const uint8_t *s);
extern flb_vector8 flb_vector8_broadcast(const uint8_t c);
extern flb_vector8 flb_vector8_eq(const flb_vector8 v1, const flb_vector8 v2);
extern _Bool flb_vector8_is_highbit_set(const flb_vector8 v);
extern int my_printf(const char *fmt, ...);

static inline const char *json_find_escapable_simd(const char *s, size_t n) {
    const char *p = s;
    uint8_t c;
    const size_t vlen = sizeof(flb_vector8);
    flb_vector8 dq = flb_vector8_broadcast((uint8_t)'"');
    size_t i;

    while (n >= vlen) {
        flb_vector8 v;
        flb_vector8_load(&v, (const uint8_t *)p);
        _Bool has_dq = flb_vector8_is_highbit_set(flb_vector8_eq(v, dq));
        if (has_dq) {
            for (i = 0; i < vlen; i++) {
                c = (uint8_t)p[i];
                if (c == '"') {
                    return p + i;
                }
            }
        }
        p += vlen;
        n -= vlen;
    }
    while (n--) {
        c = (uint8_t)*p;
        if (c == '"') {
            return p;
        }
        p++;
    }
    return (const char *)0;
}

static inline int is_float(const char *buf, int len) {
    const char *end = buf + len;
    const char *p = buf;
    const size_t vlen = sizeof(flb_vector8);
    flb_vector8 vdot = flb_vector8_broadcast((uint8_t)'.');
    flb_vector8 v;
    while ((size_t)(end - p) >= vlen) {
        flb_vector8_load(&v, (const uint8_t *)p);
        if (flb_vector8_is_highbit_set(flb_vector8_eq(v, vdot))) {
            return 1;
        }
        p += vlen;
    }
    while (p < end) {
        if (*p == '.') {
            return 1;
        }
        p++;
    }
    return 0;
}

void print_loop(size_t n) {
    size_t cnt = 0;
    while (cnt < n) {
        my_printf("[%zu] ", cnt++);
    }
}
"#;
    // Deliberate pin update, card R12H-PLAIN-NAME-VIEW-AT-ACTUAL (rule 12h):
    // the view `(const uint8_t *)p` at a call actual names its pointee through
    // a typedef, which rule 10k's table does not classify, so the two bodies
    // that spell it are refused for that alone. Spelled `const unsigned char
    // *`, the same bodies are Safe.
    let spelled = c_source.replace("(const uint8_t *)p", "(const unsigned char *)p");
    assert_ne!(spelled, c_source);
    let refusal = "pointer view of plain name at call actual refused by rule 12h/10k";
    let contracts = contracts();
    for (source, name, expected) in [
        (c_source, "json_find_escapable_simd", Some(refusal)),
        (c_source, "is_float", Some(refusal)),
        (c_source, "print_loop", None),
        (&spelled, "json_find_escapable_simd", None),
        (&spelled, "is_float", None),
    ] {
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let functions = match analyze_unrestricted_c11(&unit, name, &contracts).expect("analysis") {
            UnrestrictedLegacyResult::Safe(cert) => cert.summary.functions,
            UnrestrictedLegacyResult::Unsafe(summary) => summary.functions,
            UnrestrictedLegacyResult::Unknown {
                partial: Some(summary),
                ..
            } => summary.functions,
            other => panic!("unexpected result for {name}: {other:?}"),
        };
        let summary = &functions[name];
        verdict_lock::record_running_case(
            &format!("// entry: {name}\n{source}"),
            &format!("{:?}", summary.status),
            summary
                .diagnostics
                .iter()
                .map(|diagnostic| format!("{:?}", diagnostic.kind))
                .collect(),
        );
        let status = if expected.is_some() {
            AnalysisStatus::Unknown
        } else {
            AnalysisStatus::Safe
        };
        assert_eq!(summary.status, status, "{name}: {:?}", summary.diagnostics);
        assert!(
            summary.diagnostics.iter().all(|diagnostic| matches!(
                &diagnostic.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if Some(description.as_str()) == expected
            )),
            "{name}: {:?}",
            summary.diagnostics
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/const_scalar_cursor.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "const_scalar_cursor",
        "subject",
        "const_scalar_cursor",
        &verdict_lock::canonical_contracts_sha256(&[("test.qv", CONTRACTS)]),
        &[(
            "is_float_and_json_find_escapable_simd_are_decided_by_their_view_spelling",
            is_float_and_json_find_escapable_simd_are_decided_by_their_view_spelling as fn(),
        )],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/const_scalar_cursor.verdicts.lock"));
}
