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

//! Card PLATFORM-ONLY-DECLARATION-SCOPE: a `[[quant #platform ...]]`
//! declaration whose function has no default declaration applies only under
//! the targets its scope admits. Under any other target, and when the target
//! is not known, the function has no contract.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::c_frontend_identity::CTargetTriple;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, CFrontendFlag, CPreprocessorOption,
    LegacyFunctionScope, UnrestrictedLegacyResult, analyze_legacy_c, analyze_unrestricted_c11,
    analyze_unrestricted_c11_with_inventory_and_cross_unit, check_legacy_safety_certificate,
    export_cross_unit_homes, prepare_translation_unit,
};
use qcore_contract::contract_loader::{
    check_source_assumptions, declared_abi_signatures_of, declared_no_return_callees,
    load_resource_contract_sources, load_resource_contract_sources_unioned,
};
use qcore_schemas::contract::ResourceContracts;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const LINUX: &str = "x86_64-pc-linux-gnu";
const WINDOWS: &str = "x86_64-pc-windows-msvc";
const WINDOWS_SCOPE: &str = "[[quant #platform Windows]]\n";

const DEFAULTS: &str = "module contract;
extern fn h_make() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};
";

fn release(scope: &str) -> String {
    format!(
        "module contract;\n{scope}extern fn h_release(p: ptr<mut, u8>) -> unit\ncontract {{\n    \
         requires resource_contract_v1;\n    ensures normal resource_released(p, nullable);\n    \
         ensures normal resource_return_none();\n}};\n"
    )
}

