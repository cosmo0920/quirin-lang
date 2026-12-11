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

//! Tests for:
//! 1. Declared `quant live` member-release body admissibility (`legacy_member_effect.rs`):
//!    a `Borrowed`-formal reset body whose kept-formal member releases are all
//!    covered by unguarded `quant live #P: T.path |-> #released|#stale;` clauses
//!    certifies `Safe`, while uncovered or `Stale`-vs-`#released` bodies fail closed.
//! 2. Nested pure data calls inside pure `resource_callback_registry_invoked`
//!    calls (`legacy_nested_call.rs`): e.g. `msgpack_pack_double(pck, strtod(p, NULL))`
//!    certifies `Safe` when `pck` is an admitted registry holder, and fails closed
//!    when `pck` is not.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

fn contracts(source: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([("test.qv".to_owned(), source.to_owned())]))
        .expect("contracts load")
}

fn status_of(c_source: &str, name: &str, loaded: &ResourceContracts) -> (AnalysisStatus, String) {
    let unit = C11TranslationUnit {
        source: c_source,
        ..Default::default()
    };
    match analyze_unrestricted_c11(&unit, name, loaded).expect("analysis") {
        UnrestrictedLegacyResult::Safe(cert) => {
            let s = &cert.summary.functions[name];
            (s.status, format!("{:?}", s.diagnostics))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let s = &summary.functions[name];
            (s.status, format!("{:?}", s.diagnostics))
        }
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            let s = &summary.functions[name];
            (s.status, format!("{:?}", s.diagnostics))
        }
        UnrestrictedLegacyResult::Unknown {
            partial: None,
            reason,
            ..
        } => (AnalysisStatus::Unknown, format!("{reason:?}")),
    }
}

#[test]
fn declared_quant_live_member_releases_admit_reset_body_and_refuse_uncovered() {
    let base_contracts = r#"
module contract;

extern fn my_free(ptr: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ptr, nullable);
    ensures normal resource_return_none();
};
"#;

    let c_cleared = r#"
#define NULL ((void *)0)
struct pack_state {
    void *tokens;
    void *buf_data;
    int tokens_size;
};
extern void my_free(void *ptr);

void pack_state_reset(struct pack_state *s) {
    my_free(s->tokens);
    s->tokens = NULL;
    s->tokens_size = 0;
    my_free(s->buf_data);
    s->buf_data = NULL;
}
"#;

    // Positive: both released & cleared members are declared `#released`.
    let covered = contracts(&format!(
        "{base_contracts}
extern fn pack_state_reset(s: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    quant live #s: pack_state.tokens |-> #released;
    quant live #s: pack_state.buf_data |-> #released;
}};
"
    ));
    let (st, diag) = status_of(c_cleared, "pack_state_reset", &covered);
    assert_eq!(st, AnalysisStatus::Safe, "covered reset: {diag}");

    // Negative 1: missing `buf_data` in declared `quant live` must fail closed.
    let partial = contracts(&format!(
        "{base_contracts}
extern fn pack_state_reset(s: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    quant live #s: pack_state.tokens |-> #released;
}};
"
    ));
    let (st, diag) = status_of(c_cleared, "pack_state_reset", &partial);
    assert_eq!(st, AnalysisStatus::Unknown, "partial reset: {diag}");

    // Negative 2: releasing WITHOUT clearing (`Stale`) when declared `#released`
    // must fail closed.
    let c_stale = r#"
struct pack_state {
    void *tokens;
    void *buf_data;
};
extern void my_free(void *ptr);

void pack_state_reset(struct pack_state *s) {
    my_free(s->tokens);
    my_free(s->buf_data);
}
"#;
    let (st, diag) = status_of(c_stale, "pack_state_reset", &covered);
    assert_eq!(st, AnalysisStatus::Unknown, "stale reset: {diag}");
}

#[test]
fn nested_pure_data_call_inside_pure_registry_invocation_certifies_and_fails_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let contract_src = r#"
module contract;

extern fn my_strtod(s: ptr<const, u8>, endp: ptr<mut, ptr<mut, u8>>) -> f64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(endp);
    ensures normal resource_return_none();
};

