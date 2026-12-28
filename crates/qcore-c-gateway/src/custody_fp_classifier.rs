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

/// Pure predicate matching `QCore.CustodyFpClassifier.shouldDowngradeLeak`:
/// a `Leak` at `leak_line` is downgraded from `Unsafe` to `Unknown` iff
/// - `leak_line == 0` and line 0 is not the closing-brace exit, OR
/// - an `UnknownAlias` was recorded at a release site on some earlier line
///   `release_line < leak_line` (with `release_line > 0`) AND the function
///   already carries an `UnknownAlias` diagnostic leaf.
#[must_use]
pub fn leak_downgrade_reason(
    leak_line: usize,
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
    let prior_release_line = release_unknown_alias_lines
        .iter()
        .copied()
        .rfind(|&rline| rline > 0 && rline < leak_line)?;
    Some((
        CustodyFpMechanism::UnknownAliasAtRelease,
        Some(prior_release_line),
    ))
}

/// Downgrade unvalidated `Leak` diagnostics in `diagnostics` from `Unsafe` to
/// `Unknown` (`Unsupported`), preserving every `UnknownAlias` leaf and never
/// promoting any row to `Safe` or `Pending`.
pub fn downgrade_unvalidated_unsafe(
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
    zero_line: ZeroLine,
    release_unknown_alias_lines: &BTreeSet<usize>,
) -> FpDowngradeReport {
    let has_unknown_alias_leaf = diagnostics
        .iter()
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::UnknownAlias { .. }));

    let mut to_remove = Vec::new();
    let mut to_insert = Vec::new();
    let mut downgraded = Vec::new();

    for diag in diagnostics.iter() {
        let LegacyDiagnosticKind::Leak { acquisition_line } = diag.kind else {
            continue;
        };
        let Some((mechanism, release_alias_line)) = leak_downgrade_reason(
            diag.line,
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
}
