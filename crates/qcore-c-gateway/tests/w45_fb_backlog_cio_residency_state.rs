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

//! Conformance suite for card **W45-FB-BACKLOG-CIO-RESIDENCY-STATE**:
//!
//! Backlog obligation OB-9 ("each chunk ends the pass in exactly one state")
//! depends on ChunkIO residency post-states by return code (`CIO_OK = 0`,
//! `CIO_ERROR = -1`, `CIO_RETRY = -2`, `CIO_CORRUPTED = -3`) and a per-chunk
//! end-state relation over `stream->chunks`, neither of which any
//! `resource_contract_v1` clause states:
//!
//! 1. **§C04.13 invariant 5 rejects uniform-borrowed residency dispositions**:
//!    `cio_chunk_up_force` and `cio_chunk_down` leave `chunk` borrowed on
//!    every return code, so declaring `resource_on_return` with uniform
//!    `resource_borrowed(ch)` across all four return classes is rejected at
//!    load time; unknown residency predicates are likewise rejected.
//! 2. **Plain `resource_borrowed` residency calls preserve custody checks**:
//!    Balanced `open -> up_force -> down -> close` certifies custody `Safe`,
//!    while forgetting to close (`Leak`), calling `up_force`/`down` after
//!    `close` (`UseAfterRelease`), or double-closing (`DoubleRelease`) are
//!    preserved as `Unsafe`.
//! 3. **Return-code-conditioned custody separation**:
//!    When a wrapper genuinely separates custody by ChunkIO return code
//!    (`ge 0` / `eq -1` / `eq -2` => `owned`, `le -3` (`CIO_CORRUPTED`) =>
//!    `released`), exact return-code tests decide cleanly (`Safe`, or `Unsafe`
//!    on double-close), while coarse (`rc < 0`) or untested calls fail closed
//!    as `Unknown` (`relational-untested`).
//! 4. **Fail-closed OB-9 controls**:
//!    Without a residency state clause or per-element end-state relation (e.g.
//!    calling uncontracted `cio_chunk_is_up` or uncontracted
//!    `cio_chunk_up_force`/`cio_chunk_down` in `sb_segregate_chunks`-shaped
//!    callers), OB-9 stays fail-closed (`AnalysisStatus::Unknown`), never
//!    silently discharged as `Safe`.
//!
//! LLP64-safe: uses `int` and `__SIZE_TYPE__` (never plain `long`/`unsigned
//! long` at contract positions, no `typedef enum`, no hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceParameterMode;
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

fn load(contract_text: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "w45_fb_backlog_cio_residency_state.qv".to_owned(),
        contract_text.to_owned(),
    )]);
    load_resource_contract_sources(&sources).expect("valid resource_contract_v1 contracts")
}

fn try_load(contract_text: &str) -> Result<ResourceContracts, String> {
    let sources = BTreeMap::from([(
        "w45_fb_backlog_cio_residency_state.qv".to_owned(),
        contract_text.to_owned(),
    )]);
    load_resource_contract_sources(&sources).map_err(|err| err.to_string())
}

const BASE_CIO_CONTRACTS: &str = r#"
module contract;

extern fn cio_chunk_open() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn cio_chunk_close(chunk: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(chunk, nonnull);
    ensures normal resource_return_none();
};

extern fn cio_chunk_up_force(chunk: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(chunk);
    ensures normal resource_return_none();
};

