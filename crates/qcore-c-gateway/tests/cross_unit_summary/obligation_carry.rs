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

//! Card **CROSS-UNIT-OBLIGATION-CARRY** (rule 4c, amended).
//!
//! The probe pins the review's acceptance case 3 (CFL -> CTraces -> span
//! setter) in three variants under one environment and one set of build
//! inputs: the wrapper's body inlined at the call, the wrapper defined in the
//! caller's unit, and the wrapper in another unit. It also pins an
//! obligation-bearing home: rule 37's checked `rd_strdup` specification (the
//! real provider manifest) under a forwarding function whose `Safe` row
//! carries the `asserted_allocation` premise.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionScope, ResourceContracts,
    UnrestrictedLegacyResult, analyze_prepared_translation_unit_with_cross_unit,
    export_cross_unit_homes, prepare_translation_unit,
};
// The premised-home tests below read the real provider manifest and run only
// on Linux/glibc; on every other target their helpers are compiled out.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
use qcore_c_gateway::legacy_c::check_legacy_safety_certificate;
use qcore_contract::contract_loader::load_resource_contract_sources;

/// The pinned provider declarations the chain reads, verbatim in substance
/// (quirin-provider-cfl `sds_lifetime.qv`, quirin-provider-ctraces
/// `context_lifetime.qv`).
pub(super) const DECLARATIONS: &str = r"module contract;
extern fn cfl_kvlist_insert_array(list: ptr<mut, u8>, key: ptr<mut, u8>, value: ptr<mut, u8>) -> i32 contract { requires resource_contract_v1; ensures normal resource_borrowed(list); ensures normal resource_borrowed(key); ensures normal resource_on_return(eq, 0, resource_consumed(value, nullable)); ensures normal resource_on_return(ne, 0, resource_owned(value, nullable)); ensures normal resource_return_none(); };
extern fn ctr_attributes_set_array(attr: ptr<mut, u8>, key: ptr<mut, u8>, value: ptr<mut, u8>) -> i32 contract { requires resource_contract_v1; ensures normal resource_borrowed(attr); ensures normal resource_borrowed(key); ensures normal resource_on_return(eq, 0, resource_consumed(value, nonnull)); ensures normal resource_on_return(ne, 0, resource_owned(value, nonnull)); ensures normal resource_return_none(); };
extern fn cfl_array_create(slot_count: usize) -> ptr<mut, u8> contract { requires resource_contract_v1; ensures normal resource_borrowed(slot_count); ensures normal resource_return_owned(nullable); };
extern fn cfl_array_destroy(array: ptr<mut, u8>) -> unit contract { requires resource_contract_v1; ensures normal resource_released(array, nullable); ensures normal resource_return_none(); };
";

/// No `<stddef.h>`: the size type is spelled `__SIZE_TYPE__` (LLP64 notice).
pub(super) const PRELUDE: &str = "struct cfl_kvlist; struct cfl_array;\n\
struct ctrace_attributes { struct cfl_kvlist *kv; };\n\
struct ctrace_span { struct ctrace_attributes *attr; };\n\
int cfl_kvlist_insert_array(struct cfl_kvlist *list, char *key, struct cfl_array *value);\n\
int ctr_attributes_set_array(struct ctrace_attributes *attr, char *key, struct cfl_array *value);\n\
struct cfl_array *cfl_array_create(__SIZE_TYPE__ slot_count);\n\
void cfl_array_destroy(struct cfl_array *array);\n";

/// `ctr_span.c`'s wrapper, as written at both audited revisions.
pub(super) const WRAPPER: &str = "int ctr_span_set_attribute_array(struct ctrace_span *span, char *key, struct cfl_array *value)\n\
{ return ctr_attributes_set_array(span->attr, key, value); }\n";

pub(super) const WRAPPER_PROTOTYPE: &str = "int ctr_span_set_attribute_array(struct ctrace_span *span, char *key, struct cfl_array *value);\n";

pub(super) const SETTER: &str = "ctr_span_set_attribute_array";

