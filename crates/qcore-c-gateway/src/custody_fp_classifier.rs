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

//! Cycle 19 custody false-positive classification and fail-closed `Unsafe -> Unknown`
//! downgrade pass.
//!
//! # Hard invariants (verified in `proof/QCore/CustodyFpClassifier.lean`)
//!
//! 1. **Fail-closed only.** This pass NEVER promotes `Unknown` or `Pending` to
//!    `Safe`, and NEVER promotes `Unsafe` to `Safe` or `Pending`. The only
//!    permitted verdict transition is `Unsafe -> Unknown` when a reported
//!    `Leak` rests on unvalidated evidence.
//! 2. **Release-site `UnknownAlias` downgrade.** When a function reports
//!    `UnknownAlias` at a resource-release site (`release_line`) strictly before
//!    a `Leak` diagnostic (`release_line < leak.line`), the analyzer cannot
//!    prove a reachable leak because the unresolved release may have discharged
//!    the obligation. Downgrading that `Leak` to an `Unsupported` diagnostic
//!    (while preserving the `UnknownAlias` leaf) keeps the row `Unknown` and
//!    eliminates false-positive `Unsafe` accusations (Fluent Bit N14, N15, N23,
//!    N24) without touching true positives whose leaks precede or lack any
//!    release-site `UnknownAlias` (Fluent Bit N1–N11, including N8).
//! 3. **Unmapped exit-line downgrade.** A `Leak` diagnostic at `line == 0`
//!    with no known source exit has no validated location and is downgraded
//!    from `Unsafe` to `Unknown`. The CFG builder also gives line 0 to the one
//!    exit at a body's closing brace: a function that ends without a `return`
//!    leaves there, so a leak at that exit is located and stays `Unsafe`
//!    ([`ZeroLine::ClosingBrace`]). Invariant 2 compares source lines and does
//!    not reach that exit: a leak there beside a refused release of another
//!    object is an independent one.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::legacy_c::{LegacyCfgNode, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction};

/// Structured false-positive / defect mechanism tags from the Cycle 19
/// Fluent Bit custody evaluation ledger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CustodyFpMechanism {
    /// M1: Intrusive-container ownership (`mk_list_add` / `mk_list_del`, embedded node).
    M1IntrusiveContainer,
    /// M2: Handle != base pointer (e.g. `sds_alloc` returning `head->buf`, sbuffer out-param).
    M2HandleNotBase,
    /// M3: Shadow flag guards ownership state (e.g. `conf_created`, `extra_keys`).
    M3ShadowFlag,
    /// M4: Allocator failure leaves original block owned (`realloc` failure semantics).
    M4AllocatorFailure,
    /// M7: SDS growth consumes input only on success (`flb_sds_cat` / `flb_sds_increase`).
    M7SdsGrowth,
    /// M8: Ownership flag read after `memset` zeroed the enclosing object (true-positive trap).
    M8ResetBeforeFlagRead,
    /// Unresolved alias (`UnknownAlias`) fired at a release site before a reported `Leak`.
    UnknownAliasAtRelease,
    /// Unmapped preprocessed exit location (`line == 0`) on a reported `Leak`.
    UnmappedExitLine,
    /// Companion `CustodyConflict` when a constructor both returns and links an object.
    ReturnAndContainerCustodyConflict,
    /// Unestablished `no-return` call (`no-return contract of ... not established at this call`)
    /// preceded a `DoubleRelease`, `UseAfterRelease`, or `ReleaseAfterEscape` diagnostic,
    /// fabricating a fallthrough path past a terminating call (C-19).
    UnestablishedNoreturn,
    /// Uncontracted store through `*out` preceded a `DoubleRelease` or `UseAfterRelease`.
    UncontractedOutParamStore,
}

