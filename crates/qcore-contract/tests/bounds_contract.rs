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

//! Card CG16-INDEX-AND-OFFSET-EXTENTS: bounds contract v1 (grammar G05b,
//! contract specification C09.1) loads total-or-reject, keeps review state,
//! and is never read by the resource-v1 consumer.

use std::collections::BTreeMap;

#[path = "../../../tests/support/tracked_files.rs"]
mod tracked_files;

use qcore_contract::bounds_contract::{
    BoundsClause, BoundsCount, BoundsUnit, RESERVED_SPELLINGS, load_bounds_contract_sources,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn one(text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([("bounds.qv".to_owned(), text.to_owned())])
}

const FILL: &str = "module contract;
extern fn fill(p: ptr<mut, u8>, n: usize, i: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    requires bounds_extent(p, n, elements);
    requires bounds_index(i, n);
    ensures normal bounds_return_extent(n, elements);
};
";

#[test]
fn a_complete_declaration_loads_with_its_clauses() {
    let contracts = load_bounds_contract_sources(&one(FILL)).expect("loads");
    let fill = contracts.contract("fill").expect("fill");
    assert!(!fill.held());
    assert_eq!(fill.clauses.len(), 3);
    assert_eq!(
        fill.clauses[0].clause,
        BoundsClause::Extent {
            parameter: "p".into(),
            count: BoundsCount::Parameter("n".into()),
            unit: BoundsUnit::Elements
        }
    );
    assert_eq!(fill.text_sha256.len(), 64);
    assert_eq!(contracts.digest().len(), 64);
}

#[test]
fn a_review_marker_holds_the_declaration_and_names_the_clause() {
    let held = FILL.replace(
        "requires bounds_index(i, n);",
        "requires bounds_review_pending(bounds_index(i, n), \"is i always below n?\", \"owner\");",
    );
    let contracts = load_bounds_contract_sources(&one(&held)).expect("loads");
    let fill = contracts.contract("fill").unwrap();
    assert!(fill.held());
    let holds = fill.holds();
    assert_eq!(holds.len(), 1);
    assert!(holds[0].contains("bounds_index(i, n)"), "{holds:?}");
    assert!(holds[0].contains("is i always below n?"));
    assert!(holds[0].contains("acceptable-as-written-after-review"));
    // Contract-level, with the rewrite disposition.
    let whole = FILL.replace(
        "requires bounds_contract_v1;",
        "requires bounds_contract_v1;\n    requires bounds_review_pending(\"unchecked\", rewrite_before_acceptance);",
    );
    let fill = load_bounds_contract_sources(&one(&whole))
        .unwrap()
        .functions["fill"]
        .clone();
    assert!(fill.held());
    assert!(fill.holds()[0].contains("must-be-rewritten-before-acceptance"));
    // Resolution is the edit: the same text without the marker is in force,
    // and its digest differs from the held text's.
    let resolved = load_bounds_contract_sources(&one(FILL)).unwrap();
    assert_ne!(resolved.functions["fill"].text_sha256, fill.text_sha256);
}

#[test]
fn malformed_declarations_reject_the_whole_module() {
    let cases = [
        // No selector.
        FILL.replace("requires bounds_contract_v1;\n", ""),
        // Two selectors.
        FILL.replace("requires bounds_contract_v1;", "requires bounds_contract_v1; requires bounds_contract_v1;"),
        // A pointer extent on a scalar.
        FILL.replace("bounds_extent(p, n, elements)", "bounds_extent(n, 4, elements)"),
        // An unknown unit.
        FILL.replace("bounds_extent(p, n, elements)", "bounds_extent(p, n, words)"),
        // A non-canonical literal.
        FILL.replace("bounds_extent(p, n, elements)", "bounds_extent(p, 08, elements)"),
        // A postcondition under requires.
        FILL.replace("ensures normal bounds_return_extent", "requires bounds_return_extent"),
        // A blank reason.
        FILL.replace("requires bounds_index(i, n);", "requires bounds_review_pending(\" \");"),
        // A marker wrapping a marker.
        FILL.replace(
            "requires bounds_index(i, n);",
            "requires bounds_review_pending(bounds_review_pending(\"a\"), \"b\");",
        ),
        // A held selector.
        FILL.replace(
            "requires bounds_contract_v1;",
            "requires bounds_contract_v1; requires bounds_review_pending(bounds_contract_v1, \"x\");",
        ),
        // Two clauses for one position.
        FILL.replace("requires bounds_index(i, n);", "requires bounds_index(i, n); requires bounds_index(i, 4);"),
        // A resource-v1 clause.
        FILL.replace("requires bounds_index(i, n);", "ensures normal resource_borrowed(p);"),
        // An error-exit clause.
        FILL.replace("ensures normal", "ensures any"),
        // Inclusion and inheritance (G05a) are not part of this vocabulary.
        FILL.replace("module contract;", "module contract;\n#include \"other.qv\";"),
        // Card CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS (rule 14j): an
        // inheriting declaration is refused too, so neither form reaches a
        // bounds view un-elaborated.
        format!(
            "{FILL}\nextern fn child(p: ptr<mut, u8>, i: usize, n: usize) -> ptr<mut, u8>\ncontract inherit fill;\n"
        ),
    ];
    for case in cases {
        assert!(load_bounds_contract_sources(&one(&case)).is_err(), "{case}");
    }
}

/// Acceptance control: the old resource-v1 consumer presented with the new
/// clause rejects totally; it never publishes a full-contract result.
#[test]
fn the_resource_v1_consumer_rejects_a_bounds_clause() {
    let mixed = "module contract;
extern fn q_fill(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires bounds_extent(p, 4, elements);
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";
    assert!(load_resource_contract_sources(&one(mixed)).is_err());
    assert!(load_resource_contract_sources(&one(FILL)).is_err());
    assert!(load_bounds_contract_sources(&one(mixed)).is_err());
}

/// Whether `text` holds `word` as a whole identifier: the array-bounds
/// vocabulary's `array_bounds_contract_v1` is another word than
/// `bounds_contract_v1`.
fn uses_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|token| token == word)
}

