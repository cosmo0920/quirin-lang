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

//! Card S3-Wire (Rule 11rb, §C04.27): end-to-end integration tests for
//! `resource_field_unchanged(p, field.path)` mirroring
//! `QCore.FieldInvarianceAcrossCall`.
//!
//! Covers:
//! 1. `flb_storage_quarantine_chunk` shape (`ctx->storage_rejected_limit`
//!    preserved across contracted `cio_chunk_is_up` + disjoint `snprintf` ->
//!    `Safe`; without contract -> `Unknown`);
//! 2. `flb_help_output` shape (`ins->flags & FLB_IO_OPT_TLS` preserved across
//!    contracted disjoint and field-unchanged calls -> `Safe`; without
//!    contract -> `Unknown`);
//! 3. `flb_sp_do` shape (`task->aggregate_keys` and `task->window.type`
//!    preserved across contracted calls including strict-prefix coverage
//!    `window` for `window.type` -> `Safe`; without contract -> `Unknown`);
//! 4. Fail-closed negative controls: uncontracted callee, wrong field path,
//!    direct write to `p->field`, base pointer reassignment `p = other`,
//!    possible pointer aliasing, and union-aliased field access -> all
//!    `Unknown`.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, ResourceContracts, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn cio_chunk_is_up(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_field_unchanged(ctx, storage_rejected_limit);
    ensures normal resource_return_none();
};

extern fn snprintf(buf: ptr<mut, u8>, size: usize, fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(size);
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_data_tail();
    ensures normal resource_return_none();
};

extern fn log_limit(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn get_tls_map(cfg: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cfg);
    ensures normal resource_return_none();
};

extern fn get_http_map(cfg: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cfg);
    ensures normal resource_return_none();
};

extern fn check_ins_meta(ins: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_field_unchanged(ins, flags);
    ensures normal resource_return_none();
};

