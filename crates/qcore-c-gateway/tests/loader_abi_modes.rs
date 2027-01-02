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

//! LOADER-ABI-MODES — a declared custody *mode* is compared against the
//! validated summary derived from the callee's own body
//! (`docs/reports/remaining-loader-abi-modes/README.md`).
//!
//! Card LOADER-ABI closed the *type* half of this and recorded the rest as its
//! own follow-on: "this card compares TYPES; nothing compares a declared mode
//! against anything the source says". A type-faithful declaration with an
//! unfaithful mode was therefore exactly as trusted as a faithful one, and §1
//! below reproduces three `Safe` callers that rest on one.
//!
//! **The family is held out.** An `m_*` API unrelated to Fluent Bit, ChunkIO,
//! Monkey, libevent and every earlier card's fixtures.
//!
//! Nothing here promotes anything: every `Safe` below is `Safe` for a synthetic
//! declared custody projection under the premises the fixture names, and every
//! provisional `Unsafe` is a projection allegation, never an upstream defect
//! claim (hard invariant 2).

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, MemberBaseKind, ModeOutcome, ModeRefusal, ResourceContracts,
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, compared_summary, declared_mode_census, mode_contradiction,
    mode_refinement, mode_withdrawal,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::DerivedExtent;
use qcore_schemas::reason::{ReasonCategory, ReasonSubject};

fn load(source: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "m_api.qcore".to_owned(),
        format!("module contract;\n\n{source}"),
    )]))
    .expect("the fixture module loads")
}

fn function<'a>(summary: &'a LegacyProgramSummary, name: &str) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .expect("the function is analysed")
}

fn unsupported(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

fn has_summary_conflict(summary: &LegacyFunctionSummary) -> bool {
    summary.diagnostics.iter().any(|diagnostic| {
        matches!(
            diagnostic.kind,
            LegacyDiagnosticKind::SummaryConflict { .. }
        )
    })
}

fn analyse(source: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    qcore_c_gateway::legacy_c::analyze_legacy_c_translation_unit(source, "caller", contracts)
        .expect("the fixture tokenizes")
}

/// The refusal a mode-withdrawn callee's call carries, by key.
fn withdrawal(callee: &str, refusal: ModeRefusal) -> String {
    format!(
        "call to `{callee}` whose declared contract was withdrawn against the summary derived \
         from its body in this translation unit ({})",
        refusal.as_str()
    )
}

fn outcomes(source: &str, contracts: &ResourceContracts) -> BTreeMap<String, ModeOutcome> {
    declared_mode_census(source, contracts)
        .into_iter()
        .map(|row| (row.function, row.outcome))
        .collect()
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

/// The allocator and releaser every fixture below shares. Both are declared
/// faithfully and neither is *defined* in any fixture, so this card never
/// compares them: they are the ambient projection, not the subject.
const AMBIENT: &str = "\
extern fn m_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn m_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

#[cfg(all(windows, target_pointer_width = "64"))]
const AMBIENT_C: &str = "\
typedef unsigned long long size_t;
void *m_alloc(size_t size);
void m_free(void *p);
";

// The raw-token reader these fixtures use does not expand `__SIZE_TYPE__`, so
// each target spells its own `size_t`; this arm is LP64-only by its `cfg`.
#[cfg(all(not(windows), target_pointer_width = "64"))]
const AMBIENT_C: &str = concat!(
    "typedef unsigned long size_t;\n", // llp64-scan: allow (LP64-only cfg arm)
    "void *m_alloc(size_t size);\n",
    "void m_free(void *p);\n",
);

#[cfg(target_pointer_width = "32")]
const AMBIENT_C: &str = "\
typedef unsigned int size_t;
void *m_alloc(size_t size);
void m_free(void *p);
";

// ---------------------------------------------------------------------------
// 1. The fail-open, reproduced in all three classes, and closed
// ---------------------------------------------------------------------------

/// **Class 1 — a declared `Borrowed` the body releases.** The caller keeps its
/// duty across a call that already destroyed the resource, so it releases it a
/// second time and the projection calls that `Safe`.
///
/// Measured before this card: `caller` **`Safe`**, with *no* diagnostic at all,
/// beside an `m_sink` already reported `Unknown` with a `SummaryConflict`. The
/// disagreement was known and the caller was checked against it anyway.
#[test]
fn a_borrowed_parameter_the_body_releases_is_withdrawn() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); m_sink(h); m_free(h); }}
"
    );
    let summary = analyse(&source, &contracts);
    let caller = function(&summary, "caller");
    assert_ne!(
        caller.status,
        AnalysisStatus::Safe,
        "the double release must no longer be certified: {:?}",
        unsupported(caller)
    );
    assert!(
        unsupported(caller).contains(&withdrawal(
            "m_sink",
            ModeRefusal::ParameterCustodyContradiction
        )),
        "{:?}",
        unsupported(caller)
    );
    assert_eq!(
        outcomes(&source, &contracts).get("m_sink"),
        Some(&ModeOutcome::Contradicted(
            ModeRefusal::ParameterCustodyContradiction
        ))
    );
}

/// **Class 2 — a declared `Released` the body never performs.** The caller
/// drops its duty at a call that left the resource live, so the leak is
/// invisible.
///
/// The withdrawal makes the leak visible, which is a **provisional `Unsafe`**:
/// the caller now holds an acquisition nothing accounts for. That is the
/// direction card LOADER-ABI recorded as `LOADER-ABI-WITHDRAWAL-UNSAFE`, it is
/// asserted here rather than left to surprise a later reader, and it is a
/// statement about this synthetic fixture's projection — not an upstream defect.
#[test]
fn a_released_parameter_the_body_never_releases_is_withdrawn() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_retire(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_retire(void *p);
void m_retire(void *p) {{ (void)p; }}
void caller(void) {{ void *h = m_alloc(8); m_retire(h); }}
"
    );
    let summary = analyse(&source, &contracts);
    let caller = function(&summary, "caller");
    // The declaration's hidden leak used to be reported here (`Unsafe`). Card
    // W44-LEAK-PIN-AUDIT: the withdrawn call site is a refused statement that
    // hands `h` to `m_retire`, so the refused hand-on rule withdraws the leak;
    // the caller is `Unknown`, never `Safe`, and the withdrawal is reported.
    assert_eq!(caller.status, AnalysisStatus::Unknown);
    assert!(
        !caller
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic.kind, LegacyDiagnosticKind::Leak { .. })),
        "a leak through a refused hand-on is not claimed: {:?}",
        caller.diagnostics
    );
    assert!(
        unsupported(caller).contains(&withdrawal(
            "m_retire",
            ModeRefusal::ParameterCustodyContradiction
        )),
        "the withdrawal is reported, so the allegation is never silent: {:?}",
        unsupported(caller)
    );
}

/// **Class 3 — a declared absent result the body produces.** The caller
/// accounts for nothing while the body hands back fresh custody.
#[test]
fn an_absent_result_the_body_produces_is_withdrawn() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_make() -> ptr<mut, u8>
contract {{
    requires resource_contract_v1;
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void *m_make(void);
void *m_make(void) {{ void *p = m_alloc(8); return p; }}
void caller(void) {{ m_make(); }}
"
    );
    let summary = analyse(&source, &contracts);
    let caller = function(&summary, "caller");
    assert_ne!(caller.status, AnalysisStatus::Safe);
    assert_eq!(
        unsupported(caller),
        vec![withdrawal(
            "m_make",
            ModeRefusal::ResultCustodyContradiction
        )]
    );
    assert_eq!(
        outcomes(&source, &contracts).get("m_make"),
        Some(&ModeOutcome::Contradicted(
            ModeRefusal::ResultCustodyContradiction
        ))
    );
}

// ---------------------------------------------------------------------------
// 2. Non-vacuity: the gate is not refusing everything
// ---------------------------------------------------------------------------

/// The same three bodies under **faithful** declarations. Nothing is withdrawn,
/// every declaration is `Agreed`, and the caller decides on its own merits.
///
/// Without this row every test above could be passing because the gate refuses
/// any contracted callee that happens to be defined in the unit.
#[test]
fn faithful_declarations_are_admitted_and_still_decide() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_sink(h); }} }}
"
    );
    let summary = analyse(&source, &contracts);
    let caller = function(&summary, "caller");
    assert_eq!(
        caller.status,
        AnalysisStatus::Safe,
        "the faithful declaration must still certify: {:?}",
        caller.diagnostics
    );
    assert!(unsupported(caller).is_empty());
    assert_eq!(
        outcomes(&source, &contracts).get("m_sink"),
        Some(&ModeOutcome::Agreed)
    );
    assert!(
        !has_summary_conflict(function(&summary, "m_sink")),
        "an agreeing declaration reports no conflict either"
    );
}

/// **Absence of evidence is not evidence.** A declared contract whose callee
/// this unit does not define is never compared, and applies exactly as it did
/// before this card.
///
/// This is the half that keeps the declared-trust architecture: requiring a
/// derived summary before applying a contract would withdraw every declaration
/// in the corpus, because the bodies live in other translation units.
#[test]
fn a_callee_defined_in_another_unit_is_never_compared() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_sink(h); }} }}
"
    );
    let summary = analyse(&source, &contracts);
    assert_eq!(function(&summary, "caller").status, AnalysisStatus::Safe);
    assert_eq!(
        outcomes(&source, &contracts),
        BTreeMap::from([
            ("m_alloc".to_owned(), ModeOutcome::Undefined),
            ("m_free".to_owned(), ModeOutcome::Undefined),
            ("m_sink".to_owned(), ModeOutcome::Undefined),
        ])
    );

    // The census short-circuits a unit that defines no contracted name, and the
    // short-circuit is exact: adding a definition of one — with a *faithful*
    // declaration, so nothing is withdrawn — takes the full route and every
    // other row is unchanged. Without this half the row above could be passing
    // because the short-circuit answers `Undefined` for everything.
    let defining = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_sink(h); }} }}
