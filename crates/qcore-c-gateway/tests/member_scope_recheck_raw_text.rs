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

//! Card `MEMBER-SCOPE-RECHECK-RAW-TEXT` conformance tests.
//!
//! Verifies the exact premise boundary between raw-text token absence and
//! preprocessed-text token absence for `member-facts-scope.json` exclusions
//! (gateway rule 12n, `QCore.MemberScopeRecheckRawText`):
//!
//! - Negative fail-closed controls (must never certify `Safe`):
//!   1. Macro `##` token pasting (`PASTE(handle, _s)` / `PASTE(err, _cb)`)
//!      hides closure tokens from raw text, but preprocessing reveals them and
//!      reading the unit brings its uncontracted `rogue` store into
//!      `RunMemberFacts`, keeping `use_err` non-`Safe` (`Unknown`).
//!   2. C translation phase-2 backslash-newline splicing (`hand\\\nle_s` /
//!      `err\\\n_cb`) hides closure tokens from a naive unspliced raw scan,
//!      but preprocessing reveals them and brings `rogue` into
//!      `RunMemberFacts`, keeping `use_err` non-`Safe` (`Unknown`).
//!   3. An unverified / unreadable excluded unit (dropped exclusion whose `-E`
//!      fails, recorded in `RunMemberFacts::unread`) opens every member,
//!      keeping `use_err` non-`Safe` (`Unknown`).
//!   4. Absent `RunMemberFacts` (`None`) stays fail-closed (`Unknown`, never
//!      `Safe`).
//! - Positive controls (must certify `Safe` with certificate recheck):
//!   5. A silent unit that names no closure token in raw or preprocessed text
//!   (no `##` pasting, no absent headers) preserves the closed empty
//!   closure and certifies `Safe` with a rechecked certificate.
//!   6. A unit storing only a contracted callback (`safe_err_cb`) via `##`
//!   pasting closes `handle_s.conf.err_cb` over `{"safe_err_cb"}` once
//!   preprocessed and read, certifying `Safe` with a rechecked certificate.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`/`unsigned long`, no `typedef enum`, and no hosted
//! `#include`. Synthetic test contracts use the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_c_gateway::callback_member_closure::{MemberFacts, closure_tokens, read_unit};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, UnrestrictedLegacyResult, check_legacy_safety_certificate,
    preprocess_unrestricted_c11,
};
use qcore_c_gateway::member_run_facts::{RunMemberFacts, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent MEMBER-SCOPE-RECHECK-RAW-TEXT test: {reason}");
            false
        }
    }
}

const CONTRACTS_QV: &str = "\
module contract;

extern fn serve_err(rk: ptr<mut, u8>, len: usize) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(rk);
    ensures normal resource_borrowed(len);
    ensures normal resource_callback_member_invoked(rk, handle_s.conf.err_cb, rk);
    ensures normal resource_return_none();
};

extern fn safe_err_cb(rk: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(rk);
    ensures normal resource_return_none();
};
";

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both Linux
// LP64 and Windows LLP64 without hosted headers, and no `typedef enum` is used.
const RECORDS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef void log_fn(void *);
struct conf_s { log_fn *log_cb; log_fn *err_cb; int level; };
struct handle_s { int kind; struct conf_s conf; };
void serve_err(struct handle_s *rk, size_t len);
void safe_err_cb(void *rk);
";

const USE_UNIT: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef void log_fn(void *);
struct conf_s { log_fn *log_cb; log_fn *err_cb; int level; };
struct handle_s { int kind; struct conf_s conf; };
void serve_err(struct handle_s *rk, size_t len);
void safe_err_cb(void *rk);

void use_err(struct handle_s *h, size_t n) {
    serve_err(h, n);
}
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_scope_recheck_raw_text.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("member_scope_recheck_raw_text.qv loads")
}

/// Extract standalone ASCII C identifiers from raw text without splicing or
/// preprocessing, modelling a naive raw-text token scan.
fn naive_raw_identifiers(text: &str) -> BTreeSet<String> {
    let bytes = text.as_bytes();
    let mut out = BTreeSet::new();
    let mut at = 0;
    while at < bytes.len() {
        let b = bytes[at];
        if b == b'_' || b.is_ascii_alphabetic() {
            let start = at;
            while at < bytes.len() && (bytes[at] == b'_' || bytes[at].is_ascii_alphanumeric()) {
                at += 1;
            }
            out.insert(text[start..at].to_owned());
        } else if b.is_ascii_digit() {
            while at < bytes.len() && (bytes[at] == b'_' || bytes[at].is_ascii_alphanumeric()) {
                at += 1;
            }
        } else {
            at += 1;
        }
    }
    out
}

fn read_c_unit_facts(source: &str) -> (String, MemberFacts) {
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let preprocessed = preprocess_unrestricted_c11(&unit)
        .unwrap_or_else(|error| panic!("Clang preprocessing failed: {error:?}\n{source}"));
    let facts = read_unit(&preprocessed, &unit)
        .unwrap_or_else(|error| panic!("member fact read failed: {error}\n{source}"));
    (preprocessed, facts)
}

