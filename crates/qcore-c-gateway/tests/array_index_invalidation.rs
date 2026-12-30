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

//! Card **ARRAY-BOUNDS-INDEX-INVALIDATION**: an index's known range ends where
//! something else may change it.
//!
//! `fixtures/array_index_invalidation/` holds one function per case. A `bad_*`
//! function may leave its array, so neither reader may prove it; an `ok_*`
//! function stays inside, and a reader that cannot prove one is listed here by
//! name. The token reader is `array_bounds`; the source review is the
//! `FixedArrayWrite` observation of `current`. Both answers for every function
//! are pinned by `locks/array_index_invalidation.verdicts.lock`: the verdict is
//! the token reader's, and a diagnostic says what the source review left.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::array_bounds::{RefinementVerdict, analyze_c_units_array_bounds};
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::index_extent::source_observations::ObservationKind;
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_schemas::contract::ResourceContracts;

const CASES: &str = include_str!("fixtures/array_index_invalidation/cases.c");
const MACROS: &str = include_str!("fixtures/array_index_invalidation/macros.c");

/// In-bounds writes the source review does not prove. Card
/// ARRAY-INDEX-RANGE-PRECISION discharged all five remaining cases
/// (`ok_counter`, `ok_goto_cleanup`, `ok_loop_down`, `ok_unsigned_for`,
/// `ok_while_step`).
const REVIEW_UNPROVED: &[&str] = &[];

/// In-bounds accesses the token reader does not prove. Card
/// ARRAY-INDEX-RANGE-PRECISION discharged `ok_for_sum` (`8 + i`).
const TOKENS_UNPROVED: &[&str] = &[];

/// Reads past the end: the source review reports writes only.
const REVIEW_NOT_A_WRITE: &[&str] = &["bad_condition_access", "bad_declared_step"];

/// The functions of a fixture whose name starts with `prefix`.
fn cases(source: &str, prefix: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| line.strip_prefix("void "))
        .filter(|rest| rest.starts_with(prefix) && rest.contains('{'))
        .filter_map(|rest| rest.split_once('('))
        .map(|(name, _)| name.to_owned())
        .collect()
}

