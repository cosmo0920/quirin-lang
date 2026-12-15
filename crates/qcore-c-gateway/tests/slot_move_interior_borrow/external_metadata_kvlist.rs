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

//! Card BORROW-CREATED-INSERTED-CHILD (gateway rule 13a amended): the
//! production `get_or_create_external_metadata_kvlist` declaration
//! (`providers/quirin-provider-cmetrics/contracts/cmetrics/context_lifetime.qv`)
//! over the production CFL kvlist declarations
//! (`providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv`), on a
//! reproduction of the pinned body (`lib/cmetrics/src/cmt_decode_opentelemetry.c:
//! 232-262` at Fluent Bit 046accf6) and its callers, in both directions: the
//! faithful body keeps the declaration in its defining unit, and a body whose
//! child may be freed or not inserted on a returning path has it withdrawn
//! there. A `Safe` here is over the production declarations and the
//! fixture's own C and promotes nothing. Its cases join the suite's one
//! verdict-lock session (`chunk_lifecycle_contracts.rs`).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{DerivedExtent, ResourceParameterMode, ResourceReturnMode};

use super::chunk_lifecycle_contracts::verdict_lock;

const CMETRICS: &str = include_str!(
    "../../../../providers/quirin-provider-cmetrics/contracts/cmetrics/context_lifetime.qv"
);
const CFL: &str =
    include_str!("../../../../providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv");
/// The card's marker in the production module: the text before it is the
/// module as it stood at the card's base.
const MARKER: &str = "// ## Card BORROW-CREATED-INSERTED-CHILD";

/// The C the fixtures share, cut to the members the bodies read. `NULL` is
/// spelled as `<stddef.h>` spells it.
const PRELUDE: &str = "\
#define NULL ((void *)0)
struct cfl_kvlist;
struct cfl_variant { int type; union { struct cfl_kvlist *as_kvlist; } data; };
struct cfl_variant *cfl_kvlist_fetch(struct cfl_kvlist *list, char *key);
struct cfl_kvlist *cfl_kvlist_create();
void cfl_kvlist_destroy(struct cfl_kvlist *list);
int cfl_kvlist_insert_kvlist(struct cfl_kvlist *list, char *key, struct cfl_kvlist *value);
struct cfl_kvlist *get_or_create_external_metadata_kvlist(struct cfl_kvlist *root, char *key);
";

/// The pinned body, verbatim but for whitespace.
const BODY: &str = "\
struct cfl_kvlist *get_or_create_external_metadata_kvlist(
    struct cfl_kvlist *root, char *key)
{
    struct cfl_variant *entry_variant;
    struct cfl_kvlist  *entry_kvlist;
    int                 result;

    entry_variant = cfl_kvlist_fetch(root, key);

    if (entry_variant == NULL) {
        entry_kvlist = cfl_kvlist_create();

        if (entry_kvlist == NULL) {
            return NULL;
        }

        result = cfl_kvlist_insert_kvlist(root,
                                          key,
                                          entry_kvlist);

        if (result != 0) {
            cfl_kvlist_destroy(entry_kvlist);

            return NULL;
        }
    }
    else {
        entry_kvlist = entry_variant->data.as_kvlist;
    }

    return entry_kvlist;
}
";

/// A caller that reads the child and owns nothing else.
const READ: &str = "int caller(struct cfl_kvlist *root) { \
     struct cfl_kvlist *otlp = get_or_create_external_metadata_kvlist(root, \"otlp\"); \
     return otlp != NULL; }";

/// `get_or_create_metric_metadata_context`'s chain (`:367-390` at 046accf6),
/// cut to the nested lookups: each child the parent of the next.
const CHAIN: &str = "struct cfl_kvlist *chain(struct cfl_kvlist *root, char *name) { \
     struct cfl_kvlist *otlp; struct cfl_kvlist *metrics; \
     otlp = get_or_create_external_metadata_kvlist(root, \"otlp\"); \
     if (otlp == NULL) { return NULL; } \
     metrics = get_or_create_external_metadata_kvlist(otlp, \"metrics\"); \
     if (metrics == NULL) { return NULL; } \
     return get_or_create_external_metadata_kvlist(metrics, name); }";