#[test]
fn a_reserved_spelling_is_matched_as_a_whole_identifier() {
    let word = "bounds_contract_v1";
    assert!(uses_word("requires bounds_contract_v1;", word));
    assert!(uses_word("bounds_contract_v1", word));
    assert!(uses_word("#bounds_contract_v1(p)", word));
    assert!(!uses_word("requires array_bounds_contract_v1;", word));
    assert!(!uses_word("bounds_contract_v10", word));
}

/// The source-spelling census for the new identifiers: none of them occurs
/// in any tracked contract module before this card (they are new words, so a
/// module that already used one would change meaning).
///
/// Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS (deliberate change): a tracked
/// module the bounds loader accepts (a provider's bounds view: chunkio's
/// `meta_len_bounds.qv`) uses this vocabulary with its meaning, so it is
/// exempt; every other tracked module still uses none of the words, and the
/// number of tracked bounds modules is pinned.
#[test]
fn the_reserved_spellings_are_unused_by_tracked_contracts() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let files = tracked_files::tracked_files(&root)
        .into_iter()
        .filter(|path| {
            // Frozen report source snapshots are not production corpus modules.
            path.starts_with(root.join("providers"))
                && matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("qv" | "qcore")
                )
        })
        .collect::<Vec<_>>();
    assert!(!files.is_empty(), "no tracked contract modules");
    let mut bounds_modules = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if load_bounds_contract_sources(&one(&text)).is_ok() {
            bounds_modules.push(file);
            continue;
        }
        for spelling in RESERVED_SPELLINGS {
            if spelling == "rewrite_before_acceptance" {
                continue; // C06.1's own word, reused with its meaning.
            }
            assert!(
                !uses_word(&text, spelling),
                "{} uses `{spelling}`",
                file.display()
            );
        }
    }
    // Card CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS adds the second:
    // `chunkio/file_st_bounds.qv`, the neighbouring header accessors.
    // Card NULL-SAFETY-PROPERTY adds three: the `quant null-deref` modules of
    // cmetrics, librdkafka and fluent-bit (C09.3).
    // Card NULL-TRIAGE-UNRESOLVED-PATHS adds cfl's (`cfl_list_size`'s result
    // range, G05e). Card CELL-GUARD-RESULT-RANGE-CHECKED adds two: libc's
    // `libc/result_sets.qv` (G05j) and libevent's `monkey/result_range.qv`.
    // Card CELL-RESULT-SET-WRITTEN-SET-DERIVATION adds Fluent Bit's
    // `fluent_bit/result_range.qv` (`flb_pipe_create`'s derived written sets).
    // Card OTEL-PROTO-NULL-CONDITIONAL-READING adds the OpenTelemetry
    // unpacks' `fluent_otel_proto/wellformed.qv` (G05n). Card
    // RUST-SIDE-CONTRACT-MIGRATION phase 3 adds libc's `libc/null_deref.qv`
    // (`__errno_location`'s flexible non-null result, C09.4).
    assert_eq!(
        bounds_modules.len(),
        11,
        "tracked bounds modules: {bounds_modules:?}"
    );
    let mut names = bounds_modules
        .iter()
        .map(|path| {
            let mut parts = path.iter().rev().take(2).collect::<Vec<_>>();
            parts.reverse();
            parts
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(
        names,
        [
            "cfl/null_deref.qv",
            "chunkio/file_st_bounds.qv",
            "chunkio/meta_len_bounds.qv",
            "cmetrics/null_deref.qv",
            "fluent_bit/null_deref.qv",
            "fluent_bit/result_range.qv",
            "fluent_otel_proto/wellformed.qv",
            "libc/null_deref.qv",
            "libc/result_sets.qv",
            "librdkafka/null_deref.qv",
            "monkey/result_range.qv",
        ]
    );
}

/// Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: a pin not in force holds the whole
/// declaration exactly as a review marker does (`QCore.BoundsPinHold`'s
/// `standingVectors`: held unless no marker and the pin in force), names
/// itself in the holds, and is part of the environment digest.
#[test]
fn a_pin_hold_holds_the_declaration_and_changes_the_digest() {
    let held = FILL.replace(
        "    requires bounds_extent",
        "    requires bounds_review_pending(\"layout\");\n    requires bounds_extent",
    );
    // (review marker, pin not in force, held)
    for (review, mismatch, expected) in [
        (false, false, false),
        (true, false, true),
        (false, true, true),
        (true, true, true),
    ] {
        let mut contracts =
            load_bounds_contract_sources(&one(if review { &held } else { FILL })).unwrap();
        let before = contracts.digest();
        if mismatch {
            contracts
                .hold_for_pin_mismatch("fill", "source-changed", "body differs")
                .unwrap();
            assert_ne!(contracts.digest(), before);
        } else {
            assert_eq!(contracts.digest(), before);
        }
        let fill = &contracts.functions["fill"];
        assert_eq!(fill.held(), expected, "{review} {mismatch}");
        assert_eq!(
            fill.holds().iter().any(
                |h| h.starts_with("contract-pin-mismatch: fill: contract — pin source-changed")
            ),
            mismatch
        );
    }
    let mut contracts = load_bounds_contract_sources(&one(FILL)).unwrap();
    assert!(
        contracts
            .hold_for_pin_mismatch("absent", "no-lock", "")
            .is_err()
    );
}

/// Card FL-02 (`CG16-BOUNDS-CONTRACT-TRANSPORT`, G05a): a published bounds
/// module may `#include` a published bounds module and `contract inherit` its
/// declarations under positional parameter renaming (covering quant check
/// predicates, parameter counts, frames and derived relations); path-less
/// loading refuses inclusion (`QI013`), and tampered evidence fails replay
/// (`QI016`).
#[test]
fn g05a_bounds_inclusion_inheritance_agreement_and_replay() {
    use qcore_contract::bounds_contract::{
        bounds_declarations_agree, load_published_bounds_contracts,
        verify_bounds_inclusion_evidence,
    };
    use qcore_contract::contract_inclusion::{ContractLoadPath, PublishedContractCrate};
    use qcore_contract::contract_loader::PublishedModuleRef;
    use std::collections::BTreeSet;

    let parent_src = "module contract;

extern fn base_scan(dst: ptr<mut, u8>, src: ptr<const, u8>, n: usize) -> u8
contract {
    requires bounds_contract_v1;
    requires bounds_extent(dst, n, bytes);
    quant checks src, Idx #i: 0 <= #i && #i < n;
    ensures normal bounds_frame_writes(dst);
    ensures normal bounds_frame_reads(src);
};
";
    let child_src = "module contract;
#include \"quirin-provider-parent:parent/base.qv\";

extern fn child_scan(out: ptr<mut, u8>, buf: ptr<const, u8>, len: usize) -> u8
contract inherit parent::base_scan;
";

    // Path-less entry point refuses G05a inclusion syntax with QI013.
    let err = load_bounds_contract_sources(&one(child_src)).unwrap_err();
    assert!(err.contains("QI013"), "{err}");

    let load_path = ContractLoadPath::new(vec![
        PublishedContractCrate {
            name: "quirin-provider-parent".into(),
            version: "0.1.0".into(),
            namespace: "parent".into(),
            dependencies: BTreeSet::new(),
            modules: BTreeMap::from([("parent/base.qv".into(), parent_src.into())]),
            published: BTreeSet::from(["parent/base.qv".into()]),
        },
        PublishedContractCrate {
            name: "quirin-provider-child".into(),
            version: "0.1.0".into(),
            namespace: "child".into(),
            dependencies: BTreeSet::from(["quirin-provider-parent".into()]),
            modules: BTreeMap::from([("child/scan.qv".into(), child_src.into())]),
            published: BTreeSet::new(),
        },
    ])
    .unwrap();

    let selection = [
        PublishedModuleRef {
            crate_name: "quirin-provider-parent".into(),
            module: "parent/base.qv".into(),
        },
        PublishedModuleRef {
            crate_name: "quirin-provider-child".into(),
            module: "child/scan.qv".into(),
        },
    ];
    let loaded = load_published_bounds_contracts(&load_path, &selection).unwrap();
    assert!(loaded.functions.contains_key("base_scan"));
    assert!(loaded.functions.contains_key("child_scan"));
    assert!(
        loaded
            .inclusion_evidence
            .contains_key("quirin-provider-child:child/scan.qv")
    );
    assert!(bounds_declarations_agree(
        &loaded.functions["child_scan"],
        &loaded.functions["base_scan"]
    ));
    verify_bounds_inclusion_evidence(&loaded).unwrap();

    // Negative control: tampered elaborated source fails evidence replay (QI016).
    let mut tampered = loaded.clone();
    tampered.source_assumptions.insert(
        "quirin-provider-child:child/scan.qv".into(),
        parent_src.replace("base_scan", "child_scan"),
    );
    let replay_err = verify_bounds_inclusion_evidence(&tampered).unwrap_err();
    assert!(replay_err.contains("QI016"), "{replay_err}");

    // Negative control: agreement gate refuses changed quant predicate, count,
    // or dropped review marker.
    let diff_pred =
        load_bounds_contract_sources(&one(&parent_src.replace("0 <= #i", "1 <= #i"))).unwrap();
    assert!(!bounds_declarations_agree(
        &diff_pred.functions["base_scan"],
        &loaded.functions["base_scan"]
    ));
    let diff_count = load_bounds_contract_sources(&one(&parent_src.replace(
        "bounds_extent(dst, n, bytes)",
        "bounds_extent(dst, 4, bytes)",
    )))
    .unwrap();
    assert!(!bounds_declarations_agree(
        &diff_count.functions["base_scan"],
        &loaded.functions["base_scan"]
    ));
}

/// Card FL-02 (`CG16-BOUNDS-CONTRACT-TRANSPORT`, G05a): an inherited review
/// marker (`bounds_review_pending`) holds the child declaration exactly as it
/// holds the parent, and dropping it violates the agreement gate.
#[test]
fn g05a_bounds_inherited_review_marker_holds_child() {
    use qcore_contract::bounds_contract::{
        bounds_declarations_agree, load_published_bounds_contracts,
    };
    use qcore_contract::contract_inclusion::{ContractLoadPath, PublishedContractCrate};
    use qcore_contract::contract_loader::PublishedModuleRef;
    use std::collections::BTreeSet;

    let parent_held = "module contract;

extern fn base_scan(p: ptr<const, u8>, n: usize) -> u8
contract {
    requires bounds_contract_v1;
    requires bounds_review_pending(\"layout under review\", \"reviewer\");
    quant checks p, Idx #i: 0 <= #i && #i < n;
};
";
    let child_src = "module contract;
#include \"quirin-provider-parent:parent/base.qv\";

extern fn child_scan(buf: ptr<const, u8>, len: usize) -> u8
contract inherit parent::base_scan;
";
    let load_path = ContractLoadPath::new(vec![
        PublishedContractCrate {
            name: "quirin-provider-parent".into(),
            version: "0.1.0".into(),
            namespace: "parent".into(),
            dependencies: BTreeSet::new(),
            modules: BTreeMap::from([("parent/base.qv".into(), parent_held.into())]),
            published: BTreeSet::from(["parent/base.qv".into()]),
        },
        PublishedContractCrate {
            name: "quirin-provider-child".into(),
            version: "0.1.0".into(),
            namespace: "child".into(),
            dependencies: BTreeSet::from(["quirin-provider-parent".into()]),
            modules: BTreeMap::from([("child/scan.qv".into(), child_src.into())]),
            published: BTreeSet::new(),
        },
    ])
    .unwrap();
    let loaded = load_published_bounds_contracts(
        &load_path,
        &[PublishedModuleRef {
            crate_name: "quirin-provider-child".into(),
            module: "child/scan.qv".into(),
        }],
    )
    .unwrap();
    let child = &loaded.functions["child_scan"];
    assert!(child.held(), "inherited review marker must hold child");
    assert!(
        child
            .holds()
            .iter()
            .any(|h| h.contains("layout under review")),
        "{:?}",
        child.holds()
    );

    // Dropping the review marker violates the agreement gate.
    let unheld = load_bounds_contract_sources(&one(&parent_held.replace(
        "    requires bounds_review_pending(\"layout under review\", \"reviewer\");\n",
        "",
    )))
    .unwrap();
    assert!(!bounds_declarations_agree(
        &unheld.functions["base_scan"],
        child
    ));
}