impl CustodyFpMechanism {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::M1IntrusiveContainer => "M1-intrusive-container",
            Self::M2HandleNotBase => "M2-handle-not-base",
            Self::M3ShadowFlag => "M3-shadow-flag",
            Self::M4AllocatorFailure => "M4-allocator-failure",
            Self::M7SdsGrowth => "M7-sds-growth",
            Self::M8ResetBeforeFlagRead => "M8-reset-before-flag-read",
            Self::UnknownAliasAtRelease => "unknown-alias-at-release",
            Self::UnmappedExitLine => "unmapped-exit-line",
            Self::ReturnAndContainerCustodyConflict => "return-and-container-custody-conflict",
            Self::UnestablishedNoreturn => "unestablished-noreturn",
            Self::UncontractedOutParamStore => "uncontracted-out-param-store",
        }
    }
}

impl fmt::Display for CustodyFpMechanism {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// What line 0 means for the leaks of one function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZeroLine {
    /// The reached exit at the body's closing brace, and nothing else.
    ClosingBrace,
    /// No known source location.
    Unmapped,
}

impl ZeroLine {
    /// Read from the CFG: the closing-brace exit is the exit `NoOp` node the
    /// builder places at line 0. Any other instruction at line 0, or a
    /// closing brace no path reaches, leaves the line unmapped.
    #[must_use]
    pub fn of(nodes: &[LegacyCfgNode], reached: impl Fn(usize) -> bool) -> Self {
        let mut closing_brace = false;
        for (id, node) in nodes.iter().enumerate() {
            if node.line != 0 || !reached(id) {
                continue;
            }
            if !matches!(node.instruction, LegacyInstruction::NoOp) {
                return Self::Unmapped;
            }
            closing_brace |= node.is_exit;
        }
        if closing_brace {
            Self::ClosingBrace
        } else {
            Self::Unmapped
        }
    }
}

/// One downgraded `Leak` record produced by [`downgrade_unvalidated_unsafe`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DowngradedDiagnostic {
    pub function: String,
    pub line: usize,
    pub acquisition_line: usize,
    pub mechanism: CustodyFpMechanism,
    pub release_alias_line: Option<usize>,
}

/// Summary returned by [`downgrade_unvalidated_unsafe`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FpDowngradeReport {
    pub downgraded: Vec<DowngradedDiagnostic>,
}

impl FpDowngradeReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.downgraded.is_empty()
    }
}

/// Whether an `Unsupported` diagnostic description records a store through an
/// indirect pointer (`*...`) without an out-parameter contract.
#[must_use]
pub fn is_uncontracted_out_param_store(description: &str) -> bool {
    description.ends_with("without an out-parameter contract")
        && (description.starts_with("store through `*")
            || description.starts_with("store through *")
            || description.contains("stored through `*"))
}

/// Pure predicate matching `QCore.OutParamOverwriteLoopFp.shouldDowngradeOutParamViolation`:
/// a `DoubleRelease` or `UseAfterRelease` at `violation_line` is downgraded from
/// `Unsafe` to `Unknown` iff the function carries an `Unsupported` uncontracted
/// out-parameter store at some line `store_line <= violation_line` (with
/// `store_line > 0`). Never applies to `Leak` or `ReleaseAfterEscape`.
#[must_use]
pub fn out_param_violation_downgrade_reason(
    violation_line: usize,
    uncontracted_out_param_store_lines: &BTreeSet<usize>,
) -> Option<(CustodyFpMechanism, Option<usize>)> {
    if violation_line == 0 {
        return None;
    }
    let prior_store_line = uncontracted_out_param_store_lines
        .iter()
        .copied()
        .rfind(|&sline| sline > 0 && sline <= violation_line)?;
    Some((
        CustodyFpMechanism::UncontractedOutParamStore,
        Some(prior_store_line),
    ))
}