/// The caller over `call` (the setter call taking `array`); `checked` tests
/// the created array before the call.
pub(super) fn caller(call: &str, checked: bool) -> String {
    let guard = if checked {
        "if (array == 0) { return -1; }"
    } else {
        ""
    };
    format!(
        "int caller(struct ctrace_span *span, char *key)\n{{ struct cfl_array *array = cfl_array_create(4); {guard} if ({call} != 0) {{ cfl_array_destroy(array); return -1; }} return 0; }}\n"
    )
}

pub(super) fn chain_environment() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "chain.qv".to_owned(),
        DECLARATIONS.to_owned(),
    )]))
    .expect("chain declarations")
}

pub(super) fn unit(source: &str) -> qcore_c_gateway::legacy_c::PreparedTranslationUnit {
    prepare_translation_unit(&C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    })
}

/// A row's status, its carried premises (`rule:name`) and its leaves.
pub(super) fn row(
    result: &UnrestrictedLegacyResult,
    function: &str,
) -> (AnalysisStatus, Vec<String>, String) {
    let summary = match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        UnrestrictedLegacyResult::Unknown { reason, .. } => {
            return (AnalysisStatus::Unknown, Vec::new(), reason.clone());
        }
    };
    let row = &summary.functions[function];
    assert!(row.rule_obligations.open.is_empty(), "{row:#?}");
    (
        row.status,
        row.rule_obligations
            .premises
            .iter()
            .map(|carriage| format!("{}:{}", carriage.rule, carriage.name))
            .collect(),
        format!("{:?}", row.diagnostics),
    )
}

pub(super) const NULLABLE_LEAF: &str = "nullable resource `array` used by a non-null contract";

/// Acceptance case 3, direct and local-wrapper variants: a checked array is
/// `Safe` and rests on no rule-package premise; an unchecked one stays
/// `Unknown` at the wrapper's non-null requirement in both variants (the
/// base declaration permits a nullable `value`, the wrapper's in-force
/// declaration does not, and nothing widens it).
#[test]
fn the_pilot_chain_direct_and_local_variants_agree() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let environment = chain_environment();
    for checked in [true, false] {
        let direct = unit(&format!(
            "{PRELUDE}{}",
            caller("ctr_attributes_set_array(span->attr, key, array)", checked)
        ));
        let direct =
            analyze_prepared_translation_unit_with_cross_unit(&direct, "caller", &environment, &[])
                .expect("direct variant");
        let local = unit(&format!(
            "{PRELUDE}{WRAPPER}{}",
            caller("ctr_span_set_attribute_array(span, key, array)", checked)
        ));
        let local =
            analyze_prepared_translation_unit_with_cross_unit(&local, "caller", &environment, &[])
                .expect("local-wrapper variant");
        let (wrapper, premises, _) = row(&local, SETTER);
        assert_eq!((wrapper, premises), (AnalysisStatus::Safe, Vec::new()));
        for (variant, result) in [("direct", &direct), ("local", &local)] {
            let (status, premises, leaves) = row(result, "caller");
            assert!(premises.is_empty(), "{variant}: {premises:?}");
            if checked {
                assert_eq!(status, AnalysisStatus::Safe, "{variant}: {leaves}");
            } else {
                assert_eq!(status, AnalysisStatus::Unknown, "{variant}: {leaves}");
                assert!(leaves.contains(NULLABLE_LEAF), "{variant}: {leaves}");
            }
        }
    }
}

