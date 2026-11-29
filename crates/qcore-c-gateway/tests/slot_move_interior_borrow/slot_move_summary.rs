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

//! Card SLOT-MOVE-SUMMARY-INFERENCE (gateway rule 12x amended): a helper that
//! forwards its own slot formal to slot-moving callees publishes a slot-move
//! summary, or nothing. Over the synthetic `sm_cat` (nullable) and `sm_grow`
//! (nonnull) of `fixtures/contracts/slot_move_borrow.qv`, and the production
//! `cfl_sds_cat_safe` declaration. A `Safe` here is over trusted
//! declarations and promotes nothing. A module of
//! `slot_move_interior_borrow.rs`, so the suite gains no test target
//! (GATE-SCOPE-READ-CENSUS-FLOOR).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::{clang_available, rows, summary_of};

const UNDECIDED: &str = "slot-move-undecided";
const ALIAS: &str = "slot-move-alias";

/// The forwarding helper the callers below call.
const HELPER: &str = "void g(char **buf) { sm_cat(buf, \"x\"); sm_cat(buf, \"y\"); }";

fn status(source: &str, name: &str) -> (AnalysisStatus, Vec<String>) {
    let rows = rows(source);
    let row = rows
        .get(name)
        .unwrap_or_else(|| panic!("no row `{name}` in {rows:?}"));
    (row.status, row.kinds.clone())
}

#[test]
fn a_forwarding_helper_publishes_the_slot_move() {
    if !clang_available() {
        return;
    }
    let (helper, kinds) = status(HELPER, "g");
    assert_eq!(helper, AnalysisStatus::Safe, "{kinds:?}");
    // Probe: Unknown (refused at the address). The caller now reads the move.
    let (caller, kinds) = status(
        &format!("{HELPER} void f(void) {{ char *b = sm_alloc(8); g(&b); sm_free(b); }}"),
        "f",
    );
    assert_eq!(caller, AnalysisStatus::Safe, "{kinds:?}");
    // Probe: `h` refused every slot-moving call (`g` was no slot mover).
    // Both levels now summarise, and a caller of the outer helper is Safe.
    let chain = format!(
        "{HELPER} void h(char **buf) {{ g(buf); sm_cat(buf, \"z\"); }} \
         void f(void) {{ char *b = sm_alloc(8); h(&b); sm_free(b); }}"
    );
    for name in ["h", "f"] {
        let (row, kinds) = status(&chain, name);
        assert_eq!(row, AnalysisStatus::Safe, "{name}: {kinds:?}");
    }
    // Other formals and a result ride on the validated summary.
    let (caller, kinds) = status(
        "int g(int n, char **buf, const char *t) { if (n) sm_cat(buf, t); return n; } \
         void f(void) { char *b = sm_alloc(8); char *t = sm_alloc(2); \
         if (g(1, &b, t)) sm_len(b); sm_free(t); sm_free(b); }",
        "f",
    );
    assert_eq!(caller, AnalysisStatus::Safe, "{kinds:?}");
    // The slot still owes its object: never released, it leaks.
    let (caller, kinds) = status(
        &format!("{HELPER} void f(void) {{ char *b = sm_alloc(8); g(&b); }}"),
        "f",
    );
    assert!(
        caller != AnalysisStatus::Safe && kinds.iter().any(|k| k.contains("Leak")),
        "{caller:?} {kinds:?}"
    );
}

#[test]
fn a_near_miss_publishes_nothing() {
    if !clang_available() {
        return;
    }
    // Each helper mentions its slot somewhere other than a whole slot-moving
    // actual, or is otherwise defective: no caller of it is Safe.
    for helper in [
        // Read directly.
        "void g(char **buf) { sm_len(*buf); sm_cat(buf, \"x\"); }",
        // Stored directly.
        "void g(char **buf) { sm_cat(buf, \"x\"); *buf = 0; }",
        // Passed to a non-moving call.
        "void g(char **buf) { sm_touch(buf); sm_cat(buf, \"x\"); }",
        // Aliased.
        "void g(char **buf) { char **q = buf; sm_cat(q, \"x\"); }",
        // Tested, then moved.
        "void g(char **buf) { if (buf) sm_cat(buf, \"x\"); }",
        "void g(char **buf) { if (*buf) sm_cat(buf, \"x\"); }",
        // Forwarded twice in one call (the slot and its object).
        "void g(char **buf) { sm_cat(buf, *buf); }",
        // A defect elsewhere in the body.
        "void g(char **buf) { char *l = sm_alloc(1); sm_cat(buf, \"x\"); }",
    ] {
        let (caller, kinds) = status(
            &format!("{helper} void f(void) {{ char *b = sm_alloc(8); g(&b); sm_free(b); }}"),
            "f",
        );
        assert_ne!(caller, AnalysisStatus::Safe, "{helper}: {kinds:?}");
    }
    // A recursive helper, and its caller: no recursive route publishes.
    let recursive = "void g(char **buf, int n) { sm_cat(buf, \"x\"); if (n) g(buf, n - 1); } \
                     void f(void) { char *b = sm_alloc(8); g(&b, 2); sm_free(b); }";
    for name in ["g", "f"] {
        let (row, kinds) = status(recursive, name);
        assert_ne!(row, AnalysisStatus::Safe, "{name}: {kinds:?}");
    }
}