/// Pure predicate matching `QCore.CustodyFpClassifier.shouldDowngradeLeak` and
/// `QCore.OutParamOverwriteLoopFp.shouldDowngradeLoopLeak`:
/// a `Leak` at `leak_line` (acquired at `acquisition_line`) is downgraded from
/// `Unsafe` to `Unknown` iff
/// - `leak_line == 0` and line 0 is not the closing-brace exit, OR
/// - an `UnknownAlias` was recorded at a release site on some earlier line
///   `release_line < leak_line` (with `release_line > 0`) AND the function
///   already carries an `UnknownAlias` diagnostic leaf, OR
/// - the leak is a loop-back-edge leak (`acquisition_line > leak_line`) AND the
///   function already carries an `UnknownAlias` diagnostic leaf alongside at
///   least one release-site `UnknownAlias` (`release_line > 0`).
#[must_use]
pub fn leak_downgrade_reason(
    leak_line: usize,
    acquisition_line: usize,
    zero_line: ZeroLine,
    release_unknown_alias_lines: &BTreeSet<usize>,
    has_unknown_alias_leaf: bool,
) -> Option<(CustodyFpMechanism, Option<usize>)> {
    if leak_line == 0 {
        return match zero_line {
            ZeroLine::ClosingBrace => None,
            ZeroLine::Unmapped => Some((CustodyFpMechanism::UnmappedExitLine, None)),
        };
    }
    if !has_unknown_alias_leaf {
        return None;
    }
    if let Some(prior_release_line) = release_unknown_alias_lines
        .iter()
        .copied()
        .rfind(|&rline| rline > 0 && rline < leak_line)
    {
        return Some((
            CustodyFpMechanism::UnknownAliasAtRelease,
            Some(prior_release_line),
        ));
    }
    if acquisition_line > leak_line
        && let Some(release_line) = release_unknown_alias_lines
            .iter()
            .copied()
            .find(|&rline| rline > 0)
    {
        return Some((
            CustodyFpMechanism::UnknownAliasAtRelease,
            Some(release_line),
        ));
    }
    None
}

/// Downgrade unvalidated `Leak`, `DoubleRelease`, and `UseAfterRelease`
/// diagnostics in `diagnostics` from `Unsafe` to `Unknown` (`Unsupported`),
/// preserving every `UnknownAlias` and `Unsupported` leaf and never promoting
/// any row to `Safe` or `Pending`.
pub fn downgrade_unvalidated_unsafe(
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
    zero_line: ZeroLine,
    release_unknown_alias_lines: &BTreeSet<usize>,
) -> FpDowngradeReport {
    let has_unknown_alias_leaf = diagnostics
        .iter()
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::UnknownAlias { .. }));
    let uncontracted_out_param_store_lines: BTreeSet<usize> = diagnostics
        .iter()
        .filter_map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description }
                if d.line > 0 && is_uncontracted_out_param_store(description) =>
            {
                Some(d.line)
            }
            _ => None,
        })
        .collect();

    let mut to_remove = Vec::new();
    let mut to_insert = Vec::new();
    let mut downgraded = Vec::new();

    for diag in diagnostics.iter() {
        match diag.kind {
            LegacyDiagnosticKind::Leak { acquisition_line } => {
                let Some((mechanism, release_alias_line)) = leak_downgrade_reason(
                    diag.line,
                    acquisition_line,
                    zero_line,
                    release_unknown_alias_lines,
                    has_unknown_alias_leaf,
                ) else {
                    continue;
                };
                let description = match (mechanism, release_alias_line) {
                    (CustodyFpMechanism::UnmappedExitLine, _) => format!(
                        "fp-downgrade({}): leak candidate (acquired line {}) has no mapped source exit line (line 0)",
                        mechanism.code(),
                        acquisition_line,
                    ),
                    (CustodyFpMechanism::UnknownAliasAtRelease, Some(rline)) => format!(
                        "fp-downgrade({}): leak candidate (acquired line {}) follows unresolved alias at release site line {}",
                        mechanism.code(),
                        acquisition_line,
                        rline,
                    ),
                    (other, _) => format!(
                        "fp-downgrade({}): leak candidate (acquired line {}) is unvalidated",
                        other.code(),
                        acquisition_line,
                    ),
                };
                to_remove.push(diag.clone());
                to_insert.push(LegacyDiagnostic {
                    function: diag.function.clone(),
                    line: diag.line,
                    kind: LegacyDiagnosticKind::Unsupported { description },
                });
                downgraded.push(DowngradedDiagnostic {
                    function: diag.function.clone(),
                    line: diag.line,
                    acquisition_line,
                    mechanism,
                    release_alias_line,
                });
            }
            LegacyDiagnosticKind::DoubleRelease { acquisition_line }
            | LegacyDiagnosticKind::UseAfterRelease { acquisition_line } => {
                let Some((mechanism, store_line)) = out_param_violation_downgrade_reason(
                    diag.line,
                    &uncontracted_out_param_store_lines,
                ) else {
                    continue;
                };
                let kind_label = match diag.kind {
                    LegacyDiagnosticKind::DoubleRelease { .. } => "double-release",
                    LegacyDiagnosticKind::UseAfterRelease { .. } => "use-after-release",
                    _ => unreachable!(),
                };
                let description = match store_line {
                    Some(sline) => format!(
                        "fp-downgrade({}): {kind_label} candidate (acquired line {}) follows uncontracted out-parameter store at line {sline}",
                        mechanism.code(),
                        acquisition_line,
                    ),
                    None => format!(
                        "fp-downgrade({}): {kind_label} candidate (acquired line {}) follows uncontracted out-parameter store",
                        mechanism.code(),
                        acquisition_line,
                    ),
                };
                to_remove.push(diag.clone());
                to_insert.push(LegacyDiagnostic {
                    function: diag.function.clone(),
                    line: diag.line,
                    kind: LegacyDiagnosticKind::Unsupported { description },
                });
                downgraded.push(DowngradedDiagnostic {
                    function: diag.function.clone(),
                    line: diag.line,
                    acquisition_line,
                    mechanism,
                    release_alias_line: store_line,
                });
            }
            _ => {}
        }
    }

    for diag in to_remove {
        diagnostics.remove(&diag);
    }
    for diag in to_insert {
        diagnostics.insert(diag);
    }

    let noreturn_report = downgrade_unestablished_noreturn(diagnostics);
    downgraded.extend(noreturn_report.downgraded);

    FpDowngradeReport { downgraded }
}

