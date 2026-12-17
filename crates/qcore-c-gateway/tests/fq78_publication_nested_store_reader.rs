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

//! Card FQ-78 (follow-up `W47-PUBLICATION-NESTED-STORE-READER`, gateway rule
//! 10 amended): the continued-access publication reader reads every
//! continued-access store of the body through rule 10o's token reader, not
//! only a statement that starts with its destination
//! (`docs/reports/fq-78-w47-publication-nested-store-reader/README.md`).
//!
//! Every body below was measured at the base `892c0d37b` before the reader
//! changed (`docs/reports/fq-78-w47-publication-nested-store-reader/artifacts/`
//! `base-outcomes.txt` and `tip-outcomes.txt`); the `BASE:` comment of each
//! control records that answer. No control is `Safe` at the base or at the
//! tip, and no verdict head moves: the record only acts at a statement already
//! refused, where the refused-escape rule had already withdrawn the residual
//! claim. What moves is the diagnostic vector (the publication is named, and
//! its poisoning adds refusals). Outcomes print with `--nocapture` as
//! `OUTCOME` lines.
//!
//! The fixtures reuse card C02-P's generic `b_*` API, as
//! `publication_custody.rs` does; no name in them can matter.

use std::collections::BTreeMap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = include_str!("fixtures/contracts/c02p_generic.qv");
/// Card `CTWIN-RESIDUALS` needs a declared **`Out`** position, which the `b_*`
/// surface has none of; BORROW-RESIDUALS' `y_*` surface supplies one and is
/// equally synthetic and equally unrelated to any library.
const OUT_CONTRACTS: &str = include_str!("fixtures/contracts/borrow_residuals.qv");

/// C02-P's declarations, verbatim, so every generic gateway family shares one
/// surface.
const DECLARATIONS: &str = "\
struct b_ctx; struct b_pool; struct b_handle; struct b_other; \
struct b_storage { int state; struct b_ctx *cio; struct b_pool *stream; }; \
struct b_instance { int flags; struct b_storage *storage; }; \
struct b_handle *b_open(struct b_ctx *cio, struct b_pool *stream, int flags); \
void b_close(struct b_handle *h); \
int b_probe(void *h); \
int b_write(struct b_handle *h, int n); \
void b_adopt(void *p); \
void b_release(void *p); \
struct b_storage *b_pick(struct b_instance *in); \
void *y_take(int n); \
void y_release(void *p); \
void y_fill(void **destination);";

fn contracts() -> qcore_c_gateway::legacy_c::ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("c02p_generic.qcore".to_owned(), CONTRACTS.to_owned()),
        (
            "borrow_residuals.qcore".to_owned(),
            OUT_CONTRACTS.to_owned(),
        ),
    ]))
    .expect("the generic contract fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent FQ-78 test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS} {body}");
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

fn entry(summary: &LegacyProgramSummary) -> &LegacyFunctionSummary {
    summary.functions.get("w").expect("missing function `w`")
}

/// The **complete** ordered diagnostic vector, rendered as short keys.
///
/// An `Unsupported` keeps enough of its description to separate this card's
/// refusal from the pre-existing ones, because several tests below assert that
/// a shape keeps the diagnostic it already had rather than gaining this one.
fn vector(summary: &LegacyFunctionSummary) -> Vec<String> {
    let mut keys = summary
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
                match description.strip_prefix("publication of a tracked resource into the ") {
                    Some(rest) => format!(
                        "publication:{}",
                        rest.trim_start_matches("static-storage object `")
                            .split('`')
                            .next()
                            .unwrap_or_default()
                    ),
                    None => format!("unsupported:{description}"),
                }
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    keys
}

