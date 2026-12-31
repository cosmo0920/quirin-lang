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

//! Card W45-REVIEW-HOLD-PREEMPTS-STATEMENT-REFUSAL — a call held for a human
//! act (a declaration awaiting review, C06.1, or withheld for a pin mismatch,
//! C06.2) never masks a reason that would stand without the hold
//! (`docs/reports/w45-review-hold-preempts-statement-refusal/README.md`).
//!
//! Before the card the held call's `Pending` refusal replaced its statement's
//! other refusal and the held call had no effect, so a function whose accepted
//! declaration would still leave it `Unknown` (or alleging a violation) was
//! published `Pending`, below its real standing. A `Pending` row is now
//! joined with every reason its function carries with the held declarations
//! in force; only a row whose sole non-`Safe` reason is the hold stays
//! `Pending`.
//!
//! **The family is held out.** A `k_*` API unrelated to every production
//! library, declared inline: no fixture file and no production contract moves.
//! `k_input_new` has the shape W47-LOOP-OWNER-INSTANCE-FLOW reported
//! (`flb_input` over a review-held `flb_input_new`), with an actual the
//! projection refuses even under the declaration; the real `flb_input` is
//! `Safe` with its declaration accepted, so it stays `Pending` (report §6).
//! Every `Safe` below is `Safe` for a synthetic declared custody
//! projection under the premises the fixture names, and every `Unsafe` is
//! provisional.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::review_standing::{
    STANDING_PREFIX, is_standing_reason, observe_second_pass_scope,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_legacy_c,
    analyze_legacy_c_translation_unit, analyze_unrestricted_c11, held_call, pin_hold,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract_revision::PinMismatchReason;
use qcore_schemas::reason::ReasonCategory;
use qcore_schemas::verdict::Verdict;

const BARE: &str = "module contract;

extern fn k_open() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn k_close(h: ptr<mut, u8>, n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};

extern fn k_input_new(config: ptr<mut, u8>, input: ptr<const, u8>, data: ptr<mut, u8>, public_only: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(config);
    ensures normal resource_borrowed(input);
    ensures normal resource_borrowed(data);
    ensures normal resource_borrowed(public_only);
    ensures normal resource_return_none();
};
";

const PRELUDE: &str = "void *k_open(void);\nvoid k_close(void *h, int n);\n\
     struct k_config;\nstruct k_ctx { struct k_config *config; struct k_ctx *next; };\n\
     void *k_input_new(struct k_config *config, const char *input, void *data, int public_only);\n";

/// Open, test, close: `Safe` under the bare contracts.
const BALANCED: &str = "void w(void) { void *h; h = k_open(); if (!h) { return; } k_close(h, 0); }";
/// Close twice: a provisional double release under the bare contracts.
const TWICE: &str =
    "void w(void) { void *h; h = k_open(); if (!h) { return; } k_close(h, 0); k_close(h, 0); }";
/// Open and forget: a provisional leak under the bare contracts.
const LEAKED: &str = "void w(void) { void *h; h = k_open(); if (!h) { return; } }";
/// The observed shape: the held call's own statement reads its first actual
/// through a pointer the projection refuses (`(*ctx)->config`; the observed
/// `ctx->config` refuses there as `indirect memory access is outside the
/// resource projection`, which a complete fixture type would admit).
const ARGUMENT_ACCESS: &str = "int w(struct k_ctx **ctx, const char *input, void *data) \
     { void *i; i = k_input_new((*ctx)->config, input, data, 1); if (!i) { return -1; } return 0; }";
/// The same call with a plain formal: nothing but the hold is open.
const PLAIN_ACTUAL: &str = "int w(struct k_config *config, const char *input, void *data) \
     { void *i; i = k_input_new(config, input, data, 1); if (!i) { return -1; } return 0; }";
/// A refusal later on the path, which the held analysis records itself.
const LATER_REFUSAL: &str = "int w(struct k_config *config, const char *input, void *data, struct k_ctx *x) \
     { void *i; i = k_input_new(config, input, data, 1); x->next->next = x; if (!i) { return -1; } return 0; }";

fn load(text: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([("k.qcore".to_owned(), text.to_owned())]))
        .expect("the fixture module loads")
}

