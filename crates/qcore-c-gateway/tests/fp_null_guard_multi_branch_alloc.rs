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

//! Card **FP-PLUG-NULL-GUARD-MULTI-BRANCH-ALLOC**: a local variable that joins
//! disjoint fresh nullable allocations across `if / else if` branches and is
//! then tested for `== NULL` must settle those fresh obligations on the null
//! edge (never emitting a false `Leak` at `return -1`), while keeping:
//! - TP D-6 (`wrap_rendered_root_array_output`, overwriting an already-live
//!   handle with a nullable realloc) strictly `Unsafe` (`Leak`);
//! - genuine leaks on the non-null branch strictly `Unsafe` (`Leak`);
//! - fail-closed refusal (`Unknown`, never promoted to `Safe`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t` at contract positions.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
typedef char *flb_sds_t;\n\
void *flb_calloc(size_t count, size_t size);\n\
void *flb_realloc(void *ptr, size_t size);\n\
void flb_free(void *ptr);\n\
flb_sds_t flb_sds_create(const char *str);\n\
flb_sds_t flb_sds_create_len(const char *str, int len);\n\
flb_sds_t flb_sds_create_size(size_t size);\n\
flb_sds_t flb_sds_cat(flb_sds_t s, const char *str, int len);\n\
flb_sds_t flb_sds_printf(flb_sds_t *sds, const char *fmt, ...);\n\
void flb_sds_destroy(flb_sds_t s);\n\
void *memset(void *dst, int c, size_t n);\n\
void flb_errno(void);\n";

const CONTRACTS: &str = "\
module contract;\n\
extern fn flb_calloc(count: usize, size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(count);\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn flb_realloc(ptr: ptr<mut, u8>, size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_owned(ptr, nullable);\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_reallocated(ptr, nullable);\n\
};\n\
extern fn flb_free(ptr: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(ptr, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn flb_sds_create(str: ptr<const, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(str);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn flb_sds_create_len(str: ptr<const, u8>, len: i32) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(str);\n\
    ensures normal resource_borrowed(len);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn flb_sds_create_size(size: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(size);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn flb_sds_cat(s: ptr<mut, u8>, str: ptr<const, u8>, len: i32) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_owned(s, nonnull);\n\
    ensures normal resource_borrowed(str);\n\
    ensures normal resource_borrowed(len);\n\
    ensures normal resource_return_reallocated(s, nullable);\n\
};\n\
extern fn flb_sds_printf(sds: ptr<mut, ptr<mut, u8>>, fmt: ptr<const, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(sds);\n\
    ensures normal resource_borrowed(fmt);\n\
    ensures normal resource_slot_moved(sds, nonnull);\n\
    ensures normal resource_variadic_borrowed_tail();\n\
    ensures normal resource_return_slot_pointee(sds);\n\
};\n\
extern fn flb_sds_destroy(s: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(s, nullable);\n\
    ensures normal resource_return_none();\n\
};\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fp_null_guard_multi_branch_alloc.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent fp_null_guard_multi_branch_alloc test: {reason}");
            false
        }
    }
}

fn analyse(body: &str, entry: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .expect("fixture analyses");
    let summary: &LegacyProgramSummary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    };
    let row = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"))
        .clone();
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{source}"),
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    row
}

fn has_leak(row: &LegacyFunctionSummary) -> bool {
    row.diagnostics
        .iter()
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. }))
}

#[test]
fn c04_flb_config_task_map_resize_is_not_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
struct flb_task_map { int id; };
struct flb_config {
    struct flb_task_map *task_map;
    size_t task_map_size;
};

int flb_config_task_map_resize(struct flb_config *config, size_t new_size)
{
    struct flb_task_map *new_task_map;

    if (new_size == config->task_map_size) {
        return 0;
    }

    if (new_size == 0) {
        if (config->task_map != (void *)0) {
            flb_free(config->task_map);
            config->task_map = (void *)0;
            config->task_map_size = 0;
        }
        return 0;
    }

    if (config->task_map == (void *)0) {
        new_task_map = flb_calloc(new_size, sizeof(struct flb_task_map));
    }
    else {
        new_task_map = flb_realloc(config->task_map, new_size * sizeof(struct flb_task_map));
    }

    if (new_task_map == (void *)0) {
        flb_errno();
        return -1;
    }

    if (new_size > config->task_map_size) {
        memset(&new_task_map[config->task_map_size],
               0,
               (new_size - config->task_map_size) * sizeof(struct flb_task_map));
    }

    config->task_map = new_task_map;
    config->task_map_size = new_size;
    return 0;
}
";
    let row = analyse(body, "flb_config_task_map_resize");
    assert_ne!(
        row.status,
        AnalysisStatus::Unsafe,
        "C-04 must not emit false Unsafe/Leak on NULL guard: {:?}",
        row.diagnostics
    );
    assert!(
        !has_leak(&row),
        "C-04 must not emit Leak on NULL guard: {:?}",
        row.diagnostics
    );
}

#[test]
fn c16_object_to_sds_is_not_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
struct str_view { const char *ptr; int size; };
struct msgpack_obj {
    int type;
    struct str_view str;
    int boolean;
    unsigned long long u64;
    long long i64;
};