"
    );
    assert_eq!(
        outcomes(&defining, &contracts),
        BTreeMap::from([
            ("m_alloc".to_owned(), ModeOutcome::Undefined),
            ("m_free".to_owned(), ModeOutcome::Undefined),
            ("m_sink".to_owned(), ModeOutcome::Agreed),
        ])
    );
}

/// A body the projection cannot summarise yields **no** derived summary, so
/// there is nothing to contradict and the declaration still applies.
///
/// Here `m_sink` releases on one path and not the other: no single parameter
/// mode describes every exit, so W4 publishes nothing. The declaration — which
/// happens to be the one a caller wants — is believed, exactly as before.
#[test]
fn a_body_that_yields_no_summary_leaves_the_declaration_in_force() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>, keep: i32) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_borrowed(keep);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p, int keep);
void m_sink(void *p, int keep) {{ if (keep) {{ return; }} m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_sink(h, 0); }} }}
"
    );
    let summary = analyse(&source, &contracts);
    assert_eq!(
        function(&summary, "caller").status,
        AnalysisStatus::Safe,
        "an uncheckable declaration keeps the trusted premise it already was"
    );
    assert_eq!(
        outcomes(&source, &contracts).get("m_sink"),
        Some(&ModeOutcome::NoSummary)
    );
}

// ---------------------------------------------------------------------------
// 3. The duty relation, decided row by row
// ---------------------------------------------------------------------------

/// Every representative of every custody duty, in both positions.
///
/// The relation is taken in *duties*, not in modes: a difference has to be one
/// a caller can be wrong about — which side holds the resource after the call.
/// The table below is the whole relation, and it is decided exhaustively rather
/// than sampled.
#[test]
fn the_duty_relation_decides_every_pair() {
    // (label, mode, duty group). Modes in the same group must never contradict
    // each other; modes in different groups always must.
    let modes: [(&str, ResourceParameterMode, &str); 8] = [
        ("borrowed", ResourceParameterMode::Borrowed, "retained"),
        (
            "owned",
            ResourceParameterMode::Owned { nullable: false },
            "retained",
        ),
        (
            "released",
            ResourceParameterMode::Released { nullable: false },
            "transferred",
        ),
        (
            "consumed",
            ResourceParameterMode::Consumed { nullable: false },
            "transferred",
        ),
        (
            "stored",
            ResourceParameterMode::Stored {
                owner_parameter: 1,
                nullable: false,
            },
            "transferred",
        ),
        (
            "out",
            ResourceParameterMode::Out { nullable: false },
            "delivered",
        ),
        (
            "removed",
            ResourceParameterMode::Removed {
                owner_parameter: 1,
                nullable: false,
            },
            "restored",
        ),
        (
            "owned-nullable",
            ResourceParameterMode::Owned { nullable: true },
            "retained",
        ),
    ];
    for (declared_label, declared_mode, declared_duty) in modes {
        for (derived_label, derived_mode, derived_duty) in modes {
            let declared = ResourceFunctionContract::new(
                [declared_mode, ResourceParameterMode::Borrowed],
                ResourceReturnMode::None,
            );
            let derived = ResourceFunctionContract::new(
                [derived_mode, ResourceParameterMode::Borrowed],
                ResourceReturnMode::None,
            );
            let expected = (declared_duty != derived_duty)
                .then_some(ModeRefusal::ParameterCustodyContradiction);
            assert_eq!(
                mode_contradiction(&declared, &derived),
                expected,
                "declared {declared_label} against derived {derived_label}"
            );
        }
    }

    // The result axis, likewise. `Reallocated` produces custody just as `Owned`
    // does, so the two never contradict each other; either contradicts `None`.
    let results: [(&str, ResourceReturnMode, bool); 4] = [
        ("none", ResourceReturnMode::None, false),
        ("owned", ResourceReturnMode::Owned { nullable: false }, true),
        (
            "owned-nullable",
            ResourceReturnMode::Owned { nullable: true },
            true,
        ),
        (
            "reallocated",
            ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: false,
            },
            true,
        ),
    ];
    for (declared_label, declared_result, declared_produces) in results {
        for (derived_label, derived_result, derived_produces) in results {
            let declared = ResourceFunctionContract::new([], declared_result);
            let derived = ResourceFunctionContract::new([], derived_result);
            let expected = (declared_produces != derived_produces)
                .then_some(ModeRefusal::ResultCustodyContradiction);
            assert_eq!(
                mode_contradiction(&declared, &derived),
                expected,
                "declared result {declared_label} against derived {derived_label}"
            );
        }
    }
}

/// **The two-sided tie.** The same finite duty domain, in the same order, is
/// decided in Lean (`QCore.DeclaredModeAgreement.the_checksum_is_pinned`) and
/// here, and reduced to one positional checksum. A permutation moves it and a
/// single flipped row moves it, so the two decisions cannot drift apart
/// silently.
#[test]
fn the_duty_domain_checksum_matches_the_lean_decision() {
    // `parameterDomain`, in the Lean module's order.
    let parameters = [
        ResourceParameterMode::Borrowed,
        ResourceParameterMode::Owned { nullable: false },
        ResourceParameterMode::Released { nullable: false },
        ResourceParameterMode::Consumed { nullable: false },
        ResourceParameterMode::Stored {
            owner_parameter: 1,
            nullable: false,
        },
        ResourceParameterMode::Out { nullable: false },
        ResourceParameterMode::Removed {
            owner_parameter: 1,
            nullable: false,
        },
        ResourceParameterMode::Owned { nullable: true },
    ];
    // `resultDomain`, likewise.
    let results = [
        ResourceReturnMode::None,
        ResourceReturnMode::Owned { nullable: false },
        ResourceReturnMode::Owned { nullable: true },
        ResourceReturnMode::Reallocated {
            parameter: 0,
            nullable: false,
        },
    ];
    let mut parameter_verdicts = Vec::new();
    for declared_mode in parameters {
        for derived_mode in parameters {
            let declared = ResourceFunctionContract::new(
                [declared_mode, ResourceParameterMode::Borrowed],
                ResourceReturnMode::None,
            );
            let derived = ResourceFunctionContract::new(
                [derived_mode, ResourceParameterMode::Borrowed],
                ResourceReturnMode::None,
            );
            parameter_verdicts.push(usize::from(
                mode_contradiction(&declared, &derived).is_some(),
            ));
        }
    }
    let mut result_verdicts = Vec::new();
    for declared_result in results {
        for derived_result in results {
            let declared = ResourceFunctionContract::new([], declared_result);
            let derived = ResourceFunctionContract::new([], derived_result);
            result_verdicts.push(usize::from(
                mode_contradiction(&declared, &derived).is_some(),
            ));
        }
    }
    assert_eq!(parameter_verdicts.len(), 64);
    assert_eq!(result_verdicts.len(), 16);
    let weigh = |verdicts: &[usize]| -> usize {
        verdicts
            .iter()
            .enumerate()
            .map(|(index, verdict)| verdict * (index + 1))
            .sum()
    };
    assert_eq!(weigh(&parameter_verdicts), 1502);
    assert_eq!(weigh(&result_verdicts), 36);
    assert_eq!(
        weigh(&parameter_verdicts) + 1000 * weigh(&result_verdicts),
        1502 + 1000 * 36,
        "the Lean namespace decides the same domain to the same checksum"
    );
}

/// A refinement inside one duty is **not** a contradiction, in either
/// direction: nullability, a `Stored`/`Removed` owner index and a
/// `Reallocated` replaced parameter change what the caller must additionally
/// prove, never which side holds the resource after the call.
///
/// The existing `SummaryConflict` still reports them, so nothing is lost — this
/// is where the card deliberately stops (`LOADER-ABI-MODES-REFINEMENT`).
#[test]
fn a_refinement_inside_one_duty_is_not_a_contradiction() {
    let pairs = [
        (
            ResourceParameterMode::Released { nullable: true },
            ResourceParameterMode::Released { nullable: false },
        ),
        (
            ResourceParameterMode::Stored {
                owner_parameter: 0,
                nullable: false,
            },
            ResourceParameterMode::Stored {
                owner_parameter: 1,
                nullable: false,
            },
        ),
        (
            ResourceParameterMode::Removed {
                owner_parameter: 0,
                nullable: true,
            },
            ResourceParameterMode::Removed {
                owner_parameter: 1,
                nullable: false,
            },
        ),
    ];
    for (declared_mode, derived_mode) in pairs {
        let declared = ResourceFunctionContract::new([declared_mode], ResourceReturnMode::None);
        let derived = ResourceFunctionContract::new([derived_mode], ResourceReturnMode::None);
        assert_ne!(declared, derived, "the pair is a real disagreement");
        assert_eq!(mode_contradiction(&declared, &derived), None);
    }
    // Card FQ-56: no *duty* contradiction, but the gate's whole decision
    // withdraws every one of them except the nullability-only pair.
    for (index, (declared_mode, derived_mode)) in pairs.into_iter().enumerate() {
        let declared = ResourceFunctionContract::new([declared_mode], ResourceReturnMode::None);
        let derived = ResourceFunctionContract::new([derived_mode], ResourceReturnMode::None);
        let expected = (index != 0).then_some(ModeRefusal::RefinementContradiction);
        assert_eq!(
            mode_withdrawal(&declared, &derived),
            expected,
            "pair {index}"
        );
    }
    assert_eq!(
        mode_contradiction(
            &ResourceFunctionContract::new([], ResourceReturnMode::Owned { nullable: false }),
            &ResourceFunctionContract::new(
                [],
                ResourceReturnMode::Reallocated {
                    parameter: 3,
                    nullable: true
                }
            ),
        ),
        None
    );
}

