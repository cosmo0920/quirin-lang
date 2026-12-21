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

//! Card **FQ-67** (`BORROWED-RESULT-SUMMARY-CONFLICT`,
//! `docs/reports/fq-67-borrowed-result-summary-conflict/README.md`).
//!
//! A declared parent-borrowed result (`resource_return_borrowed_from(ins,
//! nullable)`) over a body whose ordinary W4 summary is neutral turned the
//! body's **own** row `Unknown` with a `SummaryConflict`: W4 compared the
//! declaration with the R135-3 suppression of rule 36's `Derived` refinement,
//! not with the body. And the derived-result route did not publish the borrowed
//! result for a member read plus a literal offset (`return (cf->map + 2);`,
//! ChunkIO's `cio_file_hash`), which rule 13a's structural check admits.
//!
//! This card (a) adds rule 119's `base->field + K` shape (`MemberOffset`) and
//! (b) takes the defining row's conflict comparison against the same compared
//! summary the mode gate reads (`summary_conflicts`). Nothing is admitted that
//! a validated derivation of the body does not state exactly.
//!
//! **The family is held out** (`m_*`). Every `Safe` below is `Safe` for a
//! synthetic declared custody projection, never an upstream claim.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, compared_summary, mode_contradiction,
    mode_withdrawal, summary_conflicts,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::DerivedExtent;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

fn load(source: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "m_api.qv".to_owned(),
        format!("module contract;\n\n{source}"),
    )]))
    .expect("the fixture module loads")
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

/// The accessor's declaration, with the result's nullability spelled by `null`.
fn accessor_contract(null: &str) -> String {
    format!(
        "
extern fn m_hash(ins: ptr<mut, u8>) -> ptr<mut, u8>
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_return_borrowed_from(ins, {null});
}};
{UNDECLARED}"
    )
}

/// The undeclared environment: only the allocator, so the accessor's own
/// summary is inferred.
const UNDECLARED: &str = "
extern fn m_alloc(size: u32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};
";

const PRELUDE: &str = "\
struct m_file { char *map; char *name; char buf[16]; int id; };
void *m_alloc(unsigned int size);
char *m_hash(struct m_file *ins);
";

/// A caller that reads the accessor's result and owns nothing.
const READER: &str = "int caller(struct m_file *ins) { char *h = m_hash(ins); return h != 0; }\n";

/// One row of `entry` for `body` under `contracts`, through Clang (rule 119
/// reads the Clang AST).
fn row(contracts: &ResourceContracts, body: &str, entry: &str) -> LegacyFunctionSummary {
    let source = format!("{PRELUDE}{body}\n{READER}");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("Clang accepts the fixture: {error:?}\n{source}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    summary
        .functions
        .get(entry)
        .cloned()
        .expect("the entry is analysed")
}

fn has_summary_conflict(summary: &LegacyFunctionSummary) -> bool {
    summary.diagnostics.iter().any(|diagnostic| {
        matches!(
            diagnostic.kind,
            LegacyDiagnosticKind::SummaryConflict { .. }
        )
    })
}

fn withdrawn_at_call(summary: &LegacyFunctionSummary) -> bool {
    summary.diagnostics.iter().any(|diagnostic| {
        matches!(
            &diagnostic.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("withdrawn against the summary")
        )
    })
}

// ---------------------------------------------------------------------------
// 1. The defining row of a faithful borrowed-result accessor stays `Safe`
// ---------------------------------------------------------------------------

/// **The `cio_file_hash` shape.** `return (cf->map + 2);` under
/// `resource_return_borrowed_from(cf, nullable)`: rule 119's `MemberOffset`
/// route publishes `Derived(0, Borrowed, nullable)`, equal to the declaration,
/// so the defining row records no `SummaryConflict` and is decided `Safe`; the
/// in-unit caller keeps the declaration (the mode gate admits it).
///
/// Measured (`private/fq67/probe-{base,tip}.log`): for both `cf->map + 2`
/// spellings, base `f1d65b9b5` defining row `Unknown` (`SummaryConflict`,
/// inferred `{[Borrowed], None}`) and caller `Unknown`
/// (`mode-refinement-contradiction`); for `ins->buf + 4`, base defining row
/// `Unknown` without a conflict (the derived-return CFG could not lower the
/// return) and caller `Safe`; this card `Safe` and `Safe` for all three.
#[test]
fn a_literal_member_offset_accessor_keeps_its_own_row_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load(&accessor_contract("nullable"));
    for body in [
        "char *m_hash(struct m_file *ins) { return (ins->map + 2); }",
        "char *m_hash(struct m_file *ins) { return ins->map + 2; }",
        // A decayed fixed-size scalar array member, as `Member1` admits.
        "char *m_hash(struct m_file *ins) { return ins->buf + 4; }",
    ] {
        let own = row(&contracts, body, "m_hash");
        assert_eq!(
            own.status,
            AnalysisStatus::Safe,
            "{body}: {:?}",
            own.diagnostics
        );
        assert!(!has_summary_conflict(&own), "{body}");
        let caller = row(&contracts, body, "caller");
        assert_eq!(
            caller.status,
            AnalysisStatus::Safe,
            "{body}: {:?}",
            caller.diagnostics
        );
        assert!(!withdrawn_at_call(&caller), "{body}");
    }
}