/// The functions the token reader leaves unproved.
fn token_reader_unproved(source: &str) -> BTreeSet<String> {
    let report = analyze_c_units_array_bounds(&[("cases.c".to_owned(), source.to_owned())]);
    report
        .diagnostics
        .iter()
        .filter(|row| row.verdict != RefinementVerdict::Safe)
        .map(|row| row.function.clone())
        .collect()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-array-index-invalidation-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every function the source review reads, with whether it leaves a
/// `FixedArrayWrite`.
fn review(source: &str) -> BTreeMap<String, bool> {
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "cases.c",
        "options",
        &ResourceContracts::default(),
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    manifest
        .functions
        .iter()
        .map(|leaf| {
            let unproved = leaf
                .source_observations
                .iter()
                .any(|row| row.kind != ObservationKind::UninitializedCallArgument);
            (leaf.function.clone(), unproved)
        })
        .collect()
}

#[test]
fn the_fixtures_are_read_whole() {
    assert_eq!(cases(CASES, "bad_").len(), 231);
    assert_eq!(cases(CASES, "ok_").len(), 32);
    assert_eq!(cases(MACROS, "bad_").len(), 8);
    assert_eq!(cases(MACROS, "ok_").len(), 2);
}

#[test]
fn the_token_reader_proves_no_changed_index() {
    for source in [CASES, MACROS] {
        let unproved = token_reader_unproved(source);
        let wrong: Vec<_> = cases(source, "bad_")
            .into_iter()
            .filter(|name| !unproved.contains(name))
            .collect();
        assert!(wrong.is_empty(), "proved Safe: {wrong:?}");
    }
}

#[test]
fn the_token_reader_keeps_every_unchanged_index() {
    for source in [CASES, MACROS] {
        let unproved = token_reader_unproved(source);
        let lost: Vec<_> = cases(source, "ok_")
            .into_iter()
            .filter(|name| unproved.contains(name) != TOKENS_UNPROVED.contains(&name.as_str()))
            .collect();
        assert!(lost.is_empty(), "changed: {lost:?}");
    }
}

#[test]
fn the_source_review_proves_no_changed_index() {
    if !clang_available() {
        return;
    }
    for source in [CASES, MACROS] {
        let rows = review(source);
        let wrong: Vec<_> = cases(source, "bad_")
            .into_iter()
            .filter(|name| !REVIEW_NOT_A_WRITE.contains(&name.as_str()))
            .filter(|name| rows.get(name) != Some(&true))
            .collect();
        assert!(wrong.is_empty(), "proved Safe or not read: {wrong:?}");
    }
}

#[test]
fn the_source_review_keeps_every_unchanged_index() {
    if !clang_available() {
        return;
    }
    let mut unproved = Vec::new();
    for source in [CASES, MACROS] {
        let rows = review(source);
        for name in cases(source, "ok_") {
            match rows.get(&name) {
                Some(false) => {}
                Some(true) => unproved.push(name),
                None => panic!("{name} is not read"),
            }
        }
    }
    unproved.sort();
    assert_eq!(unproved, REVIEW_UNPROVED);
}

/// The definition of `name`: a fixture writes each function on one line.
fn definition<'a>(source: &'a str, name: &str) -> &'a str {
    let start = format!("void {name}(");
    source
        .lines()
        .find(|line| line.starts_with(&start) && line.contains('{'))
        .unwrap()
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let no_contracts = verdict_lock::canonical_contracts_sha256(&[]);
    let mut session = verdict_lock::VerdictLockSession::new("array_index_invalidation");
    for source in [CASES, MACROS] {
        let report = analyze_c_units_array_bounds(&[("cases.c".to_owned(), source.to_owned())]);
        let reviewed = review(source);
        for name in cases(source, "bad_").union(&cases(source, "ok_")) {
            let rows: Vec<_> = report
                .diagnostics
                .iter()
                .filter(|row| row.function == *name)
                .collect();
            let verdict = if rows
                .iter()
                .any(|row| row.verdict == RefinementVerdict::Unsafe)
            {
                "Unsafe"
            } else if rows
                .iter()
                .any(|row| row.verdict != RefinementVerdict::Safe)
            {
                "Unknown"
            } else {
                "Safe"
            };
            let mut messages: Vec<_> = rows.iter().map(|row| row.reason.clone()).collect();
            if reviewed[name] {
                messages.push("source review: unproved".to_owned());
            }
            session.record(
                name,
                name,
                "none",
                &no_contracts,
                definition(source, name),
                verdict,
                messages,
            );
        }
    }
    assert_eq!(session.len(), 273);
    session.verify_or_emit(include_str!("locks/array_index_invalidation.verdicts.lock"));
}