/// Card **FQ-56** (`LOADER-ABI-MODES-CORPUS-PROPERTY`): the gate's whole
/// decision, decided pair by pair. A nullability-only difference is admitted at
/// every mode that carries one; every other difference inside one duty — a
/// different mode of the same duty, an owner index, a replaced or derived-from
/// parameter, a derived extent, a `const_dropped` mark — withdraws with
/// `mode-refinement-contradiction`; and a duty contradiction keeps its own key.
#[test]
fn only_a_nullability_refinement_is_admitted() {
    let nullability_pairs = [
        (
            ResourceParameterMode::Owned { nullable: true },
            ResourceParameterMode::Owned { nullable: false },
        ),
        (
            ResourceParameterMode::Consumed { nullable: false },
            ResourceParameterMode::Consumed { nullable: true },
        ),
        (
            ResourceParameterMode::Out { nullable: true },
            ResourceParameterMode::Out { nullable: false },
        ),
        (
            ResourceParameterMode::Stored {
                owner_parameter: 1,
                nullable: true,
            },
            ResourceParameterMode::Stored {
                owner_parameter: 1,
                nullable: false,
            },
        ),
        (
            ResourceParameterMode::Removed {
                owner_parameter: 1,
                nullable: false,
            },
            ResourceParameterMode::Removed {
                owner_parameter: 1,
                nullable: true,
            },
        ),
    ];
    for (declared_mode, derived_mode) in nullability_pairs {
        let declared = ResourceFunctionContract::new([declared_mode], ResourceReturnMode::None);
        let derived = ResourceFunctionContract::new([derived_mode], ResourceReturnMode::None);
        assert!(!mode_refinement(&declared, &derived), "{declared_mode:?}");
        assert_eq!(
            mode_withdrawal(&declared, &derived),
            None,
            "{declared_mode:?}"
        );
    }
    let same_duty_pairs = [
        (
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Owned { nullable: false },
        ),
        (
            ResourceParameterMode::Released { nullable: false },
            ResourceParameterMode::Consumed { nullable: false },
        ),
        (
            ResourceParameterMode::Consumed { nullable: true },
            ResourceParameterMode::Stored {
                owner_parameter: 1,
                nullable: true,
            },
        ),
    ];
    for (declared_mode, derived_mode) in same_duty_pairs {
        let declared = ResourceFunctionContract::new([declared_mode], ResourceReturnMode::None);
        let derived = ResourceFunctionContract::new([derived_mode], ResourceReturnMode::None);
        assert_eq!(mode_contradiction(&declared, &derived), None);
        assert_eq!(
            mode_withdrawal(&declared, &derived),
            Some(ModeRefusal::RefinementContradiction),
            "{declared_mode:?} against {derived_mode:?}"
        );
    }
    let derived_result = |extent, nullable, const_dropped| ResourceReturnMode::Derived {
        parameter: 0,
        extent,
        nullable,
        const_dropped,
    };
    let result_pairs = [
        (
            ResourceReturnMode::Owned { nullable: true },
            ResourceReturnMode::Owned { nullable: false },
            None,
        ),
        (
            derived_result(DerivedExtent::Exact, true, false),
            derived_result(DerivedExtent::Exact, false, false),
            None,
        ),
        (
            ResourceReturnMode::Owned { nullable: true },
            ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: true,
            },
            Some(ModeRefusal::RefinementContradiction),
        ),
        (
            ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: false,
            },
            ResourceReturnMode::Reallocated {
                parameter: 1,
                nullable: false,
            },
            Some(ModeRefusal::RefinementContradiction),
        ),
        (
            ResourceReturnMode::None,
            derived_result(DerivedExtent::Exact, false, false),
            Some(ModeRefusal::RefinementContradiction),
        ),
        (
            derived_result(DerivedExtent::Exact, false, false),
            derived_result(DerivedExtent::Interior, false, false),
            Some(ModeRefusal::RefinementContradiction),
        ),
        (
            derived_result(DerivedExtent::Exact, false, false),
            derived_result(DerivedExtent::Exact, false, true),
            Some(ModeRefusal::RefinementContradiction),
        ),
        (
            ResourceReturnMode::None,
            ResourceReturnMode::Owned { nullable: true },
            Some(ModeRefusal::ResultCustodyContradiction),
        ),
    ];
    for (declared_result, derived_result, expected) in result_pairs {
        let declared = ResourceFunctionContract::new([], declared_result);
        let derived = ResourceFunctionContract::new([], derived_result);
        assert_eq!(
            mode_withdrawal(&declared, &derived),
            expected,
            "{declared_result:?} against {derived_result:?}"
        );
    }
    // The parameter half decides nothing across an arity difference, exactly
    // as the duty relation's does; the result half is still decided there.
    let narrow = ResourceFunctionContract::new(
        [ResourceParameterMode::Stored {
            owner_parameter: 0,
            nullable: false,
        }],
        ResourceReturnMode::None,
    );
    let wide = ResourceFunctionContract::new(
        [
            ResourceParameterMode::Stored {
                owner_parameter: 1,
                nullable: false,
            },
            ResourceParameterMode::Borrowed,
        ],
        ResourceReturnMode::None,
    );
    assert_eq!(mode_withdrawal(&narrow, &wide), None);
    // A duty contradiction is reported in preference to a refinement.
    assert_eq!(
        mode_withdrawal(
            &ResourceFunctionContract::new(
                [ResourceParameterMode::Borrowed],
                ResourceReturnMode::None
            ),
            &ResourceFunctionContract::new(
                [ResourceParameterMode::Released { nullable: false }],
                ResourceReturnMode::Owned { nullable: true }
            ),
        ),
        Some(ModeRefusal::ParameterCustodyContradiction)
    );
}

/// **The two-sided tie for the whole gate** (card FQ-56). The same finite
/// domain, in the same order, is decided in Lean
/// (`QCore.DeclaredModeAgreement.the_gate_checksum_is_pinned`) and here from
/// `mode_withdrawal`, each pair encoded by its refusal key, so a flipped key
/// moves the checksum as surely as a flipped admission.
#[test]
fn the_gate_domain_checksum_matches_the_lean_decision() {
    // `refinementParameterDomain`, in the Lean module's order.
    let parameters = [
        ResourceParameterMode::Borrowed,
        ResourceParameterMode::Owned { nullable: false },
        ResourceParameterMode::Owned { nullable: true },
        ResourceParameterMode::Released { nullable: false },
        ResourceParameterMode::Released { nullable: true },
        ResourceParameterMode::Consumed { nullable: false },
        ResourceParameterMode::Stored {
            owner_parameter: 0,
            nullable: false,
        },
        ResourceParameterMode::Stored {
            owner_parameter: 1,
            nullable: true,
        },
        ResourceParameterMode::Out { nullable: false },
        ResourceParameterMode::Out { nullable: true },
        ResourceParameterMode::Removed {
            owner_parameter: 0,
            nullable: false,
        },
        ResourceParameterMode::Removed {
            owner_parameter: 1,
            nullable: false,
        },
    ];
    // `refinementResultDomain`; the Lean extent index 0 is `Exact`, 1 `Interior`.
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
    let code = |refusal: Option<ModeRefusal>| -> usize {
        match refusal {
            None => 0,
            Some(ModeRefusal::ParameterCustodyContradiction) => 1,
            Some(ModeRefusal::ResultCustodyContradiction) => 2,
            Some(ModeRefusal::RefinementContradiction) => 3,
            Some(ModeRefusal::UnreadBaseNoSummary) => 4,
        }
    };
    let mut parameter_verdicts = Vec::new();
    for declared_mode in parameters {
        for derived_mode in parameters {
            let declared = ResourceFunctionContract::new(
                [declared_mode, ResourceParameterMode::Borrowed],
                ResourceReturnMode::None,
            );
            let derived = ResourceFunctionContract::new(
                [derived_mode, ResourceParameterMode::Borrowed],
                ResourceReturnMode::None,
            );
            parameter_verdicts.push(code(mode_withdrawal(&declared, &derived)));
        }
    }
    let mut result_verdicts = Vec::new();
    for declared_result in results {
        for derived_result in results {
            let declared = ResourceFunctionContract::new([], declared_result);
            let derived = ResourceFunctionContract::new([], derived_result);
            result_verdicts.push(code(mode_withdrawal(&declared, &derived)));
        }
    }
    assert_eq!(parameter_verdicts.len(), 144);
    assert_eq!(result_verdicts.len(), 81);
    let weigh = |verdicts: &[usize]| -> usize {
        verdicts
            .iter()
            .enumerate()
            .map(|(index, verdict)| verdict * (index + 1))
            .sum()
    };
    assert_eq!(weigh(&parameter_verdicts), 12303);
    assert_eq!(weigh(&result_verdicts), 6674);
    assert_eq!(
        weigh(&parameter_verdicts) + 100_000 * weigh(&result_verdicts),
        12303 + 100_000 * 6674,
        "the Lean namespace decides the same domain to the same checksum"
    );
}