/// **The plain member read, which card FQ-56 admitted at call sites only.**
/// `if (ins->name) return ins->name; return ins->map;` under the same
/// declaration: the mode gate already admitted the caller, but the defining
/// row kept its `SummaryConflict`.
///
/// Measured: base defining row `Unknown` (`SummaryConflict`), caller `Safe`;
/// this card both `Safe`.
#[test]
fn a_member_read_accessor_keeps_its_own_row_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load(&accessor_contract("nullable"));
    let body = "char *m_hash(struct m_file *ins) \
                { if (ins->name) { return ins->name; } return ins->map; }";
    let own = row(&contracts, body, "m_hash");
    assert_eq!(own.status, AnalysisStatus::Safe, "{:?}", own.diagnostics);
    assert!(!has_summary_conflict(&own));
    assert_eq!(row(&contracts, body, "caller").status, AnalysisStatus::Safe);
}

// ---------------------------------------------------------------------------
// 2. Everything the route does not state exactly keeps the conflict
// ---------------------------------------------------------------------------

/// **A NULL-only body.** No member read, so no derived result: the conflict
/// stays and the caller stays withdrawn. Measured: base and this card
/// `Unknown` / `Unknown`.
#[test]
fn a_null_only_body_keeps_its_conflict() {
    if !clang_available() {
        return;
    }
    let contracts = load(&accessor_contract("nullable"));
    let body = "char *m_hash(struct m_file *ins) { (void) ins; return 0; }";
    let own = row(&contracts, body, "m_hash");
    assert_eq!(own.status, AnalysisStatus::Unknown);
    assert!(has_summary_conflict(&own), "{:?}", own.diagnostics);
    let caller = row(&contracts, body, "caller");
    assert_eq!(caller.status, AnalysisStatus::Unknown);
    assert!(withdrawn_at_call(&caller), "{:?}", caller.diagnostics);
}

/// **Nullability is compared, not erased.** The route publishes a *nullable*
/// borrowed result; a declaration claiming `nonnull` is stronger than any
/// validated reading of the body, so the defining row keeps its conflict.
/// Measured: base and this card `Unknown` (`SummaryConflict`). (The in-unit
/// caller is the mode gate's business: a nullability-only refinement is not
/// withdrawn there, card FQ-56, so with the route now publishing a result the
/// caller reads `Safe` under the declared premise, where at base it was
/// withdrawn because the route published nothing.)
#[test]
fn a_nonnull_declaration_over_the_nullable_route_keeps_its_conflict() {
    if !clang_available() {
        return;
    }
    let contracts = load(&accessor_contract("nonnull"));
    let body = "char *m_hash(struct m_file *ins) { return (ins->map + 2); }";
    let own = row(&contracts, body, "m_hash");
    assert_eq!(own.status, AnalysisStatus::Unknown);
    assert!(has_summary_conflict(&own), "{:?}", own.diagnostics);
}