/// `BARE` with `callee`'s whole contract awaiting review.
fn deferred(callee: &str) -> ResourceContracts {
    let marker = format!("extern fn {callee}(");
    let start = BARE.find(&marker).expect("the callee is declared");
    let requires = BARE[start..]
        .find("    requires resource_contract_v1;\n")
        .map(|offset| start + offset + "    requires resource_contract_v1;\n".len())
        .expect("the contract opens");
    let mut text = BARE.to_owned();
    text.insert_str(
        requires,
        "    requires resource_review_pending(\"under review\");\n",
    );
    let contracts = load(&text);
    assert!(contracts.pending_review().contains_key(callee), "{callee}");
    contracts
}

/// The bare environment with `callee` withheld for a pin mismatch.
fn pin_withheld(callee: &str) -> ResourceContracts {
    let mut contracts = load(BARE);
    contracts
        .withhold_for_pin_mismatch(
            callee,
            "k.qcore".into(),
            PinMismatchReason::SourceChanged,
            Some("contracts.lock".into()),
            "the audited source's sites differ from the lock".into(),
        )
        .unwrap();
    contracts
}

fn analyse(body: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    analyze_legacy_c_translation_unit(&format!("{PRELUDE}{body}"), "w", contracts)
        .expect("the fixture tokenizes")
}

fn w(summary: &LegacyProgramSummary) -> &LegacyFunctionSummary {
    summary.functions.get("w").expect("w is analysed")
}