/// End to end (card FQ-56): a declared release whose body only hands the
/// resource on keeps its duty — both are `Transferred` — but is no
/// nullability refinement, so the declaration is withdrawn at the caller's
/// call site with `mode-refinement-contradiction`, and the caller that the
/// declaration made `Safe` no longer is.
#[test]
fn a_non_nullability_refinement_is_withdrawn() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_keep(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nullable);
    ensures normal resource_return_none();
}};

extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_keep(void *p);
void m_sink(void *p);
void m_sink(void *p) {{ m_keep(p); }}
void caller(void) {{ void *h = m_alloc(8); if (h) m_sink(h); }}
"
    );
    let rows = declared_mode_census(&source, &contracts);
    let sink = rows
        .iter()
        .find(|row| row.function == "m_sink")
        .expect("m_sink is censused");
    assert_eq!(
        sink.outcome,
        ModeOutcome::Contradicted(ModeRefusal::RefinementContradiction),
        "derived {:?}",
        sink.derived
    );
    let summary = analyse(&source, &contracts);
    let caller = function(&summary, "caller");
    assert_ne!(
        caller.status,
        AnalysisStatus::Safe,
        "{:?}",
        unsupported(caller)
    );
    assert!(
        unsupported(caller).contains(&withdrawal("m_sink", ModeRefusal::RefinementContradiction)),
        "{:?}",
        unsupported(caller)
    );
    assert!(
        has_summary_conflict(function(&summary, "m_sink")),
        "the defining function keeps its conflict beside the withdrawal"
    );
}

/// The negative control of the test above: the same fixture with a faithful
/// `resource_consumed` declaration is compared, admitted, and leaves the caller
/// checked against it.
#[test]
fn the_faithful_consumed_declaration_is_admitted() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_keep(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nullable);
    ensures normal resource_return_none();
}};

extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_keep(void *p);
void m_sink(void *p);
void m_sink(void *p) {{ m_keep(p); }}
void caller(void) {{ void *h = m_alloc(8); if (h) m_sink(h); }}
"
    );
    let outcome = outcomes(&source, &contracts).get("m_sink").copied();
    assert!(
        matches!(outcome, Some(ModeOutcome::Agreed | ModeOutcome::Disagreed)),
        "{outcome:?}"
    );
    let summary = analyse(&source, &contracts);
    assert!(
        !unsupported(function(&summary, "caller"))
            .iter()
            .any(|text| text.contains("withdrawn against the summary")),
        "{:?}",
        unsupported(function(&summary, "caller"))
    );
}

/// End to end: a nullability refinement is reported as a `SummaryConflict` and
/// **not** withdrawn, so the census reads `Disagreed` and the declaration goes
/// on governing call sites.
#[test]
fn a_nullability_refinement_is_reported_and_not_withdrawn() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); m_sink(h); }}
"
    );
    let summary = analyse(&source, &contracts);
    assert_eq!(
        outcomes(&source, &contracts).get("m_sink"),
        Some(&ModeOutcome::Disagreed)
    );
    assert!(
        has_summary_conflict(function(&summary, "m_sink")),
        "the disagreement is still reported at the definition"
    );
    assert!(
        !unsupported(function(&summary, "caller"))
            .iter()
            .any(|text| text.contains("withdrawn against the summary")),
        "a refinement withdraws nothing: {:?}",
        unsupported(function(&summary, "caller"))
    );
}

/// A parameter vector the derivation read at a different length decides
/// nothing here. That is a statement about the *signature*, which is card
/// LOADER-ABI's gate — and for a function this unit defines it is already
/// decided there, a definition being a declaration.
#[test]
fn an_arity_difference_decides_nothing_on_this_axis() {
    let declared = ResourceFunctionContract::new(
        [ResourceParameterMode::Released { nullable: false }],
        ResourceReturnMode::None,
    );
    let derived = ResourceFunctionContract::new(
        [
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Borrowed,
        ],
        ResourceReturnMode::None,
    );
    assert_eq!(mode_contradiction(&declared, &derived), None);
    // …but a result contradiction at a differing arity is still decided, so the
    // arity rule narrows one axis rather than switching the gate off.
    let derived = ResourceFunctionContract::new(
        [
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Borrowed,
        ],
        ResourceReturnMode::Owned { nullable: false },
    );
    assert_eq!(
        mode_contradiction(&declared, &derived),
        Some(ModeRefusal::ResultCustodyContradiction)
    );
}

// ---------------------------------------------------------------------------
// 4. What a withdrawal can and cannot do
// ---------------------------------------------------------------------------

/// A withdrawal is monotone in the refusing direction: it can only replace a
/// modeled call with an uncontracted one, which is `Unknown` and poisons the
/// enclosing function. No verdict can move towards `Safe`.
///
/// Measured on the same body under the contradicted declaration and under no
/// declaration at all — the two states the withdrawal sits between.
#[test]
fn a_withdrawal_never_moves_a_verdict_towards_safe() {
    let body = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); m_sink(h); m_free(h); }}
"
    );
    let contradicted = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};
"
    ));
    let withdrawn = analyse(&body, &contradicted);
    assert_ne!(function(&withdrawn, "caller").status, AnalysisStatus::Safe);
    // The same call with nothing declared for `m_sink` at all: `Unknown` too.
    // A withdrawal lands here, never anywhere safer.
    let undeclared = analyse(&body, &load(AMBIENT));
    assert_ne!(function(&undeclared, "caller").status, AnalysisStatus::Safe);
}

/// The environment is **not** reduced by a withdrawal, and that is the design
/// point: the declared contract is what makes the derivation record the
/// conflict, so removing it would delete the `SummaryConflict` and the
/// `Unknown` it forces on the defining function.
///
/// Both halves are asserted together, so a future change cannot quietly trade
/// one for the other.
#[test]
fn the_defining_function_keeps_its_conflict_beside_the_withdrawal() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); m_sink(h); }}
"
    );
    let summary = analyse(&source, &contracts);
    let definition = function(&summary, "m_sink");
    assert!(
        has_summary_conflict(definition),
        "the definition still reports the conflict: {:?}",
        definition.diagnostics
    );
    assert_eq!(definition.status, AnalysisStatus::Unknown);
    assert!(
        unsupported(function(&summary, "caller")).contains(&withdrawal(
            "m_sink",
            ModeRefusal::ParameterCustodyContradiction
        )),
        "and the caller now refuses too"
    );
}

/// **The carried set is load-bearing, and this is the case that shows it.**
///
/// `m_inner` is declared `Borrowed` and frees; `m_outer` is declared `Released`
/// and only calls `m_inner`. The *first* round convicts both — `m_outer`'s
/// summary reads `Borrowed` because `m_inner`'s declaration says the call keeps
/// the resource. The *second* round convicts neither: `m_inner`'s call inside
/// `m_outer` is now an uncontracted call, so `m_outer` yields no summary at all.
///
/// Recomputing the decision each round would therefore acquit `m_outer` and
/// oscillate. Carrying the accumulated set keeps both withdrawn, which is the
/// refusing direction; both halves are asserted here.
#[test]
fn the_withdrawn_set_is_carried_rather_than_recomputed() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_inner(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};

extern fn m_outer(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_inner(void *p);
void m_outer(void *p);
void m_inner(void *p) {{ m_free(p); }}
void m_outer(void *p) {{ m_inner(p); }}
void caller(void) {{ void *h = m_alloc(8); m_outer(h); }}
"
    );
    let measured = outcomes(&source, &contracts);
    assert_eq!(
        measured.get("m_inner"),
        Some(&ModeOutcome::Contradicted(
            ModeRefusal::ParameterCustodyContradiction
        ))
    );
    assert_eq!(
        measured.get("m_outer"),
        Some(&ModeOutcome::Contradicted(
            ModeRefusal::ParameterCustodyContradiction
        )),
        "the outer declaration stays withdrawn although the settled round can no \
         longer derive the summary that convicted it"
    );
    let summary = analyse(&source, &contracts);
    assert!(
        unsupported(function(&summary, "caller")).contains(&withdrawal(
            "m_outer",
            ModeRefusal::ParameterCustodyContradiction
        ))
    );
    assert!(
        unsupported(function(&summary, "m_outer")).contains(&withdrawal(
            "m_inner",
            ModeRefusal::ParameterCustodyContradiction
        )),
        "the inner withdrawal reaches the outer body too: {:?}",
        unsupported(function(&summary, "m_outer"))
    );
}

/// **The contradiction is relative to the environment's other premises**, and
/// that boundary is measured rather than argued (`LOADER-ABI-MODES-RELATIVE`).
///
/// `m_outer` is declared `Borrowed` and its body only calls `m_inner`, whose own
/// declaration — the one this gate convicts — says the call keeps the resource.
/// Under that premise `m_outer`'s declaration *agrees*, so `m_outer` is not
/// convicted; once `m_inner` is withdrawn, `m_outer` yields no summary and its
/// declaration goes on applying. A body's faithfulness is only ever decided
/// against the interfaces its own unit declares.
#[test]
fn a_contradiction_is_relative_to_the_environments_other_premises() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_inner(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};

