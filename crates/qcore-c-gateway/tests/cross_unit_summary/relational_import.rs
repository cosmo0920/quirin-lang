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

//! Card **CROSS-UNIT-RELATIONAL-IMPORT** (rule 4c, amended).
//!
//! Three homes whose summary is a relational disposition rather than a W4
//! record, each under one environment and one set of build inputs:
//!
//! * the review's acceptance case 3 wrapper (rule 12s forwarding,
//!   [`SETTER`]);
//! * an exit-specific helper (rule 11r, [`EXIT_HOME`]);
//! * an exit-specific out-slot helper whose relation rests on rule 11r(7)'s
//!   `effective-type:` premise ([`PREMISED_HOME`]).
//!
//! At base (probe commit) each home exported nothing and its caller in
//! another unit stayed `Unknown`. Now each crosses one import with its whole
//! disposition, and the cross-unit variant of every caller decides exactly
//! as the local variant does; each mismatch withdraws the import.
//!
//! Every fixture is model-independent: sizes are spelled `__SIZE_TYPE__`,
//! the only scalar out formal is `unsigned int` (32 bits under LP64 and
//! LLP64 alike), and no `long` appears at a contract position.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, CrossUnitExport, ResourceContracts, UnrestrictedLegacyResult,
    analyze_prepared_translation_unit_with_cross_unit, check_legacy_safety_certificate,
    export_cross_unit_homes,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::CrossUnitObligation;

use super::obligation_carry::{
    NULLABLE_LEAF, PRELUDE, SETTER, WRAPPER, WRAPPER_PROTOTYPE, caller, chain_environment, row,
    unit,
};

/// Rule 11r's exit-specific shape over the chain's array: released on 0,
/// borrowed on -1.
const EXIT_HOME: &str = "int ctr_release_if(struct cfl_array *array, int done)\n\
{ if (done) { cfl_array_destroy(array); return 0; } return -1; }\n";

const EXIT_PROTOTYPE: &str = "int ctr_release_if(struct cfl_array *array, int done);\n";

const EXIT: &str = "ctr_release_if";

/// Its caller: the array is destroyed only where the helper kept it.
const EXIT_CALLER: &str = "int caller(void)\n\
{ struct cfl_array *array = cfl_array_create(4); if (array == 0) { return -1; } \
if (ctr_release_if(array, 1) != 0) { cfl_array_destroy(array); return -1; } return 0; }\n";

/// Rule 11r(7)'s premised shape (chunkio's `cio_utils_read_file`): a pointer
/// out slot written before a store through a second, `unsigned int` out
/// formal.
const PREMISED_CONTRACTS: &str = "module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8> contract { requires resource_contract_v1; \
ensures normal resource_borrowed(n); ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit contract { requires resource_contract_v1; \
ensures normal resource_released(p, nullable); ensures normal resource_return_none(); };\n";

const PREMISED_PRELUDE: &str =
    "char *x_alloc(__SIZE_TYPE__ n);\nvoid x_free(void *p);\ntypedef unsigned int x_size_t;\n";

/// Rule 11r(7) reads a line holding exactly one write, so each statement
/// has its own line.
const PREMISED_HOME: &str = "int x_read(char **buf, x_size_t *size)\n{\n char *data;\n \
data = x_alloc(8);\n if (!data) {\n return -1;\n }\n *buf = data;\n *size = 8;\n return 0;\n}\n";

const PREMISED_PROTOTYPE: &str = "int x_read(char **buf, x_size_t *size);\n";

const PREMISED: &str = "x_read";

const PREMISED_CALLER: &str = "int caller(void)\n\
{ char *b; x_size_t n; if (x_read(&b, &n) != 0) return -1; x_free(b); return 0; }\n";

pub(super) const PREMISE: &str = "11r:effective-type: a non-character integer or enumeration \
store through another out formal does not modify a pointer out slot (C11 6.5p7)";

