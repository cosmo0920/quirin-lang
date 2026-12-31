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

//! Card **K1-FUNCTION-POINTER-ACTUAL-BESIDE-ACCESS**: end-to-end integration
//! tests through real Clang verifying that function-pointer actuals (direct
//! function identifiers, `NULL`, and typed function-pointer member/chain
//! reads) are admitted beside memory-reading actuals at declared `Borrowed`
//! positions of contracted callees, while keeping uncontracted callees,
//! custody-taking positions, unguarded/released dereferences, qualified
//! function-pointer members, and tracked pointer locals strictly fail-closed.
//!
//! Fixture declarations use `__SIZE_TYPE__` and no plain `long` at contract
//! positions so they read identically on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_SRC: &str = "\
module contract;

extern fn k_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn k_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn list_init(l: ptr<mut, u8>, flags: i32, cb: fnptr) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(l);
    ensures normal resource_borrowed(flags);
    ensures normal resource_borrowed(cb);
    ensures normal resource_return_none();
};

extern fn insert_q(q: ptr<mut, u8>, item: ptr<mut, u8>, cmp: fnptr) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_borrowed(item);
    ensures normal resource_borrowed(cmp);
    ensures normal resource_return_none();
};

extern fn release_cb(l: ptr<mut, u8>, cb: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(l);
    ensures normal resource_released(cb, nullable);
    ensures normal resource_return_none();
};

extern fn own_cb(l: ptr<mut, u8>, cb: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(l);
    ensures normal resource_owned(cb, nonnull);
    ensures normal resource_return_none();
};

extern fn out_cb(l: ptr<mut, u8>, cb: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(l);
    ensures normal resource_out(cb, nullable);
    ensures normal resource_return_none();
};
";

const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
typedef int (*cmp_fn)(const void *, const void *); \
typedef void (*free_fn)(void *); \
struct list_s { int count; }; \
struct queue_s { int head; }; \
struct conf_s { \
    cmp_fn cmp; \
    int (*inline_cmp)(const void *, const void *); \
    volatile cmp_fn v_cmp; \
    _Atomic cmp_fn a_cmp; \
}; \
struct topic_s { struct conf_s conf; }; \
struct box_s { \
    struct list_s l; \
    struct queue_s q; \
    struct conf_s *conf; \
    struct topic_s *topic; \
    cmp_fn cmp; \
    volatile cmp_fn v_cmp; \
    _Atomic cmp_fn a_cmp; \
}; \
typedef struct box_s box_t; \
void my_free(void *p); \
int my_cmp(const void *a, const void *b); \
void list_init(struct list_s *l, int flags, free_fn cb); \
int insert_q(struct queue_s *q, void *item, cmp_fn cmp); \
void uncontracted_list_init(struct list_s *l, int flags, free_fn cb); \
int uncontracted_insert_q(struct queue_s *q, void *item, cmp_fn cmp); \
void release_cb(struct list_s *l, void *cb); \
void own_cb(struct list_s *l, void *cb); \
int out_cb(struct list_s *l, void **cb);";

const GATE: &str = "unsupported:indirect memory access is outside the resource projection";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "callback_beside_access.qv".to_owned(),
        CONTRACTS_SRC.to_owned(),
    )]))
    .expect("callback_beside_access contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent callback_actual_beside_access test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

// -- positive: admitted callback actuals beside memory-reading actuals --------

#[test]
fn direct_function_identifier_and_null_beside_member_address_are_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "list_init(&x->l, 0, my_free)",
            "int w(struct box_s *x) {\n list_init(&x->l, 0, my_free);\n return 0;\n}",
        ),
        (
            "macro-expanded parenthesised base &(x)->l beside my_free",
            "int w(box_t *x) {\n list_init(&(x)->l, 0, my_free);\n return 0;\n}",
        ),
        (
            "explicit &my_free beside &x->l",
            "int w(struct box_s *x) {\n list_init(&x->l, 0, &my_free);\n return 0;\n}",
        ),
        (
            "NULL at function-pointer position beside &x->l",
            "int w(struct box_s *x) {\n list_init(&x->l, 0, (void *)0);\n return 0;\n}",
        ),
        (
            "allocated guarded x with list_init(&x->l, 0, my_free)",
            "int w(void) {\n struct box_s *x = k_alloc(sizeof(struct box_s));\n if (!x) return 0;\n list_init(&x->l, 0, my_free);\n k_free(x);\n return 0;\n}",
        ),
    ] {
        expect(label, body, "Safe", &[]);
    }
}

