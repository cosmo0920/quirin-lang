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

//! Card `OUT-PARAMETER-BORROWED-SLOT`: fail-closed refusal of body-derived
//! owned out-slot summaries when a local `static` helper writes a borrowed
//! pointer into `*out`.
//!
//! Negative fail-closed controls verify:
//! 1. A local `static` helper writing a borrowed formal (`*out = p`) publishes
//!    no owned out-slot summary, keeping both helper and caller non-`Safe`.
//! 2. A caller attempting `q_free(slot)` on the pointer written by a borrowed
//!    formal helper stays non-`Safe`.
//! 3. A local `static` helper writing a local copy of a borrowed formal
//!    (`char *alias = p; *out = alias;`) publishes no owned out-slot summary
//!    and a caller attempting `q_free(slot)` stays non-`Safe`.
//! 4. A local `static` helper writing a contract-derived borrowed alias
//!    (`q_borrow_alias(p)`) or borrowed interior pointer
//!    (`q_borrow_interior(p)`) into `*out` publishes no owned out-slot summary
//!    and a caller attempting `q_free(slot)` stays non-`Safe`.
//! 5. A local `static` helper writing borrowed struct members (`mk_vhost_get`
//!    shape: `*vhost = e->host; *alias = e->alias;`) or a string literal
//!    (`*out = "default"`) publishes no owned out-slot summary and callers
//!    attempting `q_free` stay non-`Safe`.
//!
//! Positive controls verify:
//! 1. A local `static` helper writing a freshly allocated non-null
//!    `q_alloc_nonnull()` into `*out` publishes a validated
//!    `ContractTrust::InferredValidated` `Out { nullable: false }` summary and
//!    a caller freeing `*out` certifies `Safe`.
//! 2. A local `static` helper writing a freshly allocated `q_alloc()` on
//!    success and `0` on failure publishes a validated
//!    `Out { nullable: true }` summary and a caller freeing `*out` certifies
//!    `Safe`.
//! 3. A local `static` helper returning `0` with fresh `q_alloc()` in `*out`
//!    and `-1` with `*out` unwritten certifies both helper and testing caller
//!    as `Safe`.
//!
//! All C fixtures are strictly LLP64-safe (`__SIZE_TYPE__` for `size_t`, no
//! plain `long` at contract positions, no `typedef enum`). Contracts are
//! synthetic trusted test assumptions loaded with the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ContractTrust, LegacyProgramSummary, ResourceContracts,
    ResourceParameterMode, ResourceSummaryRecord, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn q_alloc_nonnull(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nonnull);\n\
};\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn q_borrow_alias(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_alias(p, nonnull);\n\
};\n\
extern fn q_borrow_interior(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_return_interior(p, nullable);\n\
};\n";

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
char *q_alloc(__SIZE_TYPE__ n);\n\
char *q_alloc_nonnull(__SIZE_TYPE__ n);\n\
void q_free(void *p);\n\
char *q_borrow_alias(char *p);\n\
char *q_borrow_interior(char *p);\n\
struct q_entry { char *host; char *alias; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_parameter_borrowed_slot.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic .qv contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent out-parameter borrowed-slot test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program_summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("expected a program summary projection, got: {other:?}"),
    }
}

fn assert_non_safe_helper_and_caller(label: &str, body: &str, helper: &str) {
    if !clang_available() {
        return;
    }
    let result = analyze(body);
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "{label}: borrowed out-slot fixture must never certify Safe"
    );
    let summary = program_summary(&result);
    let helper_summary = summary
        .functions
        .get(helper)
        .unwrap_or_else(|| panic!("{label}: missing projection for helper `{helper}`"));
    assert_eq!(
        helper_summary.status,
        AnalysisStatus::Unknown,
        "{label}: helper `{helper}` must stay Unknown (fail-closed refusal)"
    );
    let caller_summary = summary
        .functions
        .get("w")
        .unwrap_or_else(|| panic!("{label}: missing projection for caller `w`"));
    assert_ne!(
        caller_summary.status,
        AnalysisStatus::Safe,
        "{label}: caller `w` must stay non-Safe when `{helper}` writes a borrowed pointer into `*out`"
    );
}