int object_to_sds(struct msgpack_obj *obj, flb_sds_t *out)
{
    flb_sds_t value;

    value = (void *)0;

    if (obj->type == 1) {
        value = flb_sds_create_len(obj->str.ptr, obj->str.size);
    }
    else if (obj->type == 2) {
        value = flb_sds_create_size(4);
        if (value != (void *)0) {
            flb_sds_printf(&value, \"%d\", obj->boolean ? 1 : 0);
        }
    }
    else if (obj->type == 3) {
        value = flb_sds_create_size(32);
        if (value != (void *)0) {
            flb_sds_printf(&value, \"%llu\", obj->u64);
        }
    }
    else if (obj->type == 4) {
        value = flb_sds_create_size(32);
        if (value != (void *)0) {
            flb_sds_printf(&value, \"%lld\", obj->i64);
        }
    }
    else if (obj->type == 5) {
        value = flb_sds_create(\"\");
    }

    if (value == (void *)0) {
        return -1;
    }

    *out = value;
    return 0;
}
";
    let row = analyse(body, "object_to_sds");
    assert_ne!(
        row.status,
        AnalysisStatus::Unsafe,
        "C-16 must not emit false Unsafe/Leak on NULL guard: {:?}",
        row.diagnostics
    );
    assert!(
        !has_leak(&row),
        "C-16 must not emit Leak on NULL guard: {:?}",
        row.diagnostics
    );
}

#[test]
fn tp_d6_overwrite_live_handle_with_realloc_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
flb_sds_t wrap_rendered_root_array_output(int pretty, const char *prefix, int plen)
{
    flb_sds_t output;

    output = flb_sds_create_size(64);
    if (output == (void *)0) {
        return (void *)0;
    }

    if (pretty) {
        output = flb_sds_cat(output, \": [\", 3);
    }
    else {
        output = flb_sds_cat(output, \":[\", 2);
    }
    if (output == (void *)0) {
        return (void *)0;
    }

    return output;
}
";
    let row = analyse(body, "wrap_rendered_root_array_output");
    assert_eq!(
        row.status,
        AnalysisStatus::Unsafe,
        "TP D-6 must remain strictly Unsafe (overwritten live handle leaked on NULL): {:?}",
        row.diagnostics
    );
    assert!(
        has_leak(&row),
        "TP D-6 must report Leak of previously live handle: {:?}",
        row.diagnostics
    );
}

#[test]
fn genuine_leak_on_non_null_branch_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
int leak_non_null(int kind)
{
    flb_sds_t value = (void *)0;

    if (kind == 1) {
        value = flb_sds_create(\"a\");
    }
    else if (kind == 2) {
        value = flb_sds_create_size(16);
    }

    if (value == (void *)0) {
        return -1;
    }

    return 0;
}
";
    let row = analyse(body, "leak_non_null");
    assert_eq!(
        row.status,
        AnalysisStatus::Unsafe,
        "Genuine leak on non-null branch must remain strictly Unsafe: {:?}",
        row.diagnostics
    );
    assert!(
        has_leak(&row),
        "Genuine leak on non-null branch must report Leak: {:?}",
        row.diagnostics
    );
}

#[test]
fn tp_d6_single_branch_overwrite_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let body = "\
flb_sds_t partial_overwrite(int cond)
{
    flb_sds_t output = flb_sds_create_size(32);
    if (output == (void *)0) {
        return (void *)0;
    }
    if (cond) {
        output = flb_sds_cat(output, \"x\", 1);
    }
    if (output == (void *)0) {
        return (void *)0;
    }
    return output;
}
";
    let row = analyse(body, "partial_overwrite");
    assert_eq!(
        row.status,
        AnalysisStatus::Unsafe,
        "Overwritten live handle on one branch must stay strictly Unsafe: {:?}",
        row.diagnostics
    );
    assert!(
        has_leak(&row),
        "Overwritten live handle on one branch must report Leak: {:?}",
        row.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/fp_null_guard_multi_branch_alloc.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "fp_null_guard_multi_branch_alloc",
        "per-case",
        "fp_null_guard_multi_branch_alloc",
        &verdict_lock::canonical_contracts_sha256(&[(
            "fp_null_guard_multi_branch_alloc.qv",
            CONTRACTS,
        )]),
        &[
            (
                "c04_flb_config_task_map_resize_is_not_unsafe",
                c04_flb_config_task_map_resize_is_not_unsafe as fn(),
            ),
            (
                "c16_object_to_sds_is_not_unsafe",
                c16_object_to_sds_is_not_unsafe as fn(),
            ),
            (
                "tp_d6_overwrite_live_handle_with_realloc_stays_unsafe",
                tp_d6_overwrite_live_handle_with_realloc_stays_unsafe as fn(),
            ),
            (
                "genuine_leak_on_non_null_branch_stays_unsafe",
                genuine_leak_on_non_null_branch_stays_unsafe as fn(),
            ),
            (
                "tp_d6_single_branch_overwrite_stays_unsafe",
                tp_d6_single_branch_overwrite_stays_unsafe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/fp_null_guard_multi_branch_alloc.verdicts.lock"
    ));
}
