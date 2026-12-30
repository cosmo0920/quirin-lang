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

//! A call held for a human act never masks a reason that would stand without
//! the hold (card **W45-REVIEW-HOLD-PREEMPTS-STATEMENT-REFUSAL**; gateway rule
//! 10i as amended, language specification §L21.2).
//!
//! # The defect
//!
//! Two rewrites hold a call for a named human act: a declaration awaiting
//! review (`review_hold`, C06.1) and a pinned declaration whose lock the
//! source does not match (`pin_hold`, C06.2). Each rewrites the callee's call
//! sites before every reader, and the statement that calls one refuses with
//! the held reason, which is `Pending`. That refusal **replaces** whatever the
//! statement would otherwise have reported (the classifier checks the hold
//! before the lexical access gate, and a statement reports one refusal), and
//! the held call has no effect, so nothing the accepted declaration would make
//! of the path (a second release, a leak) is seen either. A function whose
//! only recorded diagnostics are held calls was published `Pending`, the
//! claim that a named human act alone stands between it and `Safe`, even when
//! accepting the held declaration would leave the same statement's argument
//! refusal, or a violation, standing: a verdict below the function's real
//! standing (`Pending < Unknown`).
//! Measured in this repository's own pinned tests: `k_close(0)` held for a
//! pin mismatch (the literal actual does not match the declaration), a double
//! release and a leak held for review, and the revision-mode fixture's
//! callers of a body a re-pin as written would leave refuted.
//!
//! # The fix, and why it is here
//!
//! The hold itself stays: it is what keeps a withheld declaration from
//! discharging or accusing anything. A statement-level repair could restore
//! the statement's own refusal only by classifying its actuals with the
//! declaration in force (which actuals a borrowed position admits depends on
//! it), and it would still not see what the declaration's effect makes of
//! the rest of the path. So the reasons are
//! **re-derived**: a unit with a `Pending` row is analysed a second time under
//! [`ResourceContracts::with_human_holds_in_force`], the environment the human
//! act would produce by accepting every held declaration as written, and each
//! `Pending` row is joined with every non-`Safe` reason the same function
//! carries there ([`settle`]). A reason that would stand is recorded on the
//! row as an `Unsupported` diagnostic ([`standing_description`]), so the row
//! is `Unknown`; a validated violation there is recorded the same way, never
//! as a violation, because it rests on a declaration nobody has accepted. A
//! row whose second analysis is `Safe` keeps its `Pending`. A second analysis
//! that fails, or that has no row for the function, keeps nothing `Pending`.
//!
//! Only `Pending` rows are touched and only upward: a row is never lowered,
//! no row reaches `Safe` or `Unsafe` through this module, and a unit with no
//! `Pending` row is analysed exactly once, as before (`QCore.ReviewHoldStanding`).
//!
//! Every other hold of rule 10i (`qcore_refuted_by_body__`,
//! `qcore_abi_withdrawn__`, `qcore_mode_withdrawn__` and the literal
//! premise's `qcore_premise_unmet__`, with its `loop_owner__` and
//! `thread_sync__` marks) refuses `Unknown`, which already absorbs every
//! reason it preempts (the preempted reason is a statement refusal, itself
//! `Unknown`; a violation the withdrawn declaration would allege is not a
//! validated one while it is withdrawn), so those preemptions move
//! attribution only.
//!
//! # Premises stated, not proved
//!
//! The second analysis reads the same token stream with the holds lifted, so
//! it sees exactly the call sites the holds rewrote (the hold and its lifting
//! are decided from the stream and the environment alone). The cross-unit
//! refutation table (rule 10g) is computed from the held analysis; a held
//! declaration some other unit's body would refute once accepted is not
//! known here (`W45-REVIEW-HOLD-CROSS-UNIT-REFUTATION`).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;

use super::{
    AnalysisStatus, LegacyCError, LegacyDiagnostic, LegacyDiagnosticKind, LegacyFunctionSummary,
    Token, verdict,
};

/// The fixed opening of every standing reason's description. It is not a
/// held call's (`verdict::is_held_call` reads only the two exact held forms),
/// so a standing reason is `Unknown`.
pub const STANDING_PREFIX: &str = "reason standing beside a call held for a human act: ";

