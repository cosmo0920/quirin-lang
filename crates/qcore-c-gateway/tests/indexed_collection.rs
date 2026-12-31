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

//! Card W43-INDEXED-RESOURCE-COLLECTIONS — arrays whose elements are owned
//! resources, filled and released in index loops.
//!
//! A heap array this body acquired, declared `T **v`, is a collection: its
//! element obligations are ranges `[lo, hi)` over symbolic bounds. A fill loop
//! keeps `[0, i)` live, a release loop keeps `[0, j)` released, the partial
//! cleanup releases exactly the filled prefix, and anything unproved refuses.
//!
//! Every test asserts the **complete** diagnostic vector of `w` with its
//! status, and every `Safe` certificate is rechecked. The fixtures use a
//! generic `x_*` surface: `Safe` here is `Safe` over synthetic trusted test
//! assumptions and promotes nothing.
//!
//! Cards **MAY-ALIAS-SCALAR-POINTEE** and **SCALAR-POINTEE-COMBINED** (rule 5f)
//! add `unknown_alias:READ/RELEASED` to the expectations below where a scalar
//! pointer is read after a release of another that may denote its object. Each
//! verdict is the one it had, on the diagnostics it had.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_close(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_copy(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_sopen(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable);\n\
           ensures normal resource_return_kind(stream); };\n\
extern fn x_sclose(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_kind(p, stream);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_dopen(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable);\n\
           ensures normal resource_return_kind(directory); };\n\
extern fn x_dclose(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nonnull);\n\
           ensures normal resource_kind(p, directory);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_open(s: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(sentinel);\n\
           ensures normal resource_return_kind(descriptor); };\n\