/// **A fresh allocation plus an offset under the borrowed declaration.** The
/// derived-result route refuses a tracked local allocation, so nothing here
/// can clear a conflict: the defining row is never `Safe`. Measured: base and
/// this card `Unsafe` (a provisional allegation of this synthetic projection,
/// not an upstream claim). Since da68f6e89 (rule 124's offset-return rule)
/// `Unknown`: the offset of the live allocation refuses and withdraws it.
#[test]
fn a_fresh_allocation_offset_is_never_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load(&accessor_contract("nullable"));
    let body = "char *m_hash(struct m_file *ins) \
                { char *c = m_alloc(8); (void) ins; if (!c) { return 0; } return c + 2; }";
    let own = row(&contracts, body, "m_hash");
    assert_ne!(own.status, AnalysisStatus::Safe, "{:?}", own.diagnostics);
}

// ---------------------------------------------------------------------------
// 3. The undeclared accessor
// ---------------------------------------------------------------------------

/// Undeclared, the same body's validated summary is the derived borrowed
/// result (rule 36's refinement through rule 119's new shape); its row and a
/// reader stay `Safe`. Measured: base and this card `Safe` / `Safe`.
#[test]
fn an_undeclared_offset_accessor_stays_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load(UNDECLARED);
    let body = "char *m_hash(struct m_file *ins) { return (ins->map + 2); }";
    let own = row(&contracts, body, "m_hash");
    assert_eq!(own.status, AnalysisStatus::Safe, "{:?}", own.diagnostics);
    assert_eq!(row(&contracts, body, "caller").status, AnalysisStatus::Safe);
}

// ---------------------------------------------------------------------------
// 4. The decision, tied to Lean
// ---------------------------------------------------------------------------

/// The conflict decision over every (declared result, ordinary result,
/// alternative) triple of `refinementResultDomain`, at one borrowed parameter,
/// computed from [`summary_conflicts`] and tied to Lean's
/// `QCore.DeclaredModeAgreement.the_conflict_checksum_is_pinned`. Beside it,
/// the facts the checksum stands for: without a route result the decision is
/// the unrefined equality; a cleared conflict is only the declared-`Derived`
/// over ordinary-`None` arm with the route's result equal to the declaration;
/// a duty contradiction always conflicts; and no conflict means the mode gate
/// withdraws nothing.
#[test]
fn the_conflict_domain_checksum_matches_the_lean_decision() {
    let derived = |extent, nullable| ResourceReturnMode::Derived {
        parameter: 0,
        extent,
        nullable,
        const_dropped: false,
    };
    let results = [
        ResourceReturnMode::None,
        ResourceReturnMode::Owned { nullable: false },
        ResourceReturnMode::Owned { nullable: true },
        ResourceReturnMode::Reallocated {
            parameter: 0,
            nullable: false,
        },
        ResourceReturnMode::Reallocated {
            parameter: 1,
            nullable: false,
        },
        ResourceReturnMode::Removed {
            parameter: 0,
            nullable: true,
        },
        derived(DerivedExtent::Exact, false),
        derived(DerivedExtent::Exact, true),
        derived(DerivedExtent::Interior, false),
    ];
    let alternatives = std::iter::once(None)
        .chain(results.iter().copied().map(Some))
        .collect::<Vec<_>>();
    let mut verdicts = Vec::new();
    for declared_result in results {
        for derived_result in results {
            for alternative in &alternatives {
                let declared = ResourceFunctionContract::new(
                    [ResourceParameterMode::Borrowed],
                    declared_result,
                );
                let ordinary = ResourceFunctionContract::new(
                    [ResourceParameterMode::Borrowed],
                    derived_result,
                );
                let conflict = summary_conflicts(&declared, &ordinary, *alternative);
                assert_eq!(
                    summary_conflicts(&declared, &ordinary, None),
                    declared != ordinary
                );
                if !conflict && declared != ordinary {
                    assert!(
                        matches!(declared_result, ResourceReturnMode::Derived { .. })
                            && derived_result == ResourceReturnMode::None
                            && *alternative == Some(declared_result),
                        "{declared_result:?} / {derived_result:?} / {alternative:?}"
                    );
                }
                if mode_contradiction(&declared, &ordinary).is_some() {
                    assert!(conflict);
                }
                if !conflict {
                    assert_eq!(
                        mode_withdrawal(
                            &declared,
                            &compared_summary(&declared, &ordinary, *alternative)
                        ),
                        None
                    );
                }
                verdicts.push(usize::from(conflict));
            }
        }
    }
    assert_eq!(verdicts.len(), 810);
    let checksum: usize = verdicts
        .iter()
        .enumerate()
        .map(|(index, verdict)| verdict * (index + 1))
        .sum();
    assert_eq!(
        checksum, CONFLICT_CHECKSUM,
        "the Lean namespace decides the same domain to the same checksum"
    );
}

