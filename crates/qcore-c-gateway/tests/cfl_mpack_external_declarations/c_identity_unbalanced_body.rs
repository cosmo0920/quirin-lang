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

//! C-IDENTITY-SITES-AFTER-UNBALANCED-BODY — controls for the
//! `flb_config_prop_get` declaration this card adds to
//! `fluent_bit/scalar_helpers.qv` (quirin-provider-fluent-bit), now that its
//! pin no longer hides `flb_config_set_property`'s; report
//! `docs/reports/c-identity-sites-after-unbalanced-body/README.md`.
//!
//! A call over a list place is accepted; the measured member-address shape
//! (`flb_output_get_property`, `flb_input_get_property`) is refused at the
//! derived-result binding, never Safe; releasing the borrowed result is never
//! Safe; without the card's section the call is uncontracted again.
//!
//! Windows (LLP64): no size type and no plain `long` at a contract position.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::text::normalize_newlines;
use super::{Row, clang_available, summary_of};

const SECTION: &str = "// # Card C-IDENTITY-SITES-AFTER-UNBALANCED-BODY";

const LIBC_MEMORY: &str =
    include_str!("../../../../providers/quirin-provider-libc/contracts/libc/memory.qv");
const FLB_HELPERS: &str = include_str!(
    "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/scalar_helpers.qv"
);

/// The prototypes as Fluent Bit 046accf6's `include/fluent-bit/flb_config.h`
/// and the host's headers spell them.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
struct mk_list { struct mk_list *prev; struct mk_list *next; };
struct ins { int id; struct mk_list properties; };
void *malloc(size_t size);
void free(void *ptr);
const char *flb_config_prop_get(const char *key, struct mk_list *list);
";

fn contracts(with_card: bool) -> ResourceContracts {
    let helpers = normalize_newlines(FLB_HELPERS);
    let helpers = if with_card {
        helpers
    } else {
        let start = helpers.find(SECTION).expect("the card's section");
        helpers[..start].to_owned()
    };
    let sources = BTreeMap::from([
        ("libc/memory.qv".to_owned(), normalize_newlines(LIBC_MEMORY)),
        ("fluent_bit/scalar_helpers.qv".to_owned(), helpers),
    ]);
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|error| panic!("production contract text rejected: {error}"))
}

fn row_in(contracts: &ResourceContracts, body: &str, entry: &str) -> Row {
    let source = format!("{PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    let function = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"));
    Row {
        status: function.status,
        kinds: function
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

/// Call shapes whose list is a place (entry `a`): `flb_kafka_conf_create`'s
/// `conf = flb_config_prop_get("client_id", properties)` and a returned
/// result.
const ACCEPTING: [(&str, &str); 2] = [
    (
        "a returned result over a place",
        "const char *a(const char *key, struct mk_list *list) { return flb_config_prop_get(key, list); }",
    ),
    (
        "a bound result tested against NULL (flb_kafka_conf_create)",
        "int a(struct mk_list *properties) { const char *conf; conf = flb_config_prop_get(\"client_id\", properties); \
         if (!conf) { return -1; } return 0; }",
    ),
];

/// The measured shape of `flb_output_get_property` and
/// `flb_input_get_property`: the list is a member address. Card
/// DERIVED-BASE-CAST-READING (rule 12y amended) reads `&ins->properties` as a
/// sub-object of `*ins`, so the borrowed result is borrowed from `ins` and the
/// row is Safe; before that card it stayed Unknown on `derived result ... from
/// an unmodeled base expression`. Without the declaration the call is still
/// uncontracted.
#[test]
fn prop_get_over_a_member_address_is_borrowed_from_the_object() {
    if !clang_available() {
        return;
    }
    let body = "const char *a(const char *key, struct ins *ins) { return flb_config_prop_get(key, &ins->properties); }";
    let row = row_in(&contracts(true), body, "a");
    assert!(row.safe(), "{row:?}");
    assert!(!row.mentions("unmodeled base expression"), "{row:?}");
    // A variable subscript before the arrow is not a place: still refused.
    let indexed = "const char *a(const char *key, struct ins **ins, int i) { return flb_config_prop_get(key, &ins[i]->properties); }";
    let row = row_in(&contracts(true), indexed, "a");
    assert!(!row.safe(), "{row:?}");
    let bare = row_in(&contracts(false), body, "a");
    assert!(bare.mentions("uncontracted"), "{bare:?}");
}

#[test]
fn prop_get_measured_call_shapes_are_safe() {
    if !clang_available() {
        return;
    }
    let production = contracts(true);
    for (name, body) in ACCEPTING {
        let row = row_in(&production, body, "a");
        assert!(row.safe(), "{name}: expected Safe, got {row:?}");
    }
}

#[test]
fn prop_get_without_the_card_is_an_uncontracted_call() {
    if !clang_available() {
        return;
    }
    let bare = contracts(false);
    for (name, body) in ACCEPTING {
        let row = row_in(&bare, body, "a");
        assert!(!row.safe(), "{name}: must not be Safe without the card");
        assert!(
            row.mentions("uncontracted"),
            "{name}: expected an uncontracted call, got {row:?}"
        );
    }
}

#[test]
fn prop_get_a_borrowed_result_is_never_released() {
    if !clang_available() {
        return;
    }
    let body = "void u(struct ins *ins) { const char *v; v = flb_config_prop_get(\"k\", &ins->properties); \
                if (v) { free((void *) v); } }";
    let row = row_in(&contracts(true), body, "u");
    assert!(!row.safe(), "releasing the borrowed result: {row:?}");
}