extern fn m_outer(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_inner(void *p);
void m_outer(void *p);
void m_inner(void *p) {{ m_free(p); }}
void m_outer(void *p) {{ m_inner(p); }}
void caller(void) {{ void *h = m_alloc(8); m_outer(h); }}
"
    );
    let measured = outcomes(&source, &contracts);
    assert_eq!(
        measured.get("m_inner"),
        Some(&ModeOutcome::Contradicted(
            ModeRefusal::ParameterCustodyContradiction
        )),
        "the directly measurable body is convicted"
    );
    assert_eq!(
        measured.get("m_outer"),
        Some(&ModeOutcome::NoSummary),
        "the transitively unfaithful one is not: nothing here derives through a \
         withdrawn interface"
    );
}

/// **A withdrawn function's own recursive call is exempt from the rewrite**,
/// and both halves of why are asserted together.
///
/// Rewriting it would change the body the derivation reads, so the very summary
/// that convicted the declaration would stop being derivable — taking the
/// `SummaryConflict` and the `Unknown` it forces on the defining function with
/// it. A fail-closed pin from card C03-NFR measured exactly that during
/// implementation and was not weakened; this row keeps the repair honest.
///
/// The exemption costs nothing the withdrawal exists to buy: every genuine
/// caller is still rewritten.
#[test]
fn a_recursive_self_call_is_exempt_so_the_conflict_survives() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_make(n: i32) -> ptr<mut, u8>
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void *m_make(int n);
void *m_make(int n) {{ if (n > 0) {{ void *r = m_make(n - 1); return r; }} void *f = m_alloc(8); return f; }}
void caller(void) {{ m_make(2); }}
"
    );
    let summary = analyse(&source, &contracts);
    let definition = function(&summary, "m_make");
    assert!(
        has_summary_conflict(definition),
        "the self-recursive definition keeps the conflict that convicted it: {:?}",
        definition.diagnostics
    );
    assert_eq!(definition.status, AnalysisStatus::Unknown);
    assert!(
        !unsupported(definition)
            .iter()
            .any(|text| text.contains("withdrawn against the summary")),
        "its own recursive call is not rewritten: {:?}",
        unsupported(definition)
    );
    assert!(
        unsupported(function(&summary, "caller")).contains(&withdrawal(
            "m_make",
            ModeRefusal::ResultCustodyContradiction
        )),
        "…while a genuine caller still refuses: {:?}",
        unsupported(function(&summary, "caller"))
    );
    assert_eq!(
        outcomes(&source, &contracts).get("m_make"),
        Some(&ModeOutcome::Contradicted(
            ModeRefusal::ResultCustodyContradiction
        ))
    );
}

/// The definition of a withdrawn callee is not itself renamed: the rewrite is
/// at call positions only, so the function this unit defines is still analysed
/// and still reported under its own name.
#[test]
fn a_withdrawal_renames_call_sites_and_not_the_definition() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); m_sink(h); }}
"
    );
    let summary = analyse(&source, &contracts);
    assert_eq!(
        summary.functions.keys().cloned().collect::<BTreeSet<_>>(),
        BTreeSet::from(["caller".to_owned(), "m_sink".to_owned()])
    );
}

// ---------------------------------------------------------------------------
// 5. The vocabulary, and composition with card LOADER-ABI
// ---------------------------------------------------------------------------

/// The keyed refusal vocabulary is closed, round-trips through the token a
/// withdrawn call site carries, and is disjoint from card LOADER-ABI's.
#[test]
fn the_refusal_vocabulary_is_closed_and_round_trips() {
    for refusal in ModeRefusal::ALL {
        assert_eq!(ModeRefusal::from_token(refusal.token()), Some(refusal));
        assert!(!refusal.as_str().is_empty());
        assert!(!refusal.reason().is_empty());
        assert_eq!(refusal.category(), ReasonCategory::StaleEvidence);
        assert_ne!(
            refusal.category().subject(),
            ReasonSubject::Environment,
            "{}: a contradicted mode is never an environment failure",
            refusal.as_str()
        );
    }
    assert_eq!(
        ModeRefusal::ALL.len(),
        ModeRefusal::ALL
            .iter()
            .map(|refusal| refusal.as_str())
            .collect::<BTreeSet<_>>()
            .len(),
        "every key is distinct"
    );
    let abi = qcore_c_gateway::legacy_c::AbiRefusal::ALL
        .iter()
        .map(|refusal| refusal.as_str())
        .collect::<BTreeSet<_>>();
    for refusal in ModeRefusal::ALL {
        assert!(
            !abi.contains(refusal.as_str()),
            "the two gates' keys must stay distinguishable in a report"
        );
    }
}

/// The two withdrawals compose in one unit, each keeping its own wording, so a
/// report can tell a signature disagreement from a custody-duty contradiction.
#[test]
fn both_withdrawals_compose_and_stay_distinguishable() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};

extern fn m_note(n: usize) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
}};
"
    ));
    // `m_note` is declared `int` in C, which contradicts the declared `usize`
    // and is card LOADER-ABI's gate; `m_sink` is type-faithful and mode-
    // contradicted, which is this card's.
    let source = format!(
        "{AMBIENT_C}\
void m_note(int n);
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); m_note(1); m_sink(h); }}
"
    );
    let summary = analyse(&source, &contracts);
    let reported = unsupported(function(&summary, "caller"));
    assert!(
        reported.iter().any(|text| text.contains(
            "withdrawn against its C declaration in this translation unit \
             (abi-parameter-type-disagreement)"
        )),
        "{reported:?}"
    );
    assert!(
        reported
            .iter()
            .any(|text| text.contains("withdrawn against the summary derived from its body")),
        "{reported:?}"
    );
}

/// The same decision on the production entry point, and at certificate
/// issuance: a unit whose declaration this gate withdrew cannot be certified,
/// and the faithful control is.
#[test]
fn the_production_entry_point_and_the_certificate_agree_with_the_census() {
    if !clang_available() {
        eprintln!("skipping Clang-dependent LOADER-ABI-MODES test");
        return;
    }
    let contradicted = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_sink(void *p);
void m_sink(void *p) {{ m_free(p); }}
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_sink(h); }} }}
"
    );
    match analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "caller",
        &contradicted,
    )
    .expect("Clang accepts the fixture")
    {
        // Measured: the withdrawal exposed the acquisition the declared
        // `Borrowed` was accounting for, so the production route reported a
        // **provisional** `Unsafe` (card LOADER-ABI's recorded
        // `LOADER-ABI-WITHDRAWAL-UNSAFE` direction). Card W44-LEAK-PIN-AUDIT:
        // the withdrawn call site is a refused statement handing `h` to
        // `m_sink`, so the refused hand-on rule withdraws that allegation and
        // the route answers `Unknown`; either way it never certifies.
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            assert!(
                unsupported(function(&summary, "caller")).contains(&withdrawal(
                    "m_sink",
                    ModeRefusal::ParameterCustodyContradiction
                )),
                "the withdrawal is reported, so the allegation is never silent"
            );
        }
        other => panic!("a contradicted declaration must not certify: {other:?}"),
    }
    // The control: the same body under the callee's own faithful declaration,
    // which does certify, so the row above is not passing because nothing does.
    let faithful = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
}};
"
    ));
    assert!(
        matches!(
            analyze_unrestricted_c11(
                &C11TranslationUnit {
                    source: &source,
                    ..Default::default()
                },
                "caller",
                &faithful,
            )
            .expect("Clang accepts the control"),
            UnrestrictedLegacyResult::Safe(_)
        ),
        "the agreeing control must still certify"
    );
}

// ---------------------------------------------------------------------------
// FQ-56 narrowed (`LOADER-ABI-MODES-REFINEMENT-ORDERING`): a declared
// `Derived` result over an ordinary `None` derivation is compared against the
// validated derived-result route, and only that
// ---------------------------------------------------------------------------

/// The accessor family the controls below share: a declared parent-borrowed
/// result over a borrowed instance, the shape of Fluent Bit's
/// `flb_input_name`/`flb_output_name` (`providers/quirin-provider-fluent-bit/
/// contracts/fluent_bit/input_chunk_name.qv`), held out as `m_name`.
const NAME_CONTRACT: &str = "
extern fn m_name(ins: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_return_borrowed_from(ins, nullable);
};
";

const NAME_PRELUDE: &str = "\
struct m_inst { char *alias; char *name; int id; };
const char *m_name(struct m_inst *ins);
";

/// A caller that reads the name and owns nothing.
const NAME_READER: &str =
    "int caller(struct m_inst *ins) { const char *n = m_name(ins); return n != 0; }\n";

