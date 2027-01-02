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

//! Conformance suite for card **W45-FB-BACKLOG-MAP-ARMS**:
//!
//! `flb_input_chunk_map`'s `chunk` parameter has three distinct dispositions
//! across its return arms:
//! 1. Success (non-NULL return): `chunk` is stored into the returned
//!    `flb_input_chunk` (consumed).
//! 2. `routes_mask` allocation failure (NULL return): `chunk` is closed
//!    (released; BC-1).
//! 3. Other failure arms (NULL return): `chunk` is left open (owned by caller).
//!
//! Because every failure arm returns the same `NULL` pointer and §C04.13 only
//! admits `resource_on_return` over integer results with
//! `resource_return_none()`, no v1 declaration is faithful to
//! `flb_input_chunk_map` and backlog callers (`cb_queue_chunks`, OB-4/OB-5)
//! stay fail-closed (`AnalysisStatus::Unknown`).
//!
//! Positive controls confirm that when failure arms are unambiguously
//! separated by a signed integer return code (`int` / `-> i32` with
//! `resource_return_none()`), §C04.13 admits the declaration and callers
//! testing the separated return classes decide cleanly (`Safe`, or `Unsafe` on
//! a double-close), while coarse or untested calls remain fail-closed
//! (`Unknown`).
//!
//! LLP64-safe: all `size_t` positions use `__SIZE_TYPE__` (never plain `long`
//! at contract positions) and no `typedef enum` is used.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceParameterMode;
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

fn load(contract_text: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "w45_fb_backlog_map_arms.qv".to_owned(),
        contract_text.to_owned(),
    )]);
    load_resource_contract_sources(&sources).expect("valid resource_contract_v1 contracts")
}

fn try_load(contract_text: &str) -> Result<ResourceContracts, String> {
    let sources = BTreeMap::from([(
        "w45_fb_backlog_map_arms.qv".to_owned(),
        contract_text.to_owned(),
    )]);
    load_resource_contract_sources(&sources).map_err(|err| err.to_string())
}

const BASE_CHUNK_CONTRACTS: &str = r#"
module contract;

extern fn flb_calloc(nmemb: usize, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(nmemb);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn flb_free(ptr: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ptr, nullable);
    ensures normal resource_return_none();
};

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

extern fn flb_input_chunk_bind(ic: ptr<mut, u8>, chunk: ptr<mut, u8>, mask: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ic);
    ensures normal resource_consumed(chunk, nonnull);
    ensures normal resource_consumed(mask, nonnull);
    ensures normal resource_return_none();
};

extern fn flb_input_chunk_destroy(ic: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ic, nonnull);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe C prelude: uses `__SIZE_TYPE__` for `size_t` positions, no plain `long`, no `typedef enum`.
const C_PRELUDE: &str = r#"
typedef __SIZE_TYPE__ size_t;

struct cio_chunk { int id; };
struct flb_input_chunk { int tag; };

void *flb_calloc(size_t nmemb, size_t size);
void flb_free(void *ptr);
struct cio_chunk *cio_chunk_open(void);
void cio_chunk_close(struct cio_chunk *chunk);
void flb_input_chunk_bind(struct flb_input_chunk *ic, struct cio_chunk *chunk, void *mask);
void flb_input_chunk_destroy(struct flb_input_chunk *ic);
"#;

#[test]
fn c04_13_rejects_pointer_result_dispositions() {
    let pointer_return_owned_nullable = r#"
module contract;

extern fn flb_input_chunk_map(chunk: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(ne, 0, resource_consumed(chunk, nonnull));
    ensures normal resource_on_return(eq, 0, resource_owned(chunk, nonnull));
    ensures normal resource_return_owned(nullable);
};
"#;
    let err = try_load(pointer_return_owned_nullable)
        .expect_err("C04.13 must reject resource_on_return over pointer return with owned result");
    assert!(
        err.contains("resource_return_none") && err.contains("signed"),
        "unexpected C04.13 pointer-return rejection reason: {err}"
    );

    let pointer_return_none = r#"
module contract;

extern fn flb_input_chunk_map(chunk: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(ne, 0, resource_consumed(chunk, nonnull));
    ensures normal resource_on_return(eq, 0, resource_released(chunk, nonnull));
    ensures normal resource_return_none();
};
"#;
    let err = try_load(pointer_return_none).expect_err(
        "C04.13 must reject resource_on_return over ptr<mut, u8> even with return_none",
    );
    assert!(
        err.contains("resource_return_none") && err.contains("signed"),
        "unexpected C04.13 ptr<mut, u8> rejection reason: {err}"
    );

    let pointer_return_owned_nonnull = r#"
module contract;

extern fn flb_input_chunk_map(chunk: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_released(chunk, nonnull));
    ensures normal resource_on_return(ne, 0, resource_consumed(chunk, nonnull));
    ensures normal resource_return_owned(nonnull);
};
"#;
    assert!(
        try_load(pointer_return_owned_nonnull).is_err(),
        "C04.13 must reject resource_on_return with resource_return_owned(nonnull)"
    );
}

