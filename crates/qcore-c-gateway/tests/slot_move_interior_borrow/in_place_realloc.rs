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

//! Card W46-SDS-CAT-SAFE-IN-PLACE-REALLOC (gateway rule 12x): the slot shapes
//! of an in-place reallocation through a `T **` slot, pinned over the
//! synthetic `sm_cat` (`fixtures/contracts/slot_move_borrow.qv`) and over the
//! production `cfl_sds_cat_safe` declaration
//! (`providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv`). The
//! owned slot reallocated keeps one obligation, the failure arm keeps the
//! original owed, an alias of the old object is refused after the call on
//! every path, and every slot whose object the caller does not own alone is
//! refused. Each refusal is `Unknown`, never a violation. A `Safe` here is
//! over trusted declarations and promotes nothing. A module of
//! `slot_move_interior_borrow.rs` (rule 12x's own target), so the suite gains
//! no test target (GATE-SCOPE-READ-CENSUS-FLOOR).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::{clang_available, one};

/// The slot-move refusal of a slot the call cannot decide.
const UNDECIDED: &str = "slot-move-undecided";
/// The refusal of a use of a name a slot move invalidated.
const ALIAS: &str = "slot-move-alias";

#[test]
fn an_owned_slot_reallocated_keeps_one_obligation_on_every_outcome() {
    if !clang_available() {
        return;
    }
    // Two moves, then one release: the slot owns exactly one object.
    let row = one(
        "void f(void) { char *b = sm_alloc(8); sm_cat(&b, \"x\"); sm_cat(&b, \"y\"); sm_free(b); }",
        "f",
    );
    assert!(row.safe(), "{row:?}");
    // The failure arm leaves the slot as it was: the same name still owes
    // the (unmoved) original, tested or not.
    let row = one(
        "void f(void) { char *b = sm_alloc(8); sm_cat(&b, \"x\"); if (b) sm_len(b); sm_free(b); }",
        "f",
    );
    assert!(row.safe(), "{row:?}");
    let row = one(
        "void f(int c) { char *b = sm_alloc(8); if (c) sm_cat(&b, \"x\"); sm_free(b); }",
        "f",
    );
    assert!(row.safe(), "{row:?}");
}

#[test]
fn an_alias_of_the_old_object_is_refused_after_the_call_on_every_path() {
    if !clang_available() {
        return;
    }
    for source in [
        // An exact alias, an interior alias, an alias used after a move on
        // one branch only, and an alias read on a loop's next iteration.
        "void f(void) { char *b = sm_alloc(8); char *o = b; sm_cat(&b, \"x\"); sm_len(o); sm_free(b); }",
        "void f(void) { char *b = sm_alloc(8); char *o = b + 1; sm_cat(&b, \"x\"); sm_len(o); sm_free(b); }",
        "void f(int c) { char *b = sm_alloc(8); char *o = b; if (c) sm_cat(&b, \"x\"); sm_len(o); sm_free(b); }",
        "void f(int c) { char *b = sm_alloc(8); char *o = b; \
         while (c--) { sm_len(o); sm_cat(&b, \"x\"); } sm_free(b); }",
    ] {
        let row = one(source, "f");
        assert!(row.refused() && row.mentions(ALIAS), "{source}: {row:?}");
    }
}

/// An allocation stored into an automatic array and released under its old name
/// is not leaked; an array never released still is.
#[test]
fn a_release_under_the_old_name_is_no_leak_of_the_array() {
    if !clang_available() {
        return;
    }
    let row = one(
        "void f(void) { char *a[1]; char *b = sm_alloc(8); a[0] = b; sm_free(b); }",
        "f",
    );
    assert!(row.refused(), "{row:?}");
    let row = one(
        "void f(void) { char *a[1]; char *b = sm_alloc(8); a[0] = b; }",
        "f",
    );
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
}

#[test]
fn an_alias_a_structure_holds_is_never_moved() {
    if !clang_available() {
        return;
    }
    // A local aggregate's member, an array element and a static object hold
    // the old pointer where no name does: the move is refused.
    for source in [
        "struct h { char *p; }; void f(void) { struct h o; char *b = sm_alloc(8); o.p = b; \
         sm_cat(&b, \"x\"); sm_len(o.p); sm_free(b); }",
        "void f(void) { char *a[1]; char *b = sm_alloc(8); a[0] = b; sm_cat(&b, \"x\"); \
         sm_len(a[0]); sm_free(b); }",
        "char *g; void f(void) { char *b = sm_alloc(8); g = b; sm_cat(&b, \"x\"); sm_free(b); }",
    ] {
        let row = one(source, "f");
        assert!(
            row.refused() && row.mentions(UNDECIDED),
            "{source}: {row:?}"
        );
    }
}