fn premised_environment() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "premised.qv".to_owned(),
        PREMISED_CONTRACTS.to_owned(),
    )]))
    .expect("premised declarations")
}

/// One caller of a home, in the local variant (the home defined in the
/// caller's unit) and the cross-unit variant (only its prototype), with
/// whether it validates: the unchecked chain caller never does, because the
/// wrapper's `nonnull` requirement is not widened.
pub(super) struct Caller {
    pub(super) local: String,
    pub(super) cross: String,
    pub(super) validates: bool,
}

/// One relational home: its name, environment, home unit, its row's
/// premises and its callers.
pub(super) struct Home {
    pub(super) name: &'static str,
    pub(super) environment: ResourceContracts,
    pub(super) home: String,
    pub(super) premises: Vec<String>,
    pub(super) callers: Vec<Caller>,
}

/// The three homes, each under one environment and one set of build inputs.
pub(super) fn homes() -> Vec<Home> {
    vec![
        Home {
            name: SETTER,
            environment: chain_environment(),
            home: format!("{PRELUDE}{WRAPPER}"),
            premises: Vec::new(),
            callers: [true, false]
                .into_iter()
                .map(|checked| {
                    let body = caller("ctr_span_set_attribute_array(span, key, array)", checked);
                    Caller {
                        local: format!("{PRELUDE}{WRAPPER}{body}"),
                        cross: format!("{PRELUDE}{WRAPPER_PROTOTYPE}{body}"),
                        validates: checked,
                    }
                })
                .collect(),
        },
        Home {
            name: EXIT,
            environment: chain_environment(),
            home: format!("{PRELUDE}{EXIT_HOME}"),
            premises: Vec::new(),
            callers: vec![Caller {
                local: format!("{PRELUDE}{EXIT_HOME}{EXIT_CALLER}"),
                cross: format!("{PRELUDE}{EXIT_PROTOTYPE}{EXIT_CALLER}"),
                validates: true,
            }],
        },
        Home {
            name: PREMISED,
            environment: premised_environment(),
            home: format!("{PREMISED_PRELUDE}{PREMISED_HOME}"),
            premises: vec![PREMISE.to_owned()],
            callers: vec![Caller {
                local: format!("{PREMISED_PRELUDE}{PREMISED_HOME}{PREMISED_CALLER}"),
                cross: format!("{PREMISED_PRELUDE}{PREMISED_PROTOTYPE}{PREMISED_CALLER}"),
                validates: true,
            }],
        },
    ]
}

/// The caller row's status, premises and leaves in `source`.
pub(super) fn caller_row(
    source: &str,
    environment: &ResourceContracts,
    homes: &[qcore_c_gateway::legacy_c::CrossUnitHomeEvidence],
) -> (AnalysisStatus, Vec<String>, String) {
    let result = analyze_prepared_translation_unit_with_cross_unit(
        &unit(source),
        "caller",
        environment,
        homes,
    )
    .expect("caller unit");
    row(&result, "caller")
}

/// The local variant: a validating caller is `Safe` resting on the home's
/// premises; the unchecked chain caller is `Unknown` at the wrapper's
/// non-null requirement.
pub(super) fn assert_local(
    home: &Home,
    caller: &Caller,
    measured: &(AnalysisStatus, Vec<String>, String),
) {
    let (status, premises, leaves) = measured;
    if caller.validates {
        assert_eq!(
            (*status, premises.clone()),
            (AnalysisStatus::Safe, home.premises.clone()),
            "{}: {leaves}",
            home.name
        );
    } else {
        assert_eq!(*status, AnalysisStatus::Unknown, "{}: {leaves}", home.name);
        assert!(leaves.contains(NULLABLE_LEAF), "{}: {leaves}", home.name);
    }
}