extern fn x_fdclose(fd: i32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_released(fd, valid);\n\
           ensures normal resource_kind(fd, descriptor);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_take(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_consumed(p, nullable);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
void *x_alloc(__SIZE_TYPE__ n); char *x_fresh(__SIZE_TYPE__ n); char *x_dup(const char *s); \
void x_free(void *p); void x_close(void *p); void x_note(void *p); void x_take(void *p); char *x_copy(void *p); \
void *x_sopen(__SIZE_TYPE__ n); void x_sclose(void *p); \
void *x_dopen(const char *s); void x_dclose(void *p); \
int x_open(const char *s); int x_fdclose(int fd);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "indexed_collection.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent indexed-collection test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

/// The status and the complete, sorted, de-duplicated diagnostic vector of `w`.
fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::KindMismatchedRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    if !clang_available() {
        return;
    }
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

const INDIRECT: &str = "unsupported:indirect memory access is outside the resource projection";

/// The brief's shape: fill with a partial cleanup on failure, release loop.
const FILL: &str = "v = x_alloc(n * 8); if (!v) return 0; \
     for (i = 0; i < n; i++) { v[i] = x_dup(s); \
       if (!v[i]) { for (j = 0; j < i; j++) x_free(v[j]); x_free(v); return 0; } }";

// -- Decided: Safe -----------------------------------------------------------

#[test]
fn fill_with_partial_cleanup_then_release_certifies() {
    expect(
        "the brief's shape, every element released exactly once on every path",
        &format!(
            "int w(const char *s, unsigned long n) {{ char **v; unsigned long i; unsigned long j; \
             {FILL} for (i = 0; i < n; i++) x_free(v[i]); x_free(v); return 1; }}"
        ),
        "Safe",
        &[],
    );
}

#[test]
fn returning_the_filled_collection_transfers_every_element() {
    expect(
        "the whole collection escapes with its elements",
        &format!(
            "char **w(const char *s, unsigned long n) {{ char **v; unsigned long i; unsigned long j; \
             {FILL} return v; }}"
        ),
        "Safe",
        &[],
    );
}

#[test]
fn a_never_filled_array_owes_nothing() {
    expect(
        "allocate, test, release: no element was ever stored",
        "void w(void) { char **v = x_alloc(64); if (!v) return; x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn a_null_initialized_array_owes_nothing() {
    expect(
        "elements stored as null owe nothing and are not released",
        "void w(void) { char **v = x_alloc(64); if (!v) return; v[0] = 0; v[1] = (void *) 0; \
         x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn an_append_counter_fills_a_prefix_that_a_counted_loop_releases() {
    expect(
        "`v[n++] = …` on two paths, then `for (i = 0; i < n; i++)`",
        "void w(const char *s, int k) { char **v; unsigned long n = 0; unsigned long i; \
         v = x_alloc(64); if (!v) return; if (k) { v[n++] = x_dup(s); } v[n++] = x_dup(s); \
         for (i = 0; i < n; i++) x_free(v[i]); x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn constant_indices_are_filled_and_released() {
    expect(
        "`v[0]`, `v[1]` stored from a non-null acquirer and released by a non-null release",
        "void w(void) { char **v = x_alloc(16); if (!v) return; v[0] = x_fresh(1); \
         v[1] = x_fresh(2); x_close(v[0]); x_close(v[1]); x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn a_consumed_collection_takes_its_elements_along() {
    expect(
        "the array handed to a consuming callee",
        "void w(const char *s) { char **v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         x_take(v); }",
        "Safe",
        &[],
    );
}

// -- Decided: violation candidates ------------------------------------------

#[test]
fn freeing_the_array_with_live_elements_is_an_element_leak() {
    expect(
        "the release loop is missing",
        "void w(const char *s, unsigned long n) { char **v; unsigned long i; \
         v = x_alloc(n * 8); if (!v) return; for (i = 0; i < n; i++) v[i] = x_dup(s); x_free(v); }",
        "Unsafe",
        &["leak"],
    );
}

#[test]
fn a_partial_cleanup_that_frees_only_the_array_leaks_the_prefix() {
    expect(
        "the failure branch frees `v` but not `v[0..i)`",
        "int w(const char *s, unsigned long n) { char **v; unsigned long i; \
         v = x_alloc(n * 8); if (!v) return 0; \
         for (i = 0; i < n; i++) { v[i] = x_dup(s); if (!v[i]) { x_free(v); return 0; } } \
         for (i = 0; i < n; i++) x_free(v[i]); x_free(v); return 1; }",
        "Unsafe",
        &["leak"],
    );
}

#[test]
fn releasing_an_element_twice_is_a_double_release() {
    expect(
        "the same element released twice",
        "void w(const char *s) { char **v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         x_free(v[0]); x_free(v[0]); x_free(v); }",
        "Unsafe",
        &["double_release", "unknown_alias:v[0]/v[0]"],
    );
}

#[test]
fn a_second_release_loop_is_a_double_release() {
    expect(
        "two release loops over the same filled prefix",
        "void w(const char *s, unsigned long n) { char **v; unsigned long i; \
         v = x_alloc(n * 8); if (!v) return; for (i = 0; i < n; i++) v[i] = x_dup(s); \
         for (i = 0; i < n; i++) x_free(v[i]); for (i = 0; i < n; i++) x_free(v[i]); \
         x_free(v); }",
        "Unsafe",
        &["double_release", "unknown_alias:v[i]/v[i]"],
    );
}

#[test]
fn testing_a_released_element_is_a_use_after_release() {
    expect(
        "the element's value is indeterminate after its release",
        "void w(const char *s) { char **v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         x_free(v[0]); if (v[0]) { x_note(v); } x_free(v); }",
        "Unsafe",
        &["use_after_release"],
    );
}

#[test]
fn an_element_operation_through_a_released_array_is_a_use_after_release() {
    expect(
        "the array is released before its element",
        "void w(const char *s) { char **v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         x_free(v); x_free(v[0]); }",
        "Unsafe",
        &["leak", INDIRECT, "use_after_release"],
    );
}

#[test]
fn overwriting_a_live_element_is_a_leak() {
    expect(
        "a non-null element stored over",
        "void w(void) { char **v = x_alloc(16); if (!v) return; v[0] = x_fresh(1); \
         v[0] = x_fresh(2); x_close(v[0]); x_free(v); }",
        "Unsafe",
        &["leak"],
    );
}

// -- Refused: never assumed ---------------------------------------------------

#[test]
fn releasing_beyond_the_filled_prefix_refuses() {
    expect(
        "the cleanup releases `[0, n)` although only `[0, i)` was filled",
        "int w(const char *s, unsigned long n) { char **v; unsigned long i; unsigned long j; \
         v = x_alloc(n * 8); if (!v) return 0; \
         for (i = 0; i < n; i++) { v[i] = x_dup(s); \
           if (!v[i]) { for (j = 0; j < n; j++) x_free(v[j]); x_free(v); return 0; } } \
         for (i = 0; i < n; i++) x_free(v[i]); x_free(v); return 1; }",
        "Unknown",
        &["unknown_alias:v[j]", "unknown_alias:v[j]/v[j]"],
    );
}

#[test]
fn a_body_that_writes_the_bound_is_not_a_counted_loop() {
    expect(
        "`n--` in the release loop",
        "void w(const char *s, unsigned long n) { char **v; unsigned long i; \
         v = x_alloc(n * 8); if (!v) return; for (i = 0; i < n; i++) v[i] = x_dup(s); \
         for (i = 0; i < n; i++) { x_free(v[i]); n--; } x_free(v); }",
        "Unknown",
        &["unknown_alias:v[i]", "unknown_alias:v[i]/v[i]"],
    );
}

/// Re-pinned deliberately by card CG04-LOOP-SITE-GENERATIONS: the refused
/// element store leaves each iteration's element with an unresolved effect,
/// and rule 11a refuses merging a possibly-live generation with it (it would
/// hide the obligation), which also poisons the path the later statements
/// read. More refusal leaves, the same `Unknown`.
#[test]
fn a_break_keeps_the_exit_equation_from_holding() {
    expect(
        "a `break` leaves the fill loop before `i == n`",
        "void w(const char *s, unsigned long n, int k) { char **v; unsigned long i; \
         v = x_alloc(n * 8); if (!v) return; \
         for (i = 0; i < n; i++) { v[i] = x_dup(s); if (k) break; } \
         for (i = 0; i < n; i++) x_free(v[i]); x_free(v); }",
        "Unknown",
        &[
            "unknown_alias:v[i]",
            "unknown_alias:v[i]/v[i]",
            INDIRECT,
            "unsupported:loop re-acquisition: an earlier generation that may be live is still held",
            "unsupported:resource call with a formal embedded in an unmodeled expression",
        ],
    );
}

/// Re-pinned deliberately by card CG04-LOOP-SITE-GENERATIONS: the refused
/// element store leaves each iteration's element with an unresolved effect,
/// and rule 11a refuses merging a possibly-live generation with it (it would
/// hide the obligation), which also poisons the path the later statements
/// read. More refusal leaves, the same `Unknown`.
#[test]
fn a_narrower_unsigned_index_is_not_a_counted_loop() {
    expect(
        "`unsigned int i` below an `unsigned long` bound may wrap",
        "void w(const char *s, unsigned long n) { char **v; unsigned int i; \
         v = x_alloc(n * 8); if (!v) return; for (i = 0; i < n; i++) v[i] = x_dup(s); \
         x_free(v); }",
        "Unknown",
        &[
            "unknown_alias:v[i]",
            "unsupported:loop re-acquisition: an earlier generation that may be live is still held",
            "unsupported:resource call with a formal embedded in an unmodeled expression",
        ],
    );
}

#[test]
fn handing_a_filled_collection_to_a_borrowing_callee_refuses() {
    expect(
        "a borrow could move or free elements the ranges do not see",
        "void w(const char *s) { char **v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         x_note(v); x_free(v[0]); x_free(v); }",
        "Unknown",
        &["unknown_alias:v", "unknown_alias:v[0]"],
    );
}

#[test]
fn an_element_store_whose_call_borrows_the_collection_refuses() {
    expect(
        "the acquiring call is handed the array that already owes `v[0]`",
        "void w(const char *s) { char **v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         v[1] = x_copy(v); x_free(v[0]); x_free(v[1]); x_free(v); }",
        "Unknown",
        &[
            "unknown_alias:v",
            "unknown_alias:v[0]",
            "unknown_alias:v[1]",
            "unknown_alias:v[1]/v[0]",
        ],
    );
}

#[test]
fn a_possibly_null_element_refuses_a_non_null_release() {
    expect(
        "`x_close` requires a non-null element; `x_dup` may return null",
        "void w(const char *s) { char **v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         x_close(v[0]); x_free(v); }",
        "Unknown",
        &["unknown_alias:v[0]"],
    );
}

#[test]
fn an_element_stored_on_one_path_only_refuses_its_release() {
    expect(
        "the other path never filled `v[0]`",
        "void w(const char *s, int k) { char **v = x_alloc(16); if (!v) return; \
         if (k) v[0] = x_dup(s); x_free(v[0]); x_free(v); }",
        "Unknown",
        &["unknown_alias:v[0]"],
    );
}

#[test]
fn an_unguarded_array_keeps_the_refusal_it_had() {
    expect(
        "`v` may be null, so the store keeps its original refusal byte for byte",
        "void w(const char *s) { char **v = x_alloc(16); v[0] = x_dup(s); x_free(v); }",
        "Unknown",
        &[INDIRECT],
    );
}

#[test]
fn a_callers_array_keeps_the_refusal_it_had() {
    // Card AG1-FORMAL-ARRAY-ELEMENTS-RELEASED discharges the canonical
    // top-level counted-loop release over an unrebound formal pointer array.
    expect(
        "a formal's elements in a canonical counted loop are admitted by AG1-FORMAL-ARRAY-ELEMENTS-RELEASED",
        "void w(char **v, unsigned long n) { unsigned long i; \
         for (i = 0; i < n; i++) x_free(v[i]); }",
        "Safe",
        &[],
    );
    expect(
        "a second release in the sweep keeps the refusal",
        "void w(char **v, unsigned long n) { unsigned long i; \
         for (i = 0; i < n; i++) { x_free(v[i]); x_free(v[i]); } }",
        "Unknown",
        &["unknown_alias:v[i]/v[i]", INDIRECT],
    );
}

#[test]
fn an_index_expression_keeps_the_refusal_it_had() {
    expect(
        "`v[i + 1]` is not an admitted index",
        "void w(const char *s) { unsigned long i = 2; char **v = x_alloc(16); if (!v) return; \
         v[i + 1] = x_dup(s); x_free(v); }",
        "Unknown",
        &["unsupported:resource call with a formal embedded in an unmodeled expression"],
    );
}

#[test]
fn storing_a_named_pointer_transfers_ownership_and_certifies() {
    // Card W43-COLLECTION-NAME-STORE discharges the previous refusal:
    // `p` binds a single live, non-aliased, frame-acquired heap identity, so
    // `v[0] = p` moves its ownership into the collection and retires `p`.
    // `p` is never used afterwards and `x_free(v[0])` accepts nullable
    // elements, so the function certifies `Safe`.
    expect(
        "`v[0] = p` transfers ownership of `p` into the collection and retires `p`",
        "void w(const char *s) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_dup(s); v[0] = p; x_free(v[0]); x_free(v); }",
        "Safe",
        &[],
    );
}

/// Re-pinned deliberately by card CG04-LOOP-SITE-GENERATIONS. Each
/// iteration's array is a new object. Before the card the re-acquisition
/// wrote the one site over the old array, whose element ranges it still
/// carried, so the store into the fresh array was refused (`unknown_alias`
/// on `v[0]`). Now the old array is the previous generation with its own
/// ranges and the store into the fresh one is admitted; the older
/// generations' ranges are merged into one summary, which establishes no
/// ranges, so the exit refuses instead. Still `Unknown` (the source leaks
/// every element; nothing claims otherwise).
#[test]
fn an_array_reallocated_in_a_loop_refuses() {
    expect(
        "each iteration's array is a new generation; the older ones' ranges are not joined",
        "void w(const char *s, unsigned long n) { char **v; unsigned long i; \
         for (i = 0; i < n; i++) { v = x_alloc(16); if (!v) return; v[0] = x_dup(s); \
         x_free(v); } }",
        "Unknown",
        &["unsupported:indexed collection element ranges are not established at this exit"],
    );
}

#[test]
fn paths_that_disagree_on_the_ranges_refuse_at_the_exit() {
    expect(
        "one path fills `v[0]`, the other does not; neither form covers both",
        "void w(const char *s, int k) { char **v = x_alloc(16); if (!v) return; \
         if (k) v[0] = x_dup(s); x_free(v); }",
        "Unknown",
        &["unsupported:indexed collection element ranges are not established at this exit"],
    );
}

#[test]
fn a_helper_returning_a_filled_collection_publishes_no_summary() {
    expect(
        "the helper is Safe, but a one-identity summary would hide its elements from `w`",
        "static char **mk(const char *s) { char **v = x_alloc(16); if (!v) return 0; \
         v[0] = x_fresh(1); return v; } \
         void w(const char *s) { char **v = mk(s); if (!v) return; x_free(v); }",
        "Unknown",
        &[
            "unknown_alias:v",
            "unsupported:call to uncontracted function `mk`",
        ],
    );
}

// -- Kinds (W43-DESCRIPTOR-RESOURCE-TRACKING & W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS)

#[test]
fn a_stream_element_without_null_guard_refuses_nonnull_stream_close() {
    // Updated by card W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS: stream
    // elements are now tracked with kind `Stream`; `x_sopen` is nullable while
    // `x_sclose` requires non-null, so an unguarded `x_sclose(v[0])` still
    // refuses fail-closed (`unknown_alias:v[0]`, `Unknown`).
    expect(
        "unchecked nullable stream element refuses non-null `x_sclose`",
        "void w(void) { char **v = x_alloc(16); if (!v) return; v[0] = x_sopen(1); \
         x_sclose(v[0]); x_free(v); }",
        "Unknown",
        &["unknown_alias:v[0]"],
    );
}

#[test]
fn a_stream_release_of_a_heap_element_accuses_kind_mismatch_and_leak() {
    // Updated by card W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS: kind-
    // indexed elements track `Heap` on `v[0] = x_fresh(1)` and accuse
    // `KindMismatchedRelease` (`invalid_release`) on `x_sclose(v[0])`, leaving
    // the heap element live (`leak` when `v` is freed).
    expect(
        "`x_sclose` releases a stream, accusing kind mismatch and leaking the heap element",
        "void w(void) { char **v = x_alloc(16); if (!v) return; v[0] = x_fresh(1); \
         x_sclose(v[0]); x_free(v); }",
        "Unsafe",
        &["invalid_release", "leak"],
    );
}

#[test]
fn a_scalar_array_is_not_a_collection() {
    expect(
        "`char *buf` elements are scalars; the typed scalar route keeps them",
        "void w(void) { char *buf = x_alloc(16); if (!buf) return; buf[0] = 0; x_free(buf); }",
        "Safe",
        &[],
    );
}

// -- Named-pointer stores (card W43-COLLECTION-NAME-STORE) --------------------

const COLLECTION_STORED_REASON: &str =
    "unsupported:use of `p` after its ownership moved into a collection (collection-stored-alias)";

#[test]
fn named_pointer_loop_fill_with_null_guard_and_cleanup_certifies() {
    // LLP64-safe: `__SIZE_TYPE__` matches `usize` on both Linux and Windows.
    expect(
        "loop fill via `p = x_dup(s); if (!p) ...; v[i] = p;` with full cleanup",
        "int w(const char *s, __SIZE_TYPE__ n) { char **v; char *p; __SIZE_TYPE__ i; \
         __SIZE_TYPE__ j; v = x_alloc(n * 8); if (!v) return 0; \
         for (i = 0; i < n; i++) { p = x_dup(s); \
           if (!p) { for (j = 0; j < i; j++) x_free(v[j]); x_free(v); return 0; } \
           v[i] = p; } \
         for (i = 0; i < n; i++) x_free(v[i]); x_free(v); return 1; }",
        "Safe",
        &[],
    );
}

#[test]
fn named_pointer_guarded_nonnull_releases_with_nonnull_callee() {
    expect(
        "null-checked `p` transfers as non-null so `x_close(v[0])` succeeds",
        "void w(const char *s) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_dup(s); if (!p) { x_free(v); return; } v[0] = p; x_close(v[0]); x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn rebinding_named_pointer_after_store_clears_retirement() {
    expect(
        "rebinding `p` after `v[0] = p` allows storing the fresh allocation into `v[1]`",
        "void w(void) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_fresh(1); v[0] = p; p = x_fresh(2); v[1] = p; \
         x_close(v[0]); x_close(v[1]); x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn named_pointer_stored_without_element_release_is_an_element_leak() {
    expect(
        "freeing `v` without releasing `v[0]` catches the element leak",
        "void w(const char *s) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_dup(s); if (!p) { x_free(v); return; } v[0] = p; x_free(v); }",
        "Unsafe",
        &["leak"],
    );
}

#[test]
fn releasing_named_pointer_after_collection_store_is_refused() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_dup(s); if (!p) { x_free(v); return; } v[0] = p; x_free(p); x_free(v[0]); \
         x_free(v); }";
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "double-free via `p` after `v[0] = p` must not certify\n{body}"
    );
    assert!(
        keys.iter().any(|k| k == COLLECTION_STORED_REASON),
        "expected `{COLLECTION_STORED_REASON}` in {keys:?}"
    );
}

#[test]
fn borrowing_named_pointer_after_collection_store_is_refused() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_dup(s); if (!p) { x_free(v); return; } v[0] = p; x_free(v[0]); x_note(p); \
         x_free(v); }";
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "borrowed use of retired `p` must refuse\n{body}"
    );
    assert!(
        keys.iter().any(|k| k == COLLECTION_STORED_REASON),
        "expected `{COLLECTION_STORED_REASON}` in {keys:?}"
    );
}

#[test]
fn storing_retired_named_pointer_twice_is_refused() {
    if !clang_available() {
        return;
    }
    let body = "void w(void) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_fresh(1); v[0] = p; v[1] = p; x_close(v[0]); x_free(v); }";
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "second store of retired `p` must refuse\n{body}"
    );
    assert!(
        keys.iter().any(|k| k == COLLECTION_STORED_REASON),
        "expected `{COLLECTION_STORED_REASON}` in {keys:?}"
    );
}

#[test]
fn storing_formal_pointer_into_collection_stays_refused() {
    if !clang_available() {
        return;
    }
    let body = "void w(char *p) { char **v = x_alloc(16); if (!v) return; \
         v[0] = p; x_free(v[0]); x_free(v); }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "formal `p` must stay refused\n{body}");
    assert!(
        keys.iter().any(|k| k == INDIRECT),
        "expected `{INDIRECT}` in {keys:?}"
    );
}

#[test]
fn storing_derived_pointer_into_collection_stays_refused() {
    if !clang_available() {
        return;
    }
    let body = "void w(void) { char **v = x_alloc(16); char *p; char *q; if (!v) return; \
         p = x_fresh(8); q = p + 1; v[0] = q; x_free(v[0]); x_free(p); x_free(v); }";
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "derived pointer `q = p + 1` must stay refused\n{body}"
    );
    assert!(
        keys.iter().any(|k| k == INDIRECT),
        "expected `{INDIRECT}` in {keys:?}"
    );
}

