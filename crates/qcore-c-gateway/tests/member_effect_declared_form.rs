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

//! Card `MEMBER-EFFECT-DECLARED-FORM` conformance tests.
//!
//! Verifies the G05d declared member-effect form
//! (`quant live #P: TAG.PATH |-> #released | #moved | #stale | #kept | {V, #kept};`)
//! for bodiless callees, body-to-declaration coverage (`declared_member_paths_cover`),
//! and fail-closed refusal on undeclared, withdrawn, malformed, guarded/maybe,
//! hand-off, or conflicting member effects:
//!
//! - Positive controls:
//!   1. Bodiless destroyer (`#released`) and mover (`#moved`) release a
//!      caller-linked member and certify `Safe` with certificate recheck.
//!   2. Bodiless borrowed clearer (`#released`) releases a linked member while
//!      keeping the parent live for subsequent raw `free`.
//!   3. Bodiless borrowed drainer (`#stale`) followed by nulling the member
//!      and raw `free` certifies `Safe`.
//!   4. Parameter-guarded declared form (`when #del != 0`, `when #mode == #FREE`)
//!      with constant actuals selects the matching arm (`Safe`).
//!   5. Defined body whose kept-formal member releases are covered by unguarded,
//!      non-`maybe` `quant live #s: box.payload |-> #released;` certifies `Safe`.
//! - Negative controls (must fail closed):
//!   6. Undeclared member effect on a bodiless non-raw destructor fails closed
//!      (`Unknown` when caller also frees the linked member; `Unsafe` when leaked).
//!   7. Releasing a member after a `#stale` direct call refuses
//!      (`member-path-double-release`, `Unknown`).
//!   8. Calling a `#stale` bodiless callee twice on the same linked member
//!      refuses (`member-path-undecided`, `Unknown`).
//!   9. Calling a `{#released, #kept}` maybe-set bodiless callee refuses
//!      (`member-path-undecided`, `Unknown`).
//!   10. Parameter guard with non-constant actual refuses (`member-path-undecided`).
//!   11. Deep/overlapping path (`box.payload.x |-> #released`) when caller
//!       linked `box.payload` refuses (`member-path-unstated`).
//!   12. Direct call of a declaration with hand-off beside member-path states
//!       refuses (`member-path-direct`).
//!   13. Defined body whose only matching declared path is a `maybe` set
//!       (`{#released, #kept}`) fails closed (`Unknown`).
//!   14. Defined body with a `Stale` release (no null store) declared `#released`
//!       fails closed (`Unknown`).
//!   15. Contract loader rejects malformed, duplicate, overlapping, and
//!       conflicting `.qv` member-effect declarations.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`/`unsigned long`, `typedef unsigned int` beside an
//! untagged `enum` instead of `typedef enum`, `.qv` module names, and no
//! hosted `#include`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C prelude: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64,
// and `d_mode_t` is `unsigned int` (matching `u32`) rather than `typedef enum`.
const PRELUDE: &str = "\
#define NULL ((void *)0)
typedef __SIZE_TYPE__ size_t;
typedef unsigned int d_mode_t;
enum { D_KEEP = 0, D_FREE = 1 };
struct item { int x; };
struct box { struct item *payload; struct item *aux; };
struct item *d_item_new(size_t n);
void d_item_free(struct item *it);
struct box *d_box_new(void);
void d_box_free(struct box *b);
void d_box_destroy(struct box *b);
void d_box_destroy_move(struct box *b);
void d_box_clear(struct box *b);
void d_box_drain(struct box *b);
void d_box_destroy_maybe(struct box *b);
void d_box_destroy_del(struct box *b, int del);
void d_box_destroy_mode(struct box *b, int mode);
void d_box_destroy_deep(struct box *b);
int d_box_handoff(struct box *b);
void free(void *p);
";

const BASE_CONTRACTS_QV: &str = r#"
module contract;

alias #FREE = @D_FREE;

extern fn free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn d_item_new(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn d_item_free(it: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(it, nullable);
    ensures normal resource_return_none();
};

extern fn d_box_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn d_box_free(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_return_none();
};

extern fn d_box_destroy(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released;
};

extern fn d_box_destroy_move(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #moved;
};

extern fn d_box_clear(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released;
};

extern fn d_box_drain(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #stale;
};

extern fn d_box_destroy_maybe(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> {#released, #kept};
};

extern fn d_box_destroy_del(b: ptr<mut, u8>, del: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_borrowed(del);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released when #del != 0;
};

extern fn d_box_destroy_mode(b: ptr<mut, u8>, mode: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_borrowed(mode);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released when #mode == 1;
};

extern fn d_box_destroy_deep(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nonnull);
    ensures normal resource_return_none();
    quant live #b: box.payload.x |-> #released;
};

extern fn d_box_handoff(b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(b, nonnull);
    ensures normal resource_return_none();
    quant live #b: #owner |-> #callback when #result == @D_KEEP;
    quant live #b: box.payload |-> #released when #result != @D_KEEP;
};
"#;

fn load_qv(source: &str) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_effect_declared_form.qv".to_owned(),
        source.to_owned(),
    )]))
    .map_err(|err| format!("{err:?}"))
}