/// The home's one export.
fn export_of(home: &Home) -> CrossUnitExport {
    let prepared = unit(&home.home);
    let result = analyze_prepared_translation_unit_with_cross_unit(
        &prepared,
        home.name,
        &home.environment,
        &[],
    )
    .expect("home unit");
    let (status, premises, leaves) = row(&result, home.name);
    assert_eq!(
        (status, premises),
        (AnalysisStatus::Safe, home.premises.clone()),
        "{}: {leaves}",
        home.name
    );
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        panic!("{}: home unit not Safe: {result:?}", home.name);
    };
    assert!(
        certificate
            .summaries
            .iter()
            .all(|record| record.function != home.name),
        "{}: the home has a W4 record",
        home.name
    );
    let mut exports = export_cross_unit_homes(
        &prepared,
        &home.environment,
        &BTreeSet::from([home.name.to_owned()]),
        &"a".repeat(64),
    )
    .expect("home export");
    assert_eq!(exports.len(), 1, "{}: {exports:?}", home.name);
    exports.remove(0)
}

/// The premises a home's export carries (`rule:name`).
fn carried(export: &CrossUnitExport) -> Vec<String> {
    export
        .obligations
        .iter()
        .map(|obligation| format!("{}:{}", obligation.rule, obligation.name))
        .collect()
}

/// The caller's environment: the base, the relational import, its expected
/// identity, its premises and the link premise.
fn importing(base: &ResourceContracts, export: &CrossUnitExport) -> ResourceContracts {
    let mut environment = base.clone();
    let name = export.home.function.clone();
    environment.set_cross_unit_relational_imports(BTreeMap::from([(
        name.clone(),
        export.relational.clone().expect("a relational export"),
    )]));
    environment.set_cross_unit_import_identities(BTreeMap::from([(
        name.clone(),
        export.home.import_identity(),
    )]));
    environment
        .set_cross_unit_import_obligations(BTreeMap::from([(name, export.obligations.clone())]));
    environment.set_link_resolution_sha256(Some(export.home.link_resolution_sha256.clone()));
    environment
}

/// The three-variant comparison: each home exports its whole disposition
/// (classes, bases and premises), and every caller decides in the cross-unit
/// variant exactly as in the local one: `Safe` resting on the home's
/// premises, or, for the unchecked chain caller, `Unknown` at the wrapper's
/// non-null requirement (never widened). A `Safe` caller's certificate
/// replays the home and the caller.
#[test]
fn a_relational_home_crosses_and_agrees_with_the_local_variant() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    for home in homes() {
        let export = export_of(&home);
        let relational = export.relational.as_ref().expect("a relational export");
        assert!(relational.contract.classes.len() >= 2, "{}", home.name);
        assert!(!relational.bases.is_empty(), "{}: no base", home.name);
        assert_eq!(carried(&export), home.premises, "{}", home.name);
        let environment = importing(&home.environment, &export);
        for caller in &home.callers {
            assert_local(
                &home,
                caller,
                &caller_row(&caller.local, &home.environment, &[]),
            );
            assert_local(
                &home,
                caller,
                &caller_row(
                    &caller.cross,
                    &environment,
                    std::slice::from_ref(&export.home),
                ),
            );
            let result = analyze_prepared_translation_unit_with_cross_unit(
                &unit(&caller.cross),
                "caller",
                &environment,
                std::slice::from_ref(&export.home),
            )
            .expect("caller unit");
            if let UnrestrictedLegacyResult::Safe(certificate) = &result {
                check_legacy_safety_certificate(certificate).expect("home and caller replay");
            }
        }
    }
}

/// The checked chain caller's certificate under the cross-unit import.
fn chain_certificate() -> (
    Home,
    CrossUnitExport,
    qcore_c_gateway::legacy_c::LegacySafetyCertificate,
) {
    let home = homes().remove(0);
    let export = export_of(&home);
    let result = analyze_prepared_translation_unit_with_cross_unit(
        &unit(&home.callers[0].cross),
        "caller",
        &importing(&home.environment, &export),
        std::slice::from_ref(&export.home),
    )
    .expect("caller unit");
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("caller unit not Safe: {result:?}");
    };
    (home, export, certificate)
}