/// Acceptance case 3, cross-unit variant: the wrapper's home row is `Safe`
/// and carries no rule-package obligation, and its summary is the
/// forwarding route's relational disposition (rule 12s), which W4 records
/// do not hold. Before card CROSS-UNIT-RELATIONAL-IMPORT there was nothing
/// to export; now the export is that disposition, carrying no premise
/// (`relational_import.rs` decides the caller under it). Without the import
/// in its environment the caller's call stays uncontracted.
#[test]
fn the_pilot_chain_cross_unit_variant_exports_its_disposition() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let environment = chain_environment();
    let home = unit(&format!("{PRELUDE}{WRAPPER}"));
    let result =
        analyze_prepared_translation_unit_with_cross_unit(&home, SETTER, &environment, &[])
            .expect("home unit");
    assert_eq!(row(&result, SETTER).0, AnalysisStatus::Safe);
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        panic!("home unit not Safe: {result:?}");
    };
    assert!(
        certificate
            .summaries
            .iter()
            .all(|record| record.function != SETTER),
        "the wrapper has a W4 record"
    );
    let exports = export_cross_unit_homes(
        &home,
        &environment,
        &BTreeSet::from([SETTER.to_owned()]),
        &"a".repeat(64),
    )
    .expect("home export");
    let [export] = exports.as_slice() else {
        panic!("one export expected: {exports:?}");
    };
    assert!(export.relational.is_some() && export.obligations.is_empty());
    let caller = unit(&format!(
        "{PRELUDE}{WRAPPER_PROTOTYPE}{}",
        caller("ctr_span_set_attribute_array(span, key, array)", true)
    ));
    let result =
        analyze_prepared_translation_unit_with_cross_unit(&caller, "caller", &environment, &[])
            .expect("cross-unit caller");
    assert_eq!(row(&result, "caller").0, AnalysisStatus::Unknown);
}

/// The obligation-bearing home: `dup_name` forwards rule 37's checked
/// `rd_strdup` (`#include <assert.h>` names the source file, so the fixture
/// is a declared file).
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const HOME: &str = "#include <assert.h>\n\
char *strdup(const char *);\n\
static inline char *rd_strdup(const char *str) { char *p = strdup(str); assert(p); return p; }\n\
char *dup_name(const char *name) { return rd_strdup(name); }\n";

/// Its caller in another unit.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const HOME_CALLER: &str = "char *dup_name(const char *name);\n\
void free(void *ptr);\n\
void use_name(const char *name) { char *copy = dup_name(name); free(copy); }\n";

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn manifest_environment() -> ResourceContracts {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("repository root");
    qcore_contract::contract_loader::load_resource_contract_manifest(
        &root.join("cycle19-resource-contracts.json"),
    )
    .expect("provider manifest")
}