#[test]
fn storing_aliased_named_pointer_into_collection_stays_refused() {
    if !clang_available() {
        return;
    }
    let body = "void w(void) { char **v = x_alloc(16); char *p; char *q; if (!v) return; \
         p = x_fresh(1); q = p; v[0] = p; x_free(v[0]); x_free(v); }";
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "aliased `p` (`q = p`) must stay refused\n{body}"
    );
    assert!(
        keys.iter().any(|k| k == INDIRECT),
        "expected `{INDIRECT}` in {keys:?}"
    );
}

#[test]
fn storing_released_named_pointer_into_collection_stays_refused() {
    if !clang_available() {
        return;
    }
    let body = "void w(void) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_fresh(1); x_free(p); v[0] = p; x_free(v); }";
    let (status, keys) = outcome(body);
    assert_eq!(status, "Unknown", "released `p` must stay refused\n{body}");
    assert!(
        keys.iter().any(|k| k == INDIRECT),
        "expected `{INDIRECT}` in {keys:?}"
    );
}

#[test]
fn storing_unchecked_nullable_named_pointer_refuses_nonnull_release() {
    expect(
        "unchecked nullable `p` stored into `v[0]` refuses `x_close(v[0])`",
        "void w(const char *s) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_dup(s); v[0] = p; x_close(v[0]); x_free(v); }",
        "Unknown",
        &["unknown_alias:v[0]"],
    );
}