/// The **complete** verdict of one body, as a comparable string: this is what
/// the `CT-CTWIN-SYNC` invariance assertions compare.
fn verdict(body: &str) -> (String, Vec<String>) {
    let result = analyze(body);
    let head = match &result {
        UnrestrictedLegacyResult::Safe(_) => "safe".to_owned(),
        UnrestrictedLegacyResult::Unsafe(_) => "unsafe".to_owned(),
        UnrestrictedLegacyResult::Unknown { reason, .. } => format!("unknown: {reason}"),
    };
    (head, vector(entry(program(&result))))
}

const REG: &str = "struct b_reg { struct b_handle *slot; int a; }; struct b_reg g_reg; \
                   struct b_reg *g_ptr; struct b_handle *g_arr[4]; ";
const OPEN: &str =
    "void w(int n) { struct b_handle *h; int x; h = b_open(0,0,n); if (!h) { return; } ";

/// The outcome of `OPEN STORE TAIL }`, printed as one `OUTCOME` line.
fn outcome(label: &str, store: &str, tail: &str) -> (String, Vec<String>) {
    let body = format!("{REG}{OPEN}{store}{tail} }}");
    let (head, keys) = verdict(&body);
    let head = head.split(':').next().unwrap_or_default().to_owned();
    println!("OUTCOME {label} => {head} {keys:?}");
    (head, keys)
}

fn keys(expected: &[&str]) -> Vec<String> {
    expected.iter().map(|key| (*key).to_owned()).collect()
}

const INDIRECT: &str = "unsupported:indirect memory access is outside the resource projection";
const NULLABLE: &str = "unsupported:nullable resource `h` used by a non-null contract";

/// BASE: `unknown`, no `publication` key: both arms store `h` into a
/// file-scope object through an unbraced `if`/`else` body, which the statement
/// reading (a statement must start with its destination) did not read. The
/// residual `leak` was already withdrawn there by card W44-LEAK-PIN-AUDIT's
/// refused-escape rule (the refused store hands `h` on), so no verdict moves.
/// TIP: `unknown`, the publication named.
#[test]
fn an_unbraced_publication_is_named() {
    if !clang_available() {
        return;
    }
    for (label, store, expected) in [
        (
            "if-else-both",
            "if (n) g_reg.slot = h; else g_ptr->slot = h;",
            keys(&["publication:g_reg", INDIRECT]),
        ),
        (
            "if-else-multiline",
            "if (n)\n g_reg.slot = h;\n else\n g_ptr->slot = h;",
            keys(&["publication:g_ptr", "publication:g_reg", INDIRECT]),
        ),
        (
            "if-else-index",
            "if (n) g_arr[0] = h; else g_arr[1] = h;",
            keys(&["publication:g_arr", INDIRECT]),
        ),
    ] {
        let (head, got) = outcome(label, store, "");
        assert_eq!(head, "unknown", "{label}");
        assert_eq!(got, expected, "{label}");
    }
}

/// BASE: no `publication` key (the store was not read) and no `leak` (the
/// refused-escape rule of card W44-LEAK-PIN-AUDIT already withdrew it, or the
/// refused condition poisoned it). TIP: the same verdict head, now naming the
/// publication. Released, each also gains the poisoning's nullable refusal or
/// `unknown_alias:h`, never a `Safe`.
#[test]
fn every_nested_spelling_is_read_as_a_publication() {
    if !clang_available() {
        return;
    }
    for (label, store) in [
        ("cond", "if ((g_reg.slot = h) != 0) { x = 1; }"),
        ("while", "while ((g_reg.slot = h) == 0) { x = 1; }"),
        ("comma-later", "x = 0, g_reg.slot = h;"),
        ("value-of", "x = ((g_reg.slot = h) != 0);"),
        ("ternary", "x = n ? ((g_reg.slot = h), 1) : 0;"),
        ("paren-base", "(g_reg).slot = h;"),
        ("paren-base-arrow", "(g_ptr)->slot = h;"),
        ("cast-base", "((struct b_reg *)g_ptr)->slot = h;"),
        ("label", "goto out; out: g_reg.slot = h;"),
        ("do", "do g_reg.slot = h; while (0);"),
    ] {
        for tail in ["", " b_close(h);"] {
            let label = format!("{label}{}", if tail.is_empty() { "" } else { "+release" });
            let (head, got) = outcome(&label, store, tail);
            assert_eq!(head, "unknown", "{label}: {got:?}");
            assert!(
                got.iter().any(|key| key.starts_with("publication:")),
                "{label}: {got:?}"
            );
            assert!(!got.contains(&"leak".to_owned()), "{label}: {got:?}");
        }
    }
}