fn contracts(with_card: bool) -> ResourceContracts {
    let cmetrics = if with_card {
        CMETRICS
    } else {
        CMETRICS.split_once(MARKER).expect("the card marker").0
    };
    load_resource_contract_sources(&BTreeMap::from([
        (
            "cmetrics/context_lifetime.qv".to_owned(),
            cmetrics.to_owned(),
        ),
        ("cfl/sds_lifetime.qv".to_owned(), CFL.to_owned()),
    ]))
    .expect("the production modules load")
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    kinds: Vec<String>,
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

/// The row of `name` in the unit `PRELUDE + source`, analysed from `name`.
fn row(source: &str, name: &str, with_card: bool) -> Row {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        name,
        &contracts(with_card),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let row = &summary_of(&outcome)
        .unwrap_or_else(|| panic!("no summary: {outcome:?}"))
        .functions[name];
    Row {
        status: row.status,
        kinds: row
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

#[test]
fn the_declaration_is_a_root_borrowed_result() {
    let loaded = contracts(true);
    let contract = loaded
        .contract("get_or_create_external_metadata_kvlist")
        .expect("declared");
    assert_eq!(
        contract.parameters,
        vec![
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Borrowed
        ]
    );
    assert!(
        matches!(
            contract.result,
            ResourceReturnMode::Derived {
                parameter: 0,
                extent: DerivedExtent::Borrowed,
                nullable: true,
                ..
            }
        ),
        "{:?}",
        contract.result
    );
    assert!(
        contracts(false)
            .contract("get_or_create_external_metadata_kvlist")
            .is_none()
    );
}

/// The body with its failure statement replaced.
fn with_failure(failure: &str) -> String {
    BODY.replace(
        "cfl_kvlist_destroy(entry_kvlist);\n\n            return NULL;",
        failure,
    )
}

/// The card's cases, recorded into the suite's session.
pub(super) fn record(session: &mut verdict_lock::VerdictLockSession) {
    let base_cmetrics = CMETRICS.split_once(MARKER).expect("the card marker").0;
    let base_sha = verdict_lock::canonical_contracts_sha256(&[
        ("cmetrics/context_lifetime.qv", base_cmetrics),
        ("cfl/sds_lifetime.qv", CFL),
    ]);
    let tip_sha = verdict_lock::canonical_contracts_sha256(&[
        ("cmetrics/context_lifetime.qv", CMETRICS),
        ("cfl/sds_lifetime.qv", CFL),
    ]);
    let pinned_and_read = format!("{BODY}\n{READ}");
    let pinned_and_chain = format!("{BODY}\n{CHAIN}");
    let returns_child = format!(
        "{}\n{READ}",
        with_failure("cfl_kvlist_destroy(entry_kvlist);\n\n            return entry_kvlist;")
    );
    let falls_through = format!(
        "{}\n{READ}",
        with_failure("cfl_kvlist_destroy(entry_kvlist);")
    );
    let not_inserted = format!(
        "{}\n{READ}",
        BODY.replace(
            "result = cfl_kvlist_insert_kvlist(root,\n                                          key,\n                                          entry_kvlist);",
            "result = 0;"
        )
    );
    let released_after = format!(
        "{}\n{READ}",
        BODY.replace(
            "    return entry_kvlist;\n}",
            "    if (key == NULL) { cfl_kvlist_destroy(entry_kvlist); }\n    return entry_kvlist;\n}"
        )
    );
    let release_child = "void caller(struct cfl_kvlist *root) { \
         struct cfl_kvlist *otlp = get_or_create_external_metadata_kvlist(root, \"otlp\"); \
         cfl_kvlist_destroy(otlp); }";
    let after_root_release = "int caller(void) { struct cfl_kvlist *root = cfl_kvlist_create(); \
         struct cfl_kvlist *otlp; int ok; if (root == NULL) { return 0; } \
         otlp = get_or_create_external_metadata_kvlist(root, \"otlp\"); \
         cfl_kvlist_destroy(root); ok = otlp != NULL && cfl_kvlist_fetch(otlp, \"k\") != NULL; \
         return ok; }";
    let owned_root = "int caller(void) { struct cfl_kvlist *root = cfl_kvlist_create(); \
         struct cfl_kvlist *otlp; int ok; if (root == NULL) { return 0; } \
         otlp = get_or_create_external_metadata_kvlist(root, \"otlp\"); \
         ok = otlp != NULL && cfl_kvlist_fetch(otlp, \"k\") != NULL; \
         cfl_kvlist_destroy(root); return ok; }";
    let cases: &[(&str, &str, &str, bool)] = &[
        ("external_metadata_caller_read_base", READ, "caller", false),
        ("external_metadata_caller_read_tip", READ, "caller", true),
        ("external_metadata_chain_base", CHAIN, "chain", false),
        ("external_metadata_chain_tip", CHAIN, "chain", true),
        (
            "external_metadata_pinned_body_keeps_declaration",
            &pinned_and_read,
            "caller",
            true,
        ),
        (
            "external_metadata_pinned_body_chain",
            &pinned_and_chain,
            "chain",
            true,
        ),
        (
            "external_metadata_pinned_body_itself",
            BODY,
            "get_or_create_external_metadata_kvlist",
            true,
        ),
        (
            "external_metadata_failure_returns_child_withdraws",
            &returns_child,
            "caller",
            true,
        ),
        (
            "external_metadata_failure_falls_through_withdraws",
            &falls_through,
            "caller",
            true,
        ),
        (
            "external_metadata_not_inserted_withdraws",
            &not_inserted,
            "caller",
            true,
        ),
        (
            "external_metadata_released_after_insert_withdraws",
            &released_after,
            "caller",
            true,
        ),
        (
            "external_metadata_release_borrowed_child_refused",
            release_child,
            "caller",
            true,
        ),
        (
            "external_metadata_use_after_root_release_refused",
            after_root_release,
            "caller",
            true,
        ),
        (
            "external_metadata_owned_root_released_last",
            owned_root,
            "caller",
            true,
        ),
    ];
    for (id, source, entry, with_card) in cases {
        let full_source = format!("{PRELUDE}\n{source}\n");
        let measured = row(source, entry, *with_card);
        let verdict = match measured.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        let (label, sha) = if *with_card {
            ("external_metadata_tip", &tip_sha)
        } else {
            ("external_metadata_base", &base_sha)
        };
        session.record(
            *id,
            *entry,
            label,
            sha,
            &full_source,
            verdict,
            measured.kinds,
        );
    }
}

/// The number of cases [`record`] adds.
pub(super) const CASES: usize = 14;