#[test]
fn storing_stream_named_pointer_transfers_kind_and_certifies() {
    // Updated by card W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS: named
    // pointer-carried stream elements transfer their `Stream` kind into the
    // collection and discharge under kind-matched `x_sclose`.
    expect(
        "guarded stream-kind `p` stored into `v[0]` and closed with `x_sclose` certifies",
        "void w(void) { char **v = x_alloc(16); char *p; if (!v) return; \
         p = x_sopen(1); if (!p) { x_free(v); return; } v[0] = p; x_sclose(v[0]); x_free(v); }",
        "Safe",
        &[],
    );
}

// -- Card W43-COLLECTION-LOOP-SHAPES ----------------------------------------
// Decrementing release sweeps (`while (i-- > 0)`), counted `while` headers,
// and immutable member-bound loops (`for (i = 0; i < args->qcnt; i++)`).
// Every fixture uses `__SIZE_TYPE__` (LLP64-safe on Windows and LP64 Linux).

#[test]
fn decrementing_release_sweep_after_fill_loop_is_safe() {
    expect(
        "fill with `for (i = 0; i < n; i++)`, release with `while (i-- > 0) x_free(v[i]);`",
        "void w(const char *s, __SIZE_TYPE__ n) { char **v; __SIZE_TYPE__ i; \
         v = x_alloc(n * 8); if (!v) return; \
         for (i = 0; i < n; i++) v[i] = x_dup(s); \
         while (i-- > 0) x_free(v[i]); \
         x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn decrementing_release_sweep_after_append_counter_is_safe() {
    expect(
        "append with `v[i++] = x_dup(s)`, release with `while (i-- > 0) x_free(v[i]);`",
        "void w(const char *s, int k) { char **v; __SIZE_TYPE__ i = 0; \
         v = x_alloc(64); if (!v) return; \
         if (k) { v[i++] = x_dup(s); } v[i++] = x_dup(s); \
         while (i-- > 0) x_free(v[i]); \
         x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn decrementing_release_sweep_with_break_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s, __SIZE_TYPE__ n, int k) { char **v; __SIZE_TYPE__ i; \
         v = x_alloc(n * 8); if (!v) return; \
         for (i = 0; i < n; i++) v[i] = x_dup(s); \
         while (i-- > 0) { if (k) break; x_free(v[i]); } \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "`break` in `while (i-- > 0)` must refuse\n{body}"
    );
}

#[test]
fn decrementing_release_sweep_with_body_index_write_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s, __SIZE_TYPE__ n) { char **v; __SIZE_TYPE__ i; \
         v = x_alloc(n * 8); if (!v) return; \
         for (i = 0; i < n; i++) v[i] = x_dup(s); \
         while (i-- > 0) { x_free(v[i]); i--; } \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "body write to `i` in `while (i-- > 0)` must refuse\n{body}"
    );
}