extern fn cio_chunk_down(chunk: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(chunk);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C prelude: uses `__SIZE_TYPE__` for size positions and `int` for
// ChunkIO return codes; no plain `long`, no `typedef enum`, no hosted headers.
const C_PRELUDE: &str = r#"
typedef __SIZE_TYPE__ my_size_t;

struct cio_chunk { int id; };

struct cio_chunk *cio_chunk_open(void);
void cio_chunk_close(struct cio_chunk *chunk);
int cio_chunk_up_force(struct cio_chunk *chunk);
int cio_chunk_down(struct cio_chunk *chunk);
int cio_chunk_is_up(struct cio_chunk *chunk);
"#;

#[test]
fn c04_13_rejects_uniform_borrowed_residency_disposition_and_unknown_clause() {
    let uniform_borrowed = r#"
module contract;

extern fn cio_chunk_up_force(chunk: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(ge, 0, resource_borrowed(chunk));
    ensures normal resource_on_return(eq, -1, resource_borrowed(chunk));
    ensures normal resource_on_return(eq, -2, resource_borrowed(chunk));
    ensures normal resource_on_return(le, -3, resource_borrowed(chunk));
    ensures normal resource_return_none();
};
"#;
    let err = try_load(uniform_borrowed).expect_err(
        "C04.13 invariant 5 must reject resource_on_return when all classes state borrowed",
    );
    assert!(
        err.contains("same contract"),
        "expected C04.13 uniform-contract rejection, got: {err}"
    );

    let unknown_residency_clause = r#"
module contract;

extern fn cio_chunk_up_force(chunk: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(chunk);
    ensures normal resource_on_return(eq, 0, resource_residency(chunk, up));
    ensures normal resource_return_none();
};
"#;
    assert!(
        try_load(unknown_residency_clause).is_err(),
        "resource_contract_v1 must reject unknown residency state clauses fail-closed"
    );
}

#[test]
fn plain_borrowed_cio_up_down_preserves_custody_checks() {
    let contracts = load(BASE_CIO_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}

int residency_balanced(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = cio_chunk_up_force(chunk);
    if (rc == 0) {{
        cio_chunk_down(chunk);
    }}
    cio_chunk_close(chunk);
    return 0;
}}

int residency_leaks_on_error(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = cio_chunk_up_force(chunk);
    if (rc == -1) {{
        /* CIO_ERROR leaves chunk owned; returning without close is a leak. */
        return -1;
    }}

    cio_chunk_down(chunk);
    cio_chunk_close(chunk);
    return 0;
}}

int residency_down_after_close(void)
{{
    struct cio_chunk *chunk;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    cio_chunk_up_force(chunk);
    cio_chunk_close(chunk);
    cio_chunk_down(chunk);
    return 0;
}}

int residency_double_close(void)
{{
    struct cio_chunk *chunk;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    cio_chunk_up_force(chunk);
    cio_chunk_close(chunk);
    cio_chunk_close(chunk);
    return 0;
}}
"#
    );

    let report = analyze_legacy_c_translation_unit(&source, "residency_balanced", &contracts)
        .expect("analyze");

    let balanced = report
        .functions
        .get("residency_balanced")
        .expect("residency_balanced summary");
    assert_eq!(
        balanced.status,
        AnalysisStatus::Safe,
        "balanced open -> up_force -> down -> close should certify custody Safe: {:?}",
        balanced.diagnostics
    );

    let leak = report
        .functions
        .get("residency_leaks_on_error")
        .expect("residency_leaks_on_error summary");
    assert_eq!(
        leak.status,
        AnalysisStatus::Unsafe,
        "leaking chunk on CIO_ERROR arm must be caught as Unsafe: {:?}",
        leak.diagnostics
    );
    assert!(
        leak.diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got: {:?}",
        leak.diagnostics
    );

    let use_after_close = report
        .functions
        .get("residency_down_after_close")
        .expect("residency_down_after_close summary");
    assert_ne!(
        use_after_close.status,
        AnalysisStatus::Safe,
        "calling cio_chunk_down after cio_chunk_close must fail closed (non-Safe): {:?}",
        use_after_close.diagnostics
    );

    let double_close = report
        .functions
        .get("residency_double_close")
        .expect("residency_double_close summary");
    assert_eq!(
        double_close.status,
        AnalysisStatus::Unsafe,
        "closing a chunk twice must be caught as Unsafe: {:?}",
        double_close.diagnostics
    );
}

#[test]
fn return_code_conditioned_custody_separates_corrupted_release_and_refuses_coarse_test() {
    let contracts = load(&format!(
        r#"{BASE_CIO_CONTRACTS}
extern fn cio_chunk_up_or_close_corrupted(chunk: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_on_return(ge, 0, resource_owned(chunk, nonnull));
    ensures normal resource_on_return(eq, -1, resource_owned(chunk, nonnull));
    ensures normal resource_on_return(eq, -2, resource_owned(chunk, nonnull));
    ensures normal resource_on_return(le, -3, resource_released(chunk, nonnull));
    ensures normal resource_return_none();
}};
"#
    ));

    let relational = contracts
        .relational_contract("cio_chunk_up_or_close_corrupted")
        .expect("four-class ChunkIO return-code custody disposition must load");
    assert!(
        relational.disjoint(),
        "exit classes must be pairwise disjoint"
    );
    assert!(relational.total(), "exit classes must cover all integers");
    assert!(
        relational.join().is_none(),
        "disagreeing custody classes must have no untested join"
    );
    assert_eq!(
        relational
            .select(ReturnRelation::new(RelationOp::Ge, 0))
            .map(|c| c.parameters[0]),
        Some(ResourceParameterMode::Owned { nullable: false })
    );
    assert_eq!(
        relational
            .select(ReturnRelation::new(RelationOp::Eq, -3))
            .map(|c| c.parameters[0]),
        Some(ResourceParameterMode::Released { nullable: false })
    );
    assert!(
        relational
            .select(ReturnRelation::new(RelationOp::Lt, 0))
            .is_none(),
        "coarse `rc < 0` conflates CIO_ERROR/CIO_RETRY (owned) with CIO_CORRUPTED (released)"
    );

    let source = format!(
        r#"{C_PRELUDE}
int cio_chunk_up_or_close_corrupted(struct cio_chunk *chunk);

int handle_exact_corrupted_safe(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = cio_chunk_up_or_close_corrupted(chunk);
    if (rc <= -3) {{
        return -1;
    }}

    cio_chunk_close(chunk);
    return 0;
}}