fn refused(certificate: &qcore_c_gateway::legacy_c::LegacySafetyCertificate, phrase: &str) {
    let error = check_legacy_safety_certificate(certificate).expect_err("withdrawn");
    assert!(error.contains(phrase), "{phrase}: {error}");
}

/// Withdrawal on every mismatch the brief names, at the certificate check:
/// a different record, a stale home, a different link identity, a refuted
/// home body, a changed refutation table, a changed or withdrawn base, a
/// caller declaration (it wins), and an imported home (one hop).
#[test]
fn every_mismatch_withdraws_the_relational_import() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let (home, export, certificate) = chain_certificate();
    check_legacy_safety_certificate(&certificate).expect("the import replays");

    // A record that differs from the replay: a dropped class, a dropped base.
    let mut fewer = certificate.clone();
    let mut changed = export.relational.clone().expect("relational");
    changed.contract.classes.pop();
    fewer
        .contracts
        .set_cross_unit_relational_imports(BTreeMap::from([(SETTER.to_owned(), changed)]));
    refused(&fewer, "relational disposition differs");
    let mut baseless = certificate.clone();
    let mut changed = export.relational.clone().expect("relational");
    changed.bases.clear();
    baseless
        .contracts
        .set_cross_unit_relational_imports(BTreeMap::from([(SETTER.to_owned(), changed)]));
    refused(&baseless, "relational disposition differs");
    // The import dropped while its home is held.
    let mut dropped = certificate.clone();
    dropped
        .contracts
        .set_cross_unit_relational_imports(BTreeMap::new());
    refused(&dropped, "relational disposition differs");

    // A stale home and a different link identity.
    let mut stale = certificate.clone();
    stale.cross_unit_homes[0].preprocessed_source.push(' ');
    assert!(check_legacy_safety_certificate(&stale).is_err());
    let mut relinked = certificate.clone();
    relinked.cross_unit_homes[0].link_resolution_sha256 = "b".repeat(64);
    refused(&relinked, "link premise differs");

    // A changed base: the caller holds `ctr_attributes_set_array` with a
    // nullable `value` (the home saw it non-null), or withdrawn.
    let widened = load_resource_contract_sources(&BTreeMap::from([(
        "chain.qv".to_owned(),
        super::obligation_carry::DECLARATIONS.replace("value, nonnull", "value, nullable"),
    )]))
    .expect("widened declarations");
    let mut rebased = certificate.clone();
    let mut environment = importing(&widened, &export);
    environment.set_cross_unit_relational_imports(
        certificate
            .contracts
            .cross_unit_relational_imports()
            .clone(),
    );
    rebased.contracts = environment;
    assert!(check_legacy_safety_certificate(&rebased).is_err());
    let error = analyze_prepared_translation_unit_with_cross_unit(
        &unit(&home.callers[0].cross),
        "caller",
        &importing(&widened, &export),
        std::slice::from_ref(&export.home),
    )
    .expect_err("a changed base is refused");
    assert!(
        error.to_string().contains("base declaration differs"),
        "{error}"
    );
    let mut withdrawn_base = importing(&home.environment, &export);
    withdrawn_base.withdraw_relational("ctr_attributes_set_array", "refuted".into());
    let error = analyze_prepared_translation_unit_with_cross_unit(
        &unit(&home.callers[0].cross),
        "caller",
        &withdrawn_base,
        std::slice::from_ref(&export.home),
    )
    .expect_err("a withdrawn base is refused");
    assert!(
        error.to_string().contains("base declaration differs"),
        "{error}"
    );

    // A caller declaration of the setter wins: the import is refused.
    let mut declared = importing(&home.environment, &export);
    declared.insert_relational(SETTER, export.relational.clone().expect("r").contract);
    let error = analyze_prepared_translation_unit_with_cross_unit(
        &unit(&home.callers[0].cross),
        "caller",
        &declared,
        std::slice::from_ref(&export.home),
    )
    .expect_err("a declared disposition wins");
    assert!(
        error
            .to_string()
            .contains("declared contract or disposition"),
        "{error}"
    );

    // One hop: an environment holding a relational import is no home base,
    // and a certificate whose home environment holds one is refused.
    assert!(
        export_cross_unit_homes(
            &unit(&home.home),
            &importing(&home.environment, &export),
            &BTreeSet::from([SETTER.to_owned()]),
            &"a".repeat(64),
        )
        .is_err()
    );
    let mut chained = certificate.clone();
    chained.cross_unit_homes[0]
        .environment
        .set_cross_unit_relational_imports(
            certificate
                .contracts
                .cross_unit_relational_imports()
                .clone(),
        );
    refused(&chained, "depends on another imported summary");
}