#[test]
fn decrementing_release_sweep_with_unrelated_index_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s, __SIZE_TYPE__ n, __SIZE_TYPE__ k) { char **v; __SIZE_TYPE__ i; \
         v = x_alloc(n * 8); if (!v) return; \
         for (i = 0; i < n; i++) v[i] = x_dup(s); \
         while (k-- > 0) x_free(v[k]); \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "unrelated `k` in `while (k-- > 0)` must refuse\n{body}"
    );
}

#[test]
fn counted_while_fill_and_release_is_safe() {
    expect(
        "fill and release with `i = 0; while (i < n) { ...; i++; }`",
        "void w(const char *s, __SIZE_TYPE__ n) { char **v; __SIZE_TYPE__ i = 0; \
         v = x_alloc(n * 8); if (!v) return; \
         while (i < n) { v[i] = x_dup(s); i++; } \
         i = 0; \
         while (i < n) { x_free(v[i]); i++; } \
         x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn counted_while_with_nonzero_entry_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s, __SIZE_TYPE__ n) { char **v; __SIZE_TYPE__ i = 0; \
         v = x_alloc(n * 8); if (!v) return; \
         while (i < n) { v[i] = x_dup(s); i++; } \
         i = 1; \
         while (i < n) { x_free(v[i]); i++; } \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "nonzero `i = 1` before `while (i < n)` must refuse\n{body}"
    );
}