/// `true` when `description` is a standing reason this module recorded.
#[must_use]
pub fn is_standing_reason(description: &str) -> bool {
    description.starts_with(STANDING_PREFIX)
}

/// Which kind(s) of human-act hold a `Pending` row carries (card
/// **RETENTION-HOLD-RUN-SECTION**): determines how its standing reason names
/// the act that was hypothetically accepted in the second analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldScope {
    /// One or more held declarations (review hold, pin hold, or frame hold)
    /// and no held retention.
    Declaration,
    /// One or more named held retentions (`retention-undecided`) and no held
    /// declaration.
    Retention,
    /// Both a held declaration and a named held retention.
    DeclarationAndRetention,
}

impl HoldScope {
    /// The hold scope of a diagnostic slice.
    #[must_use]
    pub fn of_diagnostics(diagnostics: &[LegacyDiagnostic]) -> Self {
        let mut has_declaration = false;
        let mut has_retention = false;
        for diagnostic in diagnostics {
            if let LegacyDiagnosticKind::Unsupported { description } = &diagnostic.kind {
                if verdict::is_retention_hold(description) {
                    has_retention = true;
                } else if verdict::is_held_call(description) {
                    has_declaration = true;
                }
            }
        }
        match (has_declaration, has_retention) {
            (true, true) => Self::DeclarationAndRetention,
            (false, true) => Self::Retention,
            (true, false) | (false, false) => Self::Declaration,
        }
    }

    /// The hold scope of a `Pending` row, read from its recorded diagnostics.
    #[must_use]
    pub fn of_row(row: &LegacyFunctionSummary) -> Self {
        Self::of_diagnostics(&row.diagnostics)
    }
}

/// The description of one reason the function carries with every held
/// declaration in force.
#[must_use]
pub fn standing_description(kind: &LegacyDiagnosticKind) -> String {
    standing_description_for(kind, HoldScope::Declaration)
}

/// Card **RETENTION-HOLD-RUN-SECTION**: the description of one standing reason
/// naming the held act (`scope`) that the second analysis accepted.
#[must_use]
pub fn standing_description_for(kind: &LegacyDiagnosticKind, scope: HoldScope) -> String {
    let what = match kind {
        LegacyDiagnosticKind::Unsupported { description } => description.clone(),
        LegacyDiagnosticKind::UnknownAlias { variable } => {
            format!("unresolved alias `{variable}`")
        }
        LegacyDiagnosticKind::SummaryConflict { .. } => match scope {
            HoldScope::Declaration => {
                "a custody summary conflict with the declaration in force".to_owned()
            }
            HoldScope::Retention => {
                "a custody summary conflict with the retention review accepted".to_owned()
            }
            HoldScope::DeclarationAndRetention => {
                "a custody summary conflict with the held declaration and retention review in force"
                    .to_owned()
            }
        },
        violation => {
            let subject = match scope {
                HoldScope::Declaration => "a declaration awaiting a human act",
                HoldScope::Retention => "a retention review awaiting a human act",
                HoldScope::DeclarationAndRetention => {
                    "a declaration or retention review awaiting a human act"
                }
            };
            format!(
                "a {} candidate, not validated: it rests on {subject}",
                violation_name(violation)
            )
        }
    };
    let premise = match scope {
        HoldScope::Declaration => "with every held declaration in force as written",
        HoldScope::Retention => "with every held retention review accepted",
        HoldScope::DeclarationAndRetention => {
            "with every held declaration in force as written and every held retention review \
             accepted"
        }
    };
    format!("{STANDING_PREFIX}{premise}, this function still carries: {what}")
}

/// The description of a row whose second analysis could not be read.
#[must_use]
pub fn unavailable_description(why: &str) -> String {
    unavailable_description_for(why, HoldScope::Declaration)
}

