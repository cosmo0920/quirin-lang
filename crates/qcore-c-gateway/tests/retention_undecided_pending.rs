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

//! Card FQ-41 (follow-up `RETENTION-UNDECIDED-PENDING`, gateway rule 12t
//! amended in place; contract specification §C04.14).
//!
//! USER DECISION 2026-10-05 (verbatim, §C04.14): the caller "must establish
//! that `P`'s object outlives the holder (or the holder is reset or destroyed
//! first), otherwise Pending or Unknown, never Safe". A call-site refusal of a
//! retention that names both the retained object and the holder is held for
//! one named act, a review that the holder does not outlive the object, and
//! is `Pending`; every other retention refusal stays `Unknown`, and the join
//! keeps any other `Unknown` leaf, and any violation, above it. A `Pending`
//! row is checked against the analysis with the review accepted
//! (`legacy_review_standing`): a reason that would stand there makes it
//! `Unknown`.
//!
//! The declarations are CALLEE-RETENTION-CLASS1's synthetic `r_*` fixtures
//! (`fixtures/contracts/retained_by.qv`).

#[path = "support/decision_vectors.rs"]
mod decision_vectors;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::verdict::{diagnostic_verdict, is_held_call, is_retention_hold};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11,
};
use qcore_c_gateway::retained_by::{
    exit_description, named_undecided_retention, poisoned_exit_description,
    released_while_held_description, undecided_description,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::verdict::Verdict;

const PRELUDE: &str = "\
struct st { const char *base; int n; };
void *r_alloc(__SIZE_TYPE__ n); void r_free(void *p);
int r_keep(struct st *state, const char *src); void r_reset(struct st *state);
void r_global(const char *value);
void opaque(void);
";

const SOURCE: &str = "\
int formal_holder(struct st *state, const char *src) { return r_keep(state, src); }
void global_holder(const char *value) { r_global(value); }
int two_holds(struct st *a, struct st *b, const char *src) { r_keep(a, src); return r_keep(b, src); }
int hold_beside_unknown(struct st *state, const char *src) { opaque(); return r_keep(state, src); }
struct st *tracked_holder_escapes(const char *src) { struct st *h = r_alloc(16); if (!h) return 0; r_keep(h, src); return h; }
int hold_masks_a_leak(struct st *state, const char *src) { char *b = r_alloc(4); if (!b) return 0; return r_keep(state, src); }
int violation_beside_hold(struct st *state, const char *src) { char *b = r_alloc(4); if (!b) return 0; r_free(b); r_free(b); return r_keep(state, src); }
void frame_holder_decided(const char *src) { struct st s; r_keep(&s, src); r_reset(&s); }
void literal_in_global(void) { r_global(\"static\"); }
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent retention-undecided-pending test: {reason}");
            false
        }
    }
}

const CONTRACTS: &str = include_str!("fixtures/contracts/retained_by.qv");

fn text() -> String {
    format!("{PRELUDE}\n{SOURCE}\n")
}

/// `(status, every diagnostic as a lock key)` of every row of the fixture
/// unit.
fn rows() -> BTreeMap<String, (AnalysisStatus, Vec<String>)> {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "retained_by.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load");
    let text = text();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "formal_holder",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            let mut keys = row
                .diagnostics
                .iter()
                .map(|diagnostic| match &diagnostic.kind {
                    LegacyDiagnosticKind::Unsupported { description } => {
                        format!("unsupported:{description}")
                    }
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>();
            keys.sort();
            keys.dedup();
            (name.clone(), (row.status, keys))
        })
        .collect()
}

/// The refusal of each form `QCore.RetentionUndecidedPending.Form` names.
fn form_description(form: &str) -> String {
    match form {
        "callSiteNamed" => undecided_description("r_keep", "src", "state"),
        "callSiteUnreadRetained" => undecided_description("r_keep", "?", "state"),
        "callSiteUnreadHolder" => undecided_description("r_keep", "src", "?"),
        "exitHolder" => exit_description("src"),
        "exitPoisoned" => poisoned_exit_description("src"),
        "releasedWhileHeld" => released_while_held_description("src"),
        "overwrite" => "call to `r_keep` overwrites `state->base`, which is not a member path \
                        of an unrebound formal this body holds no custody of \
                        (retention-undecided)"
            .to_owned(),
        "callSiteDescriptor" => {
            qcore_c_gateway::retained_by::descriptor_undecided_description("r_keep", "fd", "state")
        }
        "callSiteDescriptorUnreadRetained" => {
            qcore_c_gateway::retained_by::descriptor_undecided_description("r_keep", "?", "state")
        }
        "callSiteDescriptorUnreadHolder" => {
            qcore_c_gateway::retained_by::descriptor_undecided_description("r_keep", "fd", "?")
        }
        other => panic!("unknown Form `{other}`"),
    }
}