#[test]
fn counted_while_with_continue_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s, __SIZE_TYPE__ n, int k) { char **v; __SIZE_TYPE__ i = 0; \
         v = x_alloc(n * 8); if (!v) return; \
         for (i = 0; i < n; i++) v[i] = x_dup(s); \
         i = 0; \
         while (i < n) { if (k) continue; x_free(v[i]); i++; } \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "`continue` in counted `while` skips `i++` and must refuse\n{body}"
    );
}

#[test]
fn counted_while_with_narrower_unsigned_index_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s, __SIZE_TYPE__ n) { char **v; unsigned int i = 0; \
         v = x_alloc(n * 8); if (!v) return; \
         while (i < n) { v[i] = x_dup(s); i++; } \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "narrower `unsigned int i` vs `__SIZE_TYPE__ n` must refuse\n{body}"
    );
}

#[test]
fn member_bound_counted_for_fill_and_release_is_safe() {
    expect(
        "fill and release with `for (i = 0; i < args->qcnt; i++)`",
        "struct q_args { __SIZE_TYPE__ qcnt; }; \
         void w(const char *s, struct q_args *args) { char **v; __SIZE_TYPE__ i; \
         if (!args) return; \
         v = x_alloc(args->qcnt * 8); if (!v) return; \
         for (i = 0; i < args->qcnt; i++) v[i] = x_dup(s); \
         for (i = 0; i < args->qcnt; i++) x_free(v[i]); \
         x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn member_bound_fill_with_decrementing_release_is_safe() {
    expect(
        "fill with `for (i = 0; i < args->qcnt; i++)` and release with `while (i-- > 0)`",
        "struct q_args { __SIZE_TYPE__ qcnt; }; \
         void w(const char *s, struct q_args *args) { char **v; __SIZE_TYPE__ i; \
         if (!args) return; \
         v = x_alloc(args->qcnt * 8); if (!v) return; \
         for (i = 0; i < args->qcnt; i++) v[i] = x_dup(s); \
         while (i-- > 0) x_free(v[i]); \
         x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn member_bound_modified_in_body_refuses() {
    if !clang_available() {
        return;
    }
    let body = "struct q_args { __SIZE_TYPE__ qcnt; }; \
         void w(const char *s, struct q_args *args) { char **v; __SIZE_TYPE__ i; \
         if (!args) return; \
         v = x_alloc(args->qcnt * 8); if (!v) return; \
         for (i = 0; i < args->qcnt; i++) v[i] = x_dup(s); \
         for (i = 0; i < args->qcnt; i++) { x_free(v[i]); args->qcnt--; } \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "mutating `args->qcnt` in loop body must refuse\n{body}"
    );
}

#[test]
fn member_bound_aliased_write_refuses() {
    if !clang_available() {
        return;
    }
    let body = "struct q_args { __SIZE_TYPE__ qcnt; }; \
         void w(const char *s, struct q_args *args, struct q_args *other) { char **v; __SIZE_TYPE__ i; \
         if (!args || !other) return; \
         v = x_alloc(args->qcnt * 8); if (!v) return; \
         for (i = 0; i < args->qcnt; i++) v[i] = x_dup(s); \
         other->qcnt = 0; \
         for (i = 0; i < args->qcnt; i++) x_free(v[i]); \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "aliased write `other->qcnt = 0` must refuse\n{body}"
    );
}