/// Rule 10g: a caller whose refutation table refutes a base the home rests
/// on (the exit-specific home's `cfl_array_destroy`), or whose table is not
/// the home's, withdraws the import.
#[test]
fn a_refuted_base_or_changed_table_withdraws_the_import() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = homes().remove(1);
    let export = export_of(&home);
    assert!(
        export
            .relational
            .as_ref()
            .expect("relational")
            .bases
            .contains_key("cfl_array_destroy")
    );
    let mut environment = importing(&home.environment, &export);
    environment.set_refuted_by_body(&BTreeMap::from([(
        "cfl_array_destroy".to_owned(),
        vec![qcore_schemas::contract_refutation::ContractRefutation {
            unit: "elsewhere.c".into(),
            kind: qcore_schemas::contract_refutation::RefutationKind::CountedUserClause,
            clause: "resource_released(array, nullable)".into(),
            origin: None,
            reason: "fixture".into(),
        }],
    )]));
    assert!(!environment.refuted_by_body().is_empty());
    let error = analyze_prepared_translation_unit_with_cross_unit(
        &unit(&home.callers[0].cross),
        "caller",
        &environment,
        std::slice::from_ref(&export.home),
    )
    .expect_err("a refuted base is refused");
    assert!(
        error.to_string().contains("refutation table differs"),
        "{error}"
    );
}

/// Rule 11r(7): the premised home's relation crosses with its premise in
/// the obligation slot; a slot that drops, adds or changes it withdraws the
/// import, and the caller row lists the premise.
#[test]
fn a_premised_relation_crosses_with_its_premise() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let home = homes().remove(2);
    let export = export_of(&home);
    assert_eq!(carried(&export), vec![PREMISE.to_owned()]);
    let environment = importing(&home.environment, &export);
    let (status, premises, leaves) = caller_row(
        &home.callers[0].cross,
        &environment,
        std::slice::from_ref(&export.home),
    );
    assert_eq!(
        (status, premises),
        (AnalysisStatus::Safe, vec![PREMISE.to_owned()]),
        "{leaves}"
    );
    let premise = export.obligations.iter().next().cloned().expect("premise");
    for slot in [
        BTreeSet::new(),
        BTreeSet::from([
            premise.clone(),
            CrossUnitObligation {
                rule: "11r".into(),
                name: "other".into(),
            },
        ]),
        BTreeSet::from([CrossUnitObligation {
            rule: "11r".into(),
            name: "other".into(),
        }]),
    ] {
        let mut changed = environment.clone();
        changed.set_cross_unit_import_obligations(BTreeMap::from([(
            PREMISED.to_owned(),
            slot.clone(),
        )]));
        let error = analyze_prepared_translation_unit_with_cross_unit(
            &unit(&home.callers[0].cross),
            "caller",
            &changed,
            std::slice::from_ref(&export.home),
        )
        .expect_err("a mismatched slot is refused");
        assert!(
            error.to_string().contains("obligations differ"),
            "{slot:?}: {error}"
        );
    }
}