/// Single-source binding of `QCore.RetentionUndecidedPending.isHold`: each
/// form's refusal is a hold exactly when the vectors say, and its verdict is
/// `Pending` for a hold and `Unknown` otherwise.
#[test]
fn form_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/retention_undecided_pending.vectors.json"
    ));
    let mut harness = vf.harness();
    harness.assert_table(
        "form",
        |row| {
            let description = form_description(row.str("form"));
            let hold = is_retention_hold(&description);
            let verdict = diagnostic_verdict(&LegacyDiagnosticKind::Unsupported {
                description: description.clone(),
            });
            assert_eq!(hold, is_held_call(&description), "{description}");
            assert_eq!(
                verdict,
                if hold {
                    Verdict::Pending
                } else {
                    Verdict::Unknown
                },
                "{description}"
            );
            hold
        },
        |row| row.expected_bool(),
    );
    harness.finish();
}

/// The parser reads only the exact named call-site form.
#[test]
fn only_the_exact_named_form_is_read() {
    let named = undecided_description("r_keep", "& c - > event", "loop");
    assert_eq!(
        named_undecided_retention(&named),
        Some(("r_keep", "& c - > event", "loop"))
    );
    let named_descriptor =
        qcore_c_gateway::retained_by::descriptor_undecided_description("d_keep_fd", "fd", "state");
    assert_eq!(
        named_undecided_retention(&named_descriptor),
        Some(("d_keep_fd", "fd", "state"))
    );
    for text in [
        format!("{named} (and more)"),
        format!("unsupported:{named}"),
        named.replace("(retention-undecided)", "(retention-released-while-held)"),
        undecided_description("r_keep", "", "loop"),
        undecided_description("r_keep", "a`b", "loop"),
        undecided_description("", "p", "loop"),
        format!("{named_descriptor} (and more)"),
        qcore_c_gateway::retained_by::descriptor_undecided_description("d_keep_fd", "?", "state"),
        qcore_c_gateway::retained_by::descriptor_undecided_description("d_keep_fd", "fd", "?"),
        qcore_c_gateway::retained_by::descriptor_undecided_description("d_keep_fd", "", "state"),
        qcore_c_gateway::retained_by::descriptor_undecided_description("d_keep_fd", "a`b", "state"),
        qcore_c_gateway::retained_by::descriptor_undecided_description("", "fd", "state"),
    ] {
        assert_eq!(named_undecided_retention(&text), None, "{text}");
    }
}

/// A function whose only open leaves are named holds is `Pending`; a
/// decided retention stays `Safe`.
#[test]
fn a_function_held_only_for_the_review_is_pending() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in ["formal_holder", "global_holder", "two_holds"] {
        let (status, keys) = &rows[name];
        assert_eq!(*status, AnalysisStatus::Pending, "{name}: {keys:?}");
        assert!(
            keys.iter().all(|key| key
                .strip_prefix("unsupported:")
                .is_some_and(is_retention_hold)),
            "{name}: {keys:?}"
        );
    }
    for name in ["frame_holder_decided", "literal_in_global"] {
        let (status, keys) = &rows[name];
        assert_eq!(*status, AnalysisStatus::Safe, "{name}: {keys:?}");
    }
}

/// Any other open leaf keeps the row `Unknown`, a violation keeps it
/// `Unsafe`, and a reason the review would leave standing (a leak the held
/// call kept unmodelled) makes it `Unknown`.
#[test]
fn every_other_reason_stays_above_pending() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "hold_beside_unknown",
        "tracked_holder_escapes",
        "hold_masks_a_leak",
    ] {
        let (status, keys) = &rows[name];
        assert_eq!(*status, AnalysisStatus::Unknown, "{name}: {keys:?}");
    }
    let (status, keys) = &rows["violation_beside_hold"];
    assert_eq!(*status, AnalysisStatus::Unsafe, "{keys:?}");
    // The review standing reason names the leak the accepted review exposes.
    let (_, keys) = &rows["hold_masks_a_leak"];
    assert!(
        keys.iter()
            .any(|key| key.contains("reason standing beside a call held for a human act")),
        "{keys:?}"
    );
}