/// The other tables a declaration may stand in: a return-code disposition and
/// a no-return fact, both Windows-only.
const SCOPED_SIDE_TABLES: &str = "module contract;
[[quant #platform Windows]]
extern fn h_open(out: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(ge, 0, resource_out(out, nonnull));
    ensures normal resource_on_return(lt, 0, resource_borrowed(out));
    ensures normal resource_return_none();
};

[[quant #platform Windows]]
extern fn h_abort() -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_no_return();
    ensures normal resource_return_none();
};
";

const SOURCE: &str = "void *h_make(void);
void h_release(void *p);
int h_open(void **out);
void h_abort(void) __attribute__((noreturn));
int pairs(void) {
    void *p = h_make();
    h_release(p);
    return 0;
}
int opens(void) {
    void *p = 0;
    if (h_open(&p) >= 0) {
        h_release(p);
    }
    return 0;
}
int aborts(int n) {
    void *p = h_make();
    if (n) {
        h_abort();
    }
    h_release(p);
    return 0;
}
";

fn load(modules: &[(&str, &str)]) -> ResourceContracts {
    let sources = modules
        .iter()
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect::<BTreeMap<_, _>>();
    load_resource_contract_sources(&sources).unwrap()
}

fn platform_only() -> ResourceContracts {
    load(&[
        ("fixture/make.qv", DEFAULTS),
        ("fixture/win32/release.qv", &release(WINDOWS_SCOPE)),
        ("fixture/win32/side.qv", SCOPED_SIDE_TABLES),
    ])
}

fn unit(source: &'static str, triple: &str) -> C11TranslationUnit<'static> {
    C11TranslationUnit {
        source,
        dialect: CCompilerDialect::C17,
        preprocessor_options: vec![CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
            CTargetTriple::parse(triple).unwrap(),
        ))],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    }
}

fn statuses(contracts: &ResourceContracts, triple: &str) -> BTreeMap<String, AnalysisStatus> {
    let result = analyze_unrestricted_c11(&unit(SOURCE, triple), "pairs", contracts).unwrap();
    let summary = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("{other:?}"),
    };
    summary
        .functions
        .into_iter()
        .map(|(name, row)| (name, row.status))
        .collect()
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

const HANDLES: [&str; 3] = ["h_release", "h_open", "h_abort"];

fn holds(contracts: &ResourceContracts, name: &str) -> bool {
    contracts.contract(name).is_some()
        || contracts.relational_contract(name).is_some()
        || contracts.retaining_contract(name).is_some()
}

/// The defect: under Linux a Windows-only release discharged the caller.
#[test]
fn a_platform_only_declaration_applies_only_where_its_scope_does() {
    if !clang_available() {
        return;
    }
    let contracts = platform_only();
    let windows = statuses(&contracts, WINDOWS);
    let linux = statuses(&contracts, LINUX);
    for function in ["pairs", "opens", "aborts"] {
        assert_eq!(windows[function], AnalysisStatus::Safe, "{function}");
        assert_eq!(linux[function], AnalysisStatus::Unknown, "{function}");
    }
}

#[test]
fn a_target_outside_the_scope_has_no_contract_in_any_table() {
    let contracts = platform_only();
    for (triple, applies) in [(LINUX, false), (WINDOWS, true)] {
        let target = contracts.specialize_for_target(triple);
        for name in HANDLES {
            assert_eq!(holds(&target, name), applies, "{triple} {name}");
            let abis = declared_abi_signatures_of(&target).unwrap();
            assert_eq!(abis.contains_key(name), applies, "{triple} {name}");
        }
        assert_eq!(
            declared_no_return_callees(&target)
                .unwrap()
                .contains("h_abort"),
            applies,
            "{triple}"
        );
        assert!(holds(&target, "h_make"), "{triple}");
        check_source_assumptions(&target).unwrap();
        assert_eq!(target.specialize_for_target(triple), target, "{triple}");
    }
}

/// An environment no target was applied to is read as if no scope matched.
#[test]
fn an_unknown_target_admits_no_platform_only_declaration() {
    let contracts = platform_only();
    check_source_assumptions(&contracts).unwrap();
    for name in HANDLES {
        assert!(!holds(&contracts, name), "{name}");
    }
    assert!(declared_no_return_callees(&contracts).unwrap().is_empty());
    // The text route has no compile command, so no target.
    let source = "void *h_make(void); void h_release(void *p); \
                  int pairs(void) { void *p = h_make(); h_release(p); return 0; }";
    let row = analyze_legacy_c(source, "pairs", &contracts);
    assert!(
        !matches!(&row, Ok(summary) if summary.status == AnalysisStatus::Safe),
        "{row:?}"
    );
}

/// A second module, and the union, keep each declaration to its scope in
/// either loading order.
#[test]
fn a_second_provider_or_a_union_never_widens_a_scope() {
    let scoped = release(WINDOWS_SCOPE);
    let default = release("");
    let sources = |modules: &[(&str, &String)]| {
        modules
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).clone()))
            .chain([("make.qv".to_owned(), DEFAULTS.to_owned())])
            .collect::<BTreeMap<_, _>>()
    };
    // Two providers state the same Windows-only declaration.
    let twice = sources(&[("a.qv", &scoped), ("b.qv", &scoped)]);
    let union = load_resource_contract_sources_unioned(&twice).unwrap();
    assert!(!holds(&union, "h_release"));
    assert!(!holds(&union.specialize_for_target(LINUX), "h_release"));
    assert!(holds(&union.specialize_for_target(WINDOWS), "h_release"));
    // One of them states a default: that one, and only that one, is for Linux.
    for (first, second) in [(&scoped, &default), (&default, &scoped)] {
        let both = sources(&[("a.qv", first), ("b.qv", second)]);
        for contracts in [
            load_resource_contract_sources(&both).unwrap(),
            load_resource_contract_sources_unioned(&both).unwrap(),
        ] {
            for triple in [LINUX, WINDOWS] {
                let target = contracts.specialize_for_target(triple);
                assert!(holds(&target, "h_release"), "{triple}");
            }
        }
    }
    // Folding loaded environments states no target either, specialised or not.
    let loaded = load_resource_contract_sources(&sources(&[("a.qv", &scoped)])).unwrap();
    for other in [
        loaded.clone(),
        loaded.specialize_for_target(LINUX),
        loaded.specialize_for_target(WINDOWS),
    ] {
        let mut folded = ResourceContracts::default();
        folded.union_functions_from(&other).unwrap();
        assert!(!holds(&folded, "h_release"));
        assert!(!holds(&folded.specialize_for_target(LINUX), "h_release"));
    }
}

