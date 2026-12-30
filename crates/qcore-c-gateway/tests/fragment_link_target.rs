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

//! Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: a linked component reads the
//! contract declarations of its units' one target, and a cross-unit import is
//! admitted on what Clang says of the two units.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::c_frontend_identity::CTargetTriple;
use qcore_c_gateway::fragment_link_facts::LinkUnitFacts;
use qcore_c_gateway::fragment_link_standing::{
    CalleeExportStanding, CallerLinkExpectation, FragmentCallSignature, LinkStandingVerdict,
    LinkedCall, RecordLayout, check_linked_call,
};
use qcore_c_gateway::fragment_link_target::{TargetContracts, component_target};
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, UnitFragmentManifest, extract_prepared_unit_gated, extract_source_unit,
};
use qcore_c_gateway::function_linker::{
    ExternalLinkPremise, LinkAuditReport, link_audit_with_context, link_context_from_manifests,
};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CFrontendFlag, COptimizationLevel, CPreprocessorOption,
    prepare_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::verdict::Verdict;

#[path = "support/decision_vectors.rs"]
mod decision_vectors;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const LINUX: &str = "x86_64-pc-linux-gnu";
const WINDOWS: &str = "x86_64-pc-windows-msvc";

struct Store {
    dir: std::path::PathBuf,
    store: BinaryFragmentStore,
}

impl Store {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-fragment-link-target-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = BinaryFragmentStore::new(&dir, MAX_OBJECT_BYTES).unwrap();
        Self { dir, store }
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

fn target(triple: &str) -> CPreprocessorOption {
    CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(CTargetTriple::parse(triple).unwrap()))
}

/// One unit: its label, its text, and its options.
type Unit<'a> = (&'a str, &'a str, Vec<CPreprocessorOption>);

/// Extract without Stage 1 results, so the link stage analyses the tokens.
fn extract(store: &Store, unit: &Unit<'_>, contracts: &ResourceContracts) -> UnitFragmentManifest {
    let (label, source, options) = unit;
    let prepared = prepare_translation_unit(&C11TranslationUnit {
        source,
        dialect: CCompilerDialect::C17,
        preprocessor_options: options.clone(),
        ..Default::default()
    });
    let receipt = extract_prepared_unit_gated(
        &store.store,
        prepared,
        *label,
        format!("task of {label}"),
        contracts,
        BTreeMap::new(),
        None,
    )
    .unwrap();
    store.store.read_manifest(&receipt.manifest_id).unwrap()
}

fn premise(homes: &[(&str, &str)]) -> ExternalLinkPremise {
    ExternalLinkPremise {
        premise: "fixture link map".into(),
        homes: homes
            .iter()
            .map(|(function, home)| ((*function).to_owned(), (*home).to_owned()))
            .collect(),
    }
}

fn link(
    store: &Store,
    manifests: &[UnitFragmentManifest],
    contracts: &ResourceContracts,
    homes: &[(&str, &str)],
    enforce: bool,
) -> LinkAuditReport {
    link_audit_with_context(
        &store.store,
        manifests,
        contracts,
        &premise(homes),
        &link_context_from_manifests(manifests, enforce),
        false,
    )
    .unwrap()
}

fn refusal_kind(refusal: &LinkStandingVerdict) -> &'static str {
    match refusal {
        LinkStandingVerdict::Admitted => "admitted",
        LinkStandingVerdict::RefusedUnpremised { .. } => "unpremised",
        LinkStandingVerdict::RefusedInternalLinkage { .. } => "internalLinkage",
        LinkStandingVerdict::RefusedConfigMismatch { .. } => "configMismatch",
        LinkStandingVerdict::RefusedMissingSignature { .. } => "missingSignature",
        LinkStandingVerdict::RefusedSignatureMismatch { .. } => "signatureMismatch",
        LinkStandingVerdict::RefusedBinding { .. } => "binding",
        LinkStandingVerdict::RefusedDuplicateDefinition { .. } => "duplicateDefinition",
        LinkStandingVerdict::RefusedTargetMismatch { .. } => "targetMismatch",
        LinkStandingVerdict::RefusedRecordLayout { .. } => "recordLayout",
        LinkStandingVerdict::RefusedDerivedStanding { .. } => "derivedRefused",
    }
}