fn base_contracts() -> ResourceContracts {
    load_qv(BASE_CONTRACTS_QV).expect("base declared-form contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent MEMBER-EFFECT-DECLARED-FORM test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    unsupported: Vec<String>,
}

impl Row {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
    fn refused_with(&self, key: &str) -> bool {
        self.status == AnalysisStatus::Unknown && self.unsupported.iter().any(|d| d.contains(key))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn analyze(entry: &str, source: &str, contracts: &ResourceContracts) -> Row {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    let row = &summary.functions[entry];
    Row {
        status: row.status,
        unsupported: row
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
    }
}

fn linking(teardown: &str) -> String {
    format!(
        "void teardown(size_t n, int flag) {{ \
         struct box *b; struct item *it; \
         b = d_box_new(); \
         it = d_item_new(n); \
         if (!it) {{ d_box_free(b); return; }} \
         b->payload = it; \
         {teardown} \
         }}"
    )
}

#[test]
fn positive_bodiless_declared_member_effects_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();

    // Bodiless destroyer (#released) and mover (#moved).
    let r = analyze("teardown", &linking("d_box_destroy(b);"), &contracts);
    assert!(r.safe(), "destroy: {r:?}");
    let r = analyze("teardown", &linking("d_box_destroy_move(b);"), &contracts);
    assert!(r.safe(), "destroy_move: {r:?}");

    // Bodiless borrowed clearer (#released) keeps parent live for raw free.
    let r = analyze("teardown", &linking("d_box_clear(b); free(b);"), &contracts);
    assert!(r.safe(), "clear + free: {r:?}");

    // Bodiless borrowed drainer (#stale) followed by nulling and raw free.
    let r = analyze(
        "teardown",
        &linking("d_box_drain(b); b->payload = NULL; free(b);"),
        &contracts,
    );
    assert!(r.safe(), "drain + null + free: {r:?}");

    // Constant parameter guards select their arm.
    let r = analyze("teardown", &linking("d_box_destroy_del(b, 1);"), &contracts);
    assert!(r.safe(), "del == 1: {r:?}");
    let r = analyze(
        "teardown",
        &linking("d_box_destroy_del(b, 0); d_item_free(it);"),
        &contracts,
    );
    assert!(r.safe(), "del == 0 + caller free: {r:?}");
    let r = analyze(
        "teardown",
        &linking("d_box_destroy_mode(b, D_FREE);"),
        &contracts,
    );
    assert!(r.safe(), "mode == D_FREE: {r:?}");
    let r = analyze(
        "teardown",
        &linking("d_box_destroy_mode(b, D_KEEP); d_item_free(it);"),
        &contracts,
    );
    assert!(r.safe(), "mode == D_KEEP + caller free: {r:?}");
}

#[test]
fn negative_undeclared_stale_maybe_overlapping_and_handoff_fail_closed() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();

    // Undeclared member effect on bodiless non-raw destructor: leaks or refuses.
    let leak = analyze("teardown", &linking("d_box_free(b);"), &contracts);
    assert!(!leak.safe(), "undeclared leak must not be Safe: {leak:?}");
    let double_unknown = analyze(
        "teardown",
        &linking("d_box_free(b); d_item_free(it);"),
        &contracts,
    );
    assert_eq!(
        double_unknown.status,
        AnalysisStatus::Unknown,
        "undeclared non-raw destructor + caller free must fail closed: {double_unknown:?}"
    );

    // Caller release after #stale refuses with member-path-double-release.
    let stale_double = analyze(
        "teardown",
        &linking("d_box_drain(b); d_item_free(it); free(b);"),
        &contracts,
    );
    assert!(
        stale_double.refused_with("member-path-double-release"),
        "stale double release: {stale_double:?}"
    );

    // Second call to #stale bodiless callee on the same linked member fails closed.
    let stale_twice = analyze(
        "teardown",
        &linking("d_box_drain(b); d_box_drain(b); b->payload = NULL; free(b);"),
        &contracts,
    );
    assert!(
        stale_twice.refused_with("member-path-undecided"),
        "second stale call must refuse: {stale_twice:?}"
    );

    // Maybe-set {#released, #kept} fails closed at direct call.
    let maybe = analyze("teardown", &linking("d_box_destroy_maybe(b);"), &contracts);
    assert!(
        maybe.refused_with("member-path-undecided"),
        "maybe set: {maybe:?}"
    );

    // Non-constant parameter guard fails closed.
    let guarded = analyze(
        "teardown",
        &linking("d_box_destroy_del(b, flag);"),
        &contracts,
    );
    assert!(
        guarded.refused_with("member-path-undecided"),
        "non-constant guard: {guarded:?}"
    );

    // Overlapping deep path (box.payload.x) when caller linked box.payload fails closed.
    let deep = analyze("teardown", &linking("d_box_destroy_deep(b);"), &contracts);
    assert!(
        deep.refused_with("member-path-unstated"),
        "overlapping deep path: {deep:?}"
    );

    // Hand-off declaration with member-path states fails closed at direct call.
    let handoff = analyze("teardown", &linking("d_box_handoff(b);"), &contracts);
    assert_eq!(
        handoff.status,
        AnalysisStatus::Unknown,
        "handoff direct call must fail closed: {handoff:?}"
    );
}

#[test]
fn body_coverage_requires_definite_unguarded_declared_state() {
    if !clang_available() {
        return;
    }

    let c_cleared = "\
void box_reset(struct box *b) {
    d_item_free(b->payload);
    b->payload = NULL;
}";

    let c_stale = "\
void box_reset(struct box *b) {
    d_item_free(b->payload);
}";

    // Definite unguarded #released covers a cleared body -> Safe.
    let definite_qv = format!(
        "{BASE_CONTRACTS_QV}
extern fn box_reset(b: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released;
}};
"
    );
    let definite = load_qv(&definite_qv).expect("definite contract loads");
    let ok = analyze("box_reset", c_cleared, &definite);
    assert!(ok.safe(), "definite #released covers cleared body: {ok:?}");

    // Stale body (no null store) is NOT covered by #released -> Unknown.
    let stale_vs_released = analyze("box_reset", c_stale, &definite);
    assert_eq!(
        stale_vs_released.status,
        AnalysisStatus::Unknown,
        "stale body must not be covered by #released: {stale_vs_released:?}"
    );

    // Maybe-set {#released, #kept}: a caller linking `b->payload` and calling
    // `box_reset` cannot treat the member as definitely released -> Unknown.
    let maybe_qv = format!(
        "{BASE_CONTRACTS_QV}
extern fn box_reset(b: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> {{#released, #kept}};
}};
"
    );
    let maybe = load_qv(&maybe_qv).expect("maybe contract loads");
    let c_caller_maybe = format!(
        "void box_reset(struct box *b);\n{}",
        linking("box_reset(b); free(b);")
    );
    let refused_maybe = analyze("teardown", &c_caller_maybe, &maybe);
    assert_eq!(
        refused_maybe.status,
        AnalysisStatus::Unknown,
        "caller of maybe-set must fail closed: {refused_maybe:?}"
    );
}

