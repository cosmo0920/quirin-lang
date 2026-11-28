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

//! Card SLOT-MOVE-SUMMARY-INFERENCE (gateway rule 12x): a helper that
//! forwards its own slot formal to slot-moving callees, over the synthetic
//! `sm_cat` (nullable) and `sm_grow` (nonnull) of
//! `fixtures/contracts/slot_move_borrow.qv`. PROBE: the base verdicts.
//! A module of `slot_move_interior_borrow.rs`, so the suite gains no test
//! target (GATE-SCOPE-READ-CENSUS-FLOOR).

use qcore_c_gateway::legacy_c::AnalysisStatus;

use super::{clang_available, rows};

const NOT_A_SLOT: &str = "the slot is neither `&NAME`, a caller's slot passed through, nor NULL";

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
fn probe_a_forwarding_helper_and_its_callers() {
    if !clang_available() {
        return;
    }
    // The helper itself: its slot formal is passed through.
    let (helper, kinds) = status(HELPER, "g");
    assert_eq!(helper, AnalysisStatus::Safe, "{kinds:?}");
    // A caller handing it `&b` of an owned object: refused at the address.
    let (caller, kinds) = status(
        &format!("{HELPER} void f(void) {{ char *b = sm_alloc(8); g(&b); sm_free(b); }}"),
        "f",
    );
    assert_eq!(caller, AnalysisStatus::Unknown, "{kinds:?}");
    // A helper forwarding to the helper and to the mover: its slot is not
    // passed through, since `g` is no slot mover.
    let (outer, kinds) = status(
        &format!("{HELPER} void h(char **buf) {{ g(buf); sm_cat(buf, \"z\"); }}"),
        "h",
    );
    assert!(
        outer == AnalysisStatus::Unknown && kinds.iter().any(|k| k.contains(NOT_A_SLOT)),
        "{outer:?} {kinds:?}"
    );
}

#[test]
fn probe_near_misses() {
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
}

#[test]
fn probe_alias_co_actual_and_recursive_shapes() {
    if !clang_available() {
        return;
    }
    // An old alias read after the helper, and the slot's object handed to
    // the helper again: never Safe.
    for source in [
        format!(
            "{HELPER} void f(void) {{ char *b = sm_alloc(8); char *o = b; g(&b); sm_len(o); \
             sm_free(b); }}"
        ),
        "void g2(char **buf, const char *t) { sm_cat(buf, t); } \
         void f(void) { char *b = sm_alloc(8); g2(&b, b); sm_free(b); }"
            .to_owned(),
    ] {
        let (caller, kinds) = status(&source, "f");
        assert_eq!(caller, AnalysisStatus::Unknown, "{source}: {kinds:?}");
    }
    // Recursion: the helper calls itself.
    let (helper, kinds) = status(
        "void g(char **buf, int n) { sm_cat(buf, \"x\"); if (n) g(buf, n - 1); }",
        "g",
    );
    assert_ne!(helper, AnalysisStatus::Safe, "{kinds:?}");
}

#[test]
fn probe_the_helper_summary_hides_the_move_from_its_callers() {
    if !clang_available() {
        return;
    }
    // PINNED BASE: the helper publishes an ordinary summary (`buf` borrowed)
    // that says nothing of the move, so a caller handing it a slot the move
    // table refuses (a NULL slot under `nonnull`, a literal, a borrowed
    // child, a by-value formal's address) reads Safe. The same slots handed
    // to `sm_cat` directly are refused (`in_place_realloc.rs`).
    for source in [
        "void gn(char **buf) { sm_grow(buf, 4); } void f(void) { char *b = 0; gn(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(void) { char *b = \"abc\"; g(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } \
         void f(void *p) { char *b = sm_child(p, \"k\"); g(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(char *s) { g(&s); }",
    ] {
        let (caller, kinds) = status(source, "f");
        assert_eq!(caller, AnalysisStatus::Safe, "{source}: {kinds:?}");
    }
    // A NULL slot under `nullable`, and a caller's own slot passed on.
    for source in [
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(void) { char *b = 0; g(&b); }",
        "void g(char **buf) { sm_cat(buf, \"x\"); } void f(char **s) { g(s); }",
    ] {
        let (caller, kinds) = status(source, "f");
        assert_eq!(caller, AnalysisStatus::Safe, "{source}: {kinds:?}");
    }
}
