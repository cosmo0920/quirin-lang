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

//! Card SUPERSESSION-OTHER-CONSUMERS (contract spec §C06.6): when contract
//! bundles conflict for a callee, both the legacy-C gateway and non-legacy
//! environment consumers (`qcore_contract::extern_bridge`) fail closed —
//! never `Safe`, never `Unsafe`, never `Pending` — and both report the refusal
//! as `contract-conflict` (`ReasonCategory::ContractConflict`), whereas clean
//! supersession (a strictly newer stamp, or byte-identical equal stamps)
//! admits the winning declaration on both consumers.
//!
//! Fixture types use `int` and `__SIZE_TYPE__` (LLP64-safe on Windows and LP64
//! Linux; no plain `long` at any contract position and no hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::conflict_hold::{CONTRACT_CONFLICT, held_call};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, LegacyFunctionSummary, LegacyProgramSummary,
    ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::{
    check_source_assumptions, load_resource_contract_sources,
    load_resource_contract_sources_stamped,
};
use qcore_contract::contract_revision::module_declaration_digests;
use qcore_contract::contract_supersession::StampTable;
use qcore_contract::extern_bridge::{
    contract_conflict_refusal, declared_contract, declared_signatures,
};
use qcore_schemas::contract_supersession::{ConflictReason, StampStanding};
use qcore_schemas::reason::{ReasonCategory, ReasonSubject};

const OPEN: &str = "module contract;

extern fn k_alloc(len: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(len);
    ensures normal resource_return_owned(nullable);
};
";

/// Bundle A: `k_release` consumes/releases its pointer.
const RELEASING: &str = "module contract;

extern fn k_release(p: ptr<mut, u8>, len: usize, flags: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_borrowed(len);
    ensures normal resource_borrowed(flags);
    ensures normal resource_return_none();
};
";

/// Bundle B: `k_release` only borrows its pointer, conflicting with Bundle A.
const BORROWING: &str = "module contract;

extern fn k_touch(flags: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flags);
    ensures normal resource_return_none();
};

extern fn k_release(p: ptr<mut, u8>, len: usize, flags: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(len);
    ensures normal resource_borrowed(flags);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `usize` and `int` for `i32`.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
void *k_alloc(size_t len);
void k_release(void *p, size_t len, int flags);
void k_touch(int flags);
";

const BALANCED: &str = "\
void w(size_t len) {
    void *p;
    p = k_alloc(len);
    if (!p) { return; }
    k_release(p, len, 0);
}
";

fn sources() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("a/open.qcore".to_owned(), OPEN.to_owned()),
        ("a/release.qcore".to_owned(), RELEASING.to_owned()),
        ("b/release.qcore".to_owned(), BORROWING.to_owned()),
    ])
}

fn digest(module: &str, function: &str) -> String {
    let sources = sources();
    module_declaration_digests(module, &sources[module])
        .unwrap()
        .into_iter()
        .find(|declaration| declaration.name == function)
        .unwrap()
        .contract_sha256
}

fn stamps_with(a: Option<StampStanding>, b: Option<StampStanding>) -> StampTable {
    let mut table = BTreeMap::new();
    for (module, standing) in [("a/release.qcore", a), ("b/release.qcore", b)] {
        if let Some(standing) = standing {
            table.insert(
                (module.to_owned(), "k_release".to_owned()),
                (digest(module, "k_release"), standing),
            );
        }
    }
    StampTable(table)
}

fn analyse(body: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    analyze_legacy_c_translation_unit(&format!("{PRELUDE}{body}"), "w", contracts)
        .expect("the fixture tokenizes")
}

fn w(summary: &LegacyProgramSummary) -> &LegacyFunctionSummary {
    summary.functions.get("w").expect("w is analysed")
}