/// `(caller status, caller unsupported reasons, census outcome of m_name)`
/// for `body` under [`NAME_CONTRACT`], analysed through Clang (rule 119's
/// derived-member route reads the Clang AST).
fn name_row(body: &str, reader: &str) -> (AnalysisStatus, Vec<String>, Option<ModeOutcome>) {
    let contracts = load(&format!("{AMBIENT}{NAME_CONTRACT}"));
    let source = format!("{AMBIENT_C}{NAME_PRELUDE}{body}\n{reader}");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "caller",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("Clang accepts the fixture: {error:?}\n{source}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    let caller = function(summary, "caller");
    (
        caller.status,
        unsupported(caller),
        outcomes(&source, &contracts).get("m_name").copied(),
    )
}

/// **The honest field-load accessor stays `Safe`.** `if (ins->alias) return
/// ins->alias; return ins->name;` — the ordinary W4 routes publish a `None`
/// result for it (a member read carries no custody), which the card's first
/// version compared against the declared `Derived` result and withdrew. The
/// validated derived-result route (rule 119, `Derived(Borrowed, nullable)` over
/// formal 0) agrees with the declaration, so it is admitted and the caller is
/// checked against it, as before card FQ-56.
///
/// Measured: base `24d4db098` `Safe`; card tip `9bedb416c` `Unknown`
/// (`mode-refinement-contradiction`); this tip `Safe`.
#[test]
fn an_honest_field_load_accessor_keeps_its_derived_declaration() {
    if !clang_available() {
        return;
    }
    let body = "const char *m_name(struct m_inst *ins) \
                { if (ins->alias) { return ins->alias; } return ins->name; }";
    let (status, reasons, _) = name_row(body, NAME_READER);
    assert_eq!(status, AnalysisStatus::Safe, "{reasons:?}");
    assert!(
        !reasons
            .iter()
            .any(|text| text.contains("withdrawn against the summary")),
        "{reasons:?}"
    );
    // A single member read is the same shape.
    let single = "const char *m_name(struct m_inst *ins) { return ins->name; }";
    let (status, reasons, _) = name_row(single, NAME_READER);
    assert_eq!(status, AnalysisStatus::Safe, "{reasons:?}");
}

/// **A body returning a fresh allocation under a `Derived` declaration is
/// withdrawn.** W4 derives an `Owned` result, a duty contradiction, so the
/// result key decides and the derived-result route is never consulted for it
/// (it refuses a tracked local allocation and never publishes `Owned` anyway).
/// The caller, no longer told the result is borrowed, holds an unaccounted
/// acquisition: a provisional `Unsafe` of this synthetic projection, the same
/// direction as `chunk_lifecycle_copy_body_withdraws_declaration`. Measured:
/// base, card tip and this tip all withdraw (`Unsafe`).
#[test]
fn a_fresh_allocation_under_a_derived_declaration_is_withdrawn() {
    if !clang_available() {
        return;
    }
    let body = "const char *m_name(struct m_inst *ins) \
                { char *copy = m_alloc(8); (void) ins; return copy; }";
    let reader = "void caller(struct m_inst *ins) { const char *n = m_name(ins); (void) n; }\n";
    let (status, reasons, census) = name_row(body, reader);
    assert_eq!(status, AnalysisStatus::Unsafe, "{reasons:?}");
    assert_eq!(
        census,
        Some(ModeOutcome::Contradicted(
            ModeRefusal::ResultCustodyContradiction
        ))
    );
}

/// **The refinement admits only what it validates.** Bodies whose ordinary
/// summary is `None` and which the derived-result route does not match to the
/// declaration stay withdrawn with `mode-refinement-contradiction`: a body
/// that only returns `NULL` (no member read, so no derived result), a member
/// and a member read through an offset of the formal, which rule 13a's
/// structural check accepts but the derived-result route does not publish as
/// the declared borrowed extent. Measured: base `Safe` (the duty relation alone
/// admitted both), card tip and this tip `Unknown`, withdrawn. (A member read
/// of a *different* formal than the declared base never reaches this gate:
/// rule 13a withdraws that declaration first and the body's own validated
/// summary governs.)
#[test]
fn a_derived_declaration_the_route_does_not_validate_stays_withdrawn() {
    if !clang_available() {
        return;
    }
    for body in [
        "const char *m_name(struct m_inst *ins) { (void) ins; return 0; }",
        "const char *m_name(struct m_inst *ins) { struct m_inst *o = ins + 1; return o->name; }",
    ] {
        let (status, reasons, _) = name_row(body, NAME_READER);
        assert_eq!(status, AnalysisStatus::Unknown, "{body}: {reasons:?}");
        assert!(
            reasons.contains(&withdrawal("m_name", ModeRefusal::RefinementContradiction)),
            "{body}: {reasons:?}"
        );
    }
}

/// Card PARENTHESISED-BASE-HIDES-CONTRACT-CONTRADICTION: a body that spells
/// the member's base in parentheses derives what the plain spelling derives.
/// Before the card it derived nothing, so a contradicted declaration stood and
/// the caller was `Safe`, and an honest accessor was refused.
#[test]
fn a_parenthesised_base_is_compared_as_the_plain_spelling() {
    if !clang_available() {
        return;
    }
    let refuted = ModeOutcome::Contradicted(ModeRefusal::RefinementContradiction);
    for body in [
        "{ struct m_inst *o = ins + 1; return o->name; }",
        "{ struct m_inst *o = ins + 1; return (o)->name; }",
        "{ struct m_inst *o = ins + 1; return ((o))->name; }",
        "{ struct m_inst *o = ins + 1; return (*o).name; }",
        "{ struct m_inst *o = ins + 1; return ((o)->name); }",
    ] {
        let full = format!("const char *m_name(struct m_inst *ins) {body}");
        let (status, reasons, census) = name_row(&full, NAME_READER);
        assert_eq!(status, AnalysisStatus::Unknown, "{body}: {reasons:?}");
        assert_eq!(census, Some(refuted), "{body}");
    }
    for body in [
        "{ return ins->name; }",
        "{ return (ins)->name; }",
        "{ return ((ins)->name); }",
        "{ if ((ins)->alias) { return (ins)->alias; } return (ins)->name; }",
    ] {
        let full = format!("const char *m_name(struct m_inst *ins) {body}");
        let (status, reasons, _) = name_row(&full, NAME_READER);
        assert_eq!(status, AnalysisStatus::Safe, "{body}: {reasons:?}");
    }
    // An owned result found through a grouped read of another member.
    let owned = "const char *m_name(struct m_inst *ins) \
                 { char *copy = m_alloc(8); int k = (ins)->id; (void) k; return copy; }";
    let (_, _, census) = name_row(owned, NAME_READER);
    assert_eq!(
        census,
        Some(ModeOutcome::Contradicted(
            ModeRefusal::ResultCustodyContradiction
        ))
    );
}

/// **The `Borrowed`-declared, `Owned`-derived withdrawals stay.** The
/// refinement touches only a `None` result against a declared `Derived` one,
/// never a parameter, so the three census rows of that shape
/// (`cio_chunk_unlock`, `cio_file_native_resize`,
/// `flb_oauth2_invalidate_token`), decided on their census mode vectors, and
/// an end-to-end body of the same shape, are still withdrawn. Measured: base
/// `Safe`, card tip and this tip withdrawn.
#[test]
fn a_borrowed_declaration_over_an_owned_body_stays_withdrawn() {
    let owned = ResourceParameterMode::Owned { nullable: false };
    for (declared, derived) in [
        (vec![ResourceParameterMode::Borrowed], vec![owned]),
        (
            vec![
                ResourceParameterMode::Borrowed,
                ResourceParameterMode::Borrowed,
            ],
            vec![owned, ResourceParameterMode::Borrowed],
        ),
    ] {
        assert_eq!(
            mode_withdrawal(
                &ResourceFunctionContract::new(declared.clone(), ResourceReturnMode::None),
                &ResourceFunctionContract::new(derived.clone(), ResourceReturnMode::None),
            ),
            Some(ModeRefusal::RefinementContradiction),
            "{declared:?} / {derived:?}"
        );
    }

    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_use(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_owned(p, nonnull);
    ensures normal resource_return_none();
}};

extern fn m_touch(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
void m_use(void *p);
void m_touch(void *p);
void m_touch(void *p) {{ m_use(p); }}
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_touch(h); m_free(h); }} }}
"
    );
    assert_eq!(
        outcomes(&source, &contracts).get("m_touch"),
        Some(&ModeOutcome::Contradicted(
            ModeRefusal::RefinementContradiction
        ))
    );
    let summary = analyse(&source, &contracts);
    let caller = function(&summary, "caller");
    assert_ne!(
        caller.status,
        AnalysisStatus::Safe,
        "{:?}",
        unsupported(caller)
    );
    assert!(
        unsupported(caller).contains(&withdrawal("m_touch", ModeRefusal::RefinementContradiction)),
        "{:?}",
        unsupported(caller)
    );
}

/// The narrowed decision over every (declared result, ordinary result,
/// alternative) triple of `refinementResultDomain`, at one borrowed parameter,
/// computed from [`compared_summary`] and [`mode_withdrawal`] and tied to
/// Lean's `the_compared_checksum_is_pinned`. Beside it, the decided facts the
/// checksum stands for: the alternative is read only for a declared `Derived`
/// result over an ordinary `None`, only a `Derived` alternative is taken, and
/// a duty contradiction or a parameter refinement is never admitted.
#[test]
fn the_compared_domain_checksum_matches_the_lean_decision() {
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
    let code = |refusal: Option<ModeRefusal>| -> usize {
        match refusal {
            None => 0,
            Some(ModeRefusal::ParameterCustodyContradiction) => 1,
            Some(ModeRefusal::ResultCustodyContradiction) => 2,
            Some(ModeRefusal::RefinementContradiction) => 3,
            Some(ModeRefusal::UnreadBaseNoSummary) => 4,
        }
    };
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
                let compared = compared_summary(&declared, &ordinary, *alternative);
                if compared != ordinary {
                    assert!(
                        matches!(declared_result, ResourceReturnMode::Derived { .. })
                            && derived_result == ResourceReturnMode::None
                            && matches!(alternative, Some(ResourceReturnMode::Derived { .. })),
                        "{declared_result:?} / {derived_result:?} / {alternative:?}"
                    );
                }
                if let Some(refusal) = mode_contradiction(&declared, &ordinary) {
                    assert_eq!(mode_withdrawal(&declared, &compared), Some(refusal));
                }
                verdicts.push(code(mode_withdrawal(&declared, &compared)));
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
        checksum, 650_708,
        "the Lean namespace decides the same domain to the same checksum"
    );
    // A parameter refinement is never repaired by an alternative.
    let declared = ResourceFunctionContract::new(
        [ResourceParameterMode::Borrowed],
        derived(DerivedExtent::Borrowed, true),
    );
    let ordinary = ResourceFunctionContract::new(
        [ResourceParameterMode::Owned { nullable: false }],
        ResourceReturnMode::None,
    );
    assert_eq!(
        mode_withdrawal(
            &declared,
            &compared_summary(
                &declared,
                &ordinary,
                Some(derived(DerivedExtent::Borrowed, true))
            )
        ),
        Some(ModeRefusal::RefinementContradiction)
    );
}