/// Card **RETENTION-HOLD-RUN-SECTION**: the description of a row whose second
/// analysis could not be read, naming the held act (`scope`).
#[must_use]
pub fn unavailable_description_for(why: &str, scope: HoldScope) -> String {
    let premise = match scope {
        HoldScope::Declaration => "with every held declaration in force",
        HoldScope::Retention => "with every held retention review accepted",
        HoldScope::DeclarationAndRetention => {
            "with every held declaration in force and every held retention review accepted"
        }
    };
    format!(
        "{STANDING_PREFIX}the analysis {premise} produced no row for this function ({why}), so no \
         reason is known to be the hold's alone"
    )
}

fn violation_name(kind: &LegacyDiagnosticKind) -> &'static str {
    match kind {
        LegacyDiagnosticKind::Leak { .. } => "leak",
        LegacyDiagnosticKind::DoubleRelease { .. } => "double release",
        LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release after escape",
        LegacyDiagnosticKind::CustodyConflict { .. } => "custody conflict",
        LegacyDiagnosticKind::InvalidRelease { .. } => "invalid release",
        LegacyDiagnosticKind::UseAfterRelease { .. } => "use after release",
        LegacyDiagnosticKind::KindMismatchedRelease { .. } => "kind-mismatched release",
        LegacyDiagnosticKind::UseAfterClose { .. } => "use after close",
        LegacyDiagnosticKind::CountedUser { .. } => "counted-user",
        LegacyDiagnosticKind::Unsupported { .. }
        | LegacyDiagnosticKind::UnknownAlias { .. }
        | LegacyDiagnosticKind::SummaryConflict { .. } => "refusal",
    }
}

/// `true` when some row is `Pending`, the only case [`settle`] reads.
#[must_use]
pub fn any_pending<'a>(rows: impl IntoIterator<Item = &'a LegacyFunctionSummary>) -> bool {
    rows.into_iter()
        .any(|row| row.status == AnalysisStatus::Pending)
}

/// The names of the `Pending` rows that [`settle`] reads.
#[must_use]
pub(crate) fn pending_names<'a>(
    rows: impl IntoIterator<Item = (&'a String, &'a LegacyFunctionSummary)>,
) -> BTreeSet<String> {
    rows.into_iter()
        .filter(|(_, row)| row.status == AnalysisStatus::Pending)
        .map(|(name, _)| name.clone())
        .collect()
}

/// Card **REVIEW-STANDING-SECOND-PASS-WHOLE-UNIT**: diagnostic observation of
/// which functions the lifted-hold second pass derived and analysed. Empty when
/// no second pass ran.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecondPassObservation {
    /// Functions passed into the second pass's derivation / withdrawal /
    /// refutation settlement (`scope`).
    pub derivation_scope: BTreeSet<String>,
    /// Functions whose rows were analysed in the second pass (`names`).
    pub analysed_rows: BTreeSet<String>,
}

thread_local! {
    static SECOND_PASS_OBSERVER: RefCell<Option<SecondPassObservation>> =
        const { RefCell::new(None) };
}

/// Run `f` while recording the functions derived and analysed by any
/// lifted-hold second pass executed on the current thread.
pub fn observe_second_pass_scope<T>(f: impl FnOnce() -> T) -> (T, SecondPassObservation) {
    struct Guard(Option<SecondPassObservation>);
    impl Drop for Guard {
        fn drop(&mut self) {
            let prev = self.0.take();
            SECOND_PASS_OBSERVER.with(|slot| {
                *slot.borrow_mut() = prev;
            });
        }
    }
    let prev = SECOND_PASS_OBSERVER
        .with(|slot| slot.borrow_mut().replace(SecondPassObservation::default()));
    let _guard = Guard(prev);
    let result = f();
    let observed = SECOND_PASS_OBSERVER
        .with(|slot| slot.borrow_mut().take())
        .unwrap_or_default();
    (result, observed)
}

pub(crate) fn note_second_pass_scope(scope: &[String], analysed: &[String]) {
    SECOND_PASS_OBSERVER.with(|slot| {
        if let Some(observed) = slot.borrow_mut().as_mut() {
            observed.derivation_scope.extend(scope.iter().cloned());
            observed.analysed_rows.extend(analysed.iter().cloned());
        }
    });
}