#[test]
fn array_index_range_precision_controls() {
    let source = r#"
int cond(void);
void seti(int *p);
void setu(unsigned int *p);

void ok_const_plus_index(void) { char a[16]; int i; for (i = 0; i < 8; i++) { a[8 + i] = 0; } }
void ok_const_expr_plus_index(void) { char a[16]; int i; for (i = 0; i < 8; i++) { a[(4 + 4) + i] = 0; } }
void bad_const_plus_index_oob(void) { char a[16]; int i; for (i = 0; i < 8; i++) { a[9 + i] = 0; } }
void bad_const_plus_index_unsigned_wrap(void) { char a[16]; unsigned int u; for (u = 0; u < 8; u++) { a[(-1) + u] = 0; } }
void bad_const_plus_index_mutated(void) { char a[16]; int i; for (i = 0; i < 8; i++) { seti(&i); a[8 + i] = 0; } }

void ok_unsigned_for_step2(void) { char a[10]; unsigned int i; for (i = 2; i < 10; i += 2) { a[i - 2] = 0; } }
void bad_unsigned_for_zero_start(void) { char a[10]; unsigned int i; for (i = 0; i < 10; i++) { a[i - 1] = 0; } }
void bad_unsigned_for_wrap_uchar(void) { char a[256]; unsigned char i; for (i = 1; i <= 255; i++) { a[i - 1] = 0; } }
void bad_unsigned_for_body_write(void) { char a[10]; unsigned int i; for (i = 1; i < 10; i++) { i = 0; a[i - 1] = 0; } }
void bad_unsigned_for_addr_taken(void) { char a[10]; unsigned int i; for (i = 1; i < 10; i++) { setu(&i); a[i - 1] = 0; } }

void ok_loop_down_unsigned_gt_zero(void) { char a[10]; unsigned int i; for (i = 9; i > 0; i--) { a[i] = 0; } }
void ok_loop_down_step2(void) { char a[10]; int i; for (i = 8; i >= 0; i -= 2) { a[i] = 0; } }
void bad_loop_down_unsigned_ge_zero(void) { char a[10]; unsigned int i; for (i = 9; i >= 0; i--) { a[i] = 0; } }
void bad_loop_down_off_by_one(void) { char a[10]; int i; for (i = 10; i >= 0; i--) { a[i] = 0; } }
void bad_loop_down_neg_bound(void) { char a[10]; int i; for (i = 9; i > -2; i--) { a[i] = 0; } }
void bad_loop_down_body_write(void) { char a[10]; int i; for (i = 9; i >= 0; i--) { i = 20; a[i] = 0; } }
void bad_loop_down_volatile(void) { char a[10]; volatile int i; for (i = 9; i >= 0; i--) { a[i] = 0; } }

void ok_while_step_pre_inc(void) { char a[10]; int i = 0; while (i < 10) { ++i; } a[i - 1] = 0; }
void bad_while_step_break(void) { char a[10]; int i = 0; while (i < 10) { if (cond()) { break; } i++; } a[i - 1] = 0; }
void bad_while_step_double_inc(void) { char a[10]; int i = 0; while (i < 10) { i++; i++; } a[i - 1] = 0; }
void bad_while_step_off_by_one(void) { char a[10]; int i = 0; while (i <= 10) { i++; } a[i - 1] = 0; }
void bad_while_step_addr_taken(void) { char a[10]; int i = 0; while (i < 10) { seti(&i); i++; } a[i - 1] = 0; }

void ok_counter_post_loop(void) { char a[10]; int i; int k = 0; for (i = 0; i < 9; i++) { if (cond()) { k++; } } a[k] = 0; }
void bad_counter_pre_inc(void) { char a[10]; int i; int k = 0; for (i = 0; i < 10; i++) { k++; a[k] = 0; } }
void bad_counter_double_inc(void) { char a[10]; int i; int k = 0; for (i = 0; i < 10; i++) { a[k] = 0; k++; k++; } }
void bad_counter_mutated(void) { char a[10]; int i; int k = 0; for (i = 0; i < 10; i++) { if (cond()) { k = 50; } a[k] = 0; k++; } }
void bad_counter_addr_taken(void) { char a[10]; int i; int k = 0; for (i = 0; i < 10; i++) { seti(&k); a[k] = 0; k++; } }
void bad_counter_signed_char_wrap(void) { char a[256]; int i; signed char k = 0; for (i = 0; i < 200; i++) { a[k] = 0; k++; } }

void ok_goto_cleanup_two_gotos(void) { char a[4]; int i; int n = 0; if (cond()) { goto done; } for (i = 0; i < 4; i++) { if (cond()) { goto done; } n++; } done: for (i = 0; i < n; i++) { a[i] = 0; } }
void bad_goto_cleanup_backward(void) { char a[2]; int i; int n = 0; for (i = 0; i < 2; i++) { if (cond()) { goto done; } n++; } done: for (i = 0; i < n; i++) { a[i] = 0; } n = 50; if (cond()) { goto done; } }
void bad_goto_cleanup_unbounded_branch(void) { char a[2]; int i; int n = 0; if (cond()) { n = 50; goto done; } for (i = 0; i < 2; i++) { n++; } done: for (i = 0; i < n; i++) { a[i] = 0; } }
void bad_goto_cleanup_into_loop(void) { char a[10]; int i = 50; if (cond()) { goto inside; } for (i = 0; i < 10; i++) { inside: a[i] = 0; } }
"#;

    // Token reader: must refuse every `bad_*` and prove every `ok_*`.
    let token_unproved = token_reader_unproved(source);
    let bad_proved_by_tokens: Vec<_> = cases(source, "bad_")
        .into_iter()
        .filter(|name| !token_unproved.contains(name))
        .collect();
    assert!(
        bad_proved_by_tokens.is_empty(),
        "token reader proved bad cases Safe: {bad_proved_by_tokens:?}"
    );
    let ok_missed_by_tokens: Vec<_> = cases(source, "ok_")
        .into_iter()
        .filter(|name| token_unproved.contains(name))
        .collect();
    assert!(
        ok_missed_by_tokens.is_empty(),
        "token reader missed ok cases: {ok_missed_by_tokens:?}"
    );

    if !clang_available() {
        return;
    }
    // Source review: must refuse every `bad_*` and prove every `ok_*`.
    let rows = review(source);
    let bad_proved_by_review: Vec<_> = cases(source, "bad_")
        .into_iter()
        .filter(|name| rows.get(name) != Some(&true))
        .collect();
    assert!(
        bad_proved_by_review.is_empty(),
        "source review proved bad cases Safe or unread: {bad_proved_by_review:?}"
    );
    let ok_missed_by_review: Vec<_> = cases(source, "ok_")
        .into_iter()
        .filter(|name| rows.get(name) != Some(&false))
        .collect();
    assert!(
        ok_missed_by_review.is_empty(),
        "source review missed ok cases: {ok_missed_by_review:?}"
    );
}