fn assert_safe_with_summary(label: &str, body: &str, helper: &str) -> Vec<ResourceSummaryRecord> {
    let result = analyze(body);
    let certificate = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate,
        other => panic!("{label}: expected Safe, got {other:?}\n{body}"),
    };
    check_legacy_safety_certificate(&certificate)
        .expect("a Safe result must carry a certificate that independently rechecks");
    let helper_summary = certificate
        .summary
        .functions
        .get(helper)
        .unwrap_or_else(|| panic!("{label}: missing projection for helper `{helper}`"));
    assert_eq!(
        helper_summary.status,
        AnalysisStatus::Safe,
        "{label}: helper `{helper}` must certify Safe"
    );
    assert!(
        helper_summary.diagnostics.is_empty(),
        "{label}: helper `{helper}` must have no diagnostics: {:?}",
        helper_summary.diagnostics
    );
    let caller_summary = certificate
        .summary
        .functions
        .get("w")
        .unwrap_or_else(|| panic!("{label}: missing projection for caller `w`"));
    assert_eq!(
        caller_summary.status,
        AnalysisStatus::Safe,
        "{label}: caller `w` must certify Safe"
    );
    assert!(
        caller_summary.diagnostics.is_empty(),
        "{label}: caller `w` must have no diagnostics: {:?}",
        caller_summary.diagnostics
    );
    certificate.summaries
}

// -- Negative fail-closed controls --------------------------------------------

#[test]
fn borrowed_formal_written_to_out_slot_stays_non_safe() {
    assert_non_safe_helper_and_caller(
        "helper writes borrowed formal directly into `*out`; caller does not free slot",
        "\
static void borrow_formal(char **out, char *p) {
    *out = p;
}
void w(void) {
    char *base = q_alloc(8);
    char *slot = 0;
    if (!base) {
        return;
    }
    borrow_formal(&slot, base);
    q_free(base);
}",
        "borrow_formal",
    );
}

#[test]
fn caller_freeing_borrowed_formal_out_slot_stays_non_safe() {
    assert_non_safe_helper_and_caller(
        "helper writes borrowed formal into `*out`; caller attempts `q_free(slot)`",
        "\
static void borrow_formal(char **out, char *p) {
    *out = p;
}
void w(void) {
    char *base = q_alloc(8);
    char *slot = 0;
    if (!base) {
        return;
    }
    borrow_formal(&slot, base);
    q_free(slot);
    q_free(base);
}",
        "borrow_formal",
    );
}

#[test]
fn borrowed_local_alias_written_to_out_slot_and_freed_by_caller_stays_non_safe() {
    assert_non_safe_helper_and_caller(
        "helper copies borrowed formal to local alias and stores into `*out`; caller frees slot",
        "\
static void borrow_local_alias(char **out, char *p) {
    char *alias = p;
    *out = alias;
}
void w(void) {
    char *base = q_alloc(8);
    char *slot = 0;
    if (!base) {
        return;
    }
    borrow_local_alias(&slot, base);
    q_free(slot);
    q_free(base);
}",
        "borrow_local_alias",
    );
}

#[test]
fn derived_borrowed_alias_written_to_out_slot_and_freed_by_caller_stays_non_safe() {
    assert_non_safe_helper_and_caller(
        "helper writes `q_borrow_alias(p)` into `*out`; caller attempts `q_free(slot)`",
        "\
static void borrow_derived_alias(char **out, char *p) {
    char *alias = q_borrow_alias(p);
    *out = alias;
}
void w(void) {
    char *base = q_alloc(8);
    char *slot = 0;
    if (!base) {
        return;
    }
    borrow_derived_alias(&slot, base);
    q_free(slot);
    q_free(base);
}",
        "borrow_derived_alias",
    );
}

#[test]
fn borrowed_interior_pointer_written_to_out_slot_and_freed_by_caller_stays_non_safe() {
    assert_non_safe_helper_and_caller(
        "helper writes `q_borrow_interior(p)` into `*out`; caller attempts `q_free(slot)`",
        "\
static void borrow_interior(char **out, char *p) {
    char *sub = q_borrow_interior(p);
    if (!sub) {
        *out = 0;
        return;
    }
    *out = sub;
}
void w(void) {
    char *base = q_alloc(8);
    char *slot = 0;
    if (!base) {
        return;
    }
    borrow_interior(&slot, base);
    q_free(slot);
    q_free(base);
}",
        "borrow_interior",
    );
}

#[test]
fn borrowed_struct_members_and_string_literal_out_slots_stay_non_safe() {
    assert_non_safe_helper_and_caller(
        "mk_vhost_get shape: helper writes borrowed struct members into two out slots",
        "\
static int get_entry(struct q_entry *e, char **vhost, char **alias) {
    if (!e) {
        return -1;
    }
    *vhost = e->host;
    *alias = e->alias;
    return 0;
}
int w(struct q_entry *e) {
    char *h = 0;
    char *a = 0;
    if (get_entry(e, &h, &a) != 0) {
        return -1;
    }
    q_free(h);
    q_free(a);
    return 0;
}",
        "get_entry",
    );

    assert_non_safe_helper_and_caller(
        "helper writes a string literal into `*out`; caller attempts `q_free(slot)`",
        "\
static void get_literal(char **out) {
    *out = \"default\";
}
void w(void) {
    char *slot = 0;
    get_literal(&slot);
    q_free(slot);
}",
        "get_literal",
    );
}

