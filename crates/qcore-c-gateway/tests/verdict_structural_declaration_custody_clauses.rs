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

//! Card **VERDICT-STRUCTURAL-DECLARATION-CUSTODY-CLAUSES** (gateway rules
//! 13g, 13i, 13j, 13m, 13n): the custody clauses of a declaration that only a
//! structural check validates have no body evidence and remain uncovered
//! (`DeclaredAssumption`), never falsely promoted to full custody validation.
//!
//! * **Structural-only (`13c` reference keep & drop):** `record.validated`
//!   records only `"13c"` (never `"W4"`, `"entry"`, or `"13m"`). Only the
//!   reference clause is covered; `resource_borrowed(#0)` and plain result
//!   clauses stay uncovered.
//! * **Structural-only (`13a` borrowed result):** a function-map borrowed-result
//!   declaration validated only by `"13a"` covers `resource_return_borrowed_from`
//!   only; its `resource_borrowed(#0)` formal stays uncovered.
//! * **Structural-only (`13d` returned reference):** a returned-reference
//!   declaration validated only by `"13d"` covers `resource_return_owned(...)
//!   kind reference` only; its `resource_borrowed(#0)` formal stays uncovered.
//! * **Full custody evidence (`W4` / `entry` / `13m`):** a pure custody
//!   declaration (`resource_released(p, nonnull)` + `resource_return_none()`)
//!   validated by W4/entry, or a nullable release refinement settled by `13m`,
//!   covers every custody clause.
//! * **Fail-closed table & failure dominance:** every structural evidence tag
//!   never covers `ClauseKind::Parameter` or `ClauseKind::Result`, and a failed
//!   unit overrides any validation in `UnitRecord::body_outcomes` /
//!   `unit_coverage`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::contract_clause_standing::{
    ClauseKind, EVIDENCE, coverage_of, covers, declaration_clauses, unit_coverage,
};
use qcore_c_gateway::contract_dependencies::{BodyOutcome, Recording, UnitRecord};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyFunctionScope, ResourceContracts, UnrestrictedLegacyResult,
    analyze_legacy_c_translation_unit, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const STRUCTURAL_EVIDENCE: [&str; 10] = [
    "11r", "12w", "13a", "13c", "13d", "13y", "12o", "14e", "30", "50",
];
const CUSTODY_EVIDENCE: [&str; 3] = ["W4", "entry", "13m"];

fn load_contracts(source: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([("fixture.qv".to_owned(), source.to_owned())]))
        .unwrap_or_else(|error| panic!("fixture contract rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent VERDICT-STRUCTURAL-DECLARATION-CUSTODY-CLAUSES test: {reason}"
            );
            false
        }
    }
}

fn covered_labels(coverage: &BTreeMap<String, BTreeSet<String>>) -> Vec<&str> {
    coverage
        .iter()
        .filter(|(_, by)| !by.is_empty())
        .map(|(label, _)| label.as_str())
        .collect()
}

fn uncovered_labels(coverage: &BTreeMap<String, BTreeSet<String>>) -> Vec<&str> {
    coverage
        .iter()
        .filter(|(_, by)| by.is_empty())
        .map(|(label, _)| label.as_str())
        .collect()
}

#[test]
fn structural_evidence_never_covers_parameter_or_plain_result_clauses() {
    // Every evidence spelling in EVIDENCE is partitioned into custody vs structural.
    let mut seen = BTreeSet::new();
    for evidence in STRUCTURAL_EVIDENCE {
        assert!(EVIDENCE.contains(&evidence), "missing {evidence}");
        seen.insert(evidence);
        assert!(
            !covers(evidence, ClauseKind::Parameter),
            "structural evidence `{evidence}` must never cover Parameter"
        );
        assert!(
            !covers(evidence, ClauseKind::Result),
            "structural evidence `{evidence}` must never cover plain Result"
        );
    }
    for evidence in CUSTODY_EVIDENCE {
        assert!(EVIDENCE.contains(&evidence), "missing {evidence}");
        seen.insert(evidence);
        assert!(
            covers(evidence, ClauseKind::Parameter),
            "custody evidence `{evidence}` must cover Parameter"
        );
        assert!(
            covers(evidence, ClauseKind::Result),
            "custody evidence `{evidence}` must cover Result"
        );
    }
    assert_eq!(seen.len(), EVIDENCE.len());
}