/// `QCore.DeclaredModeAgreement.the_conflict_checksum_is_pinned`.
const CONFLICT_CHECKSUM: usize = 290_043;

// ---------------------------------------------------------------------------
// 5. The verdict lock (docs/agents/validation.md#gateway-verdict-locks)
// ---------------------------------------------------------------------------

/// A diagnostic as a stable key: its kind name, or the text of an
/// unsupported construct.
fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// Every control above, the defining row and the caller each, locked.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let mut session = verdict_lock::VerdictLockSession::new("borrowed_result_summary_conflict");
    let cases: &[(&str, &str, &str)] = &[
        (
            "offset_parenthesised",
            "nullable",
            "char *m_hash(struct m_file *ins) { return (ins->map + 2); }",
        ),
        (
            "offset_bare",
            "nullable",
            "char *m_hash(struct m_file *ins) { return ins->map + 2; }",
        ),
        (
            "offset_array_decay",
            "nullable",
            "char *m_hash(struct m_file *ins) { return ins->buf + 4; }",
        ),
        (
            "member_reads",
            "nullable",
            "char *m_hash(struct m_file *ins) \
             { if (ins->name) { return ins->name; } return ins->map; }",
        ),
        (
            "null_only",
            "nullable",
            "char *m_hash(struct m_file *ins) { (void) ins; return 0; }",
        ),
        (
            "nonnull_over_nullable",
            "nonnull",
            "char *m_hash(struct m_file *ins) { return (ins->map + 2); }",
        ),
        // Re-pinned by da68f6e89 (rule 124's offset-return rule): `return c + 2;`
        // with `c` a live tracked allocation refuses and withdraws `c`
        // (`Unknown`), no longer a `Leak`.
        (
            "fresh_allocation_offset",
            "nullable",
            "char *m_hash(struct m_file *ins) \
             { char *c = m_alloc(8); (void) ins; if (!c) { return 0; } return c + 2; }",
        ),
        (
            "undeclared_offset",
            "undeclared",
            "char *m_hash(struct m_file *ins) { return (ins->map + 2); }",
        ),
    ];
    for &(id, profile, body) in cases {
        let text = if profile == "undeclared" {
            UNDECLARED.to_owned()
        } else {
            accessor_contract(profile)
        };
        let contracts = load(&text);
        let contracts_sha = verdict_lock::canonical_contracts_sha256(&[("m_api.qv", &text)]);
        let full_source = format!("{PRELUDE}{body}\n{READER}");
        for entry in ["m_hash", "caller"] {
            let summary = row(&contracts, body, entry);
            let mut keys = summary
                .diagnostics
                .iter()
                .map(|diagnostic| key(&diagnostic.kind))
                .collect::<Vec<_>>();
            keys.sort();
            keys.dedup();
            session.record(
                format!("{id}_{entry}"),
                entry,
                profile,
                &contracts_sha,
                &full_source,
                format!("{:?}", summary.status),
                keys,
            );
        }
    }
    assert_eq!(session.len(), 16);
    session.verify_or_emit(include_str!(
        "locks/borrowed_result_summary_conflict.verdicts.lock"
    ));
}
