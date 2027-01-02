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

//! Card **W45-LOCAL-POINTER-ARRAY-STORE**: non-owning pointer stores into
//! function-local pointer arrays (`char *labels[N]; labels[i] = ...;`),
//! covering `fts_recipe.c::fts_recipe_count` and
//! `fts_runtime.c::fts_report_policy_error`.
//!
//! All synthetic fixtures use LLP64-safe types (`__SIZE_TYPE__`, `int`, no
//! plain `long` at contract positions, no `typedef enum`, no hosted headers).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn cmt_counter_inc(c: ptr<mut, u8>, ts: u64, count: i32, labels: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_borrowed(ts); ensures normal resource_borrowed(count);\n\
           ensures normal resource_borrowed(labels); ensures normal resource_return_none(); };\n\
extern fn flb_input_name(ins: ptr<mut, u8>) -> ptr<const, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(ins);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_malloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
typedef unsigned long long u64_t;\n\
struct adapter { int event_type; };\n\
struct runtime {\n\
    void *outcomes;\n\
    char *owner;\n\
    char *scope;\n\
    char *processor;\n\
    char stage[32];\n\
    struct adapter *adapter;\n\
};\n\
struct pu { char *name; struct runtime *rt; };\n\
struct ins { struct pu *pu; };\n\
int cmt_counter_inc(void *c, u64_t ts, int count, char **labels);\n\
const char *flb_input_name(void *ins);\n\
void *x_malloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "local_pointer_array_store.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("contracts must load")
}

fn run_fn(body: &str, name: &str) -> (&'static str, String) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        name,
        &contracts(),
        &format!("entry: {name}"),
    )
    .expect("unrestricted C11 analysis must run");
    match result {
        UnrestrictedLegacyResult::Safe(_) => ("Safe", String::new()),
        UnrestrictedLegacyResult::Unknown {
            reason, partial, ..
        } => (
            "Unknown",
            format!("{reason:?} | partial={:?}", partial.map(|p| p.functions)),
        ),
        UnrestrictedLegacyResult::Unsafe(r) => ("Unsafe", format!("{:?}", r.functions)),
    }
}

#[test]
fn fts_recipe_count_shape_is_safe() {
    let (status, diag) = run_fn(
        r#"
void fts_recipe_count_like(struct runtime *ctx, const char *outcome) {
    char *labels[6];
    if (!ctx->outcomes) {
        return;
    }
    labels[0] = ctx->owner;
    labels[1] = ctx->scope;
    labels[2] = ctx->processor;
    labels[3] = ctx->stage;
    labels[4] = ctx->adapter->event_type == 1 ? "logs" :
                ctx->adapter->event_type == 2 ? "metrics" : "traces";
    labels[5] = (char *) outcome;
    cmt_counter_inc(ctx->outcomes, 0, 6, labels);
}
"#,
        "fts_recipe_count_like",
    );
    assert_eq!(status, "Safe", "diagnostics: {diag}");
}

#[test]
fn fts_report_policy_error_shape_is_safe() {
    let (status, diag) = run_fn(
        r#"
void fts_report_policy_error_like(struct ins *ins, void *input, void *counter) {
    char *labels[5];
    char stage[32];
    if (!ins->pu) {
        return;
    }
    labels[0] = "unknown";
    labels[1] = (char *) flb_input_name(input);
    labels[2] = ins->pu->name;
    labels[3] = stage;
    labels[4] = "metrics";
    cmt_counter_inc(counter, 0, 5, labels);
}
"#,
        "fts_report_policy_error_like",
    );
    assert_eq!(status, "Safe", "diagnostics: {diag}");
}

#[test]
fn negative_controls_stay_fail_closed() {
    let body = r#"
void formal_array_refused(char *labels[]) {
    labels[0] = "unknown";
}

void static_array_refused(void) {
    static char *labels[4];
    labels[0] = "unknown";
}

void owned_local_store_refused(void) {
    char *labels[2];
    void *p = x_malloc(8);
    labels[0] = (char *) p;
    x_free(p);
}

void owned_call_store_refused(void) {
    char *labels[2];
    labels[0] = (char *) x_malloc(8);
}

void freed_base_member_read_refused(struct runtime *ctx) {
    char *labels[2];
    x_free(ctx);
    labels[0] = ctx->owner;
}
"#;
    for name in [
        "formal_array_refused",
        "static_array_refused",
        "owned_local_store_refused",
        "owned_call_store_refused",
        "freed_base_member_read_refused",
    ] {
        let (status, diag) = run_fn(body, name);
        assert_ne!(
            status, "Safe",
            "{name} must NOT be Safe (fail-closed), got Safe ({diag})"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/local_pointer_array_store.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "local_pointer_array_store",
        "per-case",
        "local_pointer_array_store",
        &verdict_lock::canonical_contracts_sha256(&[("local_pointer_array_store.qv", CONTRACTS)]),
        &[
            (
                "fts_recipe_count_shape_is_safe",
                fts_recipe_count_shape_is_safe as fn(),
            ),
            (
                "fts_report_policy_error_shape_is_safe",
                fts_report_policy_error_shape_is_safe as fn(),
            ),
            (
                "negative_controls_stay_fail_closed",
                negative_controls_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/local_pointer_array_store.verdicts.lock"
    ));
}