#[test]
fn structural_13c_keep_and_drop_leave_custody_clauses_uncovered() {
    let contracts = load_contracts(
        "module contract;\n\
         extern fn obj_keep(o: ptr<mut, u8>) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(o);\n\
             ensures normal resource_reference_kept(o);\n\
             ensures normal resource_return_alias(o, nonnull);\n\
         };\n\
         extern fn obj_drop(o: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(o);\n\
             ensures normal resource_reference_dropped(o);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let unit = "\
struct obj { int refcnt; };\n\
int rc_atomic_add(int *ra, int v);\n\
static struct obj *obj_keep(struct obj *o) { rc_atomic_add(&o->refcnt, 1); return o; }\n\
static void obj_drop(struct obj *o) { rc_atomic_add(&o->refcnt, -1); }\n\
void f(struct obj *o) { struct obj *k = obj_keep(o); obj_drop(k); }\n";

    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(unit, "f", &contracts).expect("the unit analyses");
    let record = recording.finish();

    // Structural-only validation: only "13c", never W4 / entry / 13m.
    for name in ["obj_keep", "obj_drop"] {
        assert_eq!(
            record.validated.get(name),
            Some(&BTreeSet::from(["13c".to_owned()])),
            "expected structural-only 13c for {name}: {record:?}"
        );
        for custody in CUSTODY_EVIDENCE {
            assert!(
                !record.validated[name].contains(custody),
                "{name} must not carry custody evidence `{custody}`"
            );
        }
    }

    let coverage = unit_coverage(&record, &contracts);
    let keep = &coverage["obj_keep"];
    assert_eq!(covered_labels(keep), ["resource_reference_kept(#0)"]);
    assert_eq!(
        uncovered_labels(keep),
        ["resource_borrowed(#0)", "resource_return_alias(#0, nonnull)"]
    );

    let drop = &coverage["obj_drop"];
    assert_eq!(covered_labels(drop), ["resource_reference_dropped(#0)"]);
    assert_eq!(
        uncovered_labels(drop),
        ["resource_borrowed(#0)", "resource_return_none()"]
    );
}

#[test]
fn structural_13a_borrowed_result_leaves_formal_uncovered() {
    let contracts = load_contracts(
        "module contract;\n\
         extern fn sm_alloc(n: usize) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(n);\n\
             ensures normal resource_return_owned(nonnull);\n\
         };\n\
         extern fn sm_touch(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(p);\n\
             ensures normal resource_return_none();\n\
         };\n\
         extern fn sm_private(parent: ptr<mut, u8>) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(parent);\n\
             ensures normal resource_return_borrowed_from(parent, nonnull);\n\
         };\n",
    );
    // Use __SIZE_TYPE__ for size_t so the fixture is LLP64-safe on Windows.
    let unit = "\
typedef __SIZE_TYPE__ size_t;\n\
void *sm_alloc(size_t n);\n\
void sm_touch(void *p);\n\
struct node { void *priv; };\n\
static void *sm_private(void *parent) {\n\
    struct node *n = parent;\n\
    void *p;\n\
    if (!(p = n->priv)) { p = sm_alloc(4); n->priv = p; }\n\
    return p;\n\
}\n\
void caller(void *parent) { void *c = sm_private(parent); sm_touch(c); }\n";

    let recording = Recording::start();
    let _ =
        analyze_legacy_c_translation_unit(unit, "caller", &contracts).expect("the unit analyses");
    let record = recording.finish();

    assert_eq!(
        record.validated.get("sm_private"),
        Some(&BTreeSet::from(["13a".to_owned()])),
        "expected structural-only 13a for sm_private: {record:?}"
    );
    let coverage = unit_coverage(&record, &contracts);
    let private = &coverage["sm_private"];
    assert_eq!(
        covered_labels(private),
        ["resource_return_borrowed_from(#0, nonnull)"]
    );
    assert_eq!(uncovered_labels(private), ["resource_borrowed(#0)"]);
}

#[test]
fn structural_13d_returned_reference_leaves_formal_uncovered() {
    let contracts = load_contracts(
        "module contract;\n\
         extern fn rr_lookup(k: i32) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(k);\n\
             ensures normal resource_return_owned(nullable);\n\
             ensures normal resource_return_kind(reference);\n\
         };\n\
         extern fn rr_get(k: i32) -> ptr<mut, u8>\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(k);\n\
             ensures normal resource_return_owned(nullable);\n\
             ensures normal resource_return_kind(reference);\n\
         };\n\
         extern fn rr_drop(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_borrowed(p);\n\
             ensures normal resource_reference_dropped(p);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let unit = "\
void lock_table(void);\n\
void unlock_table(void);\n\
void *rr_lookup(int k);\n\
void rr_drop(void *p);\n\
static void *rr_get(int k) {\n\
    lock_table();\n\
    void *p = rr_lookup(k);\n\
    unlock_table();\n\
    return p;\n\
}\n\
void g(int k) { void *p = rr_get(k); if (!p) return; rr_drop(p); }\n";

    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(unit, "g", &contracts).expect("the unit analyses");
    let record = recording.finish();

    assert_eq!(
        record.validated.get("rr_get"),
        Some(&BTreeSet::from(["13d".to_owned()])),
        "expected structural-only 13d for rr_get: {record:?}"
    );
    let coverage = unit_coverage(&record, &contracts);
    let get = &coverage["rr_get"];
    assert_eq!(
        covered_labels(get),
        ["resource_return_owned(nullable) kind reference"]
    );
    assert_eq!(uncovered_labels(get), ["resource_borrowed(#0)"]);
}

#[test]
fn full_custody_w4_evidence_covers_every_clause_of_release_declaration() {
    let contracts = load_contracts(
        "module contract;\n\
         extern fn my_free(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_released(p, nonnull);\n\
             ensures normal resource_return_none();\n\
         };\n\
         extern fn release_wrapper(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_released(p, nonnull);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let unit = "\
void my_free(void *p);\n\
void release_wrapper(void *p) { my_free(p); }\n";

    let recording = Recording::start();
    let _ = analyze_legacy_c_translation_unit(unit, "release_wrapper", &contracts)
        .expect("the unit analyses");
    let record = recording.finish();

    assert!(
        record
            .validated
            .get("release_wrapper")
            .is_some_and(|by| by.contains("W4")),
        "expected W4 custody evidence for release_wrapper: {record:?}"
    );
    let coverage = unit_coverage(&record, &contracts);
    let wrapper = &coverage["release_wrapper"];
    assert_eq!(
        covered_labels(wrapper),
        ["resource_released(#0, nonnull)", "resource_return_none()"]
    );
    assert!(uncovered_labels(wrapper).is_empty());
}

#[test]
fn full_custody_13m_evidence_covers_nullable_release_refinement_under_c11() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(
        "module contract;\n\
         extern fn sink_nullable(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_released(p, nullable);\n\
             ensures normal resource_return_none();\n\
         };\n\
         extern fn w_release(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_released(p, nullable);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    // Use __SIZE_TYPE__ for size_t so the header is LLP64-safe on Windows.
    let header = "\
typedef __SIZE_TYPE__ size_t;\n\
void sink_nullable(void *p);\n\
static inline void w_release(void *p) { sink_nullable(p); }\n";
    let main = "void caller(void *p) { w_release(p); }\n";

    let directory = std::env::temp_dir().join(format!(
        "qcore-vsdcc-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::create_dir_all(&directory).expect("temporary directory");
    std::fs::write(directory.join("w.h"), header).expect("write header");
    let source = format!("#include \"w.h\"\n{main}");
    let unit = C11TranslationUnit {
        source: &source,
        include_paths: vec![directory.to_string_lossy().into_owned()],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..C11TranslationUnit::default()
    };
    let recording = Recording::start();
    let result = analyze_unrestricted_c11(&unit, "caller", &contracts)
        .unwrap_or_else(|error| panic!("fixture rejected: {error:?}"));
    let record = recording.finish();
    std::fs::remove_dir_all(&directory).expect("cleanup");
    assert!(
        matches!(
            result,
            UnrestrictedLegacyResult::Safe(_)
                | UnrestrictedLegacyResult::Unsafe(_)
                | UnrestrictedLegacyResult::Unknown {
                    partial: Some(_),
                    ..
                }
        ),
        "expected analysable unit: {result:?}"
    );

    assert_eq!(
        record.body_outcomes().get("w_release"),
        Some(&BodyOutcome::Validated),
        "{record:?}"
    );
    assert!(
        record
            .validated
            .get("w_release")
            .is_some_and(|by| by.contains("13m") || by.contains("W4")),
        "expected custody evidence (13m or W4) for w_release: {record:?}"
    );
    let coverage = unit_coverage(&record, &contracts);
    let w = &coverage["w_release"];
    assert_eq!(
        covered_labels(w),
        ["resource_released(#0, nullable)", "resource_return_none()"]
    );
    assert!(uncovered_labels(w).is_empty());
}

#[test]
fn failed_unit_overrides_structural_and_custody_evidence_fail_closed() {
    let contracts = load_contracts(
        "module contract;\n\
         extern fn release_decl(p: ptr<mut, u8>) -> unit\n\
         contract {\n\
             requires resource_contract_v1;\n\
             ensures normal resource_released(p, nonnull);\n\
             ensures normal resource_return_none();\n\
         };\n",
    );
    let clauses = declaration_clauses(&contracts, "release_decl");
    assert_eq!(clauses.len(), 2);

    // Structural-only evidence covers nothing of a pure custody declaration.
    let structural_cov = coverage_of(&clauses, &BTreeSet::from(["13c".to_owned()]));
    assert!(covered_labels(&structural_cov).is_empty());
    assert_eq!(
        uncovered_labels(&structural_cov),
        ["resource_released(#0, nonnull)", "resource_return_none()"]
    );

    // A failure in UnitRecord dominates any recorded validation and omits the
    // declaration from unit_coverage (fail-closed).
    let mut record = UnitRecord::default();
    record.examined.insert("release_decl".to_owned());
    record.validated.insert(
        "release_decl".to_owned(),
        BTreeSet::from(["W4".to_owned(), "13c".to_owned()]),
    );
    record
        .failed
        .insert("release_decl".to_owned(), BTreeSet::from(["conflict".to_owned()]));
    assert_eq!(
        record.body_outcomes().get("release_decl"),
        Some(&BodyOutcome::Failed)
    );
    assert!(unit_coverage(&record, &contracts).is_empty());
}
