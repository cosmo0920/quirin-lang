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

//! Card **CUSTODY-BREAKAGE-HELPER-ADOPTION**: integration tests for derived
//! helper adoption summaries (`obj->m = q; return obj;`), call-site field
//! linking, outgoing-link removal on `result == NULL`, member-releasing vs
//! shallow destructors, negative body/call refusals, and withholding from the
//! plain function map.
//!
//! All C fixtures are LLP64-safe (no plain `long` or `unsigned long`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = r#"
module contract;

extern fn um_copy(value: ptr<mut, u8>, depth: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(depth);
    ensures normal resource_return_owned(nullable);
};

extern fn um_object_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn um_value_destroy(value: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(value, nullable);
    ensures normal resource_return_none();
};

extern fn um_object_destroy(object: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(object, nullable);
    ensures normal resource_return_none();
};

extern fn um_object_destroy_deep(object: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(object, nullable);
    ensures normal resource_return_none();
    quant live #object: um_object.value |-> #released;
};

extern fn cfl_free(ptr: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ptr, nullable);
    ensures normal resource_return_none();
};
"#;

const DECLARATIONS: &str = "\
struct um_value { int type; };
struct um_object { int type; struct um_value *value; void *data; };
struct um_value *um_copy(struct um_value *value, int depth);
struct um_object *um_object_create(void);
void um_value_destroy(struct um_value *value);
void um_object_destroy(struct um_object *object);
void um_object_destroy_deep(struct um_object *object);
void cfl_free(void *ptr);
";

const ADOPT: &str = "\
static struct um_object *adopt(struct um_value *v)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    obj->type = 3;
    obj->value = v;
    return obj;
}
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "helper_adoption.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("helper adoption test contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent helper-adoption test: {reason}");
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

fn diag_keys(result: &UnrestrictedLegacyResult, entry: &str) -> Vec<String> {
    let function = program(result)
        .functions
        .get(entry)
        .expect("entry analysed");
    let mut keys = function
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::UnknownAlias { variable } => {
                format!("unknown_alias:{variable}")
            }
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    keys
}

fn run(source: &str) -> (&'static str, Vec<String>) {
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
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
            let function = certificate.summary.functions.get("w").expect("w analysed");
            assert_eq!(function.status, AnalysisStatus::Safe);
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let keys = diag_keys(&result, "w");
    verdict_lock::record_running_case(source, status, keys.clone());
    (status, keys)
}

#[test]
fn adopted_formal_freed_via_member_releasing_destructor_is_safe() {
    if !clang_available() {
        return;
    }
    let src = format!(
        "{DECLARATIONS}\n{ADOPT}\n\
         void w(struct um_value *s) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return; }}\n\
             struct um_object *o = adopt(v);\n\
             if (!o) {{ um_value_destroy(v); return; }}\n\
             um_object_destroy_deep(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Safe", "keys={keys:?}");
    assert!(keys.is_empty(), "keys={keys:?}");
}

#[test]
fn adopted_formal_returned_with_null_cleanup_is_safe() {
    if !clang_available() {
        return;
    }
    let src = format!(
        "{DECLARATIONS}\n{ADOPT}\n\
         static struct um_object *w(struct um_object *source) {{\n\
             struct um_value *v = um_copy(source->value, 0);\n\
             if (!v) {{ return 0; }}\n\
             struct um_object *obj = adopt(v);\n\
             if (!obj) {{ um_value_destroy(v); return 0; }}\n\
             return obj;\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Safe", "keys={keys:?}");
    assert!(keys.is_empty(), "keys={keys:?}");
}

#[test]
fn null_return_where_caller_forgets_to_free_v_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let src = format!(
        "{DECLARATIONS}\n{ADOPT}\n\
         struct um_object *w(struct um_value *s) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return 0; }}\n\
             struct um_object *o = adopt(v);\n\
             if (!o) {{ return 0; }}\n\
             return o;\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Unsafe", "keys={keys:?}");
    assert!(keys.iter().any(|k| k == "leak"), "keys={keys:?}");
}

#[test]
fn shallow_raw_free_reports_residual_leak() {
    if !clang_available() {
        return;
    }
    let src = format!(
        "{DECLARATIONS}\n{ADOPT}\n\
         void w(struct um_value *s) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return; }}\n\
             struct um_object *o = adopt(v);\n\
             if (!o) {{ um_value_destroy(v); return; }}\n\
             cfl_free(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Unsafe", "keys={keys:?}");
    assert!(keys.iter().any(|k| k == "leak"), "keys={keys:?}");
}

#[test]
fn shallow_struct_destructor_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let src = format!(
        "{DECLARATIONS}\n{ADOPT}\n\
         void w(struct um_value *s) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return; }}\n\
             struct um_object *o = adopt(v);\n\
             if (!o) {{ um_value_destroy(v); return; }}\n\
             um_object_destroy(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Unknown", "keys={keys:?}");
}