fn refusals(report: &LinkAuditReport, function: &str) -> Vec<&'static str> {
    report
        .cross_unit_link_refusals
        .get(function)
        .into_iter()
        .flatten()
        .map(refusal_kind)
        .collect()
}

/// Report the case to the verdict lock: verdicts and refusal kinds only, since
/// a configuration identity names the frontend's options in full.
fn record(sources: &[Unit<'_>], report: &LinkAuditReport) {
    let mut rows = Vec::new();
    for (name, function) in &report.functions {
        rows.push(format!("{name}: {:?}", function.verdict));
        rows.extend(
            refusals(report, name)
                .iter()
                .map(|kind| format!("{name}: link refused: {kind}")),
        );
    }
    let text = sources.iter().map(|unit| unit.1).collect::<String>();
    verdict_lock::record_running_case(&text, &format!("{:?}", report.verdict), rows);
}

// ---------------------------------------------------------------- the target

const MAKE: &str = "module contract;
extern fn h_make() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};
";

fn release(scope: &str, effect: &str) -> String {
    format!(
        "module contract;\n{scope}extern fn h_release(p: ptr<mut, u8>) -> unit\ncontract {{\n    \
         requires resource_contract_v1;\n    ensures normal {effect};\n    \
         ensures normal resource_return_none();\n}};\n"
    )
}

/// `h_release` with a default and a Windows declaration that differ.
fn differing(default: &str, windows: &str) -> ResourceContracts {
    let sources = BTreeMap::from([
        ("fixture/make.qv".to_owned(), MAKE.to_owned()),
        ("fixture/release.qv".to_owned(), release("", default)),
        (
            "fixture/win32/release.qv".to_owned(),
            release("[[quant #platform Windows]]\n", windows),
        ),
    ]);
    load_resource_contract_sources(&sources).unwrap()
}

const RELEASED: &str = "resource_released(p, nullable)";
const BORROWED: &str = "resource_borrowed(p)";

const WRAP: &str = "void h_release(void *p);\nvoid wrap(void *p) { h_release(p); }\n";
const TOP: &str = "void *h_make(void);\nvoid wrap(void *p);\n\
                   void top(void) {\n    void *p = h_make();\n    wrap(p);\n}\n";

fn wrapped(
    contracts: &ResourceContracts,
    wrap: Vec<CPreprocessorOption>,
    top: Vec<CPreprocessorOption>,
    enforce: bool,
) -> LinkAuditReport {
    let store = Store::new();
    let units = [("w.c", WRAP, wrap), ("t.c", TOP, top)];
    let manifests = units
        .iter()
        .map(|unit| extract(&store, unit, contracts))
        .collect::<Vec<_>>();
    let report = link(&store, &manifests, contracts, &[("wrap", "w.c")], enforce);
    record(&units, &report);
    report
}

/// The control: the default declaration releases, the Windows one borrows, and
/// the other way round. The linked Windows component must read the Windows
/// declaration, itself and through the summary handed to the caller.
#[test]
fn a_component_and_its_summaries_read_the_target_s_declaration() {
    if !clang_available() {
        return;
    }
    for (default, windows, on_linux, on_windows) in [
        (RELEASED, BORROWED, Verdict::Safe, Verdict::Unsafe),
        (BORROWED, RELEASED, Verdict::Unsafe, Verdict::Safe),
    ] {
        let contracts = differing(default, windows);
        for (triple, expected) in [(LINUX, on_linux), (WINDOWS, on_windows)] {
            let report = wrapped(&contracts, vec![target(triple)], vec![target(triple)], true);
            assert_eq!(refusals(&report, "t.c::top"), Vec::<&str>::new());
            assert_eq!(report.functions["w.c::wrap"].verdict, Verdict::Safe);
            assert_eq!(
                report.functions["t.c::top"].verdict, expected,
                "{triple}: default {default}, Windows {windows}: {report:#?}"
            );
        }
    }
}

/// A summary inferred for one target is not imported by a unit of another,
/// whether or not the other standing conditions are enforced.
#[test]
fn a_summary_does_not_cross_targets() {
    if !clang_available() {
        return;
    }
    let contracts = differing(RELEASED, BORROWED);
    for enforce in [true, false] {
        for (wrap, top) in [(LINUX, WINDOWS), (WINDOWS, LINUX)] {
            let report = wrapped(&contracts, vec![target(wrap)], vec![target(top)], enforce);
            assert_eq!(refusals(&report, "t.c::top"), ["targetMismatch"]);
            assert_eq!(report.functions["t.c::top"].verdict, Verdict::Unknown);
        }
    }
}