#[test]
fn function_pointer_member_and_chain_reads_beside_access_are_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "single-hop member x->cmp beside &x->q",
            "int w(struct box_s *x, void *item) {\n insert_q(&x->q, item, x->cmp);\n return 0;\n}",
        ),
        (
            "chained member x->conf->cmp on formal x beside &x->q",
            "int w(struct box_s *x, void *item) {\n insert_q(&x->q, item, x->conf->cmp);\n return 0;\n}",
        ),
        (
            "inline function-pointer member x->conf->inline_cmp beside &x->q",
            "int w(struct box_s *x, void *item) {\n insert_q(&x->q, item, x->conf->inline_cmp);\n return 0;\n}",
        ),
        (
            "parenthesised root (x)->conf->cmp beside &(x)->q",
            "int w(box_t *x, void *item) {\n insert_q(&(x)->q, item, (x)->conf->cmp);\n return 0;\n}",
        ),
        (
            "pointer chain plus embedded struct x->topic->conf.cmp (rktp->rktp_rkt->rkt_conf.msg_order_cmp shape)",
            "int w(struct box_s *x, void *item) {\n insert_q(&x->q, item, x->topic->conf.cmp);\n return 0;\n}",
        ),
        (
            "allocated x with guarded bound intermediate x->conf->cmp",
            "int w(void *item) {\n struct box_s *x = k_alloc(sizeof(struct box_s));\n if (!x) return 0;\n struct conf_s *c = k_alloc(sizeof(struct conf_s));\n if (!c) { k_free(x); return 0; }\n x->conf = c;\n insert_q(&x->q, item, x->conf->cmp);\n x->conf = (void *)0;\n k_free(c);\n k_free(x);\n return 0;\n}",
        ),
        (
            "value struct dot access s.cmp beside &x->q",
            "int w(struct box_s *x, struct conf_s s, void *item) {\n insert_q(&x->q, item, s.cmp);\n return 0;\n}",
        ),
        (
            "return call insert_q(&x->q, item, x->conf->cmp)",
            "int w(struct box_s *x, void *item) {\n return insert_q(&x->q, item, x->conf->cmp);\n}",
        ),
    ] {
        expect(label, body, "Safe", &[]);
    }
}

// -- negative: fail-closed controls -------------------------------------------

#[test]
fn uncontracted_callees_keep_refusal() {
    if !clang_available() {
        return;
    }
    expect(
        "uncontracted callee with direct function pointer",
        "int w(struct box_s *x) {\n uncontracted_list_init(&x->l, 0, my_free);\n return 0;\n}",
        "Unknown",
        &["unsupported:call to uncontracted function `uncontracted_list_init`"],
    );
    expect(
        "uncontracted callee with function-pointer chain",
        "int w(struct box_s *x, void *item) {\n uncontracted_insert_q(&x->q, item, x->conf->cmp);\n return 0;\n}",
        "Unknown",
        &[GATE],
    );
}