#[test]
fn a_slot_whose_object_the_caller_does_not_own_alone_is_refused() {
    if !clang_available() {
        return;
    }
    for (source, entry) in [
        // Borrowed from a parent, and a lazily created child of one.
        (
            "void f(void *p) { char *b = sm_child(p, \"k\"); sm_cat(&b, \"x\"); }",
            "f",
        ),
        (
            "void f(void *p) { char *b = sm_private(p); sm_cat(&b, \"x\"); }",
            "f",
        ),
        // Interior to an owned object, a string literal, already released,
        // and possibly NULL beside a live object.
        (
            "void f(void) { char *o = sm_alloc(8); char *b = o + 1; sm_cat(&b, \"x\"); sm_free(o); }",
            "f",
        ),
        (
            "void f(void) { char *b = \"abc\"; sm_cat(&b, \"x\"); }",
            "f",
        ),
        (
            "void f(void) { char *b = sm_alloc(8); sm_free(b); sm_cat(&b, \"x\"); }",
            "f",
        ),
        (
            "void f(int c) { char *b = c ? sm_alloc(8) : 0; sm_cat(&b, \"x\"); sm_free(b); }",
            "f",
        ),
        // Reached through a formal the caller does not own: a by-value
        // formal's address, and a local copied out of a formal slot.
        ("void g(char *s) { sm_cat(&s, \"x\"); }", "g"),
        (
            "void g(char **buf) { char *p = *buf; sm_cat(&p, \"x\"); *buf = p; }",
            "g",
        ),
    ] {
        let row = one(source, entry);
        assert!(
            row.refused() && row.mentions(UNDECIDED),
            "{source}: {row:?}"
        );
    }
    // A member slot, through a formal or of a local aggregate, is no `&NAME`:
    // the gate refuses it before the slot is read.
    for (source, entry) in [
        (
            "struct h { char *p; }; void g(struct h *o) { sm_cat(&o->p, \"x\"); }",
            "g",
        ),
        (
            "struct h { char *p; }; void f(void) { struct h o; o.p = sm_alloc(8); \
             sm_cat(&o.p, \"x\"); sm_free(o.p); }",
            "f",
        ),
    ] {
        let row = one(source, entry);
        assert!(row.refused(), "{source}: {row:?}");
    }
}

// ---------------------------------------------------------------------------
// The production declaration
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

fn cfl_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "cfl/sds_lifetime.qv".to_owned(),
        CFL.to_owned(),
    )]))
    .expect("the production cfl module loads")
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

/// The status and refusal texts of `caller` in `CFL_PRELUDE + source`.
fn cfl_caller(source: &str) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{CFL_PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "caller",
        &cfl_contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let row = &summary_of(&outcome)
        .unwrap_or_else(|| panic!("no summary: {outcome:?}"))
        .functions["caller"];
    (
        row.status,
        row.diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    )
}

#[test]
fn the_production_declaration_reads_the_owned_slot_shape() {
    if !clang_available() {
        return;
    }
    // `cmt_encode_prometheus.c`'s shape: a fresh string grown in place and
    // handed back, or released.
    let (status, kinds) = cfl_caller(
        "cfl_sds_t caller(void) { cfl_sds_t str = cfl_sds_create_size(64); \
         if (!str) return 0; cfl_sds_cat_safe(&str, \".0\", 2); return str; }",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{kinds:?}");
    let (status, kinds) = cfl_caller(
        "void caller(void) { cfl_sds_t str = cfl_sds_create_size(64); \
         if (!str) return; cfl_sds_cat_safe(&str, \"x\", 1); cfl_sds_destroy(str); }",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{kinds:?}");
    // The old string read after the call: refused, never accused.
    let (status, kinds) = cfl_caller(
        "void caller(void) { cfl_sds_t str = cfl_sds_create_size(64); cfl_sds_t old; \
         if (!str) return; old = str; cfl_sds_cat_safe(&str, \"x\", 1); cfl_sds_len(old); \
         cfl_sds_destroy(str); }",
    );
    assert!(
        status == AnalysisStatus::Unknown && kinds.iter().any(|k| k.contains(ALIAS)),
        "{status:?} {kinds:?}"
    );
}

// ---------------------------------------------------------------------------
// Rule 12x amended: the old object handed to the moving call again
// ---------------------------------------------------------------------------

#[test]
fn an_actual_of_the_moving_call_naming_the_old_object_is_refused() {
    if !clang_available() {
        return;
    }
    // The slot's own object, an alias of it, and a cast of an alias, read
    // by the callee at the call that may free it: refused, never accused.
    for source in [
        "void f(void) { char *b = sm_alloc(8); sm_cat(&b, b); sm_free(b); }",
        "void f(void) { char *b = sm_alloc(8); char *o = b; sm_cat(&b, o); sm_free(b); }",
        "void f(void) { char *b = sm_alloc(8); char *o = b; \
         sm_cat(&b, (const char *) o); sm_free(b); }",
    ] {
        let row = one(source, "f");
        assert!(row.refused() && row.mentions(ALIAS), "{source}: {row:?}");
        assert!(row.mentions("of the same call"), "{source}: {row:?}");
    }
    // Another object, or an alias rebound away before the call, is no alias.
    for source in [
        "void f(void) { char *b = sm_alloc(8); char *t = sm_alloc(4); sm_cat(&b, t); \
         sm_free(t); sm_free(b); }",
        "void f(void) { char *b = sm_alloc(8); char *o = b; o = \"y\"; sm_cat(&b, o); sm_free(b); }",
    ] {
        let row = one(source, "f");
        assert!(row.safe(), "{source}: {row:?}");
    }
    // The production declaration: a self-append through the slot.
    let (status, kinds) = cfl_caller(
        "void caller(void) { cfl_sds_t str = cfl_sds_create_size(64); \
         if (!str) return; cfl_sds_cat_safe(&str, str, 1); cfl_sds_destroy(str); }",
    );
    assert!(
        status == AnalysisStatus::Unknown && kinds.iter().any(|k| k.contains(ALIAS)),
        "{status:?} {kinds:?}"
    );
}