fn analyze_use_err(facts: Option<Arc<RunMemberFacts>>) -> UnrestrictedLegacyResult {
    let unit = C11TranslationUnit {
        source: USE_UNIT,
        ..Default::default()
    };
    scoped(facts, || {
        let result = verdict_lock::analyze_recorded_c11(&unit, "use_err", &contracts(), "")
            .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}"));
        if let UnrestrictedLegacyResult::Safe(certificate) = &result {
            check_legacy_safety_certificate(certificate)
                .expect("Safe result must carry a certificate that rechecks");
        }
        result
    })
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn macro_token_pasting_hidden_from_raw_text_is_revealed_by_preprocessing_and_blocks_safe() {
    if !clang_available() {
        return;
    }

    let (_, use_facts) = read_c_unit_facts(USE_UNIT);
    let aside_paste = "\
#define PASTE(a, b) a##b
typedef void log_fn(void *);
struct PASTE(conf, _s) { log_fn *log_cb; log_fn *PASTE(err, _cb); int level; };
struct PASTE(handle, _s) { int kind; struct PASTE(conf, _s) conf; };
void rogue(void *);
void arm(struct PASTE(handle, _s) *h) {
    h->conf.PASTE(err, _cb) = rogue;
}
";
    // Raw text names neither `handle_s` nor `err_cb` directly.
    let raw_ids = naive_raw_identifiers(aside_paste);
    assert!(!raw_ids.contains("handle_s"), "{raw_ids:?}");
    assert!(!raw_ids.contains("err_cb"), "{raw_ids:?}");

    // Preprocessing reveals both tokens and reading the unit captures `rogue`.
    let (preprocessed, paste_facts) = read_c_unit_facts(aside_paste);
    let pre_ids = naive_raw_identifiers(&preprocessed);
    assert!(pre_ids.contains("handle_s"), "{pre_ids:?}");
    assert!(pre_ids.contains("err_cb"), "{pre_ids:?}");

    let run = Arc::new(RunMemberFacts::new(
        vec![use_facts, paste_facts],
        BTreeMap::new(),
    ));
    assert_eq!(
        run.closure("handle_s.conf.err_cb"),
        Ok(BTreeSet::from(["rogue".to_owned()]))
    );
    let result = analyze_use_err(Some(run));
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncontracted rogue callback stored via ## pasting must never certify Safe, got {result:?}"
    );
}

#[test]
fn phase_two_line_splice_hidden_from_naive_raw_scan_is_revealed_and_blocks_safe() {
    if !clang_available() {
        return;
    }

    let (_, use_facts) = read_c_unit_facts(USE_UNIT);
    let aside_splice = "\
typedef void log_fn(void *);
struct conf_s { log_fn *log_cb; log_fn *err\\\n_cb; int level; };
struct hand\\\nle_s { int kind; struct conf_s conf; };
void rogue(void *);
void arm(struct hand\\\nle_s *h) {
    h->conf.err\\\n_cb = rogue;
}
";
    // A naive unspliced raw scan misses both `handle_s` and `err_cb`.
    let naive_ids = naive_raw_identifiers(aside_splice);
    assert!(!naive_ids.contains("handle_s"), "{naive_ids:?}");
    assert!(!naive_ids.contains("err_cb"), "{naive_ids:?}");

    let (preprocessed, splice_facts) = read_c_unit_facts(aside_splice);
    let pre_ids = naive_raw_identifiers(&preprocessed);
    assert!(pre_ids.contains("handle_s"), "{pre_ids:?}");
    assert!(pre_ids.contains("err_cb"), "{pre_ids:?}");

    let run = Arc::new(RunMemberFacts::new(
        vec![use_facts, splice_facts],
        BTreeMap::new(),
    ));
    assert_eq!(
        run.closure("handle_s.conf.err_cb"),
        Ok(BTreeSet::from(["rogue".to_owned()]))
    );
    let result = analyze_use_err(Some(run));
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncontracted rogue callback stored via phase-2 line splicing must never certify Safe, got {result:?}"
    );
}

#[test]
fn unreadable_dropped_exclusion_opens_every_member_and_stays_unknown() {
    if !clang_available() {
        return;
    }

    let (_, use_facts) = read_c_unit_facts(USE_UNIT);
    let run = Arc::new(RunMemberFacts::new(
        vec![use_facts],
        BTreeMap::from([(
            "extra/excluded_absent_header.c".to_owned(),
            "its preprocessing failed: absent_generated.h not found".to_owned(),
        )]),
    ));
    assert!(
        run.closure("handle_s.conf.err_cb").is_err(),
        "unread dropped exclusion must open every member"
    );
    let result = analyze_use_err(Some(run));
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "open closure from unreadable dropped exclusion must stay non-Safe, got {result:?}"
    );
}