#[test]
fn rule_12x_decides_the_call_of_a_summarised_helper() {
    if !clang_available() {
        return;
    }
    // An old alias read after the helper: refused, never accused.
    let (caller, kinds) = status(
        &format!(
            "{HELPER} void f(void) {{ char *b = sm_alloc(8); char *o = b; g(&b); sm_len(o); \
             sm_free(b); }}"
        ),
        "f",
    );
    assert!(
        caller == AnalysisStatus::Unknown && kinds.iter().any(|k| k.contains(ALIAS)),
        "{caller:?} {kinds:?}"
    );
    // The r95 co-actual refusal: the slot's object handed to the helper again.
    for source in [
        "void g2(char **buf, const char *t) { sm_cat(buf, t); } \
         void f(void) { char *b = sm_alloc(8); g2(&b, b); sm_free(b); }",
        "void g2(char **buf, const char *t) { sm_cat(buf, t); } \
         void f(void) { char *b = sm_alloc(8); char *o = b; g2(&b, o); sm_free(b); }",
    ] {
        let (caller, kinds) = status(source, "f");
        assert!(
            caller == AnalysisStatus::Unknown && kinds.iter().any(|k| k.contains(ALIAS)),
            "{source}: {caller:?} {kinds:?}"
        );
    }
    // Probe: Safe (the ordinary summary hid the move). The table refuses a
    // literal, a borrowed child, a by-value formal's address, and a NULL slot
    // under the `nonnull` summary a nonnull mover gives.
    for source in [
        "void gn(char **buf) { sm_grow(buf, 4); } void f(void) { char *b = 0; gn(&b); }",
        "void gm(char **buf) { sm_cat(buf, \"x\"); sm_grow(buf, 4); } \
         void f(void) { char *b = 0; gm(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(void) { char *b = \"abc\"; g(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } \
         void f(void *p) { char *b = sm_child(p, \"k\"); g(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(char *s) { g(&s); }",
    ] {
        let (caller, kinds) = status(source, "f");
        assert!(
            caller == AnalysisStatus::Unknown && kinds.iter().any(|k| k.contains(UNDECIDED)),
            "{source}: {caller:?} {kinds:?}"
        );
    }
    // A NULL slot under `nullable` moves nothing, a caller's own slot passed
    // on is passed through again, and a nonnull summary takes an owned slot.
    for source in [
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(void) { char *b = 0; g(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(char **s) { g(s); }",
        "void gn(char **buf) { sm_grow(buf, 4); } \
         void f(void) { char *b = sm_alloc(8); if (!b) return; gn(&b); sm_free(b); }",
    ] {
        let (caller, kinds) = status(source, "f");
        assert_eq!(caller, AnalysisStatus::Safe, "{source}: {kinds:?}");
    }
}

// ---------------------------------------------------------------------------
// The production declaration: `cmt_encode_text.c`'s helper shape
// ---------------------------------------------------------------------------

const CFL: &str =
    include_str!("../../../../providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv");

const CFL_PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef char *cfl_sds_t;
cfl_sds_t cfl_sds_create_size(size_t size);
void cfl_sds_destroy(cfl_sds_t s);
size_t cfl_sds_len(cfl_sds_t s);
void cfl_sds_cat_safe(cfl_sds_t *buf, const char *str, int len);
";

#[test]
fn the_production_encoder_helpers_compose() {
    if !clang_available() {
        return;
    }
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "cfl/sds_lifetime.qv".to_owned(),
        CFL.to_owned(),
    )]))
    .expect("the production cfl module loads");
    // `append_metric_value` and `format_metric`'s shape: a formal slot
    // handed to `cfl_sds_cat_safe` and to a sibling helper.
    let text = format!(
        "{CFL_PRELUDE}
static void append_value(cfl_sds_t *buf, const char *name, int len) {{
    cfl_sds_cat_safe(buf, name, len);
    cfl_sds_cat_safe(buf, \"\\n\", 1);
}}
static void format_metric(cfl_sds_t *buf, const char *name, int add) {{
    if (add) {{ cfl_sds_cat_safe(buf, \"{{\", 1); }}
    append_value(buf, name, 4);
}}
cfl_sds_t caller(const char *name) {{
    cfl_sds_t buf = cfl_sds_create_size(64);
    if (!buf) return 0;
    format_metric(&buf, name, 1);
    return buf;
}}
"
    );
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "caller",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    for name in ["append_value", "format_metric", "caller"] {
        let row = &summary.functions[name];
        let kinds = row
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(row.status, AnalysisStatus::Safe, "{name}: {kinds:?}");
    }
}