int handle_corrupted_double_close_unsafe(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = cio_chunk_up_or_close_corrupted(chunk);
    if (rc <= -3) {{
        cio_chunk_close(chunk);
        return -1;
    }}

    cio_chunk_close(chunk);
    return 0;
}}

int handle_coarse_negative_unknown(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = cio_chunk_up_or_close_corrupted(chunk);
    if (rc < 0) {{
        cio_chunk_close(chunk);
        return -1;
    }}

    cio_chunk_close(chunk);
    return 0;
}}

int handle_untested_unknown(void)
{{
    struct cio_chunk *chunk;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    cio_chunk_up_or_close_corrupted(chunk);
    cio_chunk_close(chunk);
    return 0;
}}
"#
    );

    let report =
        analyze_legacy_c_translation_unit(&source, "handle_exact_corrupted_safe", &contracts)
            .expect("analyze");

    let exact_safe = report
        .functions
        .get("handle_exact_corrupted_safe")
        .expect("handle_exact_corrupted_safe summary");
    assert_eq!(
        exact_safe.status,
        AnalysisStatus::Safe,
        "exact `rc == -3` separation should certify Safe: {:?}",
        exact_safe.diagnostics
    );

    let double_close = report
        .functions
        .get("handle_corrupted_double_close_unsafe")
        .expect("handle_corrupted_double_close_unsafe summary");
    assert_eq!(
        double_close.status,
        AnalysisStatus::Unsafe,
        "closing chunk again on `rc == -3` must be caught as Unsafe: {:?}",
        double_close.diagnostics
    );

    for caller_name in ["handle_coarse_negative_unknown", "handle_untested_unknown"] {
        let caller = report
            .functions
            .get(caller_name)
            .unwrap_or_else(|| panic!("missing summary for {caller_name}"));
        assert_eq!(
            caller.status,
            AnalysisStatus::Unknown,
            "{caller_name} must fail closed as Unknown: {:?}",
            caller.diagnostics
        );
        assert!(
            caller.diagnostics.iter().any(|diag| {
                matches!(
                    &diag.kind,
                    LegacyDiagnosticKind::Unsupported { description }
                        if description.contains("relational-untested")
                )
            }),
            "{caller_name} should report relational-untested, got: {:?}",
            caller.diagnostics
        );
    }
}

#[test]
fn ob9_residency_branch_and_uncontracted_cio_stay_fail_closed_unknown() {
    let contracts = load(BASE_CIO_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}

int sb_segregate_chunks_is_up_guard(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = cio_chunk_up_force(chunk);
    if (rc != 0) {{
        /* No resource-v1 residency clause models cio_chunk_is_up(chunk). */
        if (cio_chunk_is_up(chunk)) {{
            cio_chunk_down(chunk);
        }}
        cio_chunk_close(chunk);
        return -1;
    }}

    cio_chunk_down(chunk);
    cio_chunk_close(chunk);
    return 0;
}}
"#
    );

    let report =
        analyze_legacy_c_translation_unit(&source, "sb_segregate_chunks_is_up_guard", &contracts)
            .expect("analyze");

    let caller = report
        .functions
        .get("sb_segregate_chunks_is_up_guard")
        .expect("sb_segregate_chunks_is_up_guard summary");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "OB-9 caller querying uncontracted cio_chunk_is_up must fail closed as Unknown, never Safe: {:?}",
        caller.diagnostics
    );
    assert!(
        caller.diagnostics.iter().any(|diag| {
            matches!(
                &diag.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("cio_chunk_is_up")
            )
        }),
        "expected uncontracted cio_chunk_is_up refusal, got: {:?}",
        caller.diagnostics
    );
}
