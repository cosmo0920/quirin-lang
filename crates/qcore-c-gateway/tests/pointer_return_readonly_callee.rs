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

//! Card W48-POINTER-RETURN-THROUGH-CALL-ACTUAL-ROOT:
//! Body-verified pure read-only scalar-returning same-unit callees admitted
//! prior to a pointer return (including bare `formal` actuals like
//! `cJSON_IsString(item)` and `&formal->field` actuals over typedefs like
//! `rd_list_cnt(&config->config)` before `config->config.rl_elems`), with
//! strict fail-closed negative controls (writes, frees, uncontracted helper
//! calls, address-taking, and bodyless `Borrowed` extern callees).
//!
//! All synthetic fixtures spell `size_t` as `__SIZE_TYPE__` and avoid hosted
//! headers and plain `long` so they read identically on LP64 and Windows LLP64.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn analyze(source: &str, entry: &str, contracts: &ResourceContracts) -> UnrestrictedLegacyResult {
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .expect("gateway analysis runs");
    let (status, summary) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => ("Safe", Some(&certificate.summary)),
        UnrestrictedLegacyResult::Unsafe(summary) => ("Unsafe", Some(summary)),
        UnrestrictedLegacyResult::Unknown { partial, .. } => ("Unknown", partial.as_ref()),
    };
    let keys = summary
        .and_then(|summary| summary.functions.get(entry))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| format!("{:?}", diagnostic.kind))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    verdict_lock::record_running_case(source, status, keys);
    result
}

const CONTRACTS: &str = "\
module contract;\n\
extern fn borrowed_extern(p: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn c_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };";

fn borrowed_and_free_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "pointer_return_readonly_callee.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("contracts load")
}

#[test]
fn cjson_get_string_value_single_return_is_safe() {
    let source = "\
typedef struct cJSON {
    int type;
    char *valuestring;
} cJSON;
typedef int cJSON_bool;

cJSON_bool cJSON_IsString(const cJSON * const item) {
    return (item != ((void *)0)) && ((item->type & 0xFF) == 16);
}

char *cJSON_GetStringValue(const cJSON * const item) {
    if (!cJSON_IsString(item)) {
        return ((void *)0);
    }
    return item->valuestring;
}
";
    let result = analyze(
        source,
        "cJSON_GetStringValue",
        &ResourceContracts::default(),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected Safe for cJSON_GetStringValue (single-return callee), got: {result:?}"
    );
}

#[test]
fn cjson_get_string_value_guarded_return_is_safe() {
    let source = "\
typedef struct cJSON {
    int type;
    char *valuestring;
} cJSON;
typedef int cJSON_bool;

cJSON_bool cJSON_IsString(const cJSON * const item) {
    if (item == ((void *)0)) {
        return 0;
    }
    return (item->type & 0xFF) == 16;
}

char *cJSON_GetStringValue(const cJSON * const item) {
    if (!cJSON_IsString(item)) {
        return ((void *)0);
    }
    return item->valuestring;
}
";
    let result = analyze(
        source,
        "cJSON_GetStringValue",
        &ResourceContracts::default(),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected Safe for cJSON_GetStringValue (guarded-return callee), got: {result:?}"
    );
}

#[test]
fn rd_kafka_config_resource_configs_with_attribute_unused_and_typedefs_is_safe() {
    // `__SIZE_TYPE__` keeps the signature identical on LP64 and Windows LLP64.
    let source = "\
typedef struct rd_list_s {
    int rl_size;
    int rl_cnt;
    void **rl_elems;
} rd_list_t;

static inline int __attribute__((unused)) rd_list_cnt(const rd_list_t *rl) {
    return rl->rl_cnt;
}

typedef struct rd_kafka_ConfigEntry_s {
    int dummy;
} rd_kafka_ConfigEntry_t;

typedef struct rd_kafka_ConfigResource_s {
    rd_list_t config;
} rd_kafka_ConfigResource_t;

const rd_kafka_ConfigEntry_t **
rd_kafka_ConfigResource_configs(const rd_kafka_ConfigResource_t *config, __SIZE_TYPE__ *cntp) {
    *cntp = rd_list_cnt(&config->config);
    return (const rd_kafka_ConfigEntry_t **)config->config.rl_elems;
}
";
    let result = analyze(
        source,
        "rd_kafka_ConfigResource_configs",
        &ResourceContracts::default(),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected Safe for rd_kafka_ConfigResource_configs, got: {result:?}"
    );
}

#[test]
fn ternary_read_only_callee_before_pointer_return_is_safe() {
    let source = "\
typedef struct box_s {
    int flag;
    char *label;
} box_t;

static inline int box_flag(const box_t *p) {
    return p ? p->flag : 0;
}

char *box_label_if_flagged(const box_t *b) {
    if (!box_flag(b)) {
        return ((void *)0);
    }
    return b->label;
}
";
    let result = analyze(
        source,
        "box_label_if_flagged",
        &ResourceContracts::default(),
    );
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected Safe for ternary read-only callee, got: {result:?}"
    );
}