#[test]
fn member_bound_narrower_unsigned_index_refuses() {
    if !clang_available() {
        return;
    }
    let body = "struct q_args { __SIZE_TYPE__ qcnt; }; \
         void w(const char *s, struct q_args *args) { char **v; unsigned int i; \
         if (!args) return; \
         v = x_alloc(args->qcnt * 8); if (!v) return; \
         for (i = 0; i < args->qcnt; i++) v[i] = x_dup(s); \
         x_free(v); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "narrower `unsigned int i` vs `__SIZE_TYPE__ args->qcnt` must refuse\n{body}"
    );
}

// -- Card W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS ---------------------
// Fixed-size automatic pointer arrays (`T *a[N]`) and descriptor arrays
// (`int fds[N]` / `int *fds`) with frame lifetime, array-decay refusal, and
// kind-indexed elements (`Heap`, `Stream`, `Directory`, `Descriptor`).
// Every fixture uses `__SIZE_TYPE__` (LLP64-safe on Windows and LP64 Linux).

#[test]
fn auto_pointer_array_loop_fill_and_release_certifies() {
    // LLP64-safe: `__SIZE_TYPE__` matches `usize` on both Linux and Windows.
    expect(
        "automatic array `char *a[4]` filled and released in counted loops certifies",
        "void w(const char *s) { char *a[4]; __SIZE_TYPE__ i; \
         for (i = 0; i < 4; i++) a[i] = x_dup(s); \
         for (i = 0; i < 4; i++) x_free(a[i]); }",
        "Safe",
        &[],
    );
}

#[test]
fn auto_pointer_array_constant_indices_certify() {
    expect(
        "automatic array `char *a[2]` with constant indices certifies",
        "void w(void) { char *a[2]; a[0] = x_fresh(1); a[1] = x_fresh(2); \
         x_close(a[0]); x_close(a[1]); }",
        "Safe",
        &[],
    );
}

#[test]
fn auto_pointer_array_missing_release_is_an_element_leak() {
    expect(
        "automatic array with live elements at function exit leaks them",
        "void w(const char *s) { char *a[2]; a[0] = x_dup(s); a[1] = x_dup(s); \
         x_free(a[0]); }",
        "Unsafe",
        &["leak"],
    );
}

#[test]
fn auto_pointer_array_decay_to_call_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s) { char *a[2]; a[0] = x_dup(s); x_note(a); x_free(a[0]); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "passing automatic array `a` unsubscripted to a call decays and must refuse\n{body}"
    );
}

#[test]
fn auto_pointer_array_free_of_array_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s) { char *a[2]; a[0] = x_dup(s); x_free(a[0]); x_free(a); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "`x_free(a)` on an automatic array decays and must never certify\n{body}"
    );
}

#[test]
fn auto_pointer_array_decay_to_assignment_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s) { char *a[2]; char **p = a; a[0] = x_dup(s); x_free(a[0]); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "assigning automatic array `a` to a pointer decays and must refuse\n{body}"
    );
}

#[test]
fn auto_pointer_array_decay_to_return_refuses() {
    if !clang_available() {
        return;
    }
    let body = "char **w(const char *s) { char *a[2]; a[0] = x_dup(s); return a; }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "returning automatic array `a` decays and must refuse\n{body}"
    );
}