#[test]
fn freed_or_null_root_and_unguarded_chain_fail_closed() {
    if !clang_available() {
        return;
    }
    expect(
        "freed x in list_init(&x->l, 0, my_free)",
        "int w(void) {\n struct box_s *x = k_alloc(sizeof(struct box_s));\n if (!x) return 0;\n k_free(x);\n list_init(&x->l, 0, my_free);\n return 0;\n}",
        "Unknown",
        &["unknown_alias:x"],
    );
    expect(
        "unchecked nullable x in list_init(&x->l, 0, my_free)",
        "int w(void) {\n struct box_s *x = k_alloc(sizeof(struct box_s));\n list_init(&x->l, 0, my_free);\n k_free(x);\n return 0;\n}",
        "Unknown",
        &["unknown_alias:x"],
    );
    expect(
        "freed x in insert_q(&x->q, item, x->conf->cmp)",
        "int w(void *item) {\n struct box_s *x = k_alloc(sizeof(struct box_s));\n if (!x) return 0;\n k_free(x);\n insert_q(&x->q, item, x->conf->cmp);\n return 0;\n}",
        "Unsafe",
        &["unknown_alias:x", "use_after_release"],
    );
    expect(
        "unguarded intermediate x->conf on allocated x in x->conf->cmp",
        "int w(void *item) {\n struct box_s *x = k_alloc(sizeof(struct box_s));\n if (!x) return 0;\n insert_q(&x->q, item, x->conf->cmp);\n k_free(x);\n return 0;\n}",
        "Unknown",
        &["unknown_alias:x->conf"],
    );
    expect(
        "nullable intermediate x->conf on allocated x in x->conf->cmp",
        "int w(void *item) {\n struct box_s *x = k_alloc(sizeof(struct box_s));\n if (!x) return 0;\n struct conf_s *c = k_alloc(sizeof(struct conf_s));\n x->conf = c;\n insert_q(&x->q, item, x->conf->cmp);\n x->conf = (void *)0;\n k_free(c);\n k_free(x);\n return 0;\n}",
        "Unknown",
        &["unknown_alias:x->conf"],
    );
    expect(
        "explicitly NULL intermediate x->conf on formal x",
        "int w(struct box_s *x, void *item) {\n x->conf = (void *)0;\n insert_q(&x->q, item, x->conf->cmp);\n return 0;\n}",
        "Unknown",
        &["unknown_alias:x->conf"],
    );
}

#[test]
fn custody_positions_qualified_members_and_tracked_locals_refuse() {
    if !clang_available() {
        return;
    }
    expect(
        "Released position receiving direct function pointer",
        "int w(struct box_s *x) {\n release_cb(&x->l, (void *)my_free);\n return 0;\n}",
        "Unknown",
        &["unsupported:arguments do not match resource contract for `release_cb`"],
    );
    expect(
        "Released position receiving function-pointer chain",
        "int w(struct box_s *x) {\n release_cb(&x->l, (void *)x->conf->cmp);\n return 0;\n}",
        "Unknown",
        &[GATE],
    );
    expect(
        "Owned position receiving function-pointer chain",
        "int w(struct box_s *x) {\n own_cb(&x->l, (void *)x->conf->cmp);\n return 0;\n}",
        "Unknown",
        &[GATE],
    );
    expect(
        "Out position receiving function-pointer chain",
        "int w(struct box_s *x) {\n out_cb(&x->l, (void **)&x->conf->cmp);\n return 0;\n}",
        "Unknown",
        &[GATE],
    );
    expect(
        "volatile function-pointer member refused",
        "int w(struct box_s *x, void *item) {\n insert_q(&x->q, item, x->v_cmp);\n return 0;\n}",
        "Unknown",
        &[GATE],
    );
    expect(
        "_Atomic function-pointer member refused",
        "int w(struct box_s *x, void *item) {\n insert_q(&x->q, item, x->a_cmp);\n return 0;\n}",
        "Unknown",
        &[GATE],
    );
    expect(
        "tracked freed pointer local passed at Borrowed position beside &x->l",
        "int w(struct box_s *x) {\n void *p = k_alloc(16);\n if (!p) return 0;\n k_free(p);\n insert_q(&x->q, p, my_cmp);\n return 0;\n}",
        "Unknown",
        &["unknown_alias:p"],
    );
}

/// Every case above, replayed and pinned by
/// `locks/callback_actual_beside_access.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callback_actual_beside_access",
        "w",
        "callback_actual_beside_access",
        &verdict_lock::canonical_contracts_sha256(&[("callback_beside_access.qv", CONTRACTS_SRC)]),
        &[
            (
                "direct_function_identifier_and_null_beside_member_address_are_safe",
                direct_function_identifier_and_null_beside_member_address_are_safe as fn(),
            ),
            (
                "function_pointer_member_and_chain_reads_beside_access_are_safe",
                function_pointer_member_and_chain_reads_beside_access_are_safe as fn(),
            ),
            (
                "uncontracted_callees_keep_refusal",
                uncontracted_callees_keep_refusal as fn(),
            ),
            (
                "freed_or_null_root_and_unguarded_chain_fail_closed",
                freed_or_null_root_and_unguarded_chain_fail_closed as fn(),
            ),
            (
                "custody_positions_qualified_members_and_tracked_locals_refuse",
                custody_positions_qualified_members_and_tracked_locals_refuse as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_actual_beside_access.verdicts.lock"
    ));
}