#[test]
fn negative_control_callee_that_writes_field_stays_unknown() {
    // Nested member return (`b->inner.ptr`) routes through the typed
    // pointer-return root premise (`position_pointer_root`), verifying that a
    // callee writing `p->field = 0;` is NEVER certified as read-only even when
    // the callee itself is `Safe` with a `Borrowed` summary.
    let source = "\
typedef struct inner_s {
    int field;
    char *ptr;
} inner_t;

typedef struct box_s {
    inner_t inner;
} box_t;

int mutates_field(inner_t *p) {
    p->field = 0;
    return 1;
}

char *caller(box_t *b) {
    if (!mutates_field(&b->inner)) {
        return ((void *)0);
    }
    return b->inner.ptr;
}
";
    let result = analyze(source, "caller", &ResourceContracts::default());
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "callee writing p->field must stay Unknown, got: {result:?}"
    );
}

#[test]
fn negative_control_callee_that_frees_param_stays_unknown() {
    let source = "\
typedef struct box_s {
    int field;
    char *ptr;
} box_t;

void c_free(void *p);

int frees_param(box_t *p) {
    c_free(p);
    return 1;
}

char *caller(box_t *b) {
    if (!frees_param(b)) {
        return ((void *)0);
    }
    return b->ptr;
}
";
    let contracts = borrowed_and_free_contracts();
    let result = analyze(source, "caller", &contracts);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "callee freeing p must never be Safe, got: {result:?}"
    );
}

#[test]
fn negative_control_callee_calling_uncontracted_helper_stays_unknown() {
    let source = "\
typedef struct box_s {
    int field;
    char *ptr;
} box_t;

int uncontracted_helper(const box_t *p);

int calls_helper(const box_t *p) {
    return uncontracted_helper(p);
}

char *caller(const box_t *b) {
    if (!calls_helper(b)) {
        return ((void *)0);
    }
    return b->ptr;
}
";
    let result = analyze(source, "caller", &ResourceContracts::default());
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "callee calling uncontracted helper must stay Unknown, got: {result:?}"
    );
}

#[test]
fn negative_control_callee_taking_field_address_stays_unknown() {
    let source = "\
typedef struct box_s {
    int field;
    char *ptr;
} box_t;

int takes_addr(const box_t *p) {
    return &p->field != ((void *)0);
}

char *caller(const box_t *b) {
    if (!takes_addr(b)) {
        return ((void *)0);
    }
    return b->ptr;
}
";
    let result = analyze(source, "caller", &ResourceContracts::default());
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "callee taking &p->field must stay Unknown, got: {result:?}"
    );
}

#[test]
fn negative_control_bodyless_borrowed_extern_callee_stays_unknown() {
    let source = "\
typedef struct box_s {
    int field;
    char *ptr;
} box_t;

extern int borrowed_extern(const box_t *p);

char *caller(const box_t *b) {
    if (!borrowed_extern(b)) {
        return ((void *)0);
    }
    return b->ptr;
}
";
    let contracts = borrowed_and_free_contracts();
    let result = analyze(source, "caller", &contracts);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "bodyless Borrowed extern callee must NEVER be trusted as read-only (must stay Unknown), got: {result:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/pointer_return_readonly_callee.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "pointer_return_readonly_callee",
        "per-case",
        "pointer_return_readonly_callee",
        &verdict_lock::canonical_contracts_sha256(&[(
            "pointer_return_readonly_callee.qv",
            CONTRACTS,
        )]),
        &[
            (
                "cjson_get_string_value_single_return_is_safe",
                cjson_get_string_value_single_return_is_safe as fn(),
            ),
            (
                "cjson_get_string_value_guarded_return_is_safe",
                cjson_get_string_value_guarded_return_is_safe as fn(),
            ),
            (
                "rd_kafka_config_resource_configs_with_attribute_unused_and_typedefs_is_safe",
                rd_kafka_config_resource_configs_with_attribute_unused_and_typedefs_is_safe
                    as fn(),
            ),
            (
                "ternary_read_only_callee_before_pointer_return_is_safe",
                ternary_read_only_callee_before_pointer_return_is_safe as fn(),
            ),
            (
                "negative_control_callee_that_writes_field_stays_unknown",
                negative_control_callee_that_writes_field_stays_unknown as fn(),
            ),
            (
                "negative_control_callee_that_frees_param_stays_unknown",
                negative_control_callee_that_frees_param_stays_unknown as fn(),
            ),
            (
                "negative_control_callee_calling_uncontracted_helper_stays_unknown",
                negative_control_callee_calling_uncontracted_helper_stays_unknown as fn(),
            ),
            (
                "negative_control_callee_taking_field_address_stays_unknown",
                negative_control_callee_taking_field_address_stays_unknown as fn(),
            ),
            (
                "negative_control_bodyless_borrowed_extern_callee_stays_unknown",
                negative_control_bodyless_borrowed_extern_callee_stays_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/pointer_return_readonly_callee.verdicts.lock"
    ));
}