/// Pure predicate matching `QCore.UnestablishedNoreturnFp.shouldDowngradePostNoreturn`:
/// returns the latest unestablished no-return call line `nr_line` with
/// `0 < nr_line < diag_line`, if any.
#[must_use]
pub fn unestablished_noreturn_downgrade_reason(
    diag_line: usize,
    unestablished_noreturn_lines: &BTreeSet<usize>,
) -> Option<usize> {
    unestablished_noreturn_lines
        .iter()
        .copied()
        .rfind(|&nr_line| nr_line > 0 && nr_line < diag_line)
}

/// Downgrade `DoubleRelease`, `UseAfterRelease`, and `ReleaseAfterEscape`
/// diagnostics that occur strictly after an unestablished `no-return` call
/// (`no-return contract of \`...\` not established at this call` at
/// `noreturn_line > 0` with `noreturn_line < diag.line`) from `Unsafe` to
/// `Unknown` (`Unsupported`), preserving all `Unsupported` leaves and never
/// downgrading `Leak` or promoting any verdict to `Safe` or `Pending`.
///
/// Verified in `proof/QCore/UnestablishedNoreturnFp.lean`.
pub fn downgrade_unestablished_noreturn(
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> FpDowngradeReport {
    let unestablished_noreturn_lines: BTreeSet<usize> = diagnostics
        .iter()
        .filter_map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description }
                if d.line > 0
                    && crate::call_exits::is_unestablished_no_return_description(description) =>
            {
                Some(d.line)
            }
            _ => None,
        })
        .collect();

    if unestablished_noreturn_lines.is_empty() {
        return FpDowngradeReport::default();
    }

    let mut to_remove = Vec::new();
    let mut to_insert = Vec::new();
    let mut downgraded = Vec::new();

    for diag in diagnostics.iter() {
        let (label, acquisition_line) = match diag.kind {
            LegacyDiagnosticKind::DoubleRelease { acquisition_line } => {
                ("double-release", acquisition_line)
            }
            LegacyDiagnosticKind::UseAfterRelease { acquisition_line } => {
                ("use-after-release", acquisition_line)
            }
            LegacyDiagnosticKind::ReleaseAfterEscape { acquisition_line } => {
                ("release-after-escape", acquisition_line)
            }
            _ => continue,
        };
        let Some(nr_line) =
            unestablished_noreturn_downgrade_reason(diag.line, &unestablished_noreturn_lines)
        else {
            continue;
        };
        let description = format!(
            "fp-downgrade({}): {} candidate (acquired line {}) follows unestablished no-return call at line {}",
            CustodyFpMechanism::UnestablishedNoreturn.code(),
            label,
            acquisition_line,
            nr_line,
        );
        to_remove.push(diag.clone());
        to_insert.push(LegacyDiagnostic {
            function: diag.function.clone(),
            line: diag.line,
            kind: LegacyDiagnosticKind::Unsupported { description },
        });
        downgraded.push(DowngradedDiagnostic {
            function: diag.function.clone(),
            line: diag.line,
            acquisition_line,
            mechanism: CustodyFpMechanism::UnestablishedNoreturn,
            release_alias_line: None,
        });
    }

    for diag in to_remove {
        diagnostics.remove(&diag);
    }
    for diag in to_insert {
        diagnostics.insert(diag);
    }

    FpDowngradeReport { downgraded }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::{AnalysisStatus, verdict};

    fn make_leak(function: &str, line: usize, acquisition_line: usize) -> LegacyDiagnostic {
        LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Leak { acquisition_line },
        }
    }

    fn make_unknown_alias(function: &str, line: usize, variable: &str) -> LegacyDiagnostic {
        LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: variable.to_owned(),
            },
        }
    }

    #[test]
    fn downgrades_n14_n15_n23_n24_release_site_unknown_alias_leaks_to_unknown() {
        // N24 object_to_sds shape: UnknownAlias at release line 20267 before Leak at line 20268.
        let mut diags = BTreeSet::from([
            make_unknown_alias("object_to_sds", 20267, "value"),
            make_leak("object_to_sds", 20268, 20235),
            make_leak("object_to_sds", 20268, 20238),
        ]);
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        let release_lines = BTreeSet::from([20267]);
        let report = downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &release_lines);
        assert_eq!(report.downgraded.len(), 2);
        assert!(
            report
                .downgraded
                .iter()
                .all(|d| d.mechanism == CustodyFpMechanism::UnknownAliasAtRelease)
        );
        // Must flip Unsafe -> Unknown, NEVER Safe!
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unknown
        );
    }

    #[test]
    fn downgrades_n25_unmapped_line_zero_leak_to_unknown() {
        // N25 mk_http_request_free_list shape: Leak at line 0 (unmapped).
        let mut diags = BTreeSet::from([make_leak("mk_http_request_free_list", 0, 6647)]);
        let report = downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &BTreeSet::new());
        assert_eq!(report.downgraded.len(), 1);
        assert_eq!(
            report.downgraded[0].mechanism,
            CustodyFpMechanism::UnmappedExitLine
        );
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unknown
        );
    }

    #[test]
    fn a_leak_at_the_closing_brace_stays_unsafe() {
        // A `void` function that ends without a `return` leaks at its
        // closing brace, which the CFG places at line 0.
        let mut plain = BTreeSet::from([make_leak("falls_off_the_end", 0, 12)]);
        let report =
            downgrade_unvalidated_unsafe(&mut plain, ZeroLine::ClosingBrace, &BTreeSet::new());
        assert!(report.is_empty());
        assert_eq!(
            verdict::classify(&plain.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        // Also beside a refused release of another object.
        let mut beside = BTreeSet::from([
            make_unknown_alias("falls_off_the_end", 20, "p"),
            make_leak("falls_off_the_end", 0, 12),
        ]);
        let report = downgrade_unvalidated_unsafe(
            &mut beside,
            ZeroLine::ClosingBrace,
            &BTreeSet::from([20]),
        );
        assert!(report.is_empty());
        assert_eq!(
            verdict::classify(&beside.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );
    }

    #[test]
    fn line_zero_is_the_closing_brace_only_when_nothing_else_carries_it() {
        let node = |instruction, line, is_exit| {
            LegacyCfgNode::fixture(instruction, Vec::new(), line, is_exit)
        };
        let brace = node(LegacyInstruction::NoOp, 0, true);
        let call = |line| {
            node(
                LegacyInstruction::Unknown {
                    description: "a statement".to_owned(),
                    writes: crate::legacy_c::RefusedWrites::Unbounded,
                },
                line,
                false,
            )
        };
        let of = |nodes: &[LegacyCfgNode]| ZeroLine::of(nodes, |_| true);
        assert_eq!(of(&[brace.clone(), call(7)]), ZeroLine::ClosingBrace);
        assert_eq!(of(&[brace.clone(), call(0)]), ZeroLine::Unmapped);
        assert_eq!(of(&[call(7)]), ZeroLine::Unmapped);
        assert_eq!(
            ZeroLine::of(&[brace, call(7)], |id| id != 0),
            ZeroLine::Unmapped
        );
    }

    #[test]
    fn preserves_n8_wrap_rendered_root_array_output_true_positive_as_unsafe() {
        // N8: Leaks at 20140 and 20144 occur with NO release-site UnknownAlias.
        // Even if an unrelated non-release UnknownAlias occurs later at 20152,
        // N8 MUST stay Unsafe!
        let mut diags = BTreeSet::from([
            make_leak("wrap_rendered_root_array_output", 20140, 20133),
            make_leak("wrap_rendered_root_array_output", 20144, 20138),
            make_unknown_alias("wrap_rendered_root_array_output", 20152, "output"),
            make_leak("wrap_rendered_root_array_output", 20153, 20142),
        ]);
        let release_lines = BTreeSet::new(); // No release-site UnknownAlias!
        let report = downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &release_lines);
        assert!(report.is_empty());
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );
    }

    #[test]
    fn preserves_n4_use_after_release_and_all_plain_true_positive_leaks() {
        // N4 flb_processor_instance_create (UseAfterRelease) must never be downgraded.
        let mut n4 = BTreeSet::from([
            make_unknown_alias("flb_processor_instance_create", 21462, "instance"),
            LegacyDiagnostic {
                function: "flb_processor_instance_create".to_owned(),
                line: 21467,
                kind: LegacyDiagnosticKind::UseAfterRelease {
                    acquisition_line: 21442,
                },
            },
        ]);
        let report =
            downgrade_unvalidated_unsafe(&mut n4, ZeroLine::Unmapped, &BTreeSet::from([21462]));
        assert!(report.is_empty());
        assert_eq!(
            verdict::classify(&n4.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        // N1/N2/N3/N5/N7/N9/N10/N11 plain leaks with no release-site UnknownAlias stay Unsafe.
        let mut n1 = BTreeSet::from([make_leak("flb_http_request_create", 18973, 18965)]);
        let report_n1 = downgrade_unvalidated_unsafe(&mut n1, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(report_n1.is_empty());
        assert_eq!(
            verdict::classify(&n1.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );
    }

    #[test]
    fn never_downgrades_when_release_alias_is_after_leak_or_without_unknown_leaf() {
        // Release-site UnknownAlias at line 100 must NOT downgrade an earlier leak at line 50.
        let mut diags = BTreeSet::from([
            make_leak("early_leak", 50, 10),
            make_unknown_alias("early_leak", 100, "p"),
        ]);
        let report =
            downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &BTreeSet::from([100]));
        assert!(report.is_empty());
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        // Without an UnknownAlias diagnostic leaf, release_lines alone must not downgrade.
        let mut no_leaf = BTreeSet::from([make_leak("no_leaf", 50, 10)]);
        let report_no_leaf =
            downgrade_unvalidated_unsafe(&mut no_leaf, ZeroLine::Unmapped, &BTreeSet::from([20]));
        assert!(report_no_leaf.is_empty());
        assert_eq!(
            verdict::classify(&no_leaf.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );
    }

    fn make_unestablished_noreturn(function: &str, line: usize, callee: &str) -> LegacyDiagnostic {
        LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: crate::call_exits::unestablished_description(
                    callee,
                    crate::call_exits::Resolution::Returns,
                ),
            },
        }
    }

    #[test]
    fn downgrades_post_unestablished_noreturn_double_release_uaf_and_rae_to_unknown() {
        let mut diags = BTreeSet::from([
            make_unestablished_noreturn("mk_vhost_read", 120, "exit"),
            LegacyDiagnostic {
                function: "mk_vhost_read".to_owned(),
                line: 140,
                kind: LegacyDiagnosticKind::DoubleRelease {
                    acquisition_line: 100,
                },
            },
            LegacyDiagnostic {
                function: "mk_vhost_read".to_owned(),
                line: 145,
                kind: LegacyDiagnosticKind::UseAfterRelease {
                    acquisition_line: 100,
                },
            },
            LegacyDiagnostic {
                function: "mk_vhost_read".to_owned(),
                line: 150,
                kind: LegacyDiagnosticKind::ReleaseAfterEscape {
                    acquisition_line: 100,
                },
            },
        ]);
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        let report = downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &BTreeSet::new());
        assert_eq!(report.downgraded.len(), 3);
        assert!(
            report
                .downgraded
                .iter()
                .all(|d| d.mechanism == CustodyFpMechanism::UnestablishedNoreturn)
        );
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unknown
        );
        // Preserves the original unestablished no-return leaf and adds fp-downgrade leaves.
        assert!(diags.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if crate::call_exits::is_unestablished_no_return_description(description)
        )));
        assert_eq!(
            diags
                .iter()
                .filter(|d| matches!(
                    &d.kind,
                    LegacyDiagnosticKind::Unsupported { description }
                        if description.starts_with("fp-downgrade(unestablished-noreturn): ")
                ))
                .count(),
            3
        );
    }

    #[test]
    fn preserves_leak_and_pre_or_absent_noreturn_double_release_as_unsafe() {
        // Leak after unestablished no-return stays Unsafe.
        let mut leak = BTreeSet::from([
            make_unestablished_noreturn("fn_leak", 20, "exit"),
            make_leak("fn_leak", 40, 10),
        ]);
        let r_leak = downgrade_unvalidated_unsafe(&mut leak, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(r_leak.is_empty());
        assert_eq!(
            verdict::classify(&leak.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        // DoubleRelease before or at unestablished no-return stays Unsafe.
        let mut pre = BTreeSet::from([
            LegacyDiagnostic {
                function: "fn_pre".to_owned(),
                line: 20,
                kind: LegacyDiagnosticKind::DoubleRelease {
                    acquisition_line: 10,
                },
            },
            LegacyDiagnostic {
                function: "fn_pre".to_owned(),
                line: 30,
                kind: LegacyDiagnosticKind::DoubleRelease {
                    acquisition_line: 10,
                },
            },
            make_unestablished_noreturn("fn_pre", 30, "exit"),
        ]);
        let r_pre = downgrade_unvalidated_unsafe(&mut pre, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(r_pre.is_empty());
        assert_eq!(
            verdict::classify(&pre.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        // DoubleRelease without any unestablished no-return stays Unsafe.
        let mut absent = BTreeSet::from([LegacyDiagnostic {
            function: "fn_absent".to_owned(),
            line: 25,
            kind: LegacyDiagnosticKind::DoubleRelease {
                acquisition_line: 10,
            },
        }]);
        let r_absent =
            downgrade_unvalidated_unsafe(&mut absent, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(r_absent.is_empty());
        assert_eq!(
            verdict::classify(&absent.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );
    }

    #[test]
    fn downgrades_c08_c10_uncontracted_out_param_store_double_release_and_uar() {
        let mut diags = BTreeSet::from([
            LegacyDiagnostic {
                function: "flb_parser_cri_do".to_owned(),
                line: 199,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "store through `*out_buf` without an out-parameter contract"
                        .to_owned(),
                },
            },
            LegacyDiagnostic {
                function: "flb_parser_cri_do".to_owned(),
                line: 209,
                kind: LegacyDiagnosticKind::DoubleRelease {
                    acquisition_line: 180,
                },
            },
            LegacyDiagnostic {
                function: "flb_parser_cri_do".to_owned(),
                line: 204,
                kind: LegacyDiagnosticKind::UseAfterRelease {
                    acquisition_line: 180,
                },
            },
        ]);
        let report = downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &BTreeSet::new());
        assert_eq!(report.downgraded.len(), 2);
        assert!(
            report
                .downgraded
                .iter()
                .all(|d| d.mechanism == CustodyFpMechanism::UncontractedOutParamStore)
        );
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unknown
        );
    }

    #[test]
    fn preserves_tp_d4_leak_and_tp_d7_release_after_escape_and_genuine_double_release() {
        // TP D-4: uncontracted out-param store + Leak MUST stay Unsafe.
        let mut d4 = BTreeSet::from([
            LegacyDiagnostic {
                function: "flb_utils_get_machine_id".to_owned(),
                line: 100,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "store through `*out_id` without an out-parameter contract"
                        .to_owned(),
                },
            },
            make_leak("flb_utils_get_machine_id", 120, 80),
        ]);
        let report_d4 = downgrade_unvalidated_unsafe(&mut d4, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(report_d4.is_empty());
        assert_eq!(
            verdict::classify(&d4.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        // TP D-7: uncontracted out-param store + ReleaseAfterEscape MUST stay Unsafe.
        let mut d7 = BTreeSet::from([
            LegacyDiagnostic {
                function: "flb_sp_task_create".to_owned(),
                line: 100,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "store through `*out` without an out-parameter contract"
                        .to_owned(),
                },
            },
            LegacyDiagnostic {
                function: "flb_sp_task_create".to_owned(),
                line: 120,
                kind: LegacyDiagnosticKind::ReleaseAfterEscape {
                    acquisition_line: 80,
                },
            },
        ]);
        let report_d7 = downgrade_unvalidated_unsafe(&mut d7, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(report_d7.is_empty());
        assert_eq!(
            verdict::classify(&d7.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );

        // Genuine DoubleRelease without uncontracted out-param store MUST stay Unsafe.
        let mut genuine = BTreeSet::from([LegacyDiagnostic {
            function: "genuine_double_release".to_owned(),
            line: 50,
            kind: LegacyDiagnosticKind::DoubleRelease {
                acquisition_line: 10,
            },
        }]);
        let report_genuine =
            downgrade_unvalidated_unsafe(&mut genuine, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(report_genuine.is_empty());
        assert_eq!(
            verdict::classify(&genuine.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );
    }

    #[test]
    fn downgrades_c09_loop_back_edge_leak_with_release_unknown_alias() {
        // C-09: Leak at line 404 of acquisition 517 (acquisition_line > leak_line)
        // with release-site UnknownAlias at line 541.
        let mut diags = BTreeSet::from([
            make_leak("flb_parser_decoder_do", 404, 517),
            make_unknown_alias("flb_parser_decoder_do", 541, "extra_mp_sbuf"),
        ]);
        let report =
            downgrade_unvalidated_unsafe(&mut diags, ZeroLine::Unmapped, &BTreeSet::from([541]));
        assert_eq!(report.downgraded.len(), 1);
        assert_eq!(
            report.downgraded[0].mechanism,
            CustodyFpMechanism::UnknownAliasAtRelease
        );
        assert_eq!(
            verdict::classify(&diags.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unknown
        );

        // Without release_unknown_alias_lines, loop-back-edge leak stays Unsafe.
        let mut no_release = BTreeSet::from([
            make_leak("flb_parser_decoder_do", 404, 517),
            make_unknown_alias("flb_parser_decoder_do", 541, "extra_mp_sbuf"),
        ]);
        let report_no_release =
            downgrade_unvalidated_unsafe(&mut no_release, ZeroLine::Unmapped, &BTreeSet::new());
        assert!(report_no_release.is_empty());
        assert_eq!(
            verdict::classify(&no_release.iter().cloned().collect::<Vec<_>>()),
            AnalysisStatus::Unsafe
        );
    }
}