/// The three census rows of the `Derived`-declared / `None`-derived shape,
/// re-examined under the narrowed comparison on reproductions of their bodies
/// (Fluent Bit `26af7778b`) under their production declarations, each with an
/// in-unit reader so the gate's decision is visible at a call site.
///
/// * `ctr_resource_span_get_resource` (`return resource_span->resource;`):
///   one member read of the borrowed formal under the declared
///   `resource_return_borrowed_from(_, nullable)`. The derived-result route
///   publishes the same `Derived(0, Borrowed)` result: **admitted**.
/// * `ctr_id_get_buf` (`return cid->buf;` from a `void *` function over a
///   `cfl_sds_t` member): card `LOADER-ABI-MODES-REFINEMENT-ORDERING` extends
///   rule 119's AST confirmation to unwrap an implicit pointer-to-pointer
///   `BitCast` (`char *` to `void *`), so the route publishes the declared
///   `Derived(0, Borrowed)` result and the declaration is **admitted**.
/// * `yyjson_doc_get_root` (`return doc ? doc->root : NULL;`): declared
///   `resource_return_interior(doc, nullable)` over a `const` formal and a
///   non-`const` result. The route's `Borrowed` result is not soundly covered
///   by `Interior`, so it stays **withdrawn** with
///   `mode-refinement-contradiction` — fail-closed (precision, not soundness).
#[test]
fn the_derived_census_rows_under_the_narrowed_comparison() {
    if !clang_available() {
        return;
    }
    let reader_status = |module: &str, text: &str, source: &str| {
        let contracts =
            load_resource_contract_sources(&BTreeMap::from([(module.to_owned(), text.to_owned())]))
                .expect("the production module loads");
        let outcome = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source,
                ..Default::default()
            },
            "caller",
            &contracts,
        )
        .unwrap_or_else(|error| panic!("Clang accepts the fixture: {error:?}\n{source}"));
        let summary = match &outcome {
            UnrestrictedLegacyResult::Safe(certificate) => certificate.summary.clone(),
            UnrestrictedLegacyResult::Unsafe(summary) => summary.clone(),
            UnrestrictedLegacyResult::Unknown { partial, .. } => {
                partial.clone().expect("a partial summary")
            }
        };
        let caller = function(&summary, "caller");
        (caller.status, unsupported(caller))
    };

    let builders = include_str!(
        "../../../providers/quirin-provider-ctraces/contracts/ctraces/builders_otel.qv"
    );
    let (status, reasons) = reader_status(
        "ctraces/builders_otel.qv",
        builders,
        "struct ctrace_resource { int dropped; };
struct ctrace_resource_span { struct ctrace_resource *resource; };
struct ctrace_resource *ctr_resource_span_get_resource(struct ctrace_resource_span *resource_span)
{
    return resource_span->resource;
}
int caller(struct ctrace_resource_span *span)
{
    struct ctrace_resource *r = ctr_resource_span_get_resource(span);
    return r != 0;
}
",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{reasons:?}");

    let core = include_str!(
        "../../../providers/quirin-provider-ctraces/contracts/ctraces/resource_mpack_core.qv"
    );
    let (status, reasons) = reader_status(
        "ctraces/resource_mpack_core.qv",
        core,
        "typedef char *cfl_sds_t;
struct ctrace_id { cfl_sds_t buf; };
void *ctr_id_get_buf(struct ctrace_id *cid)
{
    return cid->buf;
}
int caller(struct ctrace_id *cid)
{
    void *b = ctr_id_get_buf(cid);
    return b != 0;
}
",
    );
    assert_eq!(status, AnalysisStatus::Safe, "{reasons:?}");

    // Negative controls for card LOADER-ABI-MODES-REFINEMENT-ORDERING:
    // explicit C-style casts and integer-to-pointer casts are NOT unwrapped by
    // rule 119's implicit pointer-conversion rule and stay withdrawn.
    for (label, body) in [
        ("explicit_c_cast", "return (void *)cid->buf;"),
        ("int_to_ptr_cast", "return (void *)cid->len;"),
    ] {
        let source = format!(
            "typedef char *cfl_sds_t;
struct ctrace_id {{ cfl_sds_t buf; __SIZE_TYPE__ len; }};
void *ctr_id_get_buf(struct ctrace_id *cid)
{{
    {body}
}}
int caller(struct ctrace_id *cid)
{{
    void *b = ctr_id_get_buf(cid);
    return b != 0;
}}
"
        );
        let (status, reasons) = reader_status("ctraces/resource_mpack_core.qv", core, &source);
        assert_eq!(status, AnalysisStatus::Unknown, "{label}: {reasons:?}");
        assert!(
            reasons.contains(&withdrawal(
                "ctr_id_get_buf",
                ModeRefusal::RefinementContradiction
            )),
            "{label}: {reasons:?}"
        );
    }

    // Positive control: ternary implicit pointer conversion and fixed-size
    // scalar array decay to `void *` are also confirmed by rule 119.
    for (label, struct_def, body) in [
        (
            "ternary_bitcast",
            "typedef char *cfl_sds_t; struct ctrace_id { cfl_sds_t buf; };",
            "return cid ? cid->buf : ((void *) 0);",
        ),
        (
            "array_decay_bitcast",
            "struct ctrace_id { char buf[16]; };",
            "return cid->buf;",
        ),
    ] {
        let source = format!(
            "{struct_def}
void *ctr_id_get_buf(struct ctrace_id *cid)
{{
    {body}
}}
int caller(struct ctrace_id *cid)
{{
    void *b = ctr_id_get_buf(cid);
    return b != 0;
}}
"
        );
        let (status, reasons) = reader_status("ctraces/resource_mpack_core.qv", core, &source);
        assert_eq!(status, AnalysisStatus::Safe, "{label}: {reasons:?}");
    }

    // Negative control: caller freeing the `void *` derived result returned by
    // `ctr_id_get_buf` is still refused (never `Safe`).
    {
        let sources = BTreeMap::from([
            ("ctraces/resource_mpack_core.qv".to_owned(), core.to_owned()),
            (
                "ambient.qv".to_owned(),
                format!("module contract;\n{AMBIENT}"),
            ),
        ]);
        let contracts = load_resource_contract_sources(&sources).expect("contracts load");
        let source = "typedef char *cfl_sds_t;
void m_free(void *p);
struct ctrace_id { cfl_sds_t buf; };
void *ctr_id_get_buf(struct ctrace_id *cid)
{
    return cid->buf;
}
void caller(struct ctrace_id *cid)
{
    void *b = ctr_id_get_buf(cid);
    if (b) { m_free(b); }
}
";
        let outcome = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source,
                ..Default::default()
            },
            "caller",
            &contracts,
        )
        .expect("Clang accepts caller-free negative control");
        assert!(
            !matches!(outcome, UnrestrictedLegacyResult::Safe(_)),
            "freeing a pointer-converted derived member must never be Safe"
        );
    }

    let inlines =
        include_str!("../../../providers/quirin-provider-yyjson/contracts/yyjson/inlines.qv");
    // Card PARENTHESISED-BASE-HIDES-CONTRACT-CONTRADICTION &
    // DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT: grouped spellings contradict
    // via PlainPlaces (RefinementContradiction). Card W44-CHAIN-TYPEDEF-ROOT
    // reads the `yyjson_doc` alias, so `(*doc).root` yields a summary too and is
    // withdrawn for the same contradiction.
    for (read, expected) in [
        ("doc->root", ModeRefusal::RefinementContradiction),
        ("(doc)->root", ModeRefusal::RefinementContradiction),
        ("((doc)->root)", ModeRefusal::RefinementContradiction),
        ("((doc))->root", ModeRefusal::RefinementContradiction),
        ("(*doc).root", ModeRefusal::RefinementContradiction),
    ] {
        let source = format!(
            "typedef struct yyjson_val {{ int tag; }} yyjson_val;
typedef struct yyjson_doc {{ yyjson_val *root; }} yyjson_doc;
static inline yyjson_val *yyjson_doc_get_root(const yyjson_doc *doc)
{{
    return doc ? {read} : ((void *) 0);
}}
int caller(const yyjson_doc *doc)
{{
    yyjson_val *root = yyjson_doc_get_root(doc);
    return root != 0;
}}
"
        );
        let (status, reasons) = reader_status("yyjson/inlines.qv", inlines, &source);
        assert_eq!(status, AnalysisStatus::Unknown, "{read}: {reasons:?}");
        assert!(
            reasons.contains(&withdrawal("yyjson_doc_get_root", expected)),
            "{read}: {reasons:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 8. Card DECLARED-BODY-UNREAD-BASE-KEEPS-CONTRACT
// ---------------------------------------------------------------------------

/// `QCore.DeclaredBodyUnreadBase.the_unread_base_checksum_is_pinned`: the
/// finite member-base classification domain in Rust matches Lean's checksum.
#[test]
fn the_unread_base_domain_checksum_matches_the_lean_decision() {
    const LEAN_CHECKSUM: usize = 44;
    let checksum: usize = MemberBaseKind::ALL
        .iter()
        .enumerate()
        .map(|(idx, kind)| (idx + 1) * if kind.is_unread() { 2 } else { 1 })
        .sum();
    assert_eq!(checksum, LEAN_CHECKSUM);
}

/// Fail-closed negative controls: a declared body that yields no summary and
/// reads a member through an unread base (directly, or through an undeclared
/// unsummarised in-unit callee) is withdrawn with `UnreadBaseNoSummary`, so
/// its caller cannot stay `Safe`.
#[test]
fn a_declared_body_reading_through_an_unread_base_is_withdrawn() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_touch(p: ptr<mut, u8>, flag: i32) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
}};
"
    ));
    let header = format!(
        "{AMBIENT_C}\
struct box {{ void *item; }};
struct box *m_pick(struct box *b);
"
    );

    // Direct unread member bases in the declared body itself.
    for (label, body) in [
        (
            "deref_dot",
            "if (flag) { m_free((*((struct box *)p)).item); }",
        ),
        (
            "subscript_dot",
            "struct box *b = (struct box *)p; if (flag) { m_free(b[0].item); }",
        ),
        (
            "cast_arrow",
            "if (flag) { m_free(((struct box *)p)->item); }",
        ),
        (
            "call_arrow",
            "if (flag) { m_free(m_pick((struct box *)p)->item); }",
        ),
        (
            "ternary_arrow",
            "struct box *b = (struct box *)p; if (flag) { m_free((flag ? b : b)->item); }",
        ),
        (
            "addr_arrow",
            "struct box local; local.item = p; if (flag) { m_free((&local)->item); }",
        ),
        (
            "arith_arrow",
            "struct box *b = (struct box *)p; if (flag) { m_free((b + 0)->item); }",
        ),
        (
            "postfix_inc_arrow",
            "struct box *b = (struct box *)p; if (flag) { m_free(b++->item); }",
        ),
    ] {
        let source = format!(
            "{header}\
void m_touch(void *p, int flag);
void m_touch(void *p, int flag) {{ {body} }}
void caller(int flag) {{ void *h = m_alloc(8); if (h) {{ m_touch(h, flag); m_free(h); }} }}
"
        );
        let measured = outcomes(&source, &contracts);
        assert_eq!(
            measured.get("m_touch"),
            Some(&ModeOutcome::Contradicted(ModeRefusal::UnreadBaseNoSummary)),
            "{label}: expected UnreadBaseNoSummary"
        );
        let summary = analyse(&source, &contracts);
        let caller = function(&summary, "caller");
        assert_eq!(caller.status, AnalysisStatus::Unknown, "{label}");
        assert!(
            unsupported(caller).contains(&withdrawal("m_touch", ModeRefusal::UnreadBaseNoSummary)),
            "{label}: {:?}",
            unsupported(caller)
        );
    }

    // Undeclared unsummarised in-unit callees (1 hop and 2 hops) spelling
    // grouped or subscripted bases.
    for (label, helpers) in [
        (
            "one_hop_grouped",
            "static void helper(struct box *b, int flag) { if (flag) { m_free((b)->item); } }
void m_touch(void *p, int flag) { helper((struct box *)p, flag); }",
        ),
        (
            "two_hop_subscript",
            "static void leaf(struct box *b, int flag) { if (flag) { m_free(b[0].item); } }
static void mid(struct box *b, int flag) { leaf(b, flag); }
void m_touch(void *p, int flag) { mid((struct box *)p, flag); }",
        ),
    ] {
        let source = format!(
            "{header}\
void m_touch(void *p, int flag);
{helpers}
void caller(int flag) {{ void *h = m_alloc(8); if (h) {{ m_touch(h, flag); m_free(h); }} }}
"
        );
        let measured = outcomes(&source, &contracts);
        assert_eq!(
            measured.get("m_touch"),
            Some(&ModeOutcome::Contradicted(ModeRefusal::UnreadBaseNoSummary)),
            "{label}: expected UnreadBaseNoSummary"
        );
        let summary = analyse(&source, &contracts);
        let caller = function(&summary, "caller");
        assert_eq!(caller.status, AnalysisStatus::Unknown, "{label}");
        assert!(
            unsupported(caller).contains(&withdrawal("m_touch", ModeRefusal::UnreadBaseNoSummary)),
            "{label}: {:?}",
            unsupported(caller)
        );
    }
}

