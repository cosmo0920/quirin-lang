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

//! Card **ARRAY-BOUNDS-INDEX-INVALIDATION**, the facts the source review took
//! up later: a bound after a `for`, the second pass of a `do`, the length of a
//! formatted buffer, a compared sum, a guard on a constant, and `quant
//! #depends_on` facts. Each ends at the events of rule 11rd.
//!
//! `fixtures/array_index_invalidation/facts.c` and `redefined.c` hold one
//! function per case, with the contracts of `facts.qv`. A `bad_*` function may
//! leave its array or read an uninitialized variable, so the review may not
//! clear it; an `ok_*` function may not. An `open_*` function is cleared
//! without a foundation, and stays so until that is decided: a pointer
//! difference narrowed to `int`, and an `initialized` clause that the unit's own
//! body does not keep. The
//! token reader has no contract here; it may clear no `bad_*` array write.
//! `locks/array_index_facts.verdicts.lock` pins both answers.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::array_bounds::{
    ArrayBoundsReport, RefinementVerdict, analyze_c_units_array_bounds_with_contracts,
};
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyFunctionScope, prepare_translation_unit,
};
use qcore_contract::array_bounds_contract::load_array_bounds_contracts;
use qcore_contract::contract_inclusion::{
    ContractLoadPath, PublishedContractCrate, derive_contract_namespace,
};
use qcore_contract::contract_loader::{
    PublishedModuleRef, load_published_resource_contracts, load_resource_contract_sources,
};
use qcore_schemas::contract::ResourceContracts;

const FACTS: &str = include_str!("fixtures/array_index_invalidation/facts.c");
const REDEFINED: &str = include_str!("fixtures/array_index_invalidation/redefined.c");
const CONTRACTS: &str = include_str!("fixtures/array_index_invalidation/facts.qv");
/// The facts main added between the card's two merges, in both readers.
const DERIVED: &str = include_str!("fixtures/array_index_invalidation/derived.c");
const DERIVED_CONTRACTS: &str = include_str!("fixtures/array_index_invalidation/derived.qv");
/// The facts main added before the card's third step.
const ELEMENTS: &str = include_str!("fixtures/array_index_invalidation/elements.c");
const ELEMENTS_CONTRACTS: &str = include_str!("fixtures/array_index_invalidation/elements.qv");
/// The facts main added before the card's fifth step, which only the token
/// reader has.
const PREFIXES: &str = include_str!("fixtures/array_index_invalidation/prefixes.c");
const PREFIXES_CONTRACTS: &str = include_str!("fixtures/array_index_invalidation/prefixes.qv");

/// Every fixture with its contracts.
const FIXTURES: [(&str, &str); 5] = [
    (FACTS, CONTRACTS),
    (REDEFINED, CONTRACTS),
    (DERIVED, DERIVED_CONTRACTS),
    (ELEMENTS, ELEMENTS_CONTRACTS),
    (PREFIXES, PREFIXES_CONTRACTS),
];

/// The cases whose use is of an uninitialized variable, not of an array.
const INITIALIZATION: &str = "_init_";

/// The cases that only read their array: the review reports writes.
const READ: &str = "_read_";

/// The name a line of a fixture defines, and the line.
fn definitions(source: &str) -> BTreeMap<&str, &str> {
    source
        .lines()
        .filter(|line| line.contains('{'))
        .filter_map(|line| {
            let rest = line.strip_prefix("static ").unwrap_or(line);
            let (name, _) = rest.strip_prefix("void ")?.split_once('(')?;
            Some((name, line))
        })
        .filter(|(name, _)| !name.starts_with("call_"))
        .collect()
}