/// Where the target cannot be read, or an environment already belongs to
/// another one, nobody knows which declaration applies: the default is not
/// taken for it either.
#[test]
fn a_default_beside_a_scoped_declaration_needs_a_known_target() {
    let contracts = load(&[
        ("fixture/make.qv", DEFAULTS),
        ("fixture/release.qv", &release("")),
        ("fixture/win32/release.qv", &release(WINDOWS_SCOPE)),
    ]);
    let unknown = contracts.specialize_for_target(ResourceContracts::UNKNOWN_TARGET);
    let foreign = contracts
        .specialize_for_target(WINDOWS)
        .specialize_for_target(LINUX);
    for environment in [&unknown, &foreign] {
        assert!(!holds(environment, "h_release"));
        assert!(holds(environment, "h_make"));
        let abis = declared_abi_signatures_of(&unknown).unwrap();
        assert!(!abis.contains_key("h_release"));
    }
    check_source_assumptions(&unknown).unwrap();
}

/// A Windows certificate does not replay as a Linux one.
#[test]
fn a_certificate_is_bound_to_the_scope_s_target() {
    if !clang_available() {
        return;
    }
    let contracts = platform_only();
    let source = "void *h_make(void);\nvoid h_release(void *p);\n\
                  int pairs(void) {\n    void *p = h_make();\n    h_release(p);\n    return 0;\n}\n";
    let result = analyze_unrestricted_c11(&unit(source, WINDOWS), "pairs", &contracts).unwrap();
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("{result:?}");
    };
    check_legacy_safety_certificate(&certificate).unwrap();
    let mut other = certificate.clone();
    other.contracts = contracts.specialize_for_target(LINUX);
    assert!(check_legacy_safety_certificate(&other).is_err());
    let mut unspecialised = certificate;
    unspecialised.contracts = contracts;
    assert!(check_legacy_safety_certificate(&unspecialised).is_err());
}

/// A cross-unit home is analysed under the declarations of its own unit's
/// target, and its replay refuses any other ones.
#[test]
fn a_cross_unit_home_reads_its_own_target_s_declaration() {
    if !clang_available() {
        return;
    }
    let borrowed = release("").replace("resource_released(p, nullable)", "resource_borrowed(p)");
    let contracts = load(&[
        ("fixture/release.qv", &borrowed),
        ("fixture/win32/release.qv", &release(WINDOWS_SCOPE)),
    ]);
    let source = "void h_release(void *p);\nvoid forward(void *p) { h_release(p); }\n";
    let export = |triple: &str| {
        let prepared = prepare_translation_unit(&unit(source, triple));
        let requested = BTreeSet::from(["forward".to_owned()]);
        export_cross_unit_homes(&prepared, &contracts, &requested, &"a".repeat(64))
            .unwrap()
            .remove(0)
    };
    let linux = export(LINUX);
    let windows = export(WINDOWS);
    assert_ne!(linux.contract, windows.contract);
    assert_eq!(windows.home.environment.active_target(), Some(WINDOWS));

    let mut foreign = windows.home.clone();
    foreign.environment = linux.home.environment.clone();
    foreign.environment_sha256 = linux.home.environment_sha256.clone();
    let caller = "void forward(void *p);\nvoid call(void *p) { forward(p); }\n";
    let replay = |home: &qcore_c_gateway::legacy_c::CrossUnitHomeEvidence| {
        let mut environment = contracts.clone();
        environment.set_inferred_imports(BTreeMap::from([(
            "forward".to_owned(),
            windows.contract.clone(),
        )]));
        environment.set_cross_unit_import_identities(BTreeMap::from([(
            "forward".to_owned(),
            home.import_identity(),
        )]));
        environment.set_link_resolution_sha256(Some(home.link_resolution_sha256.clone()));
        analyze_unrestricted_c11_with_inventory_and_cross_unit(
            &unit(caller, WINDOWS),
            "call",
            &environment,
            None,
            std::slice::from_ref(home),
        )
    };
    replay(&windows.home).expect("the home's own replay");
    let refusal = format!("{:?}", replay(&foreign).unwrap_err());
    assert!(
        refusal.contains("not those of its unit's target"),
        "{refusal}"
    );
}