// -- Positive controls: fresh owned allocation out-slot summaries -------------

#[test]
fn fresh_nonnull_allocation_out_slot_publishes_validated_summary_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let summaries = assert_safe_with_summary(
        "helper writes fresh non-null `q_alloc_nonnull()` into `*out`; caller frees it",
        "\
static void make_fresh_nonnull(char **out) {
    char *p = q_alloc_nonnull(8);
    *out = p;
}
void w(void) {
    char *slot = 0;
    make_fresh_nonnull(&slot);
    q_free(slot);
}",
        "make_fresh_nonnull",
    );
    let record = summaries
        .iter()
        .find(|record| record.function == "make_fresh_nonnull")
        .expect("fresh non-null out-slot helper must publish a validated summary record");
    assert_eq!(record.trust, ContractTrust::InferredValidated);
    assert_eq!(
        record.contract.parameters,
        vec![ResourceParameterMode::Out { nullable: false }]
    );
}

#[test]
fn fresh_or_null_allocation_out_slot_publishes_validated_summary_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let summaries = assert_safe_with_summary(
        "helper writes fresh `q_alloc()` or NULL into `*out`; caller frees it",
        "\
static void make_fresh_or_null(char **out) {
    char *p = q_alloc(8);
    if (!p) {
        *out = 0;
        return;
    }
    *out = p;
}
void w(void) {
    char *slot = 0;
    make_fresh_or_null(&slot);
    q_free(slot);
}",
        "make_fresh_or_null",
    );
    let record = summaries
        .iter()
        .find(|record| record.function == "make_fresh_or_null")
        .expect("fresh-or-null out-slot helper must publish a validated summary record");
    assert_eq!(record.trust, ContractTrust::InferredValidated);
    assert_eq!(
        record.contract.parameters,
        vec![ResourceParameterMode::Out { nullable: true }]
    );
}

#[test]
fn relational_fresh_allocation_out_slot_certifies_safe() {
    if !clang_available() {
        return;
    }
    let _summaries = assert_safe_with_summary(
        "helper writes fresh `q_alloc()` on `0` and leaves `*out` unwritten on `-1`",
        "\
static int make_fresh_rc(char **out) {
    char *p = q_alloc(8);
    if (!p) {
        return -1;
    }
    *out = p;
    return 0;
}
int w(void) {
    char *slot = 0;
    if (make_fresh_rc(&slot) != 0) {
        return -1;
    }
    q_free(slot);
    return 0;
}",
        "make_fresh_rc",
    );
}

/// Every case above, replayed and pinned by
/// `locks/out_parameter_borrowed_slot.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "out_parameter_borrowed_slot",
        "w",
        "out_parameter_borrowed_slot",
        &verdict_lock::canonical_contracts_sha256(&[("out_parameter_borrowed_slot.qv", CONTRACTS)]),
        &[
            (
                "borrowed_formal_written_to_out_slot_stays_non_safe",
                borrowed_formal_written_to_out_slot_stays_non_safe as fn(),
            ),
            (
                "caller_freeing_borrowed_formal_out_slot_stays_non_safe",
                caller_freeing_borrowed_formal_out_slot_stays_non_safe as fn(),
            ),
            (
                "borrowed_local_alias_written_to_out_slot_and_freed_by_caller_stays_non_safe",
                borrowed_local_alias_written_to_out_slot_and_freed_by_caller_stays_non_safe
                    as fn(),
            ),
            (
                "derived_borrowed_alias_written_to_out_slot_and_freed_by_caller_stays_non_safe",
                derived_borrowed_alias_written_to_out_slot_and_freed_by_caller_stays_non_safe
                    as fn(),
            ),
            (
                "borrowed_interior_pointer_written_to_out_slot_and_freed_by_caller_stays_non_safe",
                borrowed_interior_pointer_written_to_out_slot_and_freed_by_caller_stays_non_safe
                    as fn(),
            ),
            (
                "borrowed_struct_members_and_string_literal_out_slots_stay_non_safe",
                borrowed_struct_members_and_string_literal_out_slots_stay_non_safe as fn(),
            ),
            (
                "fresh_nonnull_allocation_out_slot_publishes_validated_summary_and_certifies_safe",
                fresh_nonnull_allocation_out_slot_publishes_validated_summary_and_certifies_safe
                    as fn(),
            ),
            (
                "fresh_or_null_allocation_out_slot_publishes_validated_summary_and_certifies_safe",
                fresh_or_null_allocation_out_slot_publishes_validated_summary_and_certifies_safe
                    as fn(),
            ),
            (
                "relational_fresh_allocation_out_slot_certifies_safe",
                relational_fresh_allocation_out_slot_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/out_parameter_borrowed_slot.verdicts.lock"
    ));
}