#[test]
fn double_release_via_member_releasing_destructor_is_not_safe() {
    if !clang_available() {
        return;
    }
    let src = format!(
        "{DECLARATIONS}\n{ADOPT}\n\
         void w(struct um_value *s) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return; }}\n\
             struct um_object *o = adopt(v);\n\
             if (!o) {{ um_value_destroy(v); return; }}\n\
             um_value_destroy(v);\n\
             um_object_destroy_deep(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_ne!(
        status, "Safe",
        "double release must never be Safe: {keys:?}"
    );
}

#[test]
fn helper_storing_q_before_null_return_is_refused() {
    if !clang_available() {
        return;
    }
    let helper = "\
static struct um_object *adopt_then_null(struct um_value *v, int fail)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    obj->value = v;
    if (fail) {
        um_object_destroy(obj);
        return 0;
    }
    return obj;
}
";
    let src = format!(
        "{DECLARATIONS}\n{helper}\n\
         void w(struct um_value *s, int fail) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return; }}\n\
             struct um_object *o = adopt_then_null(v, fail);\n\
             if (!o) {{ um_value_destroy(v); return; }}\n\
             um_object_destroy_deep(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter()
            .any(|k| k.contains("uncontracted function `adopt_then_null`")),
        "keys={keys:?}"
    );
}

#[test]
fn helper_conditional_store_not_on_all_paths_is_refused() {
    if !clang_available() {
        return;
    }
    let helper = "\
static struct um_object *adopt_maybe(struct um_value *v, int flag)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    if (flag) {
        obj->value = v;
    }
    return obj;
}
";
    let src = format!(
        "{DECLARATIONS}\n{helper}\n\
         void w(struct um_value *s, int flag) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return; }}\n\
             struct um_object *o = adopt_maybe(v, flag);\n\
             if (!o) {{ um_value_destroy(v); return; }}\n\
             um_object_destroy_deep(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter()
            .any(|k| k.contains("uncontracted function `adopt_maybe`")),
        "keys={keys:?}"
    );
}

#[test]
fn helper_rebinding_formal_is_refused() {
    if !clang_available() {
        return;
    }
    let helper = "\
static struct um_object *adopt_rebind(struct um_value *v, struct um_value *other)
{
    struct um_object *obj;
    obj = um_object_create();
    if (!obj) {
        return 0;
    }
    v = other;
    obj->value = v;
    return obj;
}
";
    let src = format!(
        "{DECLARATIONS}\n{helper}\n\
         void w(struct um_value *s, struct um_value *other) {{\n\
             struct um_value *v = um_copy(s, 0);\n\
             if (!v) {{ return; }}\n\
             struct um_object *o = adopt_rebind(v, other);\n\
             if (!o) {{ um_value_destroy(v); return; }}\n\
             um_object_destroy_deep(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Unknown", "keys={keys:?}");
    assert!(
        keys.iter()
            .any(|k| k.contains("uncontracted function `adopt_rebind`")),
        "keys={keys:?}"
    );
}

#[test]
fn caller_passing_untracked_formal_to_adopt_is_refused() {
    if !clang_available() {
        return;
    }
    let src = format!(
        "{DECLARATIONS}\n{ADOPT}\n\
         void w(struct um_value *v) {{\n\
             struct um_object *o = adopt(v);\n\
             if (!o) {{ return; }}\n\
             um_object_destroy_deep(o);\n\
         }}\n"
    );
    let (status, keys) = run(&src);
    assert_eq!(status, "Unknown", "keys={keys:?}");
}

/// Every case above, replayed and pinned by
/// `locks/helper_adoption.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "helper_adoption",
        "w",
        "helper_adoption",
        &verdict_lock::canonical_contracts_sha256(&[("helper_adoption.qv", CONTRACTS)]),
        &[
            (
                "adopted_formal_freed_via_member_releasing_destructor_is_safe",
                adopted_formal_freed_via_member_releasing_destructor_is_safe as fn(),
            ),
            (
                "adopted_formal_returned_with_null_cleanup_is_safe",
                adopted_formal_returned_with_null_cleanup_is_safe as fn(),
            ),
            (
                "null_return_where_caller_forgets_to_free_v_is_unsafe_leak",
                null_return_where_caller_forgets_to_free_v_is_unsafe_leak as fn(),
            ),
            (
                "shallow_raw_free_reports_residual_leak",
                shallow_raw_free_reports_residual_leak as fn(),
            ),
            (
                "shallow_struct_destructor_fails_closed_unknown",
                shallow_struct_destructor_fails_closed_unknown as fn(),
            ),
            (
                "double_release_via_member_releasing_destructor_is_not_safe",
                double_release_via_member_releasing_destructor_is_not_safe as fn(),
            ),
            (
                "helper_storing_q_before_null_return_is_refused",
                helper_storing_q_before_null_return_is_refused as fn(),
            ),
            (
                "helper_conditional_store_not_on_all_paths_is_refused",
                helper_conditional_store_not_on_all_paths_is_refused as fn(),
            ),
            (
                "helper_rebinding_formal_is_refused",
                helper_rebinding_formal_is_refused as fn(),
            ),
            (
                "caller_passing_untracked_formal_to_adopt_is_refused",
                caller_passing_untracked_formal_to_adopt_is_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/helper_adoption.verdicts.lock"));
}