/// A **real** leak stays: `if (n) g_reg.slot = h;` publishes on one arm only,
/// and the `n == 0` path never releases `h`. BASE and TIP: `unsafe` with
/// `leak`; the tip also names the publication on the arm that publishes. The
/// record withdraws the claim on the identity it stores, not the path that
/// stores nothing.
#[test]
fn a_one_armed_publication_keeps_the_other_arms_leak() {
    if !clang_available() {
        return;
    }
    for (label, store) in [
        ("if-nobrace", "if (n) g_reg.slot = h;"),
        ("else-nobrace", "if (n) x = 1; else g_reg.slot = h;"),
        ("if-nobrace-arrow", "if (n) g_ptr->slot = h;"),
    ] {
        let (head, got) = outcome(label, store, "");
        assert_eq!(head, "unsafe", "{label}: {got:?}");
        assert!(got.contains(&"leak".to_owned()), "{label}: {got:?}");
        assert!(
            got.iter().any(|key| key.starts_with("publication:")),
            "{label}: {got:?}"
        );
    }
}

/// The destination half is load-bearing: the same unbraced store into a local
/// aggregate publishes nothing. BASE and TIP alike.
#[test]
fn a_nested_store_into_a_local_aggregate_publishes_nothing() {
    if !clang_available() {
        return;
    }
    let (head, got) = outcome(
        "local-if-else",
        "struct b_reg loc; if (n) loc.slot = h; else loc.a = 1;",
        "",
    );
    assert_eq!(head, "unsafe", "{got:?}");
    assert_eq!(got, keys(&["leak", INDIRECT]));
    let (head, got) = outcome(
        "local-if-else+release",
        "struct b_reg loc; if (n) loc.slot = h; else loc.a = 1;",
        " b_close(h);",
    );
    assert_eq!(head, "unknown", "{got:?}");
    assert_eq!(got, keys(&[INDIRECT]));
}

/// Every pre-existing statement-first spelling keeps its answer exactly.
#[test]
fn a_statement_first_store_keeps_its_answer() {
    if !clang_available() {
        return;
    }
    let (head, got) = outcome("plain", "g_reg.slot = h;", "");
    assert_eq!(head, "unknown");
    assert_eq!(got, keys(&["publication:g_reg", INDIRECT]));
    let (head, got) = outcome("plain+release", "g_reg.slot = h;", " b_close(h);");
    assert_eq!(head, "unknown");
    assert_eq!(
        got,
        keys(&["publication:g_reg", "unknown_alias:h", INDIRECT])
    );
}

/// The released unbraced spelling: BASE `unknown` with the indirect-access
/// refusal alone; TIP `unknown` with the publication, the poisoning's
/// `unknown_alias:h` and its nullable refusal. Never `Safe`.
#[test]
fn a_released_nested_publication_never_certifies() {
    if !clang_available() {
        return;
    }
    let (head, got) = outcome(
        "if-else-both+release",
        "if (n) g_reg.slot = h; else g_ptr->slot = h;",
        " b_close(h);",
    );
    assert_eq!(head, "unknown");
    assert_eq!(
        got,
        keys(&["publication:g_reg", "unknown_alias:h", INDIRECT, NULLABLE])
    );
}