extern fn my_pack_double(pck: ptr<mut, u8>, d: f64) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pck);
    ensures normal resource_borrowed(d);
    ensures normal resource_callback_registry_invoked(pck, _, _, _);
    ensures normal resource_return_none();
};

extern fn pack_num_forwarded(pck: ptr<mut, u8>, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pck);
    ensures normal resource_borrowed(p);
    ensures normal resource_callback_registry_invoked(pck, _, _, _);
    ensures normal resource_return_none();
};
"#;
    let loaded = contracts(contract_src);
    let c_source = r#"
#define NULL ((void *)0)
struct packer { int dummy; };
extern double my_strtod(const char *s, char **endp);
extern int my_pack_double(struct packer *pck, double d);

void pack_num_forwarded(struct packer *pck, const char *p) {
    my_pack_double(pck, my_strtod(p, NULL));
}

void pack_num_unregistered(struct packer *pck, const char *p) {
    my_pack_double(pck, my_strtod(p, NULL));
}
"#;
    let (st, diag) = status_of(c_source, "pack_num_forwarded", &loaded);
    assert_eq!(st, AnalysisStatus::Safe, "forwarded: {diag}");
    let (st, diag) = status_of(c_source, "pack_num_unregistered", &loaded);
    assert_eq!(st, AnalysisStatus::Unknown, "unregistered: {diag}");
}

#[test]
fn scalar_implicit_cast_admits_return_union_actual_and_refuses_pointer_to_bool() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let contract_src = r#"
module contract;

extern fn my_mut_obj(doc: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_return_interior(doc, nullable);
};

extern fn my_mut_strcpy(doc: ptr<mut, u8>, s: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_borrowed(s);
    ensures normal resource_return_interior(doc, nullable);
};

extern fn my_mut_bool(doc: ptr<mut, u8>, b: bool) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_interior(doc, nullable);
};

extern fn conv(doc: ptr<mut, u8>, val: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_borrowed(val);
    ensures normal resource_return_interior(doc, nullable);
};
"#;
    let loaded = contracts(contract_src);
    let c_source = r#"
#define NULL ((void *)0)
typedef char *sds_t;
struct mut_doc { int dummy; };
struct mut_val { int dummy; };
struct my_val {
    int type;
    union {
        sds_t string;
        int boolean;
    } data;
};
extern struct mut_val *my_mut_obj(struct mut_doc *doc);
extern struct mut_val *my_mut_strcpy(struct mut_doc *doc, const char *s);
extern struct mut_val *my_mut_bool(struct mut_doc *doc, _Bool b);

struct mut_val *conv(struct mut_doc *doc, struct my_val *val) {
    if (val == NULL) {
        return NULL;
    }
    switch (val->type) {
    case 1:
        return my_mut_obj(doc);
    case 2:
        return my_mut_strcpy(doc, val->data.string);
    case 3:
        return my_mut_bool(doc, val->data.boolean);
    default:
        return NULL;
    }
}

struct mut_val *conv_ptr_to_bool(struct mut_doc *doc, struct my_val *val) {
    if (val == NULL) {
        return NULL;
    }
    return my_mut_bool(doc, val->data.string);
}
"#;
    let (st, diag) = status_of(c_source, "conv", &loaded);
    assert_eq!(st, AnalysisStatus::Safe, "conv: {diag}");
    let (st, diag) = status_of(c_source, "conv_ptr_to_bool", &loaded);
    assert_eq!(
        st,
        AnalysisStatus::Unknown,
        "PointerToBoolean must stay refused fail-closed: {diag}"
    );
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent declared-member-release/registry-nested test: {reason}"
            );
            false
        }
    }
}