/// The home unit, as a declared file in a fresh directory.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn premised_home(tag: &str) -> qcore_c_gateway::legacy_c::PreparedTranslationUnit {
    let directory = std::env::temp_dir().join(format!(
        "qcore-cross-unit-carry-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).expect("fixture directory");
    std::fs::write(directory.join("home.c"), HOME).expect("fixture source");
    prepare_translation_unit(&C11TranslationUnit {
        source: HOME,
        dialect: qcore_c_gateway::legacy_c::CCompilerDialect::Gnu17,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        input: qcore_c_gateway::legacy_c::CSourceInput::DeclaredFile {
            spelled: "home.c".into(),
            directory,
        },
        ..Default::default()
    })
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn asserted_allocation() -> Vec<String> {
    vec!["37:asserted_allocation".to_owned()]
}

/// The caller's environment: the base, the import, its expected identity,
/// its residual obligations and the link premise.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn importing(
    base: &ResourceContracts,
    export: &qcore_c_gateway::legacy_c::CrossUnitExport,
    obligations: BTreeSet<qcore_schemas::contract::CrossUnitObligation>,
) -> ResourceContracts {
    let mut environment = base.clone();
    environment.set_inferred_imports(BTreeMap::from([(
        "dup_name".to_owned(),
        export.contract.clone(),
    )]));
    environment.set_cross_unit_import_identities(BTreeMap::from([(
        "dup_name".to_owned(),
        export.home.import_identity(),
    )]));
    environment
        .set_cross_unit_import_obligations(BTreeMap::from([("dup_name".to_owned(), obligations)]));
    environment.set_link_resolution_sha256(Some(export.home.link_resolution_sha256.clone()));
    environment
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn obligation(name: &str) -> qcore_schemas::contract::CrossUnitObligation {
    qcore_schemas::contract::CrossUnitObligation {
        rule: "37".into(),
        name: name.into(),
    }
}

/// The home row is `Safe` resting on rule 37's premise. Before this card the
/// exporter withheld it and the caller stayed uncontracted. Now the export
/// carries the premise; the caller's row that reaches the import is `Safe`
/// and lists it, a row that does not reach it lists nothing, and the
/// certificate replays both units.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[test]
fn a_premised_home_crosses_with_its_premise() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let base = manifest_environment();
    let home = premised_home("crosses");
    let result = analyze_prepared_translation_unit_with_cross_unit(&home, "dup_name", &base, &[])
        .expect("home unit");
    let (status, premises, _) = row(&result, "dup_name");
    assert_eq!(
        (status, premises),
        (AnalysisStatus::Safe, asserted_allocation())
    );
    let exports = export_cross_unit_homes(
        &home,
        &base,
        &BTreeSet::from(["dup_name".to_owned()]),
        &"a".repeat(64),
    )
    .expect("home export");
    let [export] = exports.as_slice() else {
        panic!("one export expected: {exports:?}");
    };
    assert_eq!(
        export.obligations,
        BTreeSet::from([obligation("asserted_allocation")])
    );
    let environment = importing(&base, export, export.obligations.clone());
    let caller = unit(&format!(
        "{HOME_CALLER}int answer(int x) {{ return x + 1; }}\n"
    ));
    let result = analyze_prepared_translation_unit_with_cross_unit(
        &caller,
        "use_name",
        &environment,
        std::slice::from_ref(&export.home),
    )
    .expect("caller unit");
    let (status, premises, leaves) = row(&result, "use_name");
    assert_eq!(status, AnalysisStatus::Safe, "{leaves}");
    assert_eq!(premises, asserted_allocation());
    let (status, premises, _) = row(&result, "answer");
    assert_eq!((status, premises), (AnalysisStatus::Safe, Vec::new()));
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("caller unit not Safe: {result:?}");
    };
    check_legacy_safety_certificate(&certificate).expect("home and caller replay");

    // Withdrawn: a slot that drops the premise, adds one or changes it.
    for slot in [
        BTreeSet::new(),
        BTreeSet::from([obligation("asserted_allocation"), obligation("other")]),
        BTreeSet::from([obligation("other")]),
    ] {
        let error = analyze_prepared_translation_unit_with_cross_unit(
            &caller,
            "use_name",
            &importing(&base, export, slot.clone()),
            std::slice::from_ref(&export.home),
        )
        .expect_err("a mismatched slot is refused");
        assert!(
            error.to_string().contains("obligations differ"),
            "{slot:?}: {error}"
        );
        let mut changed = certificate.clone();
        changed
            .contracts
            .set_cross_unit_import_obligations(BTreeMap::from([("dup_name".to_owned(), slot)]));
        assert!(
            check_legacy_safety_certificate(&changed)
                .unwrap_err()
                .contains("obligations differ")
        );
    }
    // Withdrawn: a stale home and a mismatched link identity.
    let mut stale = certificate.clone();
    stale.cross_unit_homes[0].preprocessed_source.push(' ');
    assert!(check_legacy_safety_certificate(&stale).is_err());
    let mut relinked = certificate.clone();
    relinked.cross_unit_homes[0].link_resolution_sha256 = "b".repeat(64);
    assert!(
        check_legacy_safety_certificate(&relinked)
            .unwrap_err()
            .contains("link premise differs")
    );
    // One hop: an environment holding an import obligation is no home base.
    assert!(
        export_cross_unit_homes(
            &home,
            &importing(&base, export, export.obligations.clone()),
            &BTreeSet::from(["dup_name".to_owned()]),
            &"a".repeat(64),
        )
        .is_err()
    );
    let mut chained = certificate.clone();
    chained.cross_unit_homes[0]
        .environment
        .set_cross_unit_import_obligations(BTreeMap::from([(
            "elsewhere".to_owned(),
            BTreeSet::from([obligation("asserted_allocation")]),
        )]));
    assert!(
        check_legacy_safety_certificate(&chained)
            .unwrap_err()
            .contains("depends on another imported summary")
    );
}