#[test]
fn auto_pointer_array_addressed_element_refuses() {
    if !clang_available() {
        return;
    }
    let body =
        "void w(const char *s) { char *a[2]; char **p = &a[0]; a[0] = x_dup(s); x_free(a[0]); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "taking `&a[0]` on an automatic array must refuse\n{body}"
    );
}

#[test]
fn auto_pointer_array_braced_initializer_refuses() {
    if !clang_available() {
        return;
    }
    let body = "void w(const char *s) { char *a[2] = { 0, 0 }; a[0] = x_dup(s); x_free(a[0]); }";
    let (status, _) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "braced initializer on automatic array must refuse\n{body}"
    );
}

#[test]
fn stream_elements_guarded_fill_and_release_in_heap_array_certifies() {
    // LLP64-safe: `__SIZE_TYPE__` matches `usize` on both Linux and Windows.
    expect(
        "stream elements in heap `void **` with null guard and `x_sclose` certify",
        "void w(__SIZE_TYPE__ n) { void **v = x_alloc(n * 8); __SIZE_TYPE__ i; \
         if (!v) return; \
         for (i = 0; i < n; i++) { v[i] = x_sopen(1); } \
         for (i = 0; i < n; i++) { if (v[i]) x_sclose(v[i]); } \
         x_free(v); }",
        "Safe",
        &[],
    );
}

#[test]
fn stream_elements_in_auto_array_certify() {
    expect(
        "stream elements in automatic `void *a[2]` with null guard and `x_sclose` certify",
        "void w(void) { void *a[2]; a[0] = x_sopen(1); a[1] = x_sopen(2); \
         if (a[0]) x_sclose(a[0]); if (a[1]) x_sclose(a[1]); }",
        "Safe",
        &[],
    );
}

#[test]
fn directory_elements_in_auto_array_certify() {
    expect(
        "directory elements in automatic `void *dirs[2]` with null guard and `x_dclose` certify",
        "void w(const char *s) { void *dirs[2]; dirs[0] = x_dopen(s); dirs[1] = x_dopen(s); \
         if (dirs[0]) x_dclose(dirs[0]); if (dirs[1]) x_dclose(dirs[1]); }",
        "Safe",
        &[],
    );
}

#[test]
fn cross_kind_heap_free_of_stream_element_accuses_mismatch() {
    expect(
        "releasing a `Stream` element with `x_free` accuses kind mismatch and leaks",
        "void w(void) { void *a[2]; a[0] = x_sopen(1); if (!a[0]) return; \
         x_free(a[0]); }",
        "Unsafe",
        &["invalid_release", "leak"],
    );
}

#[test]
fn cross_kind_dir_close_of_stream_element_accuses_mismatch() {
    expect(
        "releasing a `Stream` element with `x_dclose` accuses kind mismatch and leaks",
        "void w(void) { void *a[2]; a[0] = x_sopen(1); if (!a[0]) return; \
         x_dclose(a[0]); }",
        "Unsafe",
        &["invalid_release", "leak"],
    );
}

#[test]
fn auto_descriptor_array_guarded_fill_and_close_certifies() {
    // LLP64-safe: `__SIZE_TYPE__` matches `usize` on both Linux and Windows.
    expect(
        "automatic descriptor array `int fds[3]` with `>= 0` guard and `x_fdclose` certifies",
        "void w(const char *s) { int fds[3]; __SIZE_TYPE__ i; \
         for (i = 0; i < 3; i++) fds[i] = x_open(s); \
         for (i = 0; i < 3; i++) { if (fds[i] >= 0) x_fdclose(fds[i]); } }",
        "Safe",
        &[],
    );
}

#[test]
fn auto_descriptor_array_missing_close_is_a_leak() {
    expect(
        "automatic descriptor array `int fds[2]` with unclosed descriptor leaks",
        "void w(const char *s) { int fds[2]; fds[0] = x_open(s); fds[1] = x_open(s); \
         if (fds[0] >= 0) x_fdclose(fds[0]); }",
        "Unsafe",
        &["leak"],
    );
}

#[test]
fn auto_descriptor_array_sentinel_store_owes_nothing() {
    expect(
        "storing `-1` sentinel into `int fds[2]` owes nothing",
        "void w(const char *s) { int fds[2]; fds[0] = x_open(s); fds[1] = -1; \
         if (fds[0] >= 0) x_fdclose(fds[0]); }",
        "Safe",
        &[],
    );
}

#[test]
fn heap_descriptor_array_fill_and_close_certifies() {
    // LLP64-safe: `__SIZE_TYPE__` matches `usize` on both Linux and Windows.
    expect(
        "heap descriptor array `int *fds` with `< 0` failure cleanup and `x_fdclose` certifies",
        "int w(const char *s, __SIZE_TYPE__ n) { int *fds; __SIZE_TYPE__ i; __SIZE_TYPE__ j; \
         fds = x_alloc(n * 4); if (!fds) return 0; \
         for (i = 0; i < n; i++) { fds[i] = x_open(s); \
           if (fds[i] < 0) { for (j = 0; j < i; j++) x_fdclose(fds[j]); x_free(fds); return 0; } } \
         for (i = 0; i < n; i++) x_fdclose(fds[i]); \
         x_free(fds); return 1; }",
        "Safe",
        &[],
    );
}