#[test]
fn three_disposition_flb_input_chunk_map_in_unit_keeps_caller_unknown() {
    let contracts = load(BASE_CHUNK_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}

struct flb_input_chunk *flb_input_chunk_map(struct cio_chunk *chunk)
{{
    struct flb_input_chunk *ic;
    void *routes_mask;

    ic = flb_calloc(1, 32);
    if (!ic) {{
        /* Failure arm 1: chunk is left open and NULL is returned. */
        return 0;
    }}

    routes_mask = flb_calloc(1, 8);
    if (!routes_mask) {{
        /* Failure arm 2 (BC-1 routes_mask arm): chunk is closed and NULL is returned. */
        cio_chunk_close(chunk);
        flb_free(ic);
        return 0;
    }}

    /* Success arm: chunk is stored into the returned input chunk. */
    flb_input_chunk_bind(ic, chunk, routes_mask);
    return ic;
}}

int cb_queue_chunks(void)
{{
    struct cio_chunk *chunk;
    struct flb_input_chunk *ic;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    ic = flb_input_chunk_map(chunk);
    if (!ic) {{
        /* OB-5: on NULL, caller closes chunk, which collides with the routes_mask arm. */
        cio_chunk_close(chunk);
        return -1;
    }}

    flb_input_chunk_destroy(ic);
    return 0;
}}
"#
    );

    let report =
        analyze_legacy_c_translation_unit(&source, "cb_queue_chunks", &contracts).expect("analyze");

    let map_summary = report
        .functions
        .get("flb_input_chunk_map")
        .expect("flb_input_chunk_map summary");
    assert_ne!(
        map_summary.status,
        AnalysisStatus::Safe,
        "three-disposition flb_input_chunk_map must never be certified Safe: {:?}",
        map_summary.diagnostics
    );

    let caller = report
        .functions
        .get("cb_queue_chunks")
        .expect("cb_queue_chunks summary");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "caller of three-disposition flb_input_chunk_map must stay fail-closed Unknown (OB-4/OB-5): {:?}",
        caller.diagnostics
    );
    assert!(
        caller.diagnostics.iter().any(|diag| {
            matches!(
                &diag.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("flb_input_chunk_map")
            )
        }),
        "expected unsupported/uncontracted call refusal naming flb_input_chunk_map, got: {:?}",
        caller.diagnostics
    );
}

#[test]
fn undeclared_external_flb_input_chunk_map_keeps_ob5_callers_unknown() {
    let contracts = load(BASE_CHUNK_CONTRACTS);
    let source = format!(
        r#"{C_PRELUDE}
struct flb_input_chunk *flb_input_chunk_map(struct cio_chunk *chunk);

int cb_queue_chunks_close_on_null(void)
{{
    struct cio_chunk *chunk;
    struct flb_input_chunk *ic;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    ic = flb_input_chunk_map(chunk);
    if (!ic) {{
        cio_chunk_close(chunk);
        return -1;
    }}

    flb_input_chunk_destroy(ic);
    return 0;
}}

int cb_queue_chunks_keep_on_null(void)
{{
    struct cio_chunk *chunk;
    struct flb_input_chunk *ic;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    ic = flb_input_chunk_map(chunk);
    if (!ic) {{
        return -1;
    }}

    flb_input_chunk_destroy(ic);
    return 0;
}}
"#
    );

    let report =
        analyze_legacy_c_translation_unit(&source, "cb_queue_chunks_close_on_null", &contracts)
            .expect("analyze");

    for caller_name in [
        "cb_queue_chunks_close_on_null",
        "cb_queue_chunks_keep_on_null",
    ] {
        let caller = report
            .functions
            .get(caller_name)
            .unwrap_or_else(|| panic!("missing summary for {caller_name}"));
        assert_eq!(
            caller.status,
            AnalysisStatus::Unknown,
            "{caller_name} must stay fail-closed Unknown without a faithful map contract: {:?}",
            caller.diagnostics
        );
    }
}