/// Card **REVIEW-STANDING-SECOND-PASS-WHOLE-UNIT**: compute the fail-closed
/// subset of `full_scope` whose derivation, mode-withdrawal, checked-spec, and
/// refutation checks can influence any function in `targets` (the `Pending`
/// rows that [`settle`] reads).
///
/// Starting from `targets`, this takes the forward transitive closure over
/// every edge a function in `full_scope` can follow:
///
/// 1. every identifier token inside the function's body that names a member of
///    `full_scope` (a sound over-approximation of direct calls, rewritten
///    indirect calls, and function-pointer references);
/// 2. every callback target returned by `callback_route::callback_edges`;
/// 3. every callback designator returned by
///    `callback_route::invocation_designators`.
///
/// Fail-closed: if any target is missing from `full_scope`, or if any reached
/// function's body cannot be located or matched cleanly in `tokens`, this
/// returns `None`, instructing the caller to fall back to `full_scope`
/// unchanged.
pub(crate) fn second_pass_scope(
    tokens: &[Token],
    full_scope: &[String],
    targets: &BTreeSet<String>,
    contracts: &ResourceContracts,
) -> Option<BTreeSet<String>> {
    if targets.is_empty() {
        return Some(BTreeSet::new());
    }
    let candidates = full_scope.iter().cloned().collect::<BTreeSet<_>>();
    let mut reached = BTreeSet::new();
    let mut work = Vec::new();
    for target in targets {
        if !candidates.contains(target) {
            return None;
        }
        if reached.insert(target.clone()) {
            work.push(target.clone());
        }
    }
    while let Some(name) = work.pop() {
        let (open, _) = super::find_function_body(tokens, &name)?;
        let close = super::matching(tokens, open, "{", "}")?;
        for token in &tokens[open + 1..close] {
            if candidates.contains(&token.text) && reached.insert(token.text.clone()) {
                work.push(token.text.clone());
            }
        }
        for callee in super::callback_route::callback_edges(tokens, &name, &candidates, contracts) {
            if reached.insert(callee.clone()) {
                work.push(callee);
            }
        }
        for callee in
            super::callback_route::invocation_designators(tokens, &name, &candidates, contracts)
        {
            if reached.insert(callee.clone()) {
                work.push(callee);
            }
        }
    }
    Some(reached)
}

/// The environment of the second analysis, or `None` when nothing is held
/// for a human act.
#[must_use]
pub fn resolved_environment(contracts: &ResourceContracts) -> Option<ResourceContracts> {
    contracts.with_human_holds_in_force()
}

/// The reasons `resolved`'s row for the same function carries that the
/// `Pending` row may not stand beside: every diagnostic whose verdict is
/// above `Pending`, each as an `Unknown` standing reason.
fn standing_reasons(
    function: &str,
    resolved: &LegacyFunctionSummary,
    scope: HoldScope,
) -> Vec<LegacyDiagnostic> {
    resolved
        .diagnostics
        .iter()
        .filter(|diagnostic| {
            matches!(
                verdict::diagnostic_verdict(&diagnostic.kind),
                Verdict::Unknown | Verdict::Unsafe
            )
        })
        .map(|diagnostic| LegacyDiagnostic {
            function: function.to_owned(),
            line: diagnostic.line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: standing_description_for(&diagnostic.kind, scope),
            },
        })
        .collect()
}

/// Join every `Pending` row of `rows` with the reasons its function carries
/// in `resolved`, the analysis with every held act accepted, or with
/// one unavailable reason when that analysis failed (`Err` names why).
/// Returns `true` when some row moved. Rows that are not `Pending` are not
/// read.
pub fn settle(
    rows: &mut BTreeMap<String, LegacyFunctionSummary>,
    resolved: Result<&BTreeMap<String, LegacyFunctionSummary>, &str>,
) -> bool {
    let mut moved = false;
    for (name, row) in rows.iter_mut() {
        if row.status != AnalysisStatus::Pending {
            continue;
        }
        let scope = HoldScope::of_row(row);
        let unavailable = |why: &str| {
            vec![LegacyDiagnostic {
                function: name.clone(),
                line: 0,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: unavailable_description_for(why, scope),
                },
            }]
        };
        let added = match resolved {
            Ok(resolved) => match resolved.get(name) {
                Some(resolved_row) => standing_reasons(name, resolved_row, scope),
                None => unavailable("no analysed row"),
            },
            Err(why) => unavailable(why),
        };
        if added.is_empty() {
            continue;
        }
        row.diagnostics.extend(added);
        row.diagnostics.sort();
        row.diagnostics.dedup();
        row.status = verdict::classify(&row.diagnostics);
        moved = true;
    }
    moved
}

