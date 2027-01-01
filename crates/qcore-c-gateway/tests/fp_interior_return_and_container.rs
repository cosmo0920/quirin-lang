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

//! Card `FP-PLUG-INTERIOR-RETURN-AND-CONTAINER-ESCAPE`:
//! - Eliminates false positives C-01 (`unpack_cprof_resource_profiles_entry`),
//!   C-05 (`translate_default_value`), and C-11 (`sds_alloc`) by fail-closed
//!   `Unsafe -> Unknown` downgrades (never `Safe` or `Pending`).
//! - Preserves true positives D-1 (`flb_standard_chain_provider_create`),
//!   D-2 (`flb_http_request_create`), D-3 (`flb_storage_metrics_create`), and
//!   D-7 (`flb_sp_task_create`) as `Unsafe`.
//!
//! All synthetic C declarations use `__SIZE_TYPE__` for `size_t` so LP64 Linux
//! and LLP64 Windows read identical contract signatures.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn flb_malloc(size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn flb_calloc(n: usize, size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn flb_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn mk_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(entry);\n\
    ensures normal resource_borrowed(head);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn flb_sp_link_task(sp: ptr<mut, u8>, task: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(sp);\n\
    ensures normal resource_consumed(task, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn cprof_resource_profiles_create(schema_url: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(schema_url);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn cprof_resource_profiles_destroy(profiles: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(profiles, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn cprof_resource_profiles_add(context: ptr<mut, u8>, profiles: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(context);\n\
    ensures normal resource_consumed(profiles, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fp_interior_return_and_container.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent FP test: {reason}");
            false
        }
    }
}

fn summary_of(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection summary available: {other:?}"),
    }
}

fn analyze(source: &str, function: &str) -> (&'static str, Vec<LegacyDiagnosticKind>) {
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        function,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(_) => "Safe",
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let diags: Vec<LegacyDiagnosticKind> = summary_of(&result)
        .functions
        .get(function)
        .unwrap_or_else(|| panic!("missing function `{function}` in summary"))
        .diagnostics
        .iter()
        .map(|d| d.kind.clone())
        .collect();
    verdict_lock::record_running_case(
        &format!("// entry: {function}\n{source}"),
        status,
        diags.iter().map(|kind| format!("{kind:?}")).collect(),
    );
    (status, diags)
}

#[test]
fn c01_unknown_alias_at_transfer_downgrades_release_after_escape_to_unknown() {
    if !clang_available() {
        return;
    }
    // C-01 shape (`cprof_decode_msgpack.c::unpack_cprof_resource_profiles_entry`):
    // `profiles` is acquired, passed through an uncontracted helper, then
    // transferred by `cprof_resource_profiles_add` (which emits UnknownAlias
    // on the unresolved path while escaping on the clean path), and destroyed
    // on error. Must downgrade `ReleaseAfterEscape` from `Unsafe` to `Unknown`.
    let source = r#"
struct cprof { int tag; };
struct cprof_resource_profiles { int tag; };
struct cprof_resource_profiles *cprof_resource_profiles_create(char *schema_url);
void cprof_resource_profiles_destroy(struct cprof_resource_profiles *profiles);
int cprof_resource_profiles_add(struct cprof *context, struct cprof_resource_profiles *profiles);
int unmodeled_unpack(void *reader, void *user_data);

int unpack_cprof_resource_profiles_entry(void *reader, void *user_data, int flag) {
    struct cprof_resource_profiles *profiles;
    struct cprof *context;
    int result;

    if (!reader || !user_data) {
        return -1;
    }
    context = (struct cprof *) user_data;
    profiles = cprof_resource_profiles_create("");
    if (!profiles) {
        return -2;
    }
    if (flag) {
        profiles = (struct cprof_resource_profiles *) user_data;
    }
    result = unmodeled_unpack(reader, (void *) profiles);
    if (result == 0) {
        result = cprof_resource_profiles_add(context, profiles);
        if (result != 0) {
            result = -1;
        }
    }
    if (result != 0) {
        cprof_resource_profiles_destroy(profiles);
    }
    return result;
}
"#;
    let (status, diags) = analyze(source, "unpack_cprof_resource_profiles_entry");
    assert_eq!(
        status, "Unknown",
        "C-01 must downgrade to Unknown (never Unsafe or Safe); diagnostics: {diags:?}"
    );
    assert!(
        !diags
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::ReleaseAfterEscape { .. })),
        "C-01 must not retain ReleaseAfterEscape; diagnostics: {diags:?}"
    );
}

#[test]
fn c05_unmodeled_container_escape_with_sibling_unknown_alias_release_downgrades_to_unknown() {
    if !clang_available() {
        return;
    }
    // C-05 shape (`src/flb_config_map.c::translate_default_value`):
    // `entry` is heap-allocated when MULT is set, else points to `&map->value`.
    // `mk_list_add(&entry->_head, map->value.mult)` is refused as indirect
    // memory access before `return 0;`, while the error path `flb_free(entry)`
    // emits `UnknownAlias entry` and downgrades the sibling `return -1;` leak.
    let source = r#"
struct mk_list { struct mk_list *prev; struct mk_list *next; };
struct flb_config_map_val {
    int num;
    struct mk_list _head;
    struct mk_list *mult;
};
struct flb_config_map {
    int flags;
    struct flb_config_map_val value;
};
void *flb_calloc(__SIZE_TYPE__ n, __SIZE_TYPE__ size);
void flb_free(void *p);
void mk_list_add(struct mk_list *entry, struct mk_list *head);
int check_val(char *val);

int translate_default_value(struct flb_config_map *map, char *val) {
    struct flb_config_map_val *entry = (struct flb_config_map_val *) 0;

    if (map->flags & 1) {
        entry = (struct flb_config_map_val *) flb_calloc(1, sizeof(struct flb_config_map_val));
        if (!entry) {
            return -1;
        }
    } else {
        entry = &map->value;
    }

    if (check_val(val) < 0) {
        goto error;
    }

    if (map->flags & 1) {
        map->value.mult->next = &entry->_head;
        mk_list_add(&entry->_head, map->value.mult);
    }
    return 0;

error:
    if (map->flags & 1) {
        flb_free(entry);
    }
    return -1;
}
"#;
    let (status, diags) = analyze(source, "translate_default_value");
    assert_eq!(
        status, "Unknown",
        "C-05 must downgrade to Unknown (never Unsafe or Safe); diagnostics: {diags:?}"
    );
    assert!(
        !diags
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
        "C-05 must not retain Leak; diagnostics: {diags:?}"
    );
}

#[test]
fn c11_interior_pointer_return_downgrades_leak_to_unknown() {
    if !clang_available() {
        return;
    }
    // C-11 shape (`src/flb_sds.c::sds_alloc`):
    // `buf = flb_malloc(...); head = buf; s = head->buf; return s;`
    // `s = head->buf` is refused as indirect memory access, so `return s;`
    // must downgrade the `Leak` of `buf` to `Unknown` (never `Safe`).
    let source = r#"
struct flb_sds {
    __SIZE_TYPE__ len;
    __SIZE_TYPE__ alloc;
    char buf[];
};
typedef char *flb_sds_t;
void *flb_malloc(__SIZE_TYPE__ size);

flb_sds_t sds_alloc(__SIZE_TYPE__ size) {
    void *buf;
    flb_sds_t s;
    struct flb_sds *head;

    buf = flb_malloc(sizeof(struct flb_sds) + size + 1);
    if (!buf) {
        return (flb_sds_t) 0;
    }
    head = (struct flb_sds *) buf;
    head->len = 0;
    head->alloc = size;
    s = head->buf;
    *s = '\0';
    return s;
}
"#;
    let (status, diags) = analyze(source, "sds_alloc");
    assert_eq!(
        status, "Unknown",
        "C-11 must downgrade to Unknown (never Unsafe or Safe); diagnostics: {diags:?}"
    );
    assert!(
        !diags
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
        "C-11 must not retain Leak; diagnostics: {diags:?}"
    );
    assert!(
        diags.iter().any(|d| matches!(
            d,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("fp-downgrade(interior-pointer-return)")
        )),
        "C-11 must record fp-downgrade(interior-pointer-return); diagnostics: {diags:?}"
    );
}

#[test]
fn tp_controls_d1_d2_d3_and_d7_stay_unsafe() {
    if !clang_available() {
        return;
    }

    // TP D-1 (`flb_standard_chain_provider_create` shape): allocates provider
    // and leaks it on an early error `return NULL;` path.
    let d1 = r#"
struct flb_aws_provider { int tag; };
void *flb_calloc(__SIZE_TYPE__ n, __SIZE_TYPE__ size);
void flb_free(void *p);
int init_sub(void);

struct flb_aws_provider *flb_standard_chain_provider_create(void) {
    struct flb_aws_provider *provider;
    provider = (struct flb_aws_provider *) flb_calloc(1, sizeof(struct flb_aws_provider));
    if (!provider) {
        return (struct flb_aws_provider *) 0;
    }
    if (init_sub() < 0) {
        return (struct flb_aws_provider *) 0;
    }
    return provider;
}
"#;
    let (d1_status, d1_diags) = analyze(d1, "flb_standard_chain_provider_create");
    assert_eq!(
        d1_status, "Unsafe",
        "TP D-1 must stay Unsafe; diagnostics: {d1_diags:?}"
    );

    // TP D-2 (`flb_http_request_create` shape): allocates request, allocates
    // nested field, leaks request on second allocation failure.
    let d2 = r#"
struct flb_http_request { void *headers; };
void *flb_calloc(__SIZE_TYPE__ n, __SIZE_TYPE__ size);
void flb_free(void *p);

struct flb_http_request *flb_http_request_create(void) {
    struct flb_http_request *req;
    void *hdrs;
    req = (struct flb_http_request *) flb_calloc(1, sizeof(struct flb_http_request));
    if (!req) {
        return (struct flb_http_request *) 0;
    }
    hdrs = flb_calloc(1, 64);
    if (!hdrs) {
        return (struct flb_http_request *) 0;
    }
    req->headers = hdrs;
    return req;
}
"#;
    let (d2_status, d2_diags) = analyze(d2, "flb_http_request_create");
    assert_eq!(
        d2_status, "Unsafe",
        "TP D-2 must stay Unsafe; diagnostics: {d2_diags:?}"
    );

    // TP D-3 (`flb_storage_metrics_create` shape): allocates metrics struct,
    // leaks on error return NULL.
    let d3 = r#"
struct flb_storage_metrics { int active; };
void *flb_calloc(__SIZE_TYPE__ n, __SIZE_TYPE__ size);
int register_metrics(void);

struct flb_storage_metrics *flb_storage_metrics_create(void) {
    struct flb_storage_metrics *sm;
    sm = (struct flb_storage_metrics *) flb_calloc(1, sizeof(struct flb_storage_metrics));
    if (!sm) {
        return (struct flb_storage_metrics *) 0;
    }
    if (register_metrics() != 0) {
        return (struct flb_storage_metrics *) 0;
    }
    return sm;
}
"#;
    let (d3_status, d3_diags) = analyze(d3, "flb_storage_metrics_create");
    assert_eq!(
        d3_status, "Unsafe",
        "TP D-3 must stay Unsafe; diagnostics: {d3_diags:?}"
    );

    // TP D-7 (`flb_sp_task_create` shape): `mk_list_add(&task->_head, &sp->tasks)`
    // publishes `task` cleanly with NO `UnknownAlias`, then an error path calls
    // `flb_free(task)` without unlinking -> MUST STAY `Unsafe` (`ReleaseAfterEscape`)!
    let d7 = r#"
struct mk_list { struct mk_list *prev; struct mk_list *next; };
struct flb_sp { struct mk_list tasks; };
struct flb_sp_task {
    struct flb_sp *sp;
    struct mk_list _head;
};
void *flb_calloc(__SIZE_TYPE__ n, __SIZE_TYPE__ size);
void flb_free(void *p);
void flb_sp_link_task(struct flb_sp *sp, struct flb_sp_task *task);
int mk_event_timeout_create(void);

struct flb_sp_task *flb_sp_task_create(struct flb_sp *sp) {
    struct flb_sp_task *task;
    int fd;

    task = (struct flb_sp_task *) flb_calloc(1, sizeof(struct flb_sp_task));
    if (!task) {
        return (struct flb_sp_task *) 0;
    }
    task->sp = sp;
    flb_sp_link_task(sp, task);

    fd = mk_event_timeout_create();
    if (fd == -1) {
        flb_free(task);
        return (struct flb_sp_task *) 0;
    }
    return task;
}
"#;
    let (d7_status, d7_diags) = analyze(d7, "flb_sp_task_create");
    assert_eq!(
        d7_status, "Unsafe",
        "TP D-7 must stay Unsafe (ReleaseAfterEscape); diagnostics: {d7_diags:?}"
    );
    assert!(
        d7_diags
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::ReleaseAfterEscape { .. })),
        "TP D-7 must preserve ReleaseAfterEscape; diagnostics: {d7_diags:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/fp_interior_return_and_container.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("fp_interior_return_and_container","per-case","fp_interior_return_and_container",&verdict_lock::canonical_contracts_sha256(&[("fp_interior_return_and_container.qv", CONTRACTS)]),&[("c01_unknown_alias_at_transfer_downgrades_release_after_escape_to_unknown", c01_unknown_alias_at_transfer_downgrades_release_after_escape_to_unknown as fn()),("c05_unmodeled_container_escape_with_sibling_unknown_alias_release_downgrades_to_unknown", c05_unmodeled_container_escape_with_sibling_unknown_alias_release_downgrades_to_unknown as fn()),("c11_interior_pointer_return_downgrades_leak_to_unknown", c11_interior_pointer_return_downgrades_leak_to_unknown as fn()),("tp_controls_d1_d2_d3_and_d7_stay_unsafe", tp_controls_d1_d2_d3_and_d7_stay_unsafe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/fp_interior_return_and_container.verdicts.lock"
    ));
}