fn cases(source: &str, prefix: &str) -> BTreeSet<String> {
    definitions(source)
        .into_keys()
        .filter(|name| name.starts_with(prefix))
        .map(str::to_owned)
        .collect()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-array-index-invalidation-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Every function the source review reads, with whether it leaves an
/// observation of any kind.
fn review(source: &str, contracts: &str) -> BTreeMap<String, bool> {
    review_with_header(source, "", contracts)
}

fn load(contracts: &str) -> ResourceContracts {
    if !contracts.contains("quant #via") {
        let sources = BTreeMap::from([("facts.qv".to_owned(), contracts.to_owned())]);
        return load_resource_contract_sources(&sources).unwrap();
    }
    // A contract trait resolves only against a published load path.
    let name = "quirin-provider-array-index-facts";
    let module = "facts/module.qv";
    let path = ContractLoadPath::new(vec![PublishedContractCrate {
        name: name.into(),
        namespace: derive_contract_namespace(name).unwrap(),
        version: "0.1.0".into(),
        dependencies: BTreeSet::new(),
        modules: BTreeMap::from([(module.to_owned(), contracts.to_owned())]),
        published: BTreeSet::new(),
    }])
    .unwrap();
    let entry = PublishedModuleRef {
        crate_name: name.into(),
        module: module.into(),
    };
    load_published_resource_contracts(&path, &[entry]).unwrap()
}

/// The token reader's report, under the fixture's bounds contracts.
fn tokens(source: &str, contracts: &str) -> ArrayBoundsReport {
    let bounds = load_array_bounds_contracts(load(contracts).source_assumptions()).unwrap();
    let units = [("facts.c".to_owned(), source.to_owned())];
    analyze_c_units_array_bounds_with_contracts(&units, &bounds)
}

/// [`review`] of the definitions of a source that may include `defs.h`.
fn review_with_header(source: &str, header: &str, contracts: &str) -> BTreeMap<String, bool> {
    let scratch = Scratch::new();
    fs::write(scratch.0.join("defs.h"), header).unwrap();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let contracts = load(contracts);
    let unit = C11TranslationUnit {
        source,
        include_paths: vec![scratch.0.display().to_string()],
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "facts.c",
        "options",
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    manifest
        .functions
        .iter()
        .map(|leaf| (leaf.function.clone(), !leaf.source_observations.is_empty()))
        .collect()
}

#[test]
fn the_fixtures_are_read_whole() {
    assert_eq!(cases(FACTS, "bad_").len(), 139);
    assert_eq!(cases(FACTS, "ok_").len(), 33);
    assert_eq!(cases(FACTS, "open_").len(), 2);
    assert_eq!(cases(REDEFINED, "bad_").len(), 6);
    assert_eq!(cases(REDEFINED, "open_").len(), 1);
    assert_eq!(cases(DERIVED, "bad_").len(), 204);
    assert_eq!(cases(DERIVED, "ok_").len(), 32);
    assert_eq!(cases(ELEMENTS, "bad_").len(), 385);
    assert_eq!(cases(ELEMENTS, "ok_").len(), 41);
    assert_eq!(cases(PREFIXES, "bad_").len(), 168);
    assert_eq!(cases(PREFIXES, "ok_").len(), 31);
}

#[test]
fn the_token_reader_proves_no_changed_fact() {
    for (source, contracts) in FIXTURES {
        let report = tokens(source, contracts);
        let wrong: Vec<_> = cases(source, "bad_")
            .into_iter()
            .filter(|name| !name.contains(INITIALIZATION))
            .filter(|name| {
                !report
                    .diagnostics
                    .iter()
                    .any(|row| row.function == *name && row.verdict != RefinementVerdict::Safe)
            })
            .collect();
        assert!(wrong.is_empty(), "proved Safe: {wrong:?}");
    }
}

#[test]
fn the_source_review_proves_no_changed_fact() {
    if !clang_available() {
        return;
    }
    for (source, contracts) in FIXTURES {
        let rows = review(source, contracts);
        let wrong: Vec<_> = cases(source, "bad_")
            .into_iter()
            .filter(|name| !name.contains(READ))
            .filter(|name| rows.get(name) != Some(&true))
            .collect();
        assert!(wrong.is_empty(), "proved Safe or not read: {wrong:?}");
    }
}

#[test]
fn the_source_review_keeps_every_unchanged_fact() {
    if !clang_available() {
        return;
    }
    for (source, contracts) in [(FACTS, CONTRACTS), (DERIVED, DERIVED_CONTRACTS)] {
        let rows = review(source, contracts);
        let lost: Vec<_> = cases(source, "ok_")
            .union(&cases(source, "open_"))
            .filter(|name| rows.get(*name) != Some(&false))
            .cloned()
            .collect();
        assert!(lost.is_empty(), "changed: {lost:?}");
    }
}

/// Only the token reader bounds `*p` and `a[i]`; only the review reads
/// initialization.
#[test]
fn each_reader_keeps_the_unchanged_element_facts() {
    let kept = cases(ELEMENTS, "ok_");
    let report = tokens(ELEMENTS, ELEMENTS_CONTRACTS);
    let lost: Vec<_> = kept
        .iter()
        .filter(|name| !name.contains(INITIALIZATION))
        .filter(|name| {
            let mut rows = report
                .diagnostics
                .iter()
                .filter(|row| row.function == **name);
            rows.any(|row| row.verdict != RefinementVerdict::Safe)
        })
        .collect();
    assert!(lost.is_empty(), "changed: {lost:?}");
    if !clang_available() {
        return;
    }
    let rows = review(ELEMENTS, ELEMENTS_CONTRACTS);
    let lost: Vec<_> = kept
        .iter()
        .filter(|name| name.contains(INITIALIZATION))
        .filter(|name| rows.get(*name) != Some(&false))
        .collect();
    assert!(lost.is_empty(), "changed: {lost:?}");
}

#[test]
fn the_token_reader_keeps_every_unchanged_prefix() {
    let report = tokens(PREFIXES, PREFIXES_CONTRACTS);
    let lost: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|row| row.function.starts_with("ok_") && row.verdict != RefinementVerdict::Safe)
        .map(|row| (&row.function, &row.reason))
        .collect();
    assert!(lost.is_empty(), "changed: {lost:?}");
}

/// A header's definition is the unit's, and a header may name a consumer.
#[test]
fn a_header_defines_and_calls_too() {
    if !clang_available() {
        return;
    }
    let source = "#include \"defs.h\"\nvoid f(void) { char a[7]; a[small()] = 0; }\n";
    assert!(!review_with_header(source, "int small(void);\n", CONTRACTS)["f"]);
    let defining = "static int small(void) { return 50; }\n";
    assert!(review_with_header(source, defining, CONTRACTS)["f"]);

    let consumer = definitions(FACTS)["ok_dep"];
    let caller = FACTS
        .lines()
        .find(|line| line.starts_with("void call_ok_dep("))
        .unwrap();
    let source =
        format!("#include \"defs.h\"\nconst char *find(const char *s);\n{consumer}\n{caller}\n");
    let declaring = "static void ok_dep(const char *base, const char *zone);\n";
    let calling = format!("{declaring}static void g(const char *s) {{ ok_dep(s + 5, s); }}\n");
    assert!(!review_with_header(&source, declaring, CONTRACTS)["ok_dep"]);
    assert!(review_with_header(&source, &calling, CONTRACTS)["ok_dep"]);
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let mut session = verdict_lock::VerdictLockSession::new("array_index_facts");
    for (source, contracts) in FIXTURES {
        let file = match source {
            DERIVED => "derived.qv",
            ELEMENTS => "elements.qv",
            PREFIXES => "prefixes.qv",
            _ => "facts.qv",
        };
        let digest = verdict_lock::canonical_contracts_sha256(&[(file, contracts)]);
        let report = tokens(source, contracts);
        let reviewed = review(source, contracts);
        for (name, line) in definitions(source) {
            let rows: Vec<_> = report
                .diagnostics
                .iter()
                .filter(|row| row.function == name)
                .collect();
            let verdict = if rows
                .iter()
                .any(|row| row.verdict == RefinementVerdict::Unsafe)
            {
                "Unsafe"
            } else if rows
                .iter()
                .any(|row| row.verdict != RefinementVerdict::Safe)
            {
                "Unknown"
            } else {
                "Safe"
            };
            let mut messages: Vec<_> = rows.iter().map(|row| row.reason.clone()).collect();
            if reviewed[name] {
                messages.push("source review: unproved".to_owned());
            }
            session.record(name, name, file, &digest, line, verdict, messages);
        }
    }
    assert_eq!(session.len(), 1043);
    session.verify_or_emit(include_str!("locks/array_index_facts.verdicts.lock"));
}