#[test]
fn contract_loader_rejects_malformed_and_conflicting_member_effects() {
    let cases = [
        (
            "duplicate path",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released;
    quant live #b: box.payload |-> #stale;
};
"#,
            "quant-live-path-duplicate:",
        ),
        (
            "overlapping prefix/suffix path",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released;
    quant live #b: box.payload.x |-> #stale;
};
"#,
            "quant-live-path-duplicate:",
        ),
        (
            "unknown fate keyword",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #dropped;
};
"#,
            "quant-live-path-value:",
        ),
        (
            "malformed maybe set",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> {#released, #stale};
};
"#,
            "quant-live-path-set:",
        ),
        (
            "wrong arrow token",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload -> #released;
};
"#,
            "quant-live-maps-to:",
        ),
        (
            "unbound parameter",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #ghost: box.payload |-> #released;
};
"#,
            "quant-live-path-binder:",
        ),
        (
            "non-pointer parameter",
            r#"
module contract;
extern fn f(n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
    quant live #n: box.payload |-> #released;
};
"#,
            "quant-live-path-binder:",
        ),
        (
            "result guard without hand-off",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    quant live #b: box.payload |-> #released when #result != @D_KEEP;
};
"#,
            "quant-live-path-guard:",
        ),
        (
            "malformed descriptor-cell resource_member_released",
            r#"
module contract;
extern fn f(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
    ensures normal resource_member_released(b, box.payload, kept);
};
"#,
            "quant-live-cell-shape:",
        ),
    ];

    for (label, source, expected) in cases {
        let err = load_qv(source).expect_err(&format!("{label} must be rejected"));
        assert!(
            err.contains(expected),
            "{label}: expected `{expected}` in `{err}`"
        );
    }
}