fn outcome_for_lock(
    c_source: &str,
    name: &str,
    loaded: &ResourceContracts,
) -> (&'static str, Vec<String>) {
    let unit = C11TranslationUnit {
        source: c_source,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, name, loaded).expect("analysis");
    let (analysis_status, diagnostics) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            let summary = &certificate.summary.functions[name];
            (summary.status, Some(summary))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => {
            let fn_summary = &summary.functions[name];
            (fn_summary.status, Some(fn_summary))
        }
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            let fn_summary = &summary.functions[name];
            (fn_summary.status, Some(fn_summary))
        }
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => (AnalysisStatus::Unknown, None),
    };
    let status = match analysis_status {
        AnalysisStatus::Safe => "Safe",
        AnalysisStatus::Unsafe => "Unsafe",
        AnalysisStatus::Unknown => "Unknown",
        AnalysisStatus::Pending => "Pending",
    };
    let mut keys = match diagnostics {
        Some(summary) => summary
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::UnknownAlias { variable } => {
                    format!("unknown_alias:{variable}")
                }
                LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
                LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
                LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
                LegacyDiagnosticKind::Unsupported { description } => {
                    format!("unsupported:{description}")
                }
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>(),
        None => match &result {
            UnrestrictedLegacyResult::Unknown { reason, .. } => vec![format!("unknown:{reason:?}")],
            _ => Vec::new(),
        },
    };
    keys.sort();
    keys.dedup();
    (status, keys)
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }

    let mut session =
        verdict_lock::VerdictLockSession::new("declared_member_release_and_registry_nested");

    let base_contracts = r#"
module contract;

extern fn my_free(ptr: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ptr, nullable);
    ensures normal resource_return_none();
};
"#;

    let c_cleared = r#"
#define NULL ((void *)0)
struct pack_state {
    void *tokens;
    void *buf_data;
    int tokens_size;
};
extern void my_free(void *ptr);

void pack_state_reset(struct pack_state *s) {
    my_free(s->tokens);
    s->tokens = NULL;
    s->tokens_size = 0;
    my_free(s->buf_data);
    s->buf_data = NULL;
}
"#;

    let c_stale = r#"
struct pack_state {
    void *tokens;
    void *buf_data;
};
extern void my_free(void *ptr);

void pack_state_reset(struct pack_state *s) {
    my_free(s->tokens);
    my_free(s->buf_data);
}
"#;

    let covered_src = format!(
        "{base_contracts}
extern fn pack_state_reset(s: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    quant live #s: pack_state.tokens |-> #released;
    quant live #s: pack_state.buf_data |-> #released;
}};
"
    );
    let covered_sha = verdict_lock::canonical_contracts_sha256(&[("test.qv", &covered_src)]);
    let covered = contracts(&covered_src);

    let (status, keys) = outcome_for_lock(c_cleared, "pack_state_reset", &covered);
    session.record(
        "declared_member_release_covered_reset",
        "pack_state_reset",
        "declared_member_release_covered",
        &covered_sha,
        c_cleared,
        status,
        keys,
    );

    let partial_src = format!(
        "{base_contracts}
extern fn pack_state_reset(s: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    quant live #s: pack_state.tokens |-> #released;
}};
"
    );
    let partial_sha = verdict_lock::canonical_contracts_sha256(&[("test.qv", &partial_src)]);
    let partial = contracts(&partial_src);

    let (status, keys) = outcome_for_lock(c_cleared, "pack_state_reset", &partial);
    session.record(
        "declared_member_release_partial_reset",
        "pack_state_reset",
        "declared_member_release_partial",
        &partial_sha,
        c_cleared,
        status,
        keys,
    );

    let (status, keys) = outcome_for_lock(c_stale, "pack_state_reset", &covered);
    session.record(
        "declared_member_release_stale_reset",
        "pack_state_reset",
        "declared_member_release_covered",
        &covered_sha,
        c_stale,
        status,
        keys,
    );

    let registry_contract_src = r#"
module contract;

extern fn my_strtod(s: ptr<const, u8>, endp: ptr<mut, ptr<mut, u8>>) -> f64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(endp);
    ensures normal resource_return_none();
};

extern fn my_pack_double(pck: ptr<mut, u8>, d: f64) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pck);
    ensures normal resource_borrowed(d);
    ensures normal resource_callback_registry_invoked(pck, _, _, _);
    ensures normal resource_return_none();
};

extern fn pack_num_forwarded(pck: ptr<mut, u8>, p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pck);
    ensures normal resource_borrowed(p);
    ensures normal resource_callback_registry_invoked(pck, _, _, _);
    ensures normal resource_return_none();
};
"#;
    let registry_sha =
        verdict_lock::canonical_contracts_sha256(&[("test.qv", registry_contract_src)]);
    let registry_loaded = contracts(registry_contract_src);
    let registry_c_source = r#"