#[test]
fn three_class_signed_int_disposition_loads_and_coarse_negative_test_stays_unknown() {
    let contracts = load(&format!(
        r#"{BASE_CHUNK_CONTRACTS}
extern fn flb_input_chunk_map_rc(chunk: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_on_return(ge, 0, resource_consumed(chunk, nonnull));
    ensures normal resource_on_return(eq, -1, resource_released(chunk, nonnull));
    ensures normal resource_on_return(le, -2, resource_owned(chunk, nonnull));
    ensures normal resource_return_none();
}};
"#
    ));

    let relational = contracts
        .relational_contract("flb_input_chunk_map_rc")
        .expect("three-class signed int disposition must load");
    assert!(relational.disjoint(), "exit classes must be pairwise disjoint");
    assert!(relational.total(), "exit classes must cover all integers");
    assert_eq!(
        relational
            .select(ReturnRelation::new(RelationOp::Ge, 0))
            .map(|c| c.parameters[0]),
        Some(ResourceParameterMode::Consumed { nullable: false })
    );
    assert_eq!(
        relational
            .select(ReturnRelation::new(RelationOp::Eq, -1))
            .map(|c| c.parameters[0]),
        Some(ResourceParameterMode::Released { nullable: false })
    );
    assert_eq!(
        relational
            .select(ReturnRelation::new(RelationOp::Le, -2))
            .map(|c| c.parameters[0]),
        Some(ResourceParameterMode::Owned { nullable: false })
    );
    assert!(
        relational
            .select(ReturnRelation::new(RelationOp::Lt, 0))
            .is_none(),
        "coarse `rc < 0` groups -1 (released) and -2 (owned) and must refuse"
    );
    assert!(
        relational.join().is_none(),
        "untested call across disagreeing classes must refuse"
    );

    let source = format!(
        r#"{C_PRELUDE}
int flb_input_chunk_map_rc(struct cio_chunk *chunk);

int cb_queue_chunks_coarse_neg(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = flb_input_chunk_map_rc(chunk);
    if (rc < 0) {{
        cio_chunk_close(chunk);
        return -1;
    }}

    return 0;
}}

int cb_queue_chunks_untested(void)
{{
    struct cio_chunk *chunk;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    flb_input_chunk_map_rc(chunk);
    return 0;
}}
"#
    );

    let report =
        analyze_legacy_c_translation_unit(&source, "cb_queue_chunks_coarse_neg", &contracts)
            .expect("analyze");

    for caller_name in ["cb_queue_chunks_coarse_neg", "cb_queue_chunks_untested"] {
        let caller = report
            .functions
            .get(caller_name)
            .unwrap_or_else(|| panic!("missing summary for {caller_name}"));
        assert_eq!(
            caller.status,
            AnalysisStatus::Unknown,
            "{caller_name} must stay fail-closed Unknown when -1 and -2 are not separated: {:?}",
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
fn positive_control_signed_int_separated_failure_arms_decide_safe_and_detect_double_close() {
    let contracts = load(&format!(
        r#"{BASE_CHUNK_CONTRACTS}
extern fn flb_input_chunk_map_open_err(chunk: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_consumed(chunk, nonnull));
    ensures normal resource_on_return(ne, 0, resource_owned(chunk, nonnull));
    ensures normal resource_return_none();
}};

extern fn flb_input_chunk_map_closed_err(chunk: ptr<mut, u8>) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_consumed(chunk, nonnull));
    ensures normal resource_on_return(ne, 0, resource_released(chunk, nonnull));
    ensures normal resource_return_none();
}};
"#
    ));

    let source = format!(
        r#"{C_PRELUDE}
int flb_input_chunk_map_open_err(struct cio_chunk *chunk);
int flb_input_chunk_map_closed_err(struct cio_chunk *chunk);

int cb_queue_chunks_close_on_open_err(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = flb_input_chunk_map_open_err(chunk);
    if (rc != 0) {{
        cio_chunk_close(chunk);
        return -1;
    }}

    return 0;
}}

int cb_queue_chunks_keep_on_closed_err(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = flb_input_chunk_map_closed_err(chunk);
    if (rc != 0) {{
        return -1;
    }}

    return 0;
}}

int cb_queue_chunks_double_close_on_closed_err(void)
{{
    struct cio_chunk *chunk;
    int rc;

    chunk = cio_chunk_open();
    if (!chunk) {{
        return -1;
    }}

    rc = flb_input_chunk_map_closed_err(chunk);
    if (rc != 0) {{
        cio_chunk_close(chunk);
        return -1;
    }}

    return 0;
}}
"#
    );

    let report = analyze_legacy_c_translation_unit(
        &source,
        "cb_queue_chunks_close_on_open_err",
        &contracts,
    )
    .expect("analyze");

    let open_err_safe = report
        .functions
        .get("cb_queue_chunks_close_on_open_err")
        .expect("cb_queue_chunks_close_on_open_err summary");
    assert_eq!(
        open_err_safe.status,
        AnalysisStatus::Safe,
        "closing chunk on unambiguous open-on-error return code must be Safe: {:?}",
        open_err_safe.diagnostics
    );

    let closed_err_safe = report
        .functions
        .get("cb_queue_chunks_keep_on_closed_err")
        .expect("cb_queue_chunks_keep_on_closed_err summary");
    assert_eq!(
        closed_err_safe.status,
        AnalysisStatus::Safe,
        "leaving chunk untouched on unambiguous closed-on-error return code must be Safe: {:?}",
        closed_err_safe.diagnostics
    );

    let double_close_unsafe = report
        .functions
        .get("cb_queue_chunks_double_close_on_closed_err")
        .expect("cb_queue_chunks_double_close_on_closed_err summary");
    assert_eq!(
        double_close_unsafe.status,
        AnalysisStatus::Unsafe,
        "closing chunk again on closed-on-error return code must be caught as Unsafe (BC-1): {:?}",
        double_close_unsafe.diagnostics
    );
}