/// A unit whose target nobody could read has no contract where a platform
/// declaration exists, and links to nothing.
#[test]
fn an_unknown_target_reads_no_varied_declaration() {
    if !clang_available() {
        return;
    }
    let contracts = differing(RELEASED, RELEASED);
    let store = Store::new();
    let units = [
        ("w.c", WRAP, vec![target(LINUX)]),
        ("t.c", TOP, vec![target(LINUX)]),
    ];
    let mut manifests = units
        .iter()
        .map(|unit| extract(&store, unit, &contracts))
        .collect::<Vec<_>>();
    let homes = [("wrap", "w.c")];
    let known = link(&store, &manifests, &contracts, &homes, true);
    assert_eq!(known.functions["t.c::top"].verdict, Verdict::Safe);
    for manifest in &mut manifests {
        manifest.link_unit = LinkUnitFacts::default();
        for export in manifest.link_exports.values_mut() {
            export.config_id = manifest.link_unit.config_id();
        }
        for expectation in manifest.caller_expectations.values_mut().flatten() {
            expectation.config_id = manifest.link_unit.config_id();
        }
    }
    for enforce in [true, false] {
        let report = link(&store, &manifests, &contracts, &homes, enforce);
        record(&units, &report);
        assert_eq!(report.functions["w.c::wrap"].verdict, Verdict::Unknown);
        assert_eq!(report.functions["w.c::wrap"].inferred_summary, None);
        assert_eq!(report.functions["t.c::top"].verdict, Verdict::Unknown);
        let expected: &[&str] = if enforce { &["configMismatch"] } else { &[] };
        assert_eq!(refusals(&report, "t.c::top"), expected);
    }
}

#[test]
fn a_component_of_several_targets_has_none() {
    let (linux, windows) = (Some(LINUX), Some(WINDOWS));
    assert_eq!(component_target([windows, windows]), windows);
    for units in [
        vec![],
        vec![None],
        vec![linux, windows],
        vec![windows, None],
        vec![None, windows],
        vec![windows, windows, linux],
    ] {
        assert_eq!(component_target(units.clone()), None, "{units:?}");
    }
    let contracts = differing(RELEASED, BORROWED);
    let targets = TargetContracts::new(&contracts, [windows]);
    assert!(targets.of(windows).contract("h_release").is_some());
    // Linux is not a target of this run, so nothing is known of it.
    for unknown in [None, linux] {
        assert!(targets.of(unknown).contract("h_release").is_none());
        assert!(targets.of(unknown).contract("h_make").is_some());
    }
}

/// Stored work is not reused for another target: unit manifests, and the
/// component cache with everything but the target equal.
#[test]
fn stored_results_are_bound_to_the_target() {
    if !clang_available() {
        return;
    }
    let contracts = differing(RELEASED, BORROWED);
    let store = Store::new();
    let source = "void *h_make(void);\nvoid h_release(void *p);\n\
                  void both(void) {\n    void *p = h_make();\n    h_release(p);\n}\n";
    let unit = ("b.c", source, vec![target(LINUX)]);
    let linux = extract(&store, &unit, &contracts);
    let digest = &linux.unit_identity.raw_source_sha256;
    let reused = || {
        store
            .store
            .find_reusable_manifest("b.c", digest, "task of b.c", &contracts)
    };
    assert!(reused().is_some());

    // The same fragments, stated to be of Windows.
    let mut windows = linux.clone();
    windows.link_unit.target = Some(WINDOWS.to_owned());
    let first = link(&store, std::slice::from_ref(&linux), &contracts, &[], false);
    let again = link(&store, std::slice::from_ref(&linux), &contracts, &[], false);
    let other = link(
        &store,
        std::slice::from_ref(&windows),
        &contracts,
        &[],
        false,
    );
    record(std::slice::from_ref(&unit), &other);
    assert_eq!(first.functions["b.c::both"].verdict, Verdict::Safe);
    assert_eq!(again.stats.cached_components, 1);
    assert_eq!(other.stats.cached_components, 0);
    assert_eq!(other.functions["b.c::both"].verdict, Verdict::Unsafe);

    let relabelled = extract(&store, &("b.c", source, vec![target(WINDOWS)]), &contracts);
    assert_ne!(
        linux.unit_contracts_digest,
        relabelled.unit_contracts_digest
    );
    // A stored manifest whose digest was taken under another target is stale.
    store.store.write_manifest(&windows).unwrap();
    assert!(reused().is_none());
}