#define NULL ((void *)0)
struct packer { int dummy; };
extern double my_strtod(const char *s, char **endp);
extern int my_pack_double(struct packer *pck, double d);

void pack_num_forwarded(struct packer *pck, const char *p) {
    my_pack_double(pck, my_strtod(p, NULL));
}

void pack_num_unregistered(struct packer *pck, const char *p) {
    my_pack_double(pck, my_strtod(p, NULL));
}
"#;

    let (status, keys) =
        outcome_for_lock(registry_c_source, "pack_num_forwarded", &registry_loaded);
    session.record(
        "nested_pure_data_call_registry_forwarded",
        "pack_num_forwarded",
        "nested_pure_data_call_registry",
        &registry_sha,
        registry_c_source,
        status,
        keys,
    );

    let (status, keys) =
        outcome_for_lock(registry_c_source, "pack_num_unregistered", &registry_loaded);
    session.record(
        "nested_pure_data_call_registry_unregistered",
        "pack_num_unregistered",
        "nested_pure_data_call_registry",
        &registry_sha,
        registry_c_source,
        status,
        keys,
    );

    let scalar_cast_contract_src = r#"
module contract;

extern fn my_mut_obj(doc: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_return_interior(doc, nullable);
};

extern fn my_mut_strcpy(doc: ptr<mut, u8>, s: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_borrowed(s);
    ensures normal resource_return_interior(doc, nullable);
};

extern fn my_mut_bool(doc: ptr<mut, u8>, b: bool) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_interior(doc, nullable);
};

extern fn conv(doc: ptr<mut, u8>, val: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(doc);
    ensures normal resource_borrowed(val);
    ensures normal resource_return_interior(doc, nullable);
};
"#;
    let scalar_cast_sha =
        verdict_lock::canonical_contracts_sha256(&[("test.qv", scalar_cast_contract_src)]);
    let scalar_cast_loaded = contracts(scalar_cast_contract_src);
    let scalar_cast_c_source = r#"
#define NULL ((void *)0)
typedef char *sds_t;
struct mut_doc { int dummy; };
struct mut_val { int dummy; };
struct my_val {
    int type;
    union {
        sds_t string;
        int boolean;
    } data;
};
extern struct mut_val *my_mut_obj(struct mut_doc *doc);
extern struct mut_val *my_mut_strcpy(struct mut_doc *doc, const char *s);
extern struct mut_val *my_mut_bool(struct mut_doc *doc, _Bool b);

struct mut_val *conv(struct mut_doc *doc, struct my_val *val) {
    if (val == NULL) {
        return NULL;
    }
    switch (val->type) {
    case 1:
        return my_mut_obj(doc);
    case 2:
        return my_mut_strcpy(doc, val->data.string);
    case 3:
        return my_mut_bool(doc, val->data.boolean);
    default:
        return NULL;
    }
}

struct mut_val *conv_ptr_to_bool(struct mut_doc *doc, struct my_val *val) {
    if (val == NULL) {
        return NULL;
    }
    return my_mut_bool(doc, val->data.string);
}
"#;

    let (status, keys) = outcome_for_lock(scalar_cast_c_source, "conv", &scalar_cast_loaded);
    session.record(
        "scalar_implicit_cast_conv",
        "conv",
        "scalar_implicit_cast",
        &scalar_cast_sha,
        scalar_cast_c_source,
        status,
        keys,
    );

    let (status, keys) = outcome_for_lock(
        scalar_cast_c_source,
        "conv_ptr_to_bool",
        &scalar_cast_loaded,
    );
    session.record(
        "scalar_implicit_cast_conv_ptr_to_bool",
        "conv_ptr_to_bool",
        "scalar_implicit_cast",
        &scalar_cast_sha,
        scalar_cast_c_source,
        status,
        keys,
    );

    assert_eq!(session.len(), 7);
    session.verify_or_emit(include_str!(
        "locks/declared_member_release_and_registry_nested.verdicts.lock"
    ));
}