/// Positive controls: a declared `NoSummary` body with no unread member base
/// (including C99 designated initializers `{ [0].x = 1 }` and `{ .x = 1 }`,
/// or calling a summarised undeclared helper) stays `ModeOutcome::NoSummary`
/// and keeps its declaration in force.
#[test]
fn a_declared_no_summary_body_without_unread_base_keeps_its_declaration() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_sink(p: ptr<mut, u8>, keep: i32) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_borrowed(keep);
    ensures normal resource_return_none();
}};
"
    ));
    let source = format!(
        "{AMBIENT_C}\
struct pair {{ int x; int y; }};
static void ok_helper(int k) {{ (void)k; }}
void m_sink(void *p, int keep);
void m_sink(void *p, int keep) {{
    struct pair arr[2] = {{ [0].x = 1, [1].y = 2 }};
    struct pair single = {{ .x = 1, .y = 2 }};
    (void)arr;
    ok_helper(single.x);
    if (keep) {{ return; }}
    m_free(p);
}}
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_sink(h, 0); }} }}
"
    );
    let measured = outcomes(&source, &contracts);
    assert_eq!(measured.get("m_sink"), Some(&ModeOutcome::NoSummary));
    let summary = analyse(&source, &contracts);
    assert_eq!(function(&summary, "caller").status, AnalysisStatus::Safe);
}

/// Exemption of the same card: a body that is one store of an integer to an
/// untracked member cannot contradict "borrowed, returns nothing", so its
/// declaration stays. Every near miss stays withdrawn.
#[test]
fn a_declared_body_that_only_stores_an_integer_keeps_its_declaration() {
    let contracts = load(&format!(
        "{AMBIENT}
extern fn m_touch(p: ptr<mut, u8>, n: i32, q: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_borrowed(q);
    ensures normal resource_return_none();
}};
extern fn m_hold(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_user_added(p, users);
    ensures normal resource_return_none();
}};
"
    ));
    let measure = |body: &str| {
        let source = format!(
            "{AMBIENT_C}\
struct box {{ int n; int users; void *item; void *keep; struct box *next; }};
int m_side(void);
void m_touch(void *p, int n, void *q);
void m_touch(void *p, int n, void *q) {{ {body} }}
void caller(void) {{ void *h = m_alloc(8); if (h) {{ m_touch(h, 1, 0); m_free(h); }} }}
"
        );
        let outcome = outcomes(&source, &contracts).get("m_touch").cloned();
        let summary = analyse(&source, &contracts);
        let caller = function(&summary, "caller");
        (outcome, caller.status)
    };
    // W45-SUB-OBJECT-STORE-PREFIX reads the cast store, so the body now has a
    // summary, which agrees with the declaration; the caller is unchanged.
    assert_eq!(
        measure("((struct box *) p)->n = n;"),
        (Some(ModeOutcome::Agreed), AnalysisStatus::Safe)
    );
    // Card CG11-UNREAD-POINTER-PLACES: a body that stores a pointer member of
    // its caller's object publishes no summary, so `item = 0` states none.
    for body in [
        "((struct box *) p)[n].item = 0;",
        "((struct box *) ((char *) p - 16))->n = 0;",
        "(*(struct box *) p).n = n;",
    ] {
        assert_eq!(
            measure(body),
            (Some(ModeOutcome::NoSummary), AnalysisStatus::Safe),
            "{body}"
        );
    }
    for body in [
        // A pointer is kept, also behind a cast.
        "((struct box *) p)->keep = q;",
        "((struct box *) p)->keep = p;",
        "((struct box *) p)->keep = (void *) n;",
        // A call, in the place or beside the store.
        "((struct box *) p)[m_side()].n = n;",
        "((struct box *) p)->n = m_side();",
        "((struct box *) p)->n = n; m_free(((struct box *) p)->item);",
        // More than one store, or a write in the place.
        "((struct box *) p)->n = n; ((struct box *) p)->keep = q;",
        "((struct box *) p)[n++].n = 0;",
        "((struct box *) p)->n = n = 0;",
    ] {
        let (outcome, caller) = measure(body);
        assert_eq!(
            outcome,
            Some(ModeOutcome::Contradicted(ModeRefusal::UnreadBaseNoSummary)),
            "{body}"
        );
        assert_eq!(caller, AnalysisStatus::Unknown, "{body}");
    }
    // Likewise summarised since W45-SUB-OBJECT-STORE-PREFIX: a compound
    // assignment, a condition, and a member a contract counts users in. They
    // contradicted the declaration for want of a summary; the caller, which
    // has other evidence, was `Safe` before and after.
    for body in [
        "((struct box *) p)->n += n;",
        "if (n) ((struct box *) p)->n = n;",
        "((struct box *) p)->users = 0;",
    ] {
        assert_eq!(
            measure(body),
            (Some(ModeOutcome::Agreed), AnalysisStatus::Safe),
            "{body}"
        );
    }
}