/// The fixture rows' verdicts, pinned by
/// `locks/retention_undecided_pending.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("retained_by.qcore", CONTRACTS)]);
    let text = text();
    let mut session = verdict_lock::VerdictLockSession::new("retention_undecided_pending");
    for (name, (status, keys)) in rows() {
        let verdict = match status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            name.clone(),
            name,
            "retained_by",
            &contracts_sha,
            &text,
            verdict,
            keys,
        );
    }
    session.verify_or_emit(include_str!(
        "locks/retention_undecided_pending.verdicts.lock"
    ));
}

/// Card **RETENTION-DESCRIPTOR-UNDECIDED-PENDING**: a named undecided
/// descriptor retention (FQ-34) is held for a lifetime review (`Pending`,
/// never `Safe`), while the review-standing pass accepts the descriptor review
/// so a masked leak becomes `Unknown`, any other `Unknown` leaf or exit
/// refusal stays `Unknown`, a violation stays `Unsafe`, and a decided frame
/// holder stays `Safe`.
#[test]
fn a_named_descriptor_retention_is_pending_and_checked_for_standing_reasons() {
    if !clang_available() {
        return;
    }
    const DESCRIPTOR_CONTRACTS: &str = include_str!("fixtures/contracts/retained_descriptor.qv");
    const DESCRIPTOR_SOURCE: &str = "\
struct st { int fd; };
void *d_alloc(__SIZE_TYPE__ n); void d_free(void *p);
int d_open(const char *path); int d_close(int fd);
int d_keep_fd(struct st *state, int fd); void d_global_fd(int fd);
void d_reset(struct st *state);
void opaque(void);

int fd_formal_holder(struct st *state, int fd) { return d_keep_fd(state, fd); }
void fd_global_holder(int fd) { d_global_fd(fd); }
void fd_constant_zero(void) { struct st s; d_keep_fd(&s, 0); d_reset(&s); }
int fd_two_holds(struct st *a, struct st *b, int fd) { d_keep_fd(a, fd); return d_keep_fd(b, fd); }
int fd_hold_beside_unknown(struct st *state, int fd) { opaque(); return d_keep_fd(state, fd); }
int fd_hold_masks_a_leak(struct st *state, int fd) { int leaked = d_open(\"x\"); if (leaked < 0) return 0; return d_keep_fd(state, fd); }
int fd_violation_beside_hold(struct st *state, int fd) { int dup = d_open(\"x\"); if (dup < 0) return 0; d_close(dup); d_close(dup); return d_keep_fd(state, fd); }
struct st *fd_tracked_holder_escapes(int fd) { struct st *h = d_alloc(8); if (!h) return 0; d_keep_fd(h, fd); return h; }
void fd_frame_holder_decided(int fd) { struct st s; d_keep_fd(&s, fd); d_reset(&s); }
";
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "retained_descriptor.qcore".to_owned(),
        DESCRIPTOR_CONTRACTS.to_owned(),
    )]))
    .expect("the descriptor fixture contracts load");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: DESCRIPTOR_SOURCE,
            ..Default::default()
        },
        "fd_formal_holder",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("descriptor fixture rejected by Clang: {error:?}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    let row_status_and_keys = |name: &str| {
        let row = &summary.functions[name];
        let keys: Vec<String> = row
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => {
                    format!("unsupported:{description}")
                }
                other => format!("{other:?}"),
            })
            .collect();
        (row.status, keys)
    };

    for name in [
        "fd_formal_holder",
        "fd_global_holder",
        "fd_constant_zero",
        "fd_two_holds",
    ] {
        let (status, keys) = row_status_and_keys(name);
        assert_eq!(status, AnalysisStatus::Pending, "{name}: {keys:?}");
        assert!(
            keys.iter().all(|key| key
                .strip_prefix("unsupported:")
                .is_some_and(is_retention_hold)),
            "{name}: {keys:?}"
        );
    }
    for name in [
        "fd_hold_beside_unknown",
        "fd_hold_masks_a_leak",
        "fd_tracked_holder_escapes",
    ] {
        let (status, keys) = row_status_and_keys(name);
        assert_eq!(status, AnalysisStatus::Unknown, "{name}: {keys:?}");
    }
    let (_, leak_keys) = row_status_and_keys("fd_hold_masks_a_leak");
    assert!(
        leak_keys
            .iter()
            .any(|key| key.contains("reason standing beside a call held for a human act")),
        "{leak_keys:?}"
    );
    let (violation_status, violation_keys) = row_status_and_keys("fd_violation_beside_hold");
    assert_eq!(
        violation_status,
        AnalysisStatus::Unsafe,
        "{violation_keys:?}"
    );
    let (decided_status, decided_keys) = row_status_and_keys("fd_frame_holder_decided");
    assert_eq!(decided_status, AnalysisStatus::Safe, "{decided_keys:?}");
}