#[test]
fn absent_run_member_facts_stays_fail_closed_unknown() {
    if !clang_available() {
        return;
    }

    let result = analyze_use_err(None);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "absent RunMemberFacts must never certify Safe for member invocation, got {result:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn silent_excluded_unit_without_synthesis_preserves_closed_empty_closure_and_certifies_safe() {
    if !clang_available() {
        return;
    }

    let (_, use_facts) = read_c_unit_facts(USE_UNIT);
    let tokens = closure_tokens(&[&use_facts], "handle_s.conf.err_cb");
    assert!(tokens.contains("handle_s"), "{tokens:?}");
    assert!(tokens.contains("conf_s"), "{tokens:?}");

    let silent_aside = "\
typedef __SIZE_TYPE__ aside_sz_t;
aside_sz_t aside_count(aside_sz_t n) {
    return n + 1;
}
";
    let (preprocessed, aside_facts) = read_c_unit_facts(silent_aside);
    let raw_ids = naive_raw_identifiers(silent_aside);
    let pre_ids = naive_raw_identifiers(&preprocessed);
    assert!(
        tokens.is_disjoint(&raw_ids) && tokens.is_disjoint(&pre_ids),
        "silent unit must name no closure token in raw or preprocessed text"
    );

    // Skipping the silent unit vs reading it yields the exact same closed empty
    // closure and certifies Safe with certificate recheck.
    let skipped_run = Arc::new(RunMemberFacts::new(
        vec![use_facts.clone()],
        BTreeMap::new(),
    ));
    let read_run = Arc::new(RunMemberFacts::new(
        vec![use_facts, aside_facts],
        BTreeMap::new(),
    ));
    assert_eq!(
        skipped_run.closure("handle_s.conf.err_cb"),
        Ok(BTreeSet::new())
    );
    assert_eq!(
        read_run.closure("handle_s.conf.err_cb"),
        Ok(BTreeSet::new())
    );
    assert!(
        matches!(
            analyze_use_err(Some(skipped_run)),
            UnrestrictedLegacyResult::Safe(_)
        ),
        "closed empty run set with silent unit skipped must certify Safe"
    );
    assert!(
        matches!(
            analyze_use_err(Some(read_run)),
            UnrestrictedLegacyResult::Safe(_)
        ),
        "closed empty run set with silent unit read must certify Safe"
    );
}

#[test]
fn macro_pasted_contracted_callback_store_closes_member_and_certifies_safe() {
    if !clang_available() {
        return;
    }

    let (_, use_facts) = read_c_unit_facts(USE_UNIT);
    let aside_contracted_paste = format!(
        "{RECORDS}\n\
         #define PASTE(a, b) a##b\n\
         void arm_safe(struct PASTE(handle, _s) *h) {{\n\
         \th->conf.PASTE(err, _cb) = safe_err_cb;\n\
         }}\n"
    );
    let (_, paste_facts) = read_c_unit_facts(&aside_contracted_paste);
    let run = Arc::new(RunMemberFacts::new(
        vec![use_facts, paste_facts],
        BTreeMap::new(),
    ));
    assert_eq!(
        run.closure("handle_s.conf.err_cb"),
        Ok(BTreeSet::from(["safe_err_cb".to_owned()]))
    );
    let result = analyze_use_err(Some(run));
    assert!(
        matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "contracted callback stored via ## pasting must certify Safe once read, got {result:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/member_scope_recheck_raw_text.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("member_scope_recheck_raw_text","use_err","member_scope_recheck_raw_text",&verdict_lock::canonical_contracts_sha256(&[("member_scope_recheck_raw_text.qv", CONTRACTS_QV)]),&[("macro_token_pasting_hidden_from_raw_text_is_revealed_by_preprocessing_and_blocks_safe", macro_token_pasting_hidden_from_raw_text_is_revealed_by_preprocessing_and_blocks_safe as fn()),("phase_two_line_splice_hidden_from_naive_raw_scan_is_revealed_and_blocks_safe", phase_two_line_splice_hidden_from_naive_raw_scan_is_revealed_and_blocks_safe as fn()),("unreadable_dropped_exclusion_opens_every_member_and_stays_unknown", unreadable_dropped_exclusion_opens_every_member_and_stays_unknown as fn()),("absent_run_member_facts_stays_fail_closed_unknown", absent_run_member_facts_stays_fail_closed_unknown as fn()),("silent_excluded_unit_without_synthesis_preserves_closed_empty_closure_and_certifies_safe", silent_excluded_unit_without_synthesis_preserves_closed_empty_closure_and_certifies_safe as fn()),("macro_pasted_contracted_callback_store_closes_member_and_certifies_safe", macro_pasted_contracted_callback_store_closes_member_and_certifies_safe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/member_scope_recheck_raw_text.verdicts.lock"
    ));
}