/// Settle the rows of one analysis: when some row is `Pending`, run
/// `analyse` under the environment with every held declaration in force
/// (parity rows muted, since the second pass repeats the first's statements
/// under other premises), passing the set of `Pending` function names so the
/// caller may scope the second pass to their forward-closed cone while
/// reusing first-pass rows outside it, and [`settle`] every `Pending` row
/// against the result. Returns `true` when some row moved. With no `Pending`
/// row nothing runs.
pub(crate) fn settle_with<F>(
    rows: &mut BTreeMap<String, LegacyFunctionSummary>,
    contracts: &ResourceContracts,
    analyse: F,
) -> bool
where
    F: FnOnce(
        &ResourceContracts,
        &BTreeSet<String>,
    ) -> Result<BTreeMap<String, LegacyFunctionSummary>, LegacyCError>,
{
    let pending = pending_names(rows.iter());
    if pending.is_empty() {
        return false;
    }
    // Card FQ-41 (rule 12t amended): a `Pending` row may stand on a named
    // retention held for a lifetime review. The second analysis then also
    // accepts that review (`retained_by::with_retention_reviews_accepted`),
    // so whatever the held retention kept unmodelled is checked as for a
    // held call. A unit with no such row is analysed exactly as before.
    let retention_held = rows.values().any(|row| {
        row.status == AnalysisStatus::Pending
            && row.diagnostics.iter().any(|diagnostic| {
                matches!(
                    &diagnostic.kind,
                    LegacyDiagnosticKind::Unsupported { description }
                        if verdict::is_retention_hold(description)
                )
            })
    });
    let resolved = match resolved_environment(contracts) {
        Some(resolved) => resolved,
        None if retention_held => contracts.clone(),
        // A `Pending` row with nothing held for a human act has no reason
        // this module can check it against: fail closed.
        None => return settle(rows, Err("nothing is held for a human act")),
    };
    // Card VERDICT-CONTRACT-DEPENDENCIES (rule 13g): no body evidence is kept
    // from an analysis whose holds are not in force.
    match crate::contract_dependencies::hypothetical(|| {
        crate::typed_access_path::without_parity_rows(|| {
            if retention_held {
                crate::retained_by::with_retention_reviews_accepted(|| analyse(&resolved, &pending))
            } else {
                analyse(&resolved, &pending)
            }
        })
    }) {
        Ok(resolved_rows) => settle(rows, Ok(&resolved_rows)),
        Err(error) => settle(rows, Err(&error.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::tokenize;

    #[test]
    fn second_pass_scope_keeps_pending_cone_and_excludes_unrelated_functions() {
        let source = "\
            void leaf_used(void) { }
            void mid_used(void) { leaf_used(); }
            void pending_root(void) { mid_used(); }
            void unrelated_leaf(void) { }
            void unrelated_root(void) { unrelated_leaf(); }
        ";
        let tokens = tokenize(source);
        let full_scope = vec![
            "leaf_used".to_owned(),
            "mid_used".to_owned(),
            "pending_root".to_owned(),
            "unrelated_leaf".to_owned(),
            "unrelated_root".to_owned(),
        ];
        let targets = BTreeSet::from(["pending_root".to_owned()]);
        let reached = second_pass_scope(
            &tokens,
            &full_scope,
            &targets,
            &ResourceContracts::default(),
        )
        .expect("well-formed bodies resolve");
        assert_eq!(
            reached,
            BTreeSet::from([
                "pending_root".to_owned(),
                "mid_used".to_owned(),
                "leaf_used".to_owned(),
            ])
        );
    }

    #[test]
    fn second_pass_scope_handles_mutual_recursion_and_function_pointer_refs() {
        let source = "\
            void take_cb(void (*cb)(void));
            void b(void);
            void cb_target(void) { }
            void a(void) { b(); }
            void b(void) { a(); take_cb(cb_target); }
            void unrelated(void) { }
        ";
        let tokens = tokenize(source);
        let full_scope = vec![
            "cb_target".to_owned(),
            "a".to_owned(),
            "b".to_owned(),
            "unrelated".to_owned(),
        ];
        let targets = BTreeSet::from(["a".to_owned()]);
        let reached = second_pass_scope(
            &tokens,
            &full_scope,
            &targets,
            &ResourceContracts::default(),
        )
        .expect("recursive cone terminates");
        assert_eq!(
            reached,
            BTreeSet::from(["a".to_owned(), "b".to_owned(), "cb_target".to_owned()])
        );
    }

    #[test]
    fn second_pass_scope_fails_closed_on_missing_target_or_malformed_body() {
        let source = "void ok(void) { }";
        let tokens = tokenize(source);
        let full_scope = vec!["ok".to_owned()];
        let missing = BTreeSet::from(["not_in_scope".to_owned()]);
        assert_eq!(
            second_pass_scope(
                &tokens,
                &full_scope,
                &missing,
                &ResourceContracts::default()
            ),
            None
        );

        let malformed = tokenize("void broken(void) { int x = 1;");
        let broken_scope = vec!["broken".to_owned()];
        let broken_target = BTreeSet::from(["broken".to_owned()]);
        assert_eq!(
            second_pass_scope(
                &malformed,
                &broken_scope,
                &broken_target,
                &ResourceContracts::default()
            ),
            None
        );
    }

    #[test]
    fn standing_wording_names_the_held_act() {
        let leak = LegacyDiagnosticKind::Leak {
            variable: "p".to_owned(),
        };
        let decl_text = standing_description_for(&leak, HoldScope::Declaration);
        assert!(is_standing_reason(&decl_text));
        assert!(decl_text.contains("with every held declaration in force as written"));
        assert!(decl_text.contains("rests on a declaration awaiting a human act"));
        assert!(!decl_text.contains("retention"));

        let ret_text = standing_description_for(&leak, HoldScope::Retention);
        assert!(is_standing_reason(&ret_text));
        assert!(ret_text.contains("with every held retention review accepted"));
        assert!(ret_text.contains("rests on a retention review awaiting a human act"));
        assert!(!ret_text.contains("held declaration"));

        let both_text = standing_description_for(&leak, HoldScope::DeclarationAndRetention);
        assert!(is_standing_reason(&both_text));
        assert!(both_text.contains("held declaration in force as written"));
        assert!(both_text.contains("held retention review accepted"));
        assert!(both_text.contains("declaration or retention review awaiting a human act"));

        let unavail_ret = unavailable_description_for("no analysed row", HoldScope::Retention);
        assert!(is_standing_reason(&unavail_ret));
        assert!(unavail_ret.contains("with every held retention review accepted"));
        assert!(!unavail_ret.contains("held declaration"));

        // None of the standing descriptions is read as a held call.
        for text in [&decl_text, &ret_text, &both_text, &unavail_ret] {
            assert!(!verdict::is_held_call(text), "{text}");
            assert!(!verdict::is_retention_hold(text), "{text}");
        }
    }

    #[test]
    fn hold_scope_of_diagnostics_distinguishes_declaration_retention_and_both() {
        let diags = |descriptions: &[String]| {
            descriptions
                .iter()
                .map(|description| LegacyDiagnostic {
                    function: "f".to_owned(),
                    line: 1,
                    kind: LegacyDiagnosticKind::Unsupported {
                        description: description.clone(),
                    },
                })
                .collect::<Vec<_>>()
        };
        let decl = super::super::hold_description("k_close");
        let ret = crate::retained_by::undecided_description("r_keep", "src", "state");

        assert_eq!(
            HoldScope::of_diagnostics(&diags(std::slice::from_ref(&decl))),
            HoldScope::Declaration
        );
        assert_eq!(
            HoldScope::of_diagnostics(&diags(std::slice::from_ref(&ret))),
            HoldScope::Retention
        );
        assert_eq!(
            HoldScope::of_diagnostics(&diags(&[decl, ret])),
            HoldScope::DeclarationAndRetention
        );
    }
}