extern fn pack_array(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn destroy_map(m: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(m);
    ensures normal resource_return_none();
};

extern fn sp_process_data_aggr(task: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_field_unchanged(task, aggregate_keys);
    ensures normal resource_field_unchanged(task, window.type);
    ensures normal resource_return_none();
};

extern fn flb_sp_window_populate(task: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_field_unchanged(task, aggregate_keys);
    ensures normal resource_field_unchanged(task, window);
    ensures normal resource_return_none();
};

extern fn flb_sp_window_prune(task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_field_unchanged(task, aggregate_keys);
    ensures normal resource_field_unchanged(task, window.type);
    ensures normal resource_return_none();
};

extern fn package_results(out_buf: ptr<mut, u8>, out_size: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_written(out_buf);
    ensures normal resource_written(out_size);
    ensures normal resource_return_none();
};

extern fn sp_process_data(out_buf: ptr<mut, u8>, out_size: ptr<mut, u8>, count: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(gt, 0, resource_written(out_buf));
    ensures normal resource_on_return(gt, 0, resource_written(out_size));
    ensures normal resource_return_none();
};

extern fn sp_append(buf: ptr<mut, u8>, sz: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(sz);
    ensures normal resource_return_none();
};

extern fn wrong_field_callee(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_field_unchanged(ctx, other_field);
    ensures normal resource_return_none();
};

extern fn mutate_maybe_alias(ctx: ptr<mut, u8>, other: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(other);
    ensures normal resource_field_unchanged(ctx, storage_rejected_limit);
    ensures normal resource_return_none();
};

extern fn touch_union(u: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(u);
    ensures normal resource_field_unchanged(u, a);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "field_invariance.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("field_invariance fixture contracts load")
}

fn extract_observations(
    tag: &str,
    source: &str,
    contracts: &ResourceContracts,
) -> BTreeMap<String, Vec<String>> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root: PathBuf = std::env::temp_dir().join(format!(
        "qcore-s3-field-inv-{}-{}-{tag}",
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create temp dir");
    let store = BinaryFragmentStore::new(&root, MAX_OBJECT_BYTES).expect("open store");
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        format!("{tag}.c"),
        "options",
        contracts,
    )
    .expect("extract prepared unit");
    let manifest = store
        .read_manifest(&receipt.manifest_id)
        .expect("read manifest");
    let _ = fs::remove_dir_all(&root);
    let mut out = BTreeMap::new();
    let mut rows = Vec::new();
    for leaf in manifest.functions {
        if leaf.source_observations.is_empty() {
            rows.push(format!("{}: clear", leaf.function));
        } else {
            for observation in &leaf.source_observations {
                rows.push(format!("{}: {}", leaf.function, observation.message));
            }
            out.insert(
                leaf.function,
                leaf.source_observations
                    .into_iter()
                    .map(|o| o.message)
                    .collect(),
            );
        }
    }
    let verdict = if out.is_empty() { "Safe" } else { "Unknown" };
    verdict_lock::record_running_case(source, verdict, rows);
    out
}

const STORAGE_SOURCE: &str = r#"
struct flb_storage_ctx {
    int storage_rejected_limit;
    int other_field;
};
int cio_chunk_is_up(struct flb_storage_ctx *ctx);
int snprintf(char *buf, __SIZE_TYPE__ size, const char *fmt, ...);
void log_limit(int n);

void flb_storage_quarantine_shape(struct flb_storage_ctx *ctx, int bytes) {
    int dlq_total;
    char msg[64];

    if (ctx->storage_rejected_limit > 0) {
        dlq_total = bytes;
    }

    cio_chunk_is_up(ctx);
    snprintf(msg, sizeof(msg), "quarantine");

    if (ctx->storage_rejected_limit > 0) {
        log_limit(dlq_total);
    }
}
"#;

#[test]
fn flb_storage_quarantine_contracted_is_safe() {
    if !clang_available() {
        return;
    }
    let obs = extract_observations("storage_contracted", STORAGE_SOURCE, &contracts());
    assert!(
        obs.is_empty(),
        "expected contracted flb_storage_quarantine_shape to be Safe, got: {obs:?}"
    );
}

#[test]
fn flb_storage_quarantine_uncontracted_is_unknown() {
    if !clang_available() {
        return;
    }
    let obs = extract_observations(
        "storage_uncontracted",
        STORAGE_SOURCE,
        &ResourceContracts::default(),
    );
    assert!(
        obs.contains_key("flb_storage_quarantine_shape"),
        "expected uncontracted flb_storage_quarantine_shape to stay Unknown"
    );
}

const HELP_SOURCE: &str = r#"
#define FLB_IO_OPT_TLS 4u
#define FLB_IO_OPT_HTTP 2u

struct flb_input_instance {
    unsigned int flags;
    const void *config;
};
void *get_tls_map(const void *cfg);
void *get_http_map(const void *cfg);
int check_ins_meta(struct flb_input_instance *ins);
void pack_array(int n);
void destroy_map(void *m);

void flb_help_output_shape(struct flb_input_instance *ins) {
    void *tls_config_map;

    if (ins->flags & FLB_IO_OPT_TLS) {
        tls_config_map = get_tls_map(ins->config);
    }

    pack_array(1);
    check_ins_meta(ins);

    if (ins->flags & FLB_IO_OPT_HTTP) {
        get_http_map(ins->config);
    }

    if (ins->flags & FLB_IO_OPT_TLS) {
        destroy_map(tls_config_map);
    }
}
"#;

#[test]
fn flb_help_output_contracted_is_safe() {
    if !clang_available() {
        return;
    }
    let obs = extract_observations("help_contracted", HELP_SOURCE, &contracts());
    assert!(
        obs.is_empty(),
        "expected contracted flb_help_output_shape to be Safe, got: {obs:?}"
    );
}

#[test]
fn flb_help_output_uncontracted_is_unknown() {
    if !clang_available() {
        return;
    }
    let obs = extract_observations(
        "help_uncontracted",
        HELP_SOURCE,
        &ResourceContracts::default(),
    );
    assert!(
        obs.contains_key("flb_help_output_shape"),
        "expected uncontracted flb_help_output_shape to stay Unknown"
    );
}

const SP_DO_SOURCE: &str = r#"
struct flb_sp_window {
    int type;
};
struct flb_sp_task {
    int aggregate_keys;
    struct flb_sp_window window;
};
int sp_process_data_aggr(struct flb_sp_task *task);
int flb_sp_window_populate(struct flb_sp_task *task);
void flb_sp_window_prune(struct flb_sp_task *task);
void package_results(char **out_buf, __SIZE_TYPE__ *out_size);
int sp_process_data(char **out_buf, __SIZE_TYPE__ *out_size, int count);
void sp_append(char *buf, __SIZE_TYPE__ sz);

void flb_sp_do_shape(struct flb_sp_task *task, int count) {
    int ret;
    char *out_buf;
    __SIZE_TYPE__ out_size;

    if (task->aggregate_keys == 1) {
        ret = sp_process_data_aggr(task);
        if (ret == -1) {
            return;
        }
        if (flb_sp_window_populate(task) == -1) {
            return;
        }
        if (task->window.type == 0) {
            package_results(&out_buf, &out_size);
            flb_sp_window_prune(task);
        }
    } else {
        ret = sp_process_data(&out_buf, &out_size, count);
        if (ret <= 0) {
            return;
        }
    }

    if (ret == 0) {
        return;
    }

    if (task->aggregate_keys != 1 || task->window.type == 0) {
        sp_append(out_buf, out_size);
    }
}
"#;

#[test]
fn flb_sp_do_contracted_is_safe() {
    if !clang_available() {
        return;
    }
    let obs = extract_observations("sp_do_contracted", SP_DO_SOURCE, &contracts());
    assert!(
        obs.is_empty(),
        "expected contracted flb_sp_do_shape to be Safe, got: {obs:?}"
    );
}

#[test]
fn flb_sp_do_uncontracted_is_unknown() {
    if !clang_available() {
        return;
    }
    let obs = extract_observations(
        "sp_do_uncontracted",
        SP_DO_SOURCE,
        &ResourceContracts::default(),
    );
    assert!(
        obs.contains_key("flb_sp_do_shape"),
        "expected uncontracted flb_sp_do_shape to stay Unknown"
    );
}

#[test]
fn fail_closed_negative_controls_stay_unknown() {
    if !clang_available() {
        return;
    }
    let source = r#"
struct flb_storage_ctx {
    int storage_rejected_limit;
    int other_field;
};
union aliased_u {
    int a;
    int b;
};
int uncontracted_helper(struct flb_storage_ctx *ctx);
int wrong_field_callee(struct flb_storage_ctx *ctx);
int mutate_maybe_alias(struct flb_storage_ctx *ctx, struct flb_storage_ctx *other);
int touch_union(union aliased_u *u);
void log_limit(int n);

void ctrl_uncontracted_callee(struct flb_storage_ctx *ctx, int bytes) {
    int dlq_total;
    if (ctx->storage_rejected_limit > 0) {
        dlq_total = bytes;
    }
    uncontracted_helper(ctx);
    if (ctx->storage_rejected_limit > 0) {
        log_limit(dlq_total);
    }
}

void ctrl_wrong_field_path(struct flb_storage_ctx *ctx, int bytes) {
    int dlq_total;
    if (ctx->storage_rejected_limit > 0) {
        dlq_total = bytes;
    }
    wrong_field_callee(ctx);
    if (ctx->storage_rejected_limit > 0) {
        log_limit(dlq_total);
    }
}

void ctrl_direct_field_write(struct flb_storage_ctx *ctx, int bytes) {
    int dlq_total;
    if (ctx->storage_rejected_limit > 0) {
        dlq_total = bytes;
    }
    ctx->storage_rejected_limit = 1;
    if (ctx->storage_rejected_limit > 0) {
        log_limit(dlq_total);
    }
}

void ctrl_base_pointer_reassign(
    struct flb_storage_ctx *ctx,
    struct flb_storage_ctx *other,
    int bytes
) {
    int dlq_total;
    if (ctx->storage_rejected_limit > 0) {
        dlq_total = bytes;
    }
    ctx = other;
    if (ctx->storage_rejected_limit > 0) {
        log_limit(dlq_total);
    }
}

void ctrl_possible_pointer_alias(
    struct flb_storage_ctx *ctx,
    struct flb_storage_ctx *alias_ptr,
    int bytes
) {
    int dlq_total;
    if (ctx->storage_rejected_limit > 0) {
        dlq_total = bytes;
    }
    mutate_maybe_alias(ctx, alias_ptr);
    if (ctx->storage_rejected_limit > 0) {
        log_limit(dlq_total);
    }
}

void ctrl_union_aliased_field(union aliased_u *u, int bytes) {
    int dlq_total;
    if (u->a > 0) {
        dlq_total = bytes;
    }
    touch_union(u);
    if (u->a > 0) {
        log_limit(dlq_total);
    }
}
"#;

    let obs = extract_observations("negative_controls", source, &contracts());
    for func in [
        "ctrl_uncontracted_callee",
        "ctrl_wrong_field_path",
        "ctrl_direct_field_write",
        "ctrl_base_pointer_reassign",
        "ctrl_possible_pointer_alias",
        "ctrl_union_aliased_field",
    ] {
        assert!(
            obs.contains_key(func),
            "fail-closed negative control `{func}` must stay Unknown; obs={obs:?}"
        );
    }
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/field_invariance.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("field_invariance.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "field_invariance",
        "unit",
        "field_invariance",
        &contracts_sha,
        &[
            (
                "flb_storage_quarantine_contracted_is_safe",
                flb_storage_quarantine_contracted_is_safe as fn(),
            ),
            (
                "flb_storage_quarantine_uncontracted_is_unknown",
                flb_storage_quarantine_uncontracted_is_unknown as fn(),
            ),
            (
                "flb_help_output_contracted_is_safe",
                flb_help_output_contracted_is_safe as fn(),
            ),
            (
                "flb_help_output_uncontracted_is_unknown",
                flb_help_output_uncontracted_is_unknown as fn(),
            ),
            (
                "flb_sp_do_contracted_is_safe",
                flb_sp_do_contracted_is_safe as fn(),
            ),
            (
                "flb_sp_do_uncontracted_is_unknown",
                flb_sp_do_uncontracted_is_unknown as fn(),
            ),
            (
                "fail_closed_negative_controls_stay_unknown",
                fail_closed_negative_controls_stay_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/field_invariance.verdicts.lock"));
}