fn descriptions(row: &LegacyFunctionSummary) -> Vec<String> {
    row.diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

fn standing(row: &LegacyFunctionSummary) -> Vec<String> {
    descriptions(row)
        .into_iter()
        .filter(|description| is_standing_reason(description))
        .collect()
}

fn held(row: &LegacyFunctionSummary) -> Vec<String> {
    descriptions(row)
        .iter()
        .filter_map(|description| {
            held_call(description)
                .or_else(|| pin_hold::held_call(description))
                .map(str::to_owned)
        })
        .collect()
}

fn no_violation(row: &LegacyFunctionSummary) -> bool {
    row.diagnostics.iter().all(|diagnostic| {
        matches!(
            diagnostic.kind,
            LegacyDiagnosticKind::Unsupported { .. } | LegacyDiagnosticKind::UnknownAlias { .. }
        )
    })
}

// ---------------------------------------------------------------------------
// Negative controls: the reasons that stand with the declaration in force.
// ---------------------------------------------------------------------------

#[test]
fn controls_with_every_declaration_in_force() {
    let bare = load(BARE);
    assert_eq!(w(&analyse(BALANCED, &bare)).status, AnalysisStatus::Safe);
    assert_eq!(
        w(&analyse(PLAIN_ACTUAL, &bare)).status,
        AnalysisStatus::Safe
    );
    assert_eq!(w(&analyse(TWICE, &bare)).status, AnalysisStatus::Unsafe);
    assert_eq!(w(&analyse(LEAKED, &bare)).status, AnalysisStatus::Unsafe);
    // The argument access and the later store refuse on their own.
    for body in [ARGUMENT_ACCESS, LATER_REFUSAL] {
        let row = analyse(body, &bare);
        assert_eq!(w(&row).status, AnalysisStatus::Unknown, "{body}");
        assert!(standing(w(&row)).is_empty());
    }
}

// ---------------------------------------------------------------------------
// The defect's shapes: each was `Pending` before the card.
// ---------------------------------------------------------------------------

#[test]
fn a_held_call_does_not_mask_its_statements_argument_refusal() {
    for contracts in [deferred("k_input_new"), pin_withheld("k_input_new")] {
        let summary = analyse(ARGUMENT_ACCESS, &contracts);
        let row = w(&summary);
        assert_eq!(row.status, AnalysisStatus::Unknown, "{:?}", row.diagnostics);
        assert_eq!(summary.status, AnalysisStatus::Unknown);
        // The held call is still named, and the refusal the bare environment
        // reports stands beside it.
        assert_eq!(held(row), ["k_input_new"]);
        let bare = analyse(ARGUMENT_ACCESS, &load(BARE));
        let expected = descriptions(w(&bare));
        assert!(!expected.is_empty());
        for description in expected {
            assert!(
                standing(row)
                    .iter()
                    .any(|standing| standing.ends_with(&description)),
                "{description} missing from {:?}",
                row.diagnostics
            );
        }
        assert!(no_violation(row));
    }
}

/// Control: a refusal of a later statement is recorded beside the held call
/// by the held analysis itself (the refused statement's writes are havocked
/// and the path goes on), so the row was `Unknown` before the card and needs
/// no standing reason. What the hold masked is its own statement's refusal
/// and what the held declaration's effect would make of the path.
#[test]
fn a_later_refusal_on_the_path_is_recorded_by_the_held_analysis() {
    for contracts in [deferred("k_input_new"), pin_withheld("k_input_new")] {
        let row = analyse(LATER_REFUSAL, &contracts);
        assert_eq!(
            w(&row).status,
            AnalysisStatus::Unknown,
            "{:?}",
            w(&row).diagnostics
        );
        assert!(standing(w(&row)).is_empty(), "{:?}", w(&row).diagnostics);
        assert_eq!(held(w(&row)), ["k_input_new"]);
    }
}

/// A violation the held declaration would allege once accepted keeps the row
/// `Unknown`, never `Pending` and never `Unsafe`: the declaration accuses
/// nothing while it is held, and accepting it would not make the row `Safe`.
#[test]
fn a_violation_the_accepted_declaration_would_allege_keeps_the_row_unknown() {
    for (body, callee) in [(TWICE, "k_close"), (LEAKED, "k_open")] {
        for contracts in [deferred(callee), pin_withheld(callee)] {
            let row = analyse(body, &contracts);
            let row = w(&row);
            assert_eq!(
                row.status,
                AnalysisStatus::Unknown,
                "{body}: {:?}",
                row.diagnostics
            );
            assert!(no_violation(row), "{body}: {:?}", row.diagnostics);
            assert!(
                standing(row)
                    .iter()
                    .any(|standing| standing.contains("candidate, not validated")),
                "{body}: {:?}",
                row.diagnostics
            );
        }
    }
}

// ---------------------------------------------------------------------------
// What stays `Pending`: a row whose only open reason is the hold.
// ---------------------------------------------------------------------------

#[test]
fn a_row_whose_only_reason_is_the_hold_stays_pending() {
    for (body, callee) in [(BALANCED, "k_close"), (PLAIN_ACTUAL, "k_input_new")] {
        for contracts in [deferred(callee), pin_withheld(callee)] {
            let summary = analyse(body, &contracts);
            let row = w(&summary);
            assert_eq!(
                row.status,
                AnalysisStatus::Pending,
                "{body}: {:?}",
                row.diagnostics
            );
            assert_eq!(summary.status, AnalysisStatus::Pending);
            assert!(standing(row).is_empty());
            assert_eq!(held(row), [callee]);
        }
    }
}

/// A unit with no `Pending` row is analysed once and published byte for byte
/// as before: the environment holding a declaration nothing here reaches, and
/// a row that is `Unknown` for its own reasons beside a held call.
#[test]
fn rows_that_are_not_pending_are_untouched() {
    let unrelated = deferred("k_input_new");
    for body in [BALANCED, TWICE, LEAKED] {
        let with_hold = analyse(body, &unrelated);
        let without = analyse(body, &load(BARE));
        assert_eq!(format!("{with_hold:?}"), format!("{without:?}"), "{body}");
    }
    // `Unknown` beside a held call already: the second analysis adds nothing.
    let unknown = "int w(struct k_config *config, const char *input, void *data, struct k_ctx *x) \
         { void *i; x->next->next = x; i = k_input_new(config, input, data, 1); return 0; }";
    let row = analyse(unknown, &deferred("k_input_new"));
    assert_eq!(w(&row).status, AnalysisStatus::Unknown);
    assert!(standing(w(&row)).is_empty(), "{:?}", w(&row).diagnostics);
}

/// The single-function entry point settles its one row the same way.
#[test]
fn the_single_function_entry_settles_the_same_way() {
    let contracts = deferred("k_input_new");
    let row = analyze_legacy_c(&format!("{PRELUDE}{ARGUMENT_ACCESS}"), "w", &contracts).unwrap();
    assert_eq!(row.status, AnalysisStatus::Unknown, "{:?}", row.diagnostics);
    assert!(!standing(&row).is_empty());
    let row = analyze_legacy_c(&format!("{PRELUDE}{PLAIN_ACTUAL}"), "w", &contracts).unwrap();
    assert_eq!(row.status, AnalysisStatus::Pending, "{:?}", row.diagnostics);
}

#[test]
fn a_standing_reason_is_never_read_as_a_held_call() {
    assert!(STANDING_PREFIX.starts_with("reason standing"));
    let row = analyse(ARGUMENT_ACCESS, &deferred("k_input_new"));
    for description in standing(w(&row)) {
        assert!(held_call(&description).is_none());
        assert!(pin_hold::held_call(&description).is_none());
        assert!(!qcore_c_gateway::legacy_c::verdict::is_held_call(
            &description
        ));
    }
}

// ---------------------------------------------------------------------------
// The production entry point: the unit verdict.
// ---------------------------------------------------------------------------

#[test]
fn the_unit_is_unknown_not_pending_through_the_production_route() {
    if qcore_c_gateway::clang_command().is_err() {
        eprintln!("skipping Clang-dependent W45-REVIEW-HOLD-PREEMPTS-STATEMENT-REFUSAL test");
        return;
    }
    let verdict = |body: &str| {
        let source = format!("{PRELUDE}{body}");
        let unit = C11TranslationUnit {
            source: &source,
            ..Default::default()
        };
        analyze_unrestricted_c11(&unit, "w", &deferred("k_input_new"))
            .unwrap()
            .verdict()
    };
    assert_eq!(verdict(ARGUMENT_ACCESS), Verdict::Unknown);
    assert_eq!(verdict(LATER_REFUSAL), Verdict::Unknown);
    assert_eq!(verdict(PLAIN_ACTUAL), Verdict::Pending);
    let source = format!("{PRELUDE}{ARGUMENT_ACCESS}");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    match analyze_unrestricted_c11(&unit, "w", &deferred("k_input_new")).unwrap() {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => assert_eq!(summary.status, AnalysisStatus::Unknown),
        other => panic!("the held unit is Unknown: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Card REVIEW-STANDING-SECOND-PASS-WHOLE-UNIT: scoped lifted-hold second pass.
// ---------------------------------------------------------------------------

/// (1) Unrelated non-Pending functions (Safe, Unknown, and their helpers) are
/// NOT derived or re-analysed in the lifted-hold second pass; their first-pass
/// rows are preserved unchanged.
#[test]
fn second_pass_skips_unrelated_non_pending_functions() {
    let source = format!(
        "{PRELUDE}\
         static void unrelated_helper(void *h) {{ k_close(h, 0); }}\n\
         void unrelated_safe(void) {{ void *h; h = k_open(); if (!h) {{ return; }} unrelated_helper(h); }}\n\
         int unrelated_unknown(struct k_ctx *x) {{ x->next->next = x; return 0; }}\n\
         int w(struct k_config *config, const char *input, void *data) \
         {{ void *i; i = k_input_new(config, input, data, 1); if (!i) {{ return -1; }} return 0; }}\n"
    );
    let contracts = deferred("k_input_new");
    let (summary, obs) = observe_second_pass_scope(|| {
        analyze_legacy_c_translation_unit(&source, "w", &contracts)
            .expect("the multi-function unit analyses")
    });
    assert_eq!(summary.functions["w"].status, AnalysisStatus::Pending);
    assert_eq!(
        summary.functions["unrelated_safe"].status,
        AnalysisStatus::Safe
    );
    assert_eq!(
        summary.functions["unrelated_unknown"].status,
        AnalysisStatus::Unknown
    );
    assert_eq!(
        obs.derivation_scope,
        BTreeSet::from(["w".to_owned()]),
        "only the Pending cone should be derived in pass 2"
    );
    assert_eq!(
        obs.analysed_rows,
        BTreeSet::from(["w".to_owned()]),
        "only the Pending cone should be analysed in pass 2"
    );
    assert!(!obs.derivation_scope.contains("unrelated_safe"));
    assert!(!obs.derivation_scope.contains("unrelated_helper"));
    assert!(!obs.derivation_scope.contains("unrelated_unknown"));

    // Control: a unit with no Pending rows runs no second pass at all.
    let (_no_pending, no_obs) = observe_second_pass_scope(|| {
        analyze_legacy_c_translation_unit(&source, "w", &load(BARE))
            .expect("the bare unit analyses")
    });
    assert!(no_obs.derivation_scope.is_empty());
    assert!(no_obs.analysed_rows.is_empty());
}

/// (2) Pending rows and their transitive callees reaching a lifted hold ARE
/// re-analysed in the second pass and produce the exact standing reason that
/// lifting the hold exposes through the helper's W4 summary, while unrelated
/// functions in the same unit are still skipped.
#[test]
fn second_pass_reanalyses_transitive_callees_of_pending_rows() {
    let source = format!(
        "{PRELUDE}\
         static void close_helper(void *h) {{ k_close(h, 0); }}\n\
         void unrelated_safe(void) {{ void *h; h = k_open(); if (!h) {{ return; }} }}\n\
         void w(void) {{ void *h; h = k_open(); if (!h) {{ return; }} close_helper(h); k_close(h, 0); }}\n"
    );
    let contracts = deferred("k_close");
    let (_summary, obs) = observe_second_pass_scope(|| {
        analyze_legacy_c_translation_unit(&source, "w", &contracts)
            .expect("the transitive-callee unit analyses")
    });
    // In pass 1, `k_close` is held so `close_helper` publishes no summary,
    // `w` calls both `close_helper` (uncontracted -> Unknown) or if `w` only
    // calls `k_close` directly and `close_helper` is `Pending`. Check both:
    // `close_helper` itself is `Pending` in pass 1 (its only open reason is
    // the held call to `k_close`), so pass 2 MUST re-analyse `close_helper`
    // and NOT `unrelated_safe`.
    assert!(obs.derivation_scope.contains("close_helper"));
    assert!(!obs.derivation_scope.contains("unrelated_safe"));

    // Now test a Pending caller whose own standing violation only appears when
    // its transitive helper `open_helper` (which calls `k_open`) is derived in
    // pass 2 alongside the lifted hold on `k_close`:
    let transitive_source = format!(
        "{PRELUDE}\
         static void *open_helper(void) {{ return k_open(); }}\n\
         static void unrelated_work(void) {{ void *h; h = k_open(); if (!h) {{ return; }} }}\n\
         void w(void) {{ void *h; h = open_helper(); if (!h) {{ return; }} k_close(h, 0); k_close(h, 0); }}\n"
    );
    let (trans_summary, trans_obs) = observe_second_pass_scope(|| {
        analyze_legacy_c_translation_unit(&transitive_source, "w", &contracts)
            .expect("the transitive unit analyses")
    });
    let row = &trans_summary.functions["w"];
    assert_eq!(row.status, AnalysisStatus::Unknown, "{:?}", row.diagnostics);
    assert!(no_violation(row), "{:?}", row.diagnostics);
    assert!(
        standing(row)
            .iter()
            .any(|description| description.contains("double release candidate, not validated")),
        "expected double-release standing reason via transitive helper: {:?}",
        row.diagnostics
    );
    assert_eq!(
        trans_obs.derivation_scope,
        BTreeSet::from(["w".to_owned(), "open_helper".to_owned()])
    );
    assert!(!trans_obs.derivation_scope.contains("unrelated_work"));
    // Parity check: the standing reasons match analysing `w` + `open_helper`
    // alone without `unrelated_work`.
    let alone_source = format!(
        "{PRELUDE}\
         static void *open_helper(void) {{ return k_open(); }}\n\
         void w(void) {{ void *h; h = open_helper(); if (!h) {{ return; }} k_close(h, 0); k_close(h, 0); }}\n"
    );
    let alone = analyze_legacy_c_translation_unit(&alone_source, "w", &contracts)
        .expect("the isolated unit analyses");
    assert_eq!(
        standing(row),
        standing(&alone.functions["w"]),
        "scoped second pass must produce byte-identical standing reasons"
    );
}

/// (3a) Mode withdrawal (`ModeGate`) is preserved fail-closed in the scoped
/// second pass: a declared callee whose body contradicts its contract when
/// the hold is lifted stays withdrawn for the Pending caller, while unrelated
/// functions are still skipped.
#[test]
fn second_pass_preserves_mode_withdrawal_fail_closed() {
    let contracts_text = format!(
        "{BARE}\n\
         extern fn bad_release(h: ptr<mut, u8>) -> unit\n\
         contract {{\n\
             requires resource_contract_v1;\n\
             ensures normal resource_released(h, nonnull);\n\
             ensures normal resource_return_none();\n\
         }};\n"
    );
    // Defer `k_close`; `bad_release` is declared as releasing `h` but its body
    // actually does nothing (only borrows `h`), so ModeGate withdraws
    // `bad_release`. `w` calls `bad_release` and held `k_close`.
    let marker = "extern fn k_input_new(";
    let start = contracts_text.find(marker).unwrap();
    let requires = contracts_text[start..]
        .find("    requires resource_contract_v1;\n")
        .map(|offset| start + offset + "    requires resource_contract_v1;\n".len())
        .unwrap();
    let mut deferred_text = contracts_text.clone();
    deferred_text.insert_str(
        requires,
        "    requires resource_review_pending(\"under review\");\n",
    );
    let contracts = load(&deferred_text);

    // Put `bad_release` under review? No: `bad_release` is declared and its
    // body contradicts its mode ONLY when `k_input_new` is lifted (in pass 1,
    // `bad_release` calls held `k_input_new`, so W4 derives no summary for
    // `bad_release` and ModeGate cannot contradict it yet; in pass 2,
    // `k_input_new` is lifted, `bad_release`'s body validates as borrowing `h`,
    // contradicting `resource_released(h)`, so ModeGate withdraws `bad_release`!).
    let source = format!(
        "{PRELUDE}\
         void bad_release(void *h) {{ void *i; i = k_input_new((struct k_config *)0, (const char *)0, h, 1); }}\n\
         void unrelated_safe(void) {{ void *h; h = k_open(); if (!h) {{ return; }} k_close(h, 0); }}\n\
         int w(struct k_config *config, const char *input, void *data) {{\n\
             void *h; void *i;\n\
             h = k_open();\n\
             if (!h) {{ return -1; }}\n\
             i = k_input_new(config, input, data, 1);\n\
             bad_release(h);\n\
             return 0;\n\
         }}\n"
    );
    let (summary, obs) = observe_second_pass_scope(|| {
        analyze_legacy_c_translation_unit(&source, "w", &contracts)
            .expect("the mode-withdrawal unit analyses")
    });
    // `w` was Pending in pass 1 (only `k_input_new` held; `bad_release` was
    // trusted because its body had a held call so W4 could not contradict it).
    // In pass 2, `bad_release` MUST be in `derivation_scope`, ModeGate MUST
    // withdraw `bad_release`, and `w` MUST settle to `Unknown` (never stay
    // `Pending`!).
    assert!(
        obs.derivation_scope.contains("bad_release"),
        "declared callee in Pending cone must be derived for ModeGate: {:?}",
        obs.derivation_scope
    );
    assert!(
        !obs.derivation_scope.contains("unrelated_safe"),
        "unrelated function must not be derived in pass 2: {:?}",
        obs.derivation_scope
    );
    let row = &summary.functions["w"];
    assert_eq!(row.status, AnalysisStatus::Unknown, "{:?}", row.diagnostics);
    assert!(
        !standing(row).is_empty(),
        "mode withdrawal in pass 2 must produce a standing reason: {:?}",
        row.diagnostics
    );
}

/// (3b) Checked-specification withdrawal (`checked_spec`) is preserved
/// fail-closed in the scoped second pass.
#[test]
fn second_pass_preserves_checked_spec_withdrawal_fail_closed() {
    let mut contracts_text = format!(
        "{BARE}\n\
         extern fn spec_helper(h: ptr<mut, u8>) -> unit\n\
         contract {{\n\
             requires resource_contract_v1;\n\
             requires resource_body_checked;\n\
             ensures normal resource_released(h, nonnull);\n\
             ensures normal resource_return_none();\n\
         }};\n"
    );
    let marker = "extern fn k_input_new(";
    let start = contracts_text.find(marker).unwrap();
    let requires = contracts_text[start..]
        .find("    requires resource_contract_v1;\n")
        .map(|offset| start + offset + "    requires resource_contract_v1;\n".len())
        .unwrap();
    contracts_text.insert_str(
        requires,
        "    requires resource_review_pending(\"under review\");\n",
    );
    let contracts = load(&contracts_text);

    // `spec_helper` claims `resource_body_checked` + `resource_released(h)`,
    // but its body does not release `h`, so `checked_spec` withdraws it.
    let source = format!(
        "{PRELUDE}\
         void spec_helper(void *h) {{ }}\n\
         void unrelated_safe(void) {{ void *h; h = k_open(); if (!h) {{ return; }} k_close(h, 0); }}\n\
         int w(struct k_config *config, const char *input, void *data) {{\n\
             void *h; void *i;\n\
             h = k_open();\n\
             if (!h) {{ return -1; }}\n\
             i = k_input_new(config, input, data, 1);\n\
             spec_helper(h);\n\
             return 0;\n\
         }}\n"
    );
    let (summary, obs) = observe_second_pass_scope(|| {
        analyze_legacy_c_translation_unit(&source, "w", &contracts)
            .expect("the checked-spec unit analyses")
    });
    assert_eq!(
        summary.functions["unrelated_safe"].status,
        AnalysisStatus::Safe
    );
    assert_ne!(summary.functions["w"].status, AnalysisStatus::Safe);
    assert_ne!(summary.functions["w"].status, AnalysisStatus::Pending);
    assert!(
        !obs.derivation_scope.contains("unrelated_safe"),
        "unrelated function must not be derived in pass 2: {:?}",
        obs.derivation_scope
    );
}

/// Card W45-HELD-UNIT-REASON-CODE-NAMES-HOLD-FIRST:
/// - a pure `Pending` unit classifies as human-resolvable;
/// - an `Unknown` unit with a standing reason beside a held call counts the
///   standing reason separately and NEVER classifies as human-resolvable;
/// - a mixed unit with one `Pending` function and one `Unknown` function is
///   `Unknown` and NEVER classifies as human-resolvable.
#[test]
fn held_unit_reason_code_is_human_resolvable_only_for_pending_units() {
    if qcore_c_gateway::clang_command().is_err() {
        eprintln!("skipping Clang-dependent W45-HELD-UNIT-REASON-CODE test");
        return;
    }

    // 1. Pure Pending unit (`PLAIN_ACTUAL`): human-resolvable reason code.
    let pure_pending = format!("{PRELUDE}{PLAIN_ACTUAL}");
    let unit = C11TranslationUnit {
        source: &pure_pending,
        ..Default::default()
    };
    for (contracts, expected_cat, expected_suffix) in [
        (
            deferred("k_input_new"),
            ReasonCategory::AwaitingHumanReview,
            ", 1 call(s) held awaiting human review",
        ),
        (
            pin_withheld("k_input_new"),
            ReasonCategory::ContractPinMismatch,
            ", 1 call(s) held for a contract pin mismatch",
        ),
    ] {
        let result = analyze_unrestricted_c11(&unit, "w", &contracts).unwrap();
        assert_eq!(result.verdict(), Verdict::Pending);
        let UnrestrictedLegacyResult::Unknown { reason, .. } = result else {
            panic!("expected Pending via Unknown variant");
        };
        assert!(reason.ends_with(expected_suffix), "{reason}");
        let cat = ReasonCategory::classify(&reason).unwrap();
        assert_eq!(cat, expected_cat);
        assert!(cat.is_human_resolvable());
    }

    // 2. Held call with a standing reason (`ARGUMENT_ACCESS`): unit is Unknown,
    // standing reason is counted apart, and reason code is NOT human-resolvable.
    let standing_unit_src = format!("{PRELUDE}{ARGUMENT_ACCESS}");
    let standing_unit = C11TranslationUnit {
        source: &standing_unit_src,
        ..Default::default()
    };
    for contracts in [deferred("k_input_new"), pin_withheld("k_input_new")] {
        let result = analyze_unrestricted_c11(&standing_unit, "w", &contracts).unwrap();
        assert_eq!(result.verdict(), Verdict::Unknown);
        let UnrestrictedLegacyResult::Unknown { reason, .. } = result else {
            panic!("expected Unknown");
        };
        assert!(reason.contains("standing reason(s)"), "{reason}");
        let cat = ReasonCategory::classify(&reason).unwrap();
        assert_eq!(cat, ReasonCategory::UnsupportedSyntax);
        assert!(!cat.is_human_resolvable());
    }

    // 3. Mixed unit: one Pending function (`w`) + one Unknown function (`u`).
    let mixed_src = format!(
        "{PRELUDE}{PLAIN_ACTUAL}\n\
         int u(struct k_ctx *x) {{\n\
             x->next->next = x;\n\
             return 0;\n\
         }}\n"
    );
    let mixed_unit = C11TranslationUnit {
        source: &mixed_src,
        ..Default::default()
    };
    for contracts in [deferred("k_input_new"), pin_withheld("k_input_new")] {
        let result = analyze_unrestricted_c11(&mixed_unit, "w", &contracts).unwrap();
        assert_eq!(result.verdict(), Verdict::Unknown);
        let UnrestrictedLegacyResult::Unknown { reason, .. } = result else {
            panic!("expected Unknown");
        };
        let cat = ReasonCategory::classify(&reason).unwrap();
        assert_eq!(cat, ReasonCategory::UnsupportedSyntax);
        assert!(!cat.is_human_resolvable());
    }
}
