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

//! Card **W47-INSTANCE-FLOW-CONTRACT-REVIEW** — LLP64-safe conformance suite
//! exercising all four instance-flow contract shapes held for human review in
//! `providers/quirin-provider-fluent-bit/contracts/fluent_bit/input_instance.qv`
//! (`flb_create`, `flb_input`, `flb_service_set`, `flb_config_set_property`):
//!
//! 1. **Loader withholding and review dispositions (`§C06.1`)**:
//!    loading the four held instance-flow contracts records all four in
//!    `ResourceContracts::pending_review` (5 held clauses total) and omits
//!    them from the active function map. `flb_input`'s retained `data` clause
//!    carries `ReviewDisposition::MustBeRewrittenBeforeAcceptance`; the other
//!    four clauses carry `ReviewDisposition::AcceptableAsWrittenAfterReview`.
//! 2. **Fail-closed holding while `resource_review_pending` is present**:
//!    calling any of the four held contracts (`flb_create`, `flb_input`,
//!    `flb_service_set`, `flb_config_set_property`) stays non-`Safe`
//!    (`Verdict::Pending`, `AnalysisStatus::Pending`, `held_call` naming the
//!    held callee), even when `RunSyncFacts` marks the paired
//!    `resource_loop_owner` operation `SiteDecision::Discharged` and custody
//!    is otherwise clean.
//! 3. **Reviewed discharge with discharged loop-owner facts (`Safe`)**:
//!    once the review markers are resolved (with `flb_input`'s `data` clause
//!    rewritten via `resource_retained_by(data, ctx)`) and `RunSyncFacts`
//!    discharges the paired `resource_loop_owner` operation, all four
//!    instance-flow shapes certify `Safe` and pass
//!    `check_legacy_safety_certificate` wrapped in `scoped_sync_facts`.
//! 4. **Loop-owner and custody negative controls on reviewed contracts**:
//!    - Absent (`None`), `SiteDecision::Refused`, or `SiteDecision::Unresolved`
//!      loop-owner facts fail closed to `Unknown` (never `Safe`) even when the
//!      instance-flow contracts are reviewed.
//!    - Leaking `flb_create`'s owned context or releasing retained `data`
//!      before `flb_destroy(ctx)` fails closed (non-`Safe`).
//!
//! All synthetic fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int`
//! scalars, `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`, no
//! hosted headers).

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate, held_call,
};
use qcore_c_gateway::sync_run_facts::{RunSyncFacts, SiteDecision, scoped as scoped_sync_facts};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ReviewDisposition;
use qcore_schemas::verdict::Verdict;

/// Shared support contracts (allocator, context destroy, and a loop-owner
/// collector operation) present in both the held and reviewed environments.
const SUPPORT_CONTRACTS: &str = "\
extern fn x_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn x_free_nonnull(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn flb_destroy(ctx: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ctx, nonnull);
    ensures normal resource_return_none();
};

extern fn flb_input_collector_pause(coll_id: i32, ins: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_loop_owner(ins, mutate);
    ensures normal resource_borrowed(coll_id);
    ensures normal resource_borrowed(ins);
    ensures normal resource_return_none();
};
";

/// The four instance-flow contract shapes held under `resource_review_pending`,
/// mirroring `fluent_bit/input_instance.qv` after `R131-INSTANCE-CONSTRUCTORS`.
const HELD_INSTANCE_FLOW_CONTRACTS: &str = "\
extern fn flb_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_review_pending(resource_return_owned(nullable), \"P-FRESH-CONTEXT and P-REGISTERED-DESCRIPTORS\", \"fluent-bit maintainers\");
};