/// Every control body, `(id, store, tail)`, pinned in the suite's verdict lock.
const CASES: &[(&str, &str, &str)] = &[
    ("plain", "g_reg.slot = h;", ""),
    ("plain_release", "g_reg.slot = h;", " b_close(h);"),
    (
        "if_else_both",
        "if (n) g_reg.slot = h; else g_ptr->slot = h;",
        "",
    ),
    (
        "if_else_both_release",
        "if (n) g_reg.slot = h; else g_ptr->slot = h;",
        " b_close(h);",
    ),
    (
        "if_else_multiline",
        "if (n)\n g_reg.slot = h;\n else\n g_ptr->slot = h;",
        "",
    ),
    (
        "if_else_index",
        "if (n) g_arr[0] = h; else g_arr[1] = h;",
        "",
    ),
    ("if_nobrace", "if (n) g_reg.slot = h;", ""),
    ("else_nobrace", "if (n) x = 1; else g_reg.slot = h;", ""),
    ("if_nobrace_arrow", "if (n) g_ptr->slot = h;", ""),
    (
        "local_if_else",
        "struct b_reg loc; if (n) loc.slot = h; else loc.a = 1;",
        "",
    ),
    (
        "local_if_else_release",
        "struct b_reg loc; if (n) loc.slot = h; else loc.a = 1;",
        " b_close(h);",
    ),
    ("cond", "if ((g_reg.slot = h) != 0) { x = 1; }", ""),
    (
        "cond_release",
        "if ((g_reg.slot = h) != 0) { x = 1; }",
        " b_close(h);",
    ),
    ("while", "while ((g_reg.slot = h) == 0) { x = 1; }", ""),
    (
        "while_release",
        "while ((g_reg.slot = h) == 0) { x = 1; }",
        " b_close(h);",
    ),
    ("comma_later", "x = 0, g_reg.slot = h;", ""),
    (
        "comma_later_release",
        "x = 0, g_reg.slot = h;",
        " b_close(h);",
    ),
    ("value_of", "x = ((g_reg.slot = h) != 0);", ""),
    (
        "value_of_release",
        "x = ((g_reg.slot = h) != 0);",
        " b_close(h);",
    ),
    ("ternary", "x = n ? ((g_reg.slot = h), 1) : 0;", ""),
    (
        "ternary_release",
        "x = n ? ((g_reg.slot = h), 1) : 0;",
        " b_close(h);",
    ),
    ("paren_base", "(g_reg).slot = h;", ""),
    ("paren_base_release", "(g_reg).slot = h;", " b_close(h);"),
    ("paren_base_arrow", "(g_ptr)->slot = h;", ""),
    (
        "paren_base_arrow_release",
        "(g_ptr)->slot = h;",
        " b_close(h);",
    ),
    ("cast_base", "((struct b_reg *)g_ptr)->slot = h;", ""),
    (
        "cast_base_release",
        "((struct b_reg *)g_ptr)->slot = h;",
        " b_close(h);",
    ),
    ("label", "goto out; out: g_reg.slot = h;", ""),
    (
        "label_release",
        "goto out; out: g_reg.slot = h;",
        " b_close(h);",
    ),
    ("do", "do g_reg.slot = h; while (0);", ""),
    (
        "do_release",
        "do g_reg.slot = h; while (0);",
        " b_close(h);",
    ),
];

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("c02p_generic.qcore", CONTRACTS),
        ("borrow_residuals.qcore", OUT_CONTRACTS),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("fq78_publication_nested_store_reader");
    for (id, store, tail) in CASES {
        let source = format!("{DECLARATIONS} {REG}{OPEN}{store}{tail} }}");
        let result = analyze(&format!("{REG}{OPEN}{store}{tail} }}"));
        let w = entry(program(&result));
        let status: AnalysisStatus = w.status;
        assert_ne!(status, AnalysisStatus::Safe, "{id}");
        session.record(
            *id,
            "w",
            "c02p_generic+borrow_residuals",
            &contracts_sha,
            &source,
            format!("{status:?}"),
            vector(w),
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!(
        "locks/fq78_publication_nested_store_reader.verdicts.lock"
    ));
}