/// A function linker unit is reused by a digest of the contracts it consults;
/// a changed platform-only declaration changes it.
#[test]
fn a_reuse_digest_covers_platform_only_declarations() {
    let changed = release(WINDOWS_SCOPE).replace("nullable", "nonnull");
    let digest = |text: &str| {
        let contracts = load(&[("make.qv", DEFAULTS), ("release.qv", text)]);
        let callees = ["h_make".to_owned(), "h_release".to_owned()];
        qcore_c_gateway::function_fragment::function_contracts_digest("pairs", &callees, &contracts)
    };
    assert_ne!(digest(&release(WINDOWS_SCOPE)), digest(&changed));
}

/// The null projection reads the declarations of the unit's own target too:
/// under Windows as if they had no scope, under Linux as if there were none.
#[test]
fn the_null_projection_reads_its_unit_s_target() {
    if !clang_available() {
        return;
    }
    let new = |scope: &str| {
        format!(
            "module contract;\n{scope}extern fn h_new() -> ptr<mut, u8>\ncontract {{\n    \
             requires resource_contract_v1;\n    \
             ensures normal resource_return_owned(nullable);\n}};\n"
        )
    };
    let source = "char *h_new(void);\nint reads(void) { char *p = h_new(); return *p; }\n";
    let row = |contracts: &ResourceContracts, triple: &str| {
        let report = qcore_c_gateway::null_deref::analyze_null_c11(
            &unit(source, triple),
            &["reads".to_owned()],
            contracts,
            &Default::default(),
        )
        .unwrap();
        serde_json::to_value(&report.functions).unwrap()
    };
    let scoped = load(&[("new.qv", &new(WINDOWS_SCOPE))]);
    let default = load(&[("new.qv", &new(""))]);
    let none = ResourceContracts::default();
    assert_ne!(row(&default, WINDOWS), row(&none, WINDOWS));
    assert_eq!(row(&scoped, WINDOWS), row(&default, WINDOWS));
    assert_eq!(row(&scoped, LINUX), row(&none, LINUX));
}

/// A scoped declaration stating what is read before any target is chosen is
/// refused, not applied everywhere.
#[test]
fn a_scoped_declaration_states_nothing_read_without_a_target() {
    let module = |clause: &str| {
        format!(
            "module contract;\n{WINDOWS_SCOPE}extern fn h_each(f: fnptr, p: ptr<mut, u8>) -> unit\n\
             contract {{\n    requires resource_contract_v1;\n    \
             ensures normal resource_borrowed(f);\n    ensures normal resource_borrowed(p);\n    \
             {clause}\n    ensures normal resource_return_none();\n}};\n"
        )
    };
    let load = |clause: &str| {
        let sources = BTreeMap::from([("each.qv".to_owned(), module(clause))]);
        load_resource_contract_sources(&sources).map(|_| ())
    };
    load("").unwrap();
    for (clause, reason) in [
        (
            "ensures normal resource_callback_invoked(f, p);",
            "may not state a callback",
        ),
        (
            "requires resource_library_version(openssl, since \"1.1.0\");",
            "may state a library",
        ),
        (
            "requires resource_review_pending(\"who frees p?\", \"owner\");",
            "may not carry a review marker",
        ),
    ] {
        let refusal = load(clause).unwrap_err();
        assert!(refusal.contains(reason), "{clause}: {refusal}");
    }
}

/// Every function of the unit under both targets (user decision 3: a new
/// gateway integration test ships a verdict lock).
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts = platform_only();
    let sha = verdict_lock::canonical_contracts_sha256(&[
        ("fixture/make.qv", DEFAULTS),
        ("fixture/win32/release.qv", &release(WINDOWS_SCOPE)),
        ("fixture/win32/side.qv", SCOPED_SIDE_TABLES),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("platform_only_declaration_scope");
    for (label, triple) in [("linux", LINUX), ("windows", WINDOWS)] {
        for (name, status) in statuses(&contracts, triple) {
            session.record(
                format!("{name}_{label}"),
                &name,
                "fixture/make+win32/release+win32/side",
                &sha,
                SOURCE,
                match status {
                    AnalysisStatus::Safe => "Safe",
                    AnalysisStatus::Pending => "Pending",
                    AnalysisStatus::Unknown => "Unknown",
                    AnalysisStatus::Unsafe => "Unsafe",
                },
                Vec::new(),
            );
        }
    }
    session.verify_or_emit(include_str!(
        "locks/platform_only_declaration_scope.verdicts.lock"
    ));
}