fn held_conflict_descriptions(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description }
                if held_call(description) == Some("k_release") =>
            {
                Some(description.clone())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn both_legacy_c_and_extern_bridge_name_contract_conflict_for_every_conflict_reason() {
    let cases = [
        (
            "unpinned",
            stamps_with(None, None),
            ConflictReason::Unpinned,
        ),
        (
            "equal-stamps",
            stamps_with(
                Some(StampStanding::Stamped("2026-10-01T00:00:00Z".into())),
                Some(StampStanding::Stamped("2026-10-01T00:00:00Z".into())),
            ),
            ConflictReason::EqualStamps,
        ),
        (
            "missing-stamp",
            stamps_with(
                Some(StampStanding::Stamped("2026-10-02T00:00:00Z".into())),
                Some(StampStanding::Missing),
            ),
            ConflictReason::MissingStamp,
        ),
        (
            "malformed-stamp",
            stamps_with(
                Some(StampStanding::Stamped("2026-10-02T00:00:00Z".into())),
                Some(StampStanding::Malformed("not-a-stamp".into())),
            ),
            ConflictReason::MalformedStamp,
        ),
        (
            "stale-stamp",
            stamps_with(
                Some(StampStanding::Stamped("2026-10-02T00:00:00Z".into())),
                Some(StampStanding::Stale),
            ),
            ConflictReason::StaleStamp,
        ),
    ];

    for (label, table, expected_reason) in cases {
        let contracts = load_resource_contract_sources_stamped(&sources(), &table).unwrap();
        check_source_assumptions(&contracts).unwrap();
        assert_eq!(
            contracts.contract_conflict()["k_release"].reason,
            expected_reason,
            "{label}"
        );
        assert!(
            contracts.contract("k_release").is_none(),
            "{label}: conflicted callee must be absent from function table"
        );

        // 1. Legacy-C gateway: fails closed as Unknown (never Safe) and names contract-conflict.
        let summary = analyse(BALANCED, &contracts);
        let row = w(&summary);
        assert_eq!(
            row.status,
            AnalysisStatus::Unknown,
            "{label}: legacy-C must fail closed as Unknown"
        );
        let held = held_conflict_descriptions(row);
        assert!(
            !held.is_empty(),
            "{label}: legacy-C must hold k_release under contract-conflict"
        );
        for description in &held {
            let category = ReasonCategory::classify(description).expect("classifiable");
            assert_eq!(category, ReasonCategory::ContractConflict, "{label}");
            assert_eq!(category.subject(), ReasonSubject::Analyser, "{label}");
            assert!(!category.may_support_unsafe(), "{label}");
            assert!(!category.is_human_resolvable(), "{label}");
        }

        // 2. Non-legacy consumer (`extern_bridge`): fails closed and names contract-conflict.
        let signatures = declared_signatures(&contracts).expect("retained sources parse");
        assert!(
            !signatures.contains_key("k_release"),
            "{label}: conflicted callee must not appear in declared_signatures"
        );
        assert!(
            signatures.contains_key("k_alloc") && signatures.contains_key("k_touch"),
            "{label}: non-conflicted neighbours remain readable"
        );
        assert!(
            contract_conflict_refusal("k_alloc", &contracts).is_none(),
            "{label}: non-conflicted callee must not trigger contract_conflict_refusal"
        );
        let refusal = contract_conflict_refusal("k_release", &contracts)
            .expect("conflicted callee must produce contract_conflict_refusal");
        assert!(
            refusal.contains(CONTRACT_CONFLICT)
                && refusal.contains(expected_reason.as_str())
                && refusal.contains("a/release.qcore")
                && refusal.contains("b/release.qcore"),
            "{label}: unexpected refusal: {refusal}"
        );
        let category = ReasonCategory::classify(&refusal).expect("refusal classifies");
        assert_eq!(category, ReasonCategory::ContractConflict, "{label}");
        assert!(!category.may_support_unsafe(), "{label}");
        assert!(!category.is_human_resolvable(), "{label}");
    }
}

#[test]
fn all_conflicted_environment_still_reports_contract_conflict_on_extern_bridge() {
    // Only two modules, each declaring only `k_release`, so cutting out the
    // conflict leaves `source_assumptions` empty.
    let only_conflicted = BTreeMap::from([
        ("a/release.qcore".to_owned(), RELEASING.to_owned()),
        (
            "b/release.qcore".to_owned(),
            "module contract;\n\
             extern fn k_release(p: ptr<mut, u8>, len: usize, flags: i32) -> unit\n\
             contract {\n    requires resource_contract_v1;\n    \
             ensures normal resource_borrowed(p);\n    \
             ensures normal resource_borrowed(len);\n    \
             ensures normal resource_borrowed(flags);\n    \
             ensures normal resource_return_none();\n};\n"
                .to_owned(),
        ),
    ]);
    let contracts = load_resource_contract_sources(&only_conflicted).unwrap();
    check_source_assumptions(&contracts).unwrap();
    assert!(contracts.source_assumptions().is_empty());
    assert!(contracts.contract("k_release").is_none());

    // `declared_signatures` returns an empty map rather than misreporting a
    // programmatically constructed environment, so callers reach
    // `contract_conflict_refusal`.
    let signatures = declared_signatures(&contracts).expect("all-conflicted signatures");
    assert!(signatures.is_empty());
    let refusal = contract_conflict_refusal("k_release", &contracts)
        .expect("all-conflicted callee must still name contract-conflict");
    assert_eq!(
        ReasonCategory::classify(&refusal),
        Ok(ReasonCategory::ContractConflict)
    );

    // By contrast, a genuinely empty programmatic environment is still refused.
    assert!(declared_signatures(&ResourceContracts::default()).is_err());
}

#[test]
fn clean_supersession_admits_on_both_legacy_c_and_extern_bridge() {
    let contracts = load_resource_contract_sources_stamped(
        &sources(),
        &stamps_with(
            Some(StampStanding::Stamped("2026-10-02T00:00:00Z".into())),
            Some(StampStanding::Stamped("2026-10-01T00:00:00Z".into())),
        ),
    )
    .unwrap();
    check_source_assumptions(&contracts).unwrap();
    assert!(contracts.contract_conflict().is_empty());
    assert_eq!(contracts.superseded()["k_release"].len(), 1);
    assert_eq!(
        contracts.superseded()["k_release"][0].module,
        "b/release.qcore"
    );

    // Legacy-C gateway admits the winning releasing contract as Safe.
    assert_eq!(
        w(&analyse(BALANCED, &contracts)).status,
        AnalysisStatus::Safe
    );

    // Non-legacy consumer (`extern_bridge`) reports no conflict and bridges the winner.
    assert!(contract_conflict_refusal("k_release", &contracts).is_none());
    let signatures = declared_signatures(&contracts).expect("signatures read");
    let contract = contracts.contract("k_release").expect("winner in force");
    let bridged = declared_contract("k_release", &signatures["k_release"], contract)
        .expect("winning declaration bridges cleanly");
    assert_eq!(bridged.parameters.len(), 3);
}