#[test]
fn log_vsnprintf_ret_overrun_route_controls() {
    // Card LOG-VSNPRINTF-RET-OVERRUN-ROUTE:
    // Use `__SIZE_TYPE__` (LP64/LLP64 portable) and no hosted headers.
    let payload_300 = "X".repeat(300);
    let source = format!(
        r#"
typedef void *va_list;
int snprintf(char *s, __SIZE_TYPE__ n, const char *fmt, ...);
int vsnprintf(char *s, __SIZE_TYPE__ n, const char *fmt, va_list ap);
void va_start(va_list ap, const char *fmt);
void va_end(va_list ap);

struct cmt_ctx {{
    void (*log_cb)(const char *msg);
}};

void unsafe_log_vsnprintf_reachable(const char *fmt, ...) {{
    char buf[256];
    va_list args;
    va_start(args, fmt);
    int ret = vsnprintf(buf, 255, fmt, args);
    va_end(args);
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}

void call_unsafe_log(void) {{
    unsafe_log_vsnprintf_reachable("%s", "{payload_300}");
}}

void safe_log_vsnprintf_guarded(const char *fmt, ...) {{
    char buf[256];
    va_list args;
    va_start(args, fmt);
    int ret = vsnprintf(buf, 255, fmt, args);
    va_end(args);
    if (ret >= 0 && ret < 256) {{
        buf[ret] = '\0';
    }}
}}

void safe_log_snprintf_clamped(void) {{
    char buf[256];
    int ret = snprintf(buf, 255, "{payload_300}");
    if (ret >= 0) {{
        if (ret >= 256) {{
            ret = 255;
        }}
        buf[ret] = '\0';
    }}
}}

void unknown_cmt_log_print_nullable_cb(struct cmt_ctx *ctx, const char *fmt, ...) {{
    char buf[256];
    va_list args;
    if (!ctx->log_cb) {{
        return;
    }}
    va_start(args, fmt);
    int ret = vsnprintf(buf, 255, fmt, args);
    va_end(args);
    if (ret >= 0) {{
        buf[ret] = '\0';
    }}
}}

void call_cmt_log_print(struct cmt_ctx *ctx) {{
    unknown_cmt_log_print_nullable_cb(ctx, "%s", "{payload_300}");
}}
"#
    );

    let report = analyze_c_units_array_bounds(&[("log_vsnprintf_route.c".to_owned(), source)]);
    assert_eq!(
        report
            .function_verdicts
            .get("unsafe_log_vsnprintf_reachable"),
        Some(&RefinementVerdict::Unsafe),
        "reachable unchecked vsnprintf overrun must be Unsafe: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.function_verdicts.get("safe_log_vsnprintf_guarded"),
        Some(&RefinementVerdict::Safe),
        "guarded ret < 256 must be Safe: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report.function_verdicts.get("safe_log_snprintf_clamped"),
        Some(&RefinementVerdict::Safe),
        "clamped ret = 255 must be Safe: {:?}",
        report.diagnostics
    );
    assert_eq!(
        report
            .function_verdicts
            .get("unknown_cmt_log_print_nullable_cb"),
        Some(&RefinementVerdict::Unknown),
        "unchecked buf[ret] behind unproved/null log_cb guard must stay Unknown: {:?}",
        report.diagnostics
    );
}
