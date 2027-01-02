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

//! Card `LEXICAL-TYPED-TAIL-APPEND-ACTUAL-IDENTITY` (Batch 89):
//! verifies that after a lexical scalar route discharges (such as `ctx`
//! scalar updates via `legacy_scalar_precedence`), a subsequent
//! `tail_signal_manager(file->config)`-style member-read actual with an
//! unresolved, literal-null, released, or alias-invalidated `file` identity —
//! or preceded by an uncontracted/refused call — retains its fail-closed
//! `Unknown` verdict (never `Safe`) and preserves `UnknownAlias` / custody
//! leak detection, while direct formal and scalar positive controls certify
//! `Safe` (with independent certificate recheck).
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit` and `ptr<mut, u8>` / `ptr<const, u8>` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyFunctionSummary, LegacyInstruction, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const BASE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct tail_config {
    int active;
};
struct tail_file {
    struct tail_config *config;
    int count;
};
struct tail_ctx {
    int pending;
    struct tail_ctx *next;
};
void *alloc_handle(size_t size);
void release_handle(void *p);
void tail_signal_manager(void *config);
void signal_scalar(int flag);
struct tail_file *uncontracted_lookup_file(struct tail_ctx *ctx);
int uncontracted_hash_add(struct tail_ctx *ctx, struct tail_file *file);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn alloc_handle(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn release_handle(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn tail_signal_manager(config: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(config);
    ensures normal resource_return_none();
};

extern fn signal_scalar(flag: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "lexical_typed_tail_append_actual_identity.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("test contract module loads")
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
                "skipping Clang-dependent LEXICAL-TYPED-TAIL-APPEND-ACTUAL-IDENTITY test: {reason}"
            );
            false
        }
    }
}

fn analyze(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{BASE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate independently rechecks");
            certificate.summary.functions[entry].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions[entry].clone(),
        other => panic!("missing fixture summary for `{entry}`: {other:?}"),
    }
}

/// Literal-null `file` at `tail_signal_manager(file->config)` after a lexical
/// scalar route discharges (`ctx->pending = ctx->pending + 1`) must retain the
/// `UnknownAlias { variable: "file" }` refusal and stay `Unknown` (never `Safe`).
#[test]
fn literal_null_member_read_actual_retains_unknown_alias_after_scalar_discharge() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    struct tail_file *file = 0;
    tail_signal_manager(file->config);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "literal-null `file->config` actual after scalar discharge must stay Unknown: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::UnknownAlias { variable } if variable == "file"
        )),
        "expected UnknownAlias on `file` for `tail_signal_manager(file->config)`, got: {:?}",
        summary.diagnostics
    );
}

/// Same-type alias peer release (`release_handle(peer)`) before
/// `tail_signal_manager(file->config)` after a lexical scalar route discharges
/// must retain `UnknownAlias` and stay fail-closed `Unknown`.
#[test]
fn alias_peer_released_member_read_actual_stays_unknown_after_scalar_discharge() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root, struct tail_file *file, struct tail_file *peer) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    release_handle(peer);
    tail_signal_manager(file->config);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "same-type alias peer release before `tail_signal_manager(file->config)` must stay Unknown: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(&d.kind, LegacyDiagnosticKind::UnknownAlias { .. })),
        "expected UnknownAlias refusal, got: {:?}",
        summary.diagnostics
    );
}

/// Released `file` at `tail_signal_manager(file->config)` after a lexical
/// scalar route discharges must stay fail-closed `Unknown` (never `Safe`).
#[test]
fn released_file_member_read_actual_stays_unknown_after_scalar_discharge() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    struct tail_file *file = alloc_handle(sizeof(*file));
    if (!file) {
        return;
    }
    release_handle(file);
    tail_signal_manager(file->config);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "released `file->config` actual after scalar discharge must stay Unknown: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary.diagnostics.is_empty(),
        "expected fail-closed refusal diagnostic for released `file->config`"
    );
}

/// Uncontracted lookup producing `file` before `tail_signal_manager(file->config)`
/// after a lexical scalar route discharges must stay fail-closed `Unknown`.
#[test]
fn uncontracted_lookup_file_member_read_actual_stays_unknown_after_scalar_discharge() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    struct tail_file *file = uncontracted_lookup_file(ctx);
    tail_signal_manager(file->config);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "uncontracted lookup `file->config` actual after scalar discharge must stay Unknown: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary.diagnostics.is_empty(),
        "expected fail-closed refusal diagnostics for uncontracted lookup + `file->config`"
    );
}

/// Preceding uncontracted hash-table call (`uncontracted_hash_add`) before
/// `tail_signal_manager(file->config)` after a lexical scalar route discharges
/// must remain `Unknown` (scalar discharge never waives preceding call premises).
#[test]
fn preceding_uncontracted_call_before_member_read_actual_stays_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root, struct tail_file *file) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    uncontracted_hash_add(ctx, file);
    tail_signal_manager(file->config);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "preceding uncontracted call before `tail_signal_manager(file->config)` must stay Unknown: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary.diagnostics.is_empty(),
        "expected fail-closed refusal diagnostic for preceding uncontracted call"
    );
}

/// Positive control: after the same lexical scalar route discharges
/// (`ctx->pending = ctx->pending + 1`), passing a direct formal `cfg` to
/// `tail_signal_manager(cfg)` certifies `Safe` (and the certificate rechecks).
#[test]
fn direct_formal_actual_positive_control_certifies_safe_after_scalar_discharge() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root, struct tail_config *cfg) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    tail_signal_manager(cfg);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "direct formal `tail_signal_manager(cfg)` after scalar discharge should certify Safe: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.cfg.nodes.iter().any(|node| matches!(
            &node.instruction,
            LegacyInstruction::IndirectScalarAccess {
                typed_alternative: Some(_),
                ..
            }
        )),
        "expected scalar precedence typed alternative to participate on `ctx->pending`"
    );
}

/// Positive control: after the same lexical scalar route discharges, passing a
/// scalar `int` argument to `signal_scalar(flag)` certifies `Safe`.
#[test]
fn scalar_actual_positive_control_certifies_safe_after_scalar_discharge() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root, int flag) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    signal_scalar(flag);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "scalar `signal_scalar(flag)` after scalar discharge should certify Safe: {:?}",
        summary.diagnostics
    );
}

/// Custody leak control: leaking an owned allocation alongside a discharged
/// lexical scalar route and `tail_signal_manager` call is still reported
/// `Unsafe` (`Leak`).
#[test]
fn custody_leak_preserved_after_scalar_discharge() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void subject(struct tail_ctx *root) {
    struct tail_ctx *ctx = root->next;
    ctx->pending = ctx->pending + 1;
    void *buf = alloc_handle(64);
    if (!buf) {
        return;
    }
    tail_signal_manager(buf);
}
"#;
    let summary = analyze(body, "subject", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "leaked allocation after scalar discharge must stay Unsafe: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got: {:?}",
        summary.diagnostics
    );
}