extern fn flb_input(ctx: ptr<mut, u8>, input: ptr<const, u8>, data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(input);
    ensures normal resource_review_pending(resource_borrowed(data), \"retained, not borrowed: data is stored in instance->data\", rewrite_before_acceptance);
    ensures normal resource_review_pending(resource_return_none(), \"P-HEAD-INSTANCE: creation succeeded on ctx->config inputs\");
};

extern fn flb_service_set(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_review_pending(resource_variadic_data_tail(), \"key-dependent effects on NULL-terminated key/value pairs\");
    ensures normal resource_return_none();
};

extern fn flb_config_set_property(config: ptr<mut, u8>, k: ptr<const, u8>, v: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_review_pending(resource_borrowed(config), \"key-dependent effects on service_configs table\");
    ensures normal resource_borrowed(k);
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};
";

/// The same four instance-flow contract shapes after human review: all
/// `resource_review_pending` markers resolved, and `flb_input`'s `data`
/// parameter rewritten with explicit `resource_retained_by(data, ctx)`.
const REVIEWED_INSTANCE_FLOW_CONTRACTS: &str = "\
extern fn flb_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn flb_input(ctx: ptr<mut, u8>, input: ptr<const, u8>, data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(input);
    ensures normal resource_borrowed(data);
    ensures normal resource_retained_by(data, ctx);
    ensures normal resource_return_none();
};

extern fn flb_service_set(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_variadic_data_tail();
    ensures normal resource_return_none();
};

extern fn flb_config_set_property(config: ptr<mut, u8>, k: ptr<const, u8>, v: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(config);
    ensures normal resource_borrowed(k);
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};
";

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` scalars,
// no plain `long` at contract positions, no `typedef enum`, no hosted headers.
const C_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;
void *x_alloc(my_size_t n);
void x_free_nonnull(void *p);
void flb_destroy(void *ctx);
void *flb_create(void);
int flb_input(void *ctx, const char *input, void *data);
int flb_service_set(void *ctx, ...);
int flb_config_set_property(void *config, const char *k, const char *v);
int flb_input_collector_pause(int coll_id, void *ins);
";

fn held_contracts() -> ResourceContracts {
    let source = format!("module contract;\n{SUPPORT_CONTRACTS}\n{HELD_INSTANCE_FLOW_CONTRACTS}");
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_instance_flow_held.qv".to_owned(),
        source,
    )]))
    .expect("synthetic held instance-flow contracts load")
}

fn reviewed_contracts() -> ResourceContracts {
    let source =
        format!("module contract;\n{SUPPORT_CONTRACTS}\n{REVIEWED_INSTANCE_FLOW_CONTRACTS}");
    load_resource_contract_sources(&BTreeMap::from([(
        "w47_instance_flow_reviewed.qv".to_owned(),
        source,
    )]))
    .expect("synthetic reviewed instance-flow contracts load")
}

fn discharged_loop_owner_facts() -> Arc<RunSyncFacts> {
    Arc::new(RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", SiteDecision::Discharged)],
        [],
        ["P-INSTANCE-FIELDS-BY-MEMBER".to_owned()],
    ))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent w47_instance_flow_contract_review test: {reason}");
            false
        }
    }
}

fn analyze(
    body: &str,
    contracts: &ResourceContracts,
    facts: Option<Arc<RunSyncFacts>>,
) -> UnrestrictedLegacyResult {
    let source = format!("{C_DECLARATIONS}\n{body}\n");
    scoped_sync_facts(facts, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            contracts,
        )
    })
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn held_callees(result: &UnrestrictedLegacyResult) -> Vec<String> {
    let summary = match result {
        UnrestrictedLegacyResult::Safe(cert) => Some(&cert.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    summary
        .and_then(|program| program.functions.get("w"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .filter_map(|diag| match &diag.kind {
                    LegacyDiagnosticKind::Unsupported { description } => {
                        held_call(description).map(str::to_owned)
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn assert_safe(
    label: &str,
    body: &str,
    contracts: &ResourceContracts,
    facts: Option<Arc<RunSyncFacts>>,
) {
    if !clang_available() {
        return;
    }
    let result = analyze(body, contracts, facts.clone());
    match &result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(cert.summary.functions["w"].status, AnalysisStatus::Safe);
            scoped_sync_facts(facts, || check_legacy_safety_certificate(cert))
                .unwrap_or_else(|err| panic!("{label}: certificate recheck failed: {err:?}"));
        }
        other => panic!("{label}: expected Safe, got {other:?}\n{body}"),
    }
}

fn assert_held_non_safe(
    label: &str,
    body: &str,
    expected_callee: &str,
    contracts: &ResourceContracts,
    facts: Option<Arc<RunSyncFacts>>,
) {
    if !clang_available() {
        return;
    }
    let result = analyze(body, contracts, facts);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: held contract `{expected_callee}` must never certify Safe, got {result:?}"
    );
    assert!(
        matches!(result.verdict(), Verdict::Pending | Verdict::Unknown),
        "{label}: expected Pending or Unknown verdict while `{expected_callee}` is held, got {:?}",
        result.verdict()
    );
    let callees = held_callees(&result);
    assert!(
        callees.iter().any(|name| name == expected_callee),
        "{label}: expected held call diagnostic naming `{expected_callee}`, got {callees:?} (result: {result:?})"
    );
}

#[test]
fn held_contracts_are_withheld_with_expected_dispositions() {
    let contracts = held_contracts();
    let pending = contracts.pending_review();
    assert_eq!(
        pending.len(),
        4,
        "all four instance-flow contracts are held"
    );

    for callee in [
        "flb_create",
        "flb_input",
        "flb_service_set",
        "flb_config_set_property",
    ] {
        assert!(
            pending.contains_key(callee),
            "`{callee}` must be recorded in pending_review"
        );
        assert!(
            !contracts.functions().contains_key(callee),
            "`{callee}` must be withheld from the active function map"
        );
    }

    let total_clauses: usize = pending.values().map(|entry| entry.deferrals.len()).sum();
    assert_eq!(total_clauses, 5, "four held contracts carry 5 held clauses");

    let input_deferrals = &pending["flb_input"].deferrals;
    assert_eq!(input_deferrals.len(), 2);
    assert!(
        input_deferrals
            .iter()
            .any(|d| d.disposition == ReviewDisposition::MustBeRewrittenBeforeAcceptance),
        "flb_input's retained data clause must carry rewrite_before_acceptance"
    );
    for plain_callee in ["flb_create", "flb_service_set", "flb_config_set_property"] {
        assert!(
            pending[plain_callee]
                .deferrals
                .iter()
                .all(|d| d.disposition == ReviewDisposition::AcceptableAsWrittenAfterReview),
            "`{plain_callee}` markers are plain acceptable-as-written-after-review"
        );
    }
}

#[test]
fn all_four_held_instance_flow_contracts_fail_closed_even_with_discharged_loop_owner() {
    let contracts = held_contracts();
    let facts = Some(discharged_loop_owner_facts());

    // 1. flb_create held
    assert_held_non_safe(
        "held flb_create",
        "int w(void) {\n\
             void *ctx = flb_create();\n\
             if (!ctx) { return -1; }\n\
             int rc = flb_input_collector_pause(1, ctx);\n\
             flb_destroy(ctx);\n\
             return rc;\n\
         }",
        "flb_create",
        &contracts,
        facts.clone(),
    );

    // 2. flb_input held (retained data marked rewrite_before_acceptance)
    assert_held_non_safe(
        "held flb_input",
        "int w(void) {\n\
             void *ctx = x_alloc(32);\n\
             if (!ctx) { return -1; }\n\
             int rc = flb_input(ctx, \"dummy\", (void *)0);\n\
             if (rc >= 0) {\n\
                 rc = flb_input_collector_pause(1, ctx);\n\
             }\n\
             x_free_nonnull(ctx);\n\
             return rc;\n\
         }",
        "flb_input",
        &contracts,
        facts.clone(),
    );

    // 3. flb_service_set held (variadic key/value tail)
    assert_held_non_safe(
        "held flb_service_set",
        "int w(void) {\n\
             void *ctx = x_alloc(32);\n\
             if (!ctx) { return -1; }\n\
             int rc = flb_service_set(ctx, \"Flush\", \"1\", 0);\n\
             if (rc == 0) {\n\
                 rc = flb_input_collector_pause(1, ctx);\n\
             }\n\
             x_free_nonnull(ctx);\n\
             return rc;\n\
         }",
        "flb_service_set",
        &contracts,
        facts.clone(),
    );

    // 4. flb_config_set_property held (key-dependent config effects)
    assert_held_non_safe(
        "held flb_config_set_property",
        "int w(void) {\n\
             void *cfg = x_alloc(32);\n\
             if (!cfg) { return -1; }\n\
             int rc = flb_config_set_property(cfg, \"Flush\", \"1\");\n\
             if (rc == 0) {\n\
                 rc = flb_input_collector_pause(1, cfg);\n\
             }\n\
             x_free_nonnull(cfg);\n\
             return rc;\n\
         }",
        "flb_config_set_property",
        &contracts,
        facts,
    );
}

#[test]
fn all_four_reviewed_instance_flow_contracts_certify_safe_with_discharged_loop_owner() {
    let contracts = reviewed_contracts();
    assert!(
        contracts.pending_review().is_empty(),
        "reviewed contract environment has no pending_review entries"
    );
    let facts = Some(discharged_loop_owner_facts());

    // 1. Reviewed flb_create + discharged loop-owner op + flb_destroy -> Safe
    assert_safe(
        "reviewed flb_create",
        "int w(void) {\n\
             void *ctx = flb_create();\n\
             if (!ctx) { return -1; }\n\
             int rc = flb_input_collector_pause(1, ctx);\n\
             flb_destroy(ctx);\n\
             return rc;\n\
         }",
        &contracts,
        facts.clone(),
    );

    // 2. Reviewed flb_input (rewritten with resource_retained_by(data, ctx))
    //    with NULL data + discharged loop-owner op -> Safe
    assert_safe(
        "reviewed flb_input with null data",
        "int w(void) {\n\
             void *ctx = flb_create();\n\
             if (!ctx) { return -1; }\n\
             int rc = flb_input(ctx, \"dummy\", (void *)0);\n\
             if (rc >= 0) {\n\
                 rc = flb_input_collector_pause(1, ctx);\n\
             }\n\
             flb_destroy(ctx);\n\
             return rc;\n\
         }",
        &contracts,
        facts.clone(),
    );

    // 2b. Reviewed flb_input with heap-allocated data freed AFTER flb_destroy(ctx) -> Safe
    assert_safe(
        "reviewed flb_input with retained data freed after holder destroy",
        "int w(void) {\n\
             void *data = x_alloc(16);\n\
             if (!data) { return -1; }\n\
             void *ctx = flb_create();\n\
             if (!ctx) {\n\
                 x_free_nonnull(data);\n\
                 return -1;\n\
             }\n\
             int rc = flb_input(ctx, \"dummy\", data);\n\
             if (rc >= 0) {\n\
                 rc = flb_input_collector_pause(1, ctx);\n\
             }\n\
             flb_destroy(ctx);\n\
             x_free_nonnull(data);\n\
             return rc;\n\
         }",
        &contracts,
        facts.clone(),
    );

    // 3. Reviewed flb_service_set + discharged loop-owner op -> Safe
    assert_safe(
        "reviewed flb_service_set",
        "int w(void) {\n\
             void *ctx = flb_create();\n\
             if (!ctx) { return -1; }\n\
             int rc = flb_service_set(ctx, \"Flush\", \"1\", 0);\n\
             if (rc == 0) {\n\
                 rc = flb_input_collector_pause(1, ctx);\n\
             }\n\
             flb_destroy(ctx);\n\
             return rc;\n\
         }",
        &contracts,
        facts.clone(),
    );

    // 4. Reviewed flb_config_set_property + discharged loop-owner op -> Safe
    assert_safe(
        "reviewed flb_config_set_property",
        "int w(void) {\n\
             void *cfg = x_alloc(32);\n\
             if (!cfg) { return -1; }\n\
             int rc = flb_config_set_property(cfg, \"Flush\", \"1\");\n\
             if (rc == 0) {\n\
                 rc = flb_input_collector_pause(1, cfg);\n\
             }\n\
             x_free_nonnull(cfg);\n\
             return rc;\n\
         }",
        &contracts,
        facts,
    );
}

#[test]
fn reviewed_contracts_still_fail_closed_without_discharged_loop_owner_or_on_custody_errors() {
    if !clang_available() {
        return;
    }
    let contracts = reviewed_contracts();

    let body = "int w(void) {\n\
        void *ctx = flb_create();\n\
        if (!ctx) { return -1; }\n\
        int rc = flb_input(ctx, \"dummy\", (void *)0);\n\
        if (rc >= 0) {\n\
            rc = flb_input_collector_pause(1, ctx);\n\
        }\n\
        flb_destroy(ctx);\n\
        return rc;\n\
    }";

    // Absent, refused, and unresolved loop-owner facts must all stay Unknown.
    let refused = Arc::new(RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", SiteDecision::Refused)],
        [],
        [],
    ));
    let unresolved = Arc::new(RunSyncFacts::from_verdicts(
        [("w", "flb_input_collector_pause", SiteDecision::Unresolved)],
        [],
        [],
    ));
    for (label, facts) in [
        ("absent loop-owner facts", None),
        ("refused loop-owner facts", Some(refused)),
        ("unresolved loop-owner facts", Some(unresolved)),
    ] {
        let result = analyze(body, &contracts, facts);
        assert!(
            matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
            "{label}: reviewed contract without discharged loop-owner must fail closed to Unknown, got {result:?}"
        );
        assert_eq!(result.verdict(), Verdict::Unknown);
    }

    // Custody error: leaking the owned context returned by reviewed flb_create -> Unsafe.
    let leak_body = "int w(void) {\n\
        void *ctx = flb_create();\n\
        if (!ctx) { return -1; }\n\
        return flb_service_set(ctx, \"Flush\", \"1\", 0);\n\
    }";
    let leak_result = analyze(leak_body, &contracts, Some(discharged_loop_owner_facts()));
    assert_eq!(
        leak_result.verdict(),
        Verdict::Unsafe,
        "leaking flb_create's owned context must be Unsafe, got {leak_result:?}"
    );

    // Retention error: releasing data while ctx still holds it -> non-Safe.
    let early_free_body = "int w(void) {\n\
        void *data = x_alloc(16);\n\
        if (!data) { return -1; }\n\
        void *ctx = flb_create();\n\
        if (!ctx) {\n\
            x_free_nonnull(data);\n\
            return -1;\n\
        }\n\
        int rc = flb_input(ctx, \"dummy\", data);\n\
        x_free_nonnull(data);\n\
        flb_destroy(ctx);\n\
        return rc;\n\
    }";
    let early_free_result = analyze(
        early_free_body,
        &contracts,
        Some(discharged_loop_owner_facts()),
    );
    assert!(
        !matches!(early_free_result, UnrestrictedLegacyResult::Safe(_)),
        "releasing data while retained by live ctx must fail closed (non-Safe), got {early_free_result:?}"
    );
}