// -------------------------------------------------------------- the standing

const HELPER: &str = "int helper(int x) { return x + 1; }\n";
const CALLER: &str = "int helper(int x);\nint caller(int y) { return helper(y); }\n";

fn pair(name: &str, home: Unit<'_>, caller: Unit<'_>, others: &[Unit<'_>]) -> LinkAuditReport {
    let store = Store::new();
    let contracts = ResourceContracts::default();
    let mut units = vec![home, caller];
    units.extend(others.iter().cloned());
    let manifests = units
        .iter()
        .map(|unit| extract(&store, unit, &contracts))
        .collect::<Vec<_>>();
    let report = link(&store, &manifests, &contracts, &[("helper", "h.c")], true);
    record(&units, &report);
    let expected = &report.functions["c.c::caller"];
    assert!(
        refusals(&report, "c.c::caller").is_empty() == (expected.verdict == Verdict::Safe),
        "{name}: {report:#?}"
    );
    report
}

fn linux(extra: &[CPreprocessorOption]) -> Vec<CPreprocessorOption> {
    let mut options = vec![target(LINUX)];
    options.extend(extra.iter().cloned());
    options
}

fn flag(flag: CFrontendFlag) -> CPreprocessorOption {
    CPreprocessorOption::FrontendFlag(flag)
}

/// Source pairs that are one program under one configuration.
#[test]
fn a_correct_pair_links() {
    if !clang_available() {
        return;
    }
    let same = "struct s { int a; };\nint helper(struct s *p) { return 1; }\n";
    let same_caller = "struct s { int a; };\nint helper(struct s *p);\n\
                       int caller(struct s *p) { return helper(p); }\n";
    let opaque = "struct s;\nint helper(struct s *p);\n\
                  int caller(struct s *p) { return helper(p); }\n";
    let renamed = "typedef int number;\nnumber helper(number x);\n\
                   int caller(int y) { return helper(y); }\n";
    for (name, home, caller) in [
        ("plain", HELPER, CALLER),
        ("typedef", HELPER, renamed),
        ("equal layout", same, same_caller),
        ("opaque in the caller", same, opaque),
    ] {
        let report = pair(
            name,
            ("h.c", home, linux(&[])),
            ("c.c", caller, linux(&[])),
            &[],
        );
        assert_eq!(
            refusals(&report, "c.c::caller"),
            Vec::<&str>::new(),
            "{name}"
        );
    }
    // Options that change no declaration do not part two units.
    let report = pair(
        "neutral options",
        (
            "h.c",
            HELPER,
            linux(&[
                flag(CFrontendFlag::AllWarnings),
                flag(CFrontendFlag::DebugInformation),
                CPreprocessorOption::Define("A".into()),
                CPreprocessorOption::Define("B=2".into()),
            ]),
        ),
        (
            "c.c",
            CALLER,
            linux(&[
                CPreprocessorOption::Define("B=2".into()),
                CPreprocessorOption::Define("A=1".into()),
            ]),
        ),
        &[],
    );
    assert_eq!(refusals(&report, "c.c::caller"), Vec::<&str>::new());
}

#[test]
fn each_failed_condition_refuses_the_import() {
    if !clang_available() {
        return;
    }
    let knr_caller = "int helper();\nint caller(int y) { return helper(y); }\n";
    let cases: &[(&str, &str, &str, &str)] = &[
        (
            "signature",
            "int helper(int x, int y) { return x + y; }\n",
            CALLER,
            "signatureMismatch",
        ),
        (
            "return type",
            "unsigned int helper(int x) { return 1u; }\n",
            CALLER,
            "signatureMismatch",
        ),
        (
            "static",
            "static int helper(int x) { return x + 1; }\nint user(int x) { return helper(x); }\n",
            CALLER,
            "internalLinkage",
        ),
        (
            "static by an earlier declaration",
            "static int helper(int x);\nint helper(int x) { return x + 1; }\n",
            CALLER,
            "internalLinkage",
        ),
        (
            "missing home",
            "int other(int x) { return x; }\n",
            CALLER,
            "unpremised",
        ),
        ("no prototype", HELPER, knr_caller, "missingSignature"),
        (
            "weak",
            "__attribute__((weak)) int helper(int x) { return x + 1; }\n",
            CALLER,
            "binding",
        ),
        (
            "weak by an earlier declaration",
            "int helper(int x) __attribute__((weak));\nint helper(int x) { return x + 1; }\n",
            CALLER,
            "binding",
        ),
        (
            "renamed",
            "int helper(int x) __asm__(\"other\");\nint helper(int x) { return x + 1; }\n",
            CALLER,
            "binding",
        ),
        (
            "hidden",
            "__attribute__((visibility(\"hidden\"))) int helper(int x) { return x + 1; }\n",
            CALLER,
            "binding",
        ),
        (
            "inline",
            "inline int helper(int x) { return x + 1; }\n",
            CALLER,
            "binding",
        ),
        (
            "renamed in the caller",
            HELPER,
            "int helper(int x) __asm__(\"other\");\nint caller(int y) { return helper(y); }\n",
            "missingSignature",
        ),
        (
            "record layout",
            "struct s { int a; int b; };\nint helper(struct s *p) { return 1; }\n",
            "struct s { int a; };\nint helper(struct s *p);\n\
             int caller(struct s *p) { return helper(p); }\n",
            "recordLayout",
        ),
    ];
    for (name, home, caller, expected) in cases {
        let report = pair(
            name,
            ("h.c", home, linux(&[])),
            ("c.c", caller, linux(&[])),
            &[],
        );
        assert_eq!(refusals(&report, "c.c::caller"), [*expected], "{name}");
        assert_eq!(
            report.functions["c.c::caller"].verdict,
            Verdict::Unknown,
            "{name}"
        );
    }
}

#[test]
fn a_second_external_definition_refuses_the_import() {
    if !clang_available() {
        return;
    }
    let aliased = "int real(int x) { return x; }\n\
                   int helper(int x) __attribute__((alias(\"real\")));\n";
    for (name, other, expected) in [
        (
            "external",
            "int helper(int x) { return x; }\n",
            vec!["duplicateDefinition"],
        ),
        ("alias", aliased, vec!["duplicateDefinition"]),
        (
            "static",
            "static int helper(int x) { return x; }\nint user(int x) { return helper(x); }\n",
            vec![],
        ),
    ] {
        let report = pair(
            name,
            ("h.c", HELPER, linux(&[])),
            ("c.c", CALLER, linux(&[])),
            &[("o.c", other, linux(&[]))],
        );
        assert_eq!(refusals(&report, "c.c::caller"), expected, "{name}");
    }
}

/// A callee's name may be a parameter's: the call then says nothing of the
/// function, and the unit states no one type for the name.
#[test]
fn a_hidden_callee_refuses_the_import() {
    if !clang_available() {
        return;
    }
    let caller = "int helper(int x);\n\
                  int a_shadow(int (*helper)(int), int y) { return helper(y); }\n\
                  int caller(int y) { return helper(y); }\n";
    let report = pair(
        "hidden",
        ("h.c", HELPER, linux(&[])),
        ("c.c", caller, linux(&[])),
        &[],
    );
    for function in ["c.c::a_shadow", "c.c::caller"] {
        assert_eq!(refusals(&report, function), ["missingSignature"]);
        assert_eq!(report.functions[function].verdict, Verdict::Unknown);
    }
}

/// A difference in what the compile command fixes for a shared header.
#[test]
fn a_different_configuration_refuses_the_import() {
    if !clang_available() {
        return;
    }
    let define = |text: &str| CPreprocessorOption::Define(text.into());
    for (name, caller, expected) in [
        ("target", vec![target(WINDOWS)], "targetMismatch"),
        ("macro", linux(&[define("PACKED")]), "configMismatch"),
        (
            "undefined macro",
            linux(&[CPreprocessorOption::Undefine("__linux__".into())]),
            "configMismatch",
        ),
        (
            "position independence",
            linux(&[flag(CFrontendFlag::PositionIndependentCode)]),
            "configMismatch",
        ),
        (
            "optimization macros",
            linux(&[flag(CFrontendFlag::Optimization(
                COptimizationLevel::Level2,
            ))]),
            "configMismatch",
        ),
    ] {
        let report = pair(
            name,
            ("h.c", HELPER, linux(&[])),
            ("c.c", CALLER, caller),
            &[],
        );
        assert_eq!(refusals(&report, "c.c::caller"), [expected], "{name}");
    }
    let facts = |dialect| LinkUnitFacts::read(dialect, &[], &[target(LINUX)]).config_id();
    assert_ne!(facts(CCompilerDialect::C11), facts(CCompilerDialect::C17));
    // A target nobody could read agrees with nothing, itself included.
    assert_eq!(LinkUnitFacts::default().config_id(), "");
}

/// Two units that call each other are one component only when both calls are
/// admitted: its members are analysed together, by name.
#[test]
fn a_refused_call_does_not_join_two_units_into_one_component() {
    if !clang_available() {
        return;
    }
    let contracts = ResourceContracts::default();
    let a = "int b(int x);\nint a(int x) { if (x) { return b(x); } return 0; }\n";
    let good = "int a(int x);\nint b(int x) { if (x) { return a(x); } return 0; }\n";
    let bad = "int a(unsigned int x);\nint b(int x) { if (x) { return a(1u); } return 0; }\n";
    for (name, b, components, expected) in [
        ("admitted", good, 1, vec![]),
        ("refused", bad, 2, vec!["signatureMismatch"]),
    ] {
        let store = Store::new();
        let units = [("a.c", a, linux(&[])), ("b.c", b, linux(&[]))];
        let manifests = units
            .iter()
            .map(|unit| extract(&store, unit, &contracts))
            .collect::<Vec<_>>();
        let homes = [("a", "a.c"), ("b", "b.c")];
        let report = link(&store, &manifests, &contracts, &homes, true);
        record(&units, &report);
        assert_eq!(report.stats.component_count, components, "{name}");
        assert_eq!(refusals(&report, "b.c::b"), expected, "{name}");
    }
}

/// Raw source files, as `quirin-audit extract FILE...` reads them.
#[test]
fn a_correct_pair_of_source_files_links() {
    if !clang_available() {
        return;
    }
    let store = Store::new();
    let contracts = ResourceContracts::default();
    let manifests = [("h.c", HELPER), ("c.c", CALLER)].map(|(label, source)| {
        let receipt = extract_source_unit(
            &store.store,
            label,
            label,
            source,
            CCompilerDialect::C11,
            &contracts,
        )
        .unwrap();
        store.store.read_manifest(&receipt.manifest_id).unwrap()
    });
    let report = link(&store, &manifests, &contracts, &[("helper", "h.c")], true);
    assert_eq!(refusals(&report, "c.c::caller"), Vec::<&str>::new());
    assert_eq!(report.functions["c.c::caller"].verdict, Verdict::Safe);
}

/// The options left out of the configuration change no predefined macro.
#[test]
fn the_options_left_out_change_no_predefined_macro() {
    if !clang_available() {
        return;
    }
    let macros = |options: &[&str]| {
        let mut command = qcore_c_gateway::clang_command().unwrap();
        command
            .args(["--target=x86_64-pc-linux-gnu", "-dM", "-E", "-x", "c"])
            .args(options)
            .arg("-")
            .stdin(std::process::Stdio::null());
        let output = command.output().unwrap();
        assert!(output.status.success(), "{options:?}");
        String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>()
    };
    let plain = macros(&[]);
    for neutral in [
        "-Wall",
        "-Wextra",
        "-g",
        "-Wa,--noexecstack",
        "-fno-strict-aliasing",
        "-ffunction-sections",
        "-fdata-sections",
        "-O0",
    ] {
        assert_eq!(macros(&[neutral]), plain, "{neutral}");
    }
    assert_ne!(macros(&["-fPIC"]), plain);
    assert_ne!(macros(&["-O2"]), plain);
    assert_ne!(macros(&["-Os"]), macros(&["-O2"]));
    assert_eq!(macros(&["-O1"]), macros(&["-O3"]));
}

// ----------------------------------------------------------- the Lean vectors

#[test]
fn decisions_match_the_lean_model() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "vectors/fragment_link_standing.vectors.json"
    ));
    let mut harness = file.harness();
    let triple = |name: &str| match name {
        "linux" => Some(LINUX),
        "windows" => Some(WINDOWS),
        _ => None,
    };
    let name = |target: Option<&str>| match target {
        Some(LINUX) => "linux",
        Some(_) => "windows",
        None => "unknown",
    };
    harness.assert_table(
        "component_target",
        |row| {
            let units = row.input["units"].as_array().unwrap();
            name(component_target(
                units.iter().map(|unit| triple(unit.as_str().unwrap())),
            ))
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "declaration_read",
        |row| {
            let mut sources = BTreeMap::from([("make.qv".to_owned(), MAKE.to_owned())]);
            if row.input["has_default"].as_bool().unwrap() {
                sources.insert("release.qv".into(), release("", RELEASED));
            }
            if row.input["has_windows"].as_bool().unwrap() {
                sources.insert(
                    "win32/release.qv".into(),
                    release("[[quant #platform Windows]]\n", BORROWED),
                );
            }
            let contracts = load_resource_contract_sources(&sources).unwrap();
            let target = triple(row.input["target"].as_str().unwrap());
            let targets = TargetContracts::new(&contracts, [target]);
            let released = load_resource_contract_sources(&BTreeMap::from([(
                "release.qv".to_owned(),
                release("", RELEASED),
            )]))
            .unwrap();
            match targets.of(target).contract("h_release") {
                None => "none",
                read if read == released.contract("h_release") => "default",
                Some(_) => "platform",
            }
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "standing",
        |row| {
            let flag = |name: &str| row.input[name].as_bool().unwrap();
            let number = |name: &str| row.input[name].as_u64().unwrap();
            let target = |name: &str| triple(row.input[name].as_str().unwrap());
            let (caller_target, home_target) = (target("caller_target"), target("home_target"));
            let config = |target: Option<&str>, name: &str| {
                LinkUnitFacts {
                    target: target.map(str::to_owned),
                    configuration: number(name).to_string(),
                }
                .config_id()
            };
            let layouts = row.input["layouts"].as_str().unwrap();
            let signature = |name: &str, layout: RecordLayout| {
                (number(name) != 0).then(|| {
                    let mut signature = FragmentCallSignature::canonical(
                        "int",
                        [format!("t{}", number(name))],
                        false,
                    );
                    signature.records.insert("struct s".into(), layout);
                    signature
                })
            };
            let whole = |text: &str| RecordLayout::Complete(text.to_owned());
            let expectation = CallerLinkExpectation {
                callee: "helper".into(),
                declared_signature: signature(
                    "declared",
                    if layouts == "ambiguous" {
                        RecordLayout::Ambiguous
                    } else {
                        whole("a")
                    },
                ),
                config_id: config(caller_target, "caller_config"),
            };
            let export = CalleeExportStanding {
                symbol: "helper".into(),
                unit_label: "h.c".into(),
                config_id: config(home_target, "home_config"),
                external_linkage: flag("external"),
                binding: (!flag("strong")).then(|| "Weak attribute".to_owned()),
                defined_signature: signature(
                    "defined",
                    whole(if layouts == "differ" { "b" } else { "a" }),
                ),
            };
            let mut definitions = Vec::new();
            if flag("exported") && flag("external") {
                definitions.push("h.c".to_owned());
            }
            if flag("others") {
                definitions.push("o.c".to_owned());
            }
            refusal_kind(&check_linked_call(
                &LinkedCall {
                    caller_unit: "c.c",
                    caller_target,
                    expectation: &expectation,
                    home_unit: Some("h.c"),
                    home_target,
                    export: flag("exported").then_some(&export),
                    definitions: &definitions,
                    derived_standing: None,
                },
                flag("enforce"),
            ))
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.assert_table(
        "standing_derived",
        |row| {
            let flag = |key: &str| row.input[key].as_bool().unwrap();
            let number = |key: &str| row.input[key].as_u64().unwrap();
            let caller_target = triple(row.input["caller_target"].as_str().unwrap());
            let home_target = triple(row.input["home_target"].as_str().unwrap());
            let layouts = row.input["layouts"].as_str().unwrap();
            let signature = |name: &str, layout: RecordLayout| {
                (number(name) != 0).then(|| {
                    let mut signature = FragmentCallSignature::canonical(
                        "int",
                        [format!("t{}", number(name))],
                        false,
                    );
                    signature.records.insert("struct s".into(), layout);
                    signature
                })
            };
            let whole = |text: &str| RecordLayout::Complete(text.to_owned());
            // Deliberately use DIFFERENT config_ids for caller and home to
            // prove harmless macro differences are tolerated under verified
            // derived standing.
            let expectation = CallerLinkExpectation {
                callee: "helper".into(),
                declared_signature: signature(
                    "declared",
                    if layouts == "ambiguous" {
                        RecordLayout::Ambiguous
                    } else {
                        whole("a")
                    },
                ),
                config_id: "caller-cfg-no-flb-core".into(),
            };
            let export = CalleeExportStanding {
                symbol: "helper".into(),
                unit_label: "h.c".into(),
                config_id: "home-cfg-with-flb-core".into(),
                external_linkage: flag("external"),
                binding: (!flag("strong")).then(|| "Weak attribute".to_owned()),
                defined_signature: signature(
                    "defined",
                    whole(if layouts == "differ" { "b" } else { "a" }),
                ),
            };
            let mut definitions = Vec::new();
            if flag("exported") && flag("external") {
                definitions.push("h.c".to_owned());
            }
            if flag("others") {
                definitions.push("o.c".to_owned());
            }
            let mut linked_units = std::collections::BTreeSet::new();
            if flag("caller_linked") {
                linked_units.insert("c.c".to_owned());
            }
            if flag("home_linked") {
                linked_units.insert("h.c".to_owned());
            }
            let mut admitted_homes = std::collections::BTreeMap::new();
            let mut symbol_refusals = std::collections::BTreeMap::new();
            if flag("symbol_admitted") {
                admitted_homes.insert("helper".to_owned(), "h.c".to_owned());
            } else {
                symbol_refusals.insert("helper".to_owned(), "refused by artifact".to_owned());
            }
            let derived = qcore_c_gateway::fragment_link_standing::DerivedLinkStanding {
                artifact_sha256: "a".repeat(64),
                artifact_verified: flag("artifact_verified"),
                artifact_refusal: (!flag("artifact_verified")).then(|| "digest mismatch".into()),
                linked_units,
                admitted_homes,
                symbol_refusals,
            };
            refusal_kind(&check_linked_call(
                &LinkedCall {
                    caller_unit: "c.c",
                    caller_target,
                    expectation: &expectation,
                    home_unit: Some("h.c"),
                    home_target,
                    export: flag("exported").then_some(&export),
                    definitions: &definitions,
                    derived_standing: Some(&derived),
                },
                true,
            ))
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    harness.finish();
}

/// Every linked case's verdicts and refusals, pinned by
/// `locks/fragment_link_target.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[]);
    let session = verdict_lock::replay_suite(
        "fragment_link_target",
        "test",
        "none",
        &contracts_sha,
        &[
            (
                "a_component_and_its_summaries_read_the_target_s_declaration",
                a_component_and_its_summaries_read_the_target_s_declaration as fn(),
            ),
            (
                "a_summary_does_not_cross_targets",
                a_summary_does_not_cross_targets as fn(),
            ),
            (
                "an_unknown_target_reads_no_varied_declaration",
                an_unknown_target_reads_no_varied_declaration as fn(),
            ),
            (
                "stored_results_are_bound_to_the_target",
                stored_results_are_bound_to_the_target as fn(),
            ),
            ("a_correct_pair_links", a_correct_pair_links as fn()),
            (
                "each_failed_condition_refuses_the_import",
                each_failed_condition_refuses_the_import as fn(),
            ),
            (
                "a_second_external_definition_refuses_the_import",
                a_second_external_definition_refuses_the_import as fn(),
            ),
            (
                "a_hidden_callee_refuses_the_import",
                a_hidden_callee_refuses_the_import as fn(),
            ),
            (
                "a_different_configuration_refuses_the_import",
                a_different_configuration_refuses_the_import as fn(),
            ),
            (
                "a_refused_call_does_not_join_two_units_into_one_component",
                a_refused_call_does_not_join_two_units_into_one_component as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!("locks/fragment_link_target.verdicts.lock"));
}
