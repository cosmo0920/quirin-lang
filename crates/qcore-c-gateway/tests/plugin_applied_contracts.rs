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

//! Card **W45-PLUGIN-LINK-CFG-PREMISE**: `LegacyFunctionSummary::applied_contracts`
//! records every contract name actually applied during CFG transfer across all
//! lowering routes — all six `ContractCall` shapes, admitted nested calls, and
//! non-`ContractCall` contracted routes (`ElementStore`, `ElementRelease`,
//! `SubObjectStore`) — while excluding uncontracted and transfer-refused calls.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, LegacyInstruction,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_note(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_check(p: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_measure(p: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_peek(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n";

// __SIZE_TYPE__ keeps size_t identical across LP64 (Linux) and LLP64 (Windows).
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
void *x_alloc(size_t n);\n\
void *x_fresh(size_t n);\n\
void x_free(void *p);\n\
void x_note(void *p);\n\
int x_check(void *p);\n\
int x_measure(void *p);\n\
void *x_peek(void *p);\n\
void unknown_callee(void *p);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "plugin_applied_contracts.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

fn analyze(body: &str, entry: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result =
        analyze_unrestricted_c11(&unit, entry, &contracts()).expect("fixture parses and analyzes");
    let summary: LegacyProgramSummary = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        UnrestrictedLegacyResult::Unknown { reason, .. } => {
            panic!("expected partial summary for `{entry}`, got Unknown({reason})")
        }
    };
    let row = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"))
        .clone();
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect::<Vec<_>>(),
    );
    row
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn six_contract_call_shapes_record_applied_contracts() {
    if !clang_available() {
        return;
    }

    // 1. Assignment
    let assigned = analyze(
        "void f_assign(size_t n) {\n\
             void *p;\n\
             p = x_alloc(n);\n\
             x_free(p);\n\
         }",
        "f_assign",
    );
    assert_eq!(assigned.status, AnalysisStatus::Safe);
    assert_eq!(assigned.applied_contracts, set(&["x_alloc", "x_free"]));

    // 2. Initialisation
    let init = analyze(
        "void f_init(size_t n) {\n\
             void *p = x_alloc(n);\n\
             x_free(p);\n\
         }",
        "f_init",
    );
    assert_eq!(init.status, AnalysisStatus::Safe);
    assert_eq!(init.applied_contracts, set(&["x_alloc", "x_free"]));

    // 3. Return
    let returned = analyze(
        "void *f_return(size_t n) {\n\
             return x_fresh(n);\n\
         }",
        "f_return",
    );
    assert_eq!(returned.status, AnalysisStatus::Safe);
    assert_eq!(returned.applied_contracts, set(&["x_fresh"]));

    // 4. Condition
    let condition = analyze(
        "int f_cond(size_t n) {\n\
             void *p = x_fresh(n);\n\
             int r = 0;\n\
             if (x_check(p)) {\n\
                 r = 1;\n\
             }\n\
             x_free(p);\n\
             return r;\n\
         }",
        "f_cond",
    );
    assert_eq!(condition.status, AnalysisStatus::Safe);
    assert_eq!(
        condition.applied_contracts,
        set(&["x_fresh", "x_check", "x_free"])
    );

    // 5. Discarded cast
    let discarded = analyze(
        "void f_cast(size_t n) {\n\
             void *p = x_fresh(n);\n\
             (void)x_measure(p);\n\
             x_free(p);\n\
         }",
        "f_cast",
    );
    assert_eq!(discarded.status, AnalysisStatus::Safe);
    assert_eq!(
        discarded.applied_contracts,
        set(&["x_fresh", "x_measure", "x_free"])
    );

    // 6. Expression operand
    let operand = analyze(
        "int f_expr(size_t n) {\n\
             void *p = x_fresh(n);\n\
             int r = 1 + x_measure(p);\n\
             x_free(p);\n\
             return r;\n\
         }",
        "f_expr",
    );
    assert_eq!(operand.status, AnalysisStatus::Safe);
    assert_eq!(
        operand.applied_contracts,
        set(&["x_fresh", "x_measure", "x_free"])
    );
}

#[test]
fn admitted_nested_call_records_both_inner_and_outer_contracts() {
    if !clang_available() {
        return;
    }
    let summary = analyze(
        "void f_nested(size_t n) {\n\
             void *p = x_fresh(n);\n\
             x_note(x_peek(p));\n\
             x_free(p);\n\
         }",
        "f_nested",
    );
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert_eq!(
        summary.applied_contracts,
        set(&["x_fresh", "x_peek", "x_note", "x_free"])
    );
}

#[test]
fn element_store_and_element_release_record_applied_contracts() {
    if !clang_available() {
        return;
    }
    let summary = analyze(
        "void f_collection(size_t n) {\n\
             void **v = x_alloc(n);\n\
             if (!v) return;\n\
             size_t i;\n\
             for (i = 0; i < n; i++) {\n\
                 v[i] = x_fresh(n);\n\
             }\n\
             for (i = 0; i < n; i++) {\n\
                 x_free(v[i]);\n\
             }\n\
             x_free(v);\n\
         }",
        "f_collection",
    );
    assert_eq!(summary.status, AnalysisStatus::Safe);
    // Verify the CFG actually lowered `x_free(v[i])` via `ElementRelease`
    // (a non-`ContractCall` lowering route) and `v[i] = x_fresh(n)` via `ElementStore`.
    assert!(
        summary.cfg.nodes.iter().any(|node| matches!(
            &node.instruction,
            LegacyInstruction::ElementRelease { callee, .. } if callee == "x_free"
        )),
        "expected an ElementRelease node for x_free"
    );
    assert!(
        summary.cfg.nodes.iter().any(|node| matches!(
            &node.instruction,
            LegacyInstruction::ElementStore { call: Some(_), .. }
        )),
        "expected an ElementStore node with an inner call"
    );
    assert_eq!(
        summary.applied_contracts,
        set(&["x_alloc", "x_fresh", "x_free"])
    );
}

#[test]
fn sub_object_store_call_value_records_applied_contract() {
    if !clang_available() {
        return;
    }
    let summary = analyze(
        "struct box_t { int tag; };\n\
         void f_subobj(struct box_t *b, size_t n) {\n\
             void *p = x_fresh(n);\n\
             b->tag = x_measure(p);\n\
             x_free(p);\n\
         }",
        "f_subobj",
    );
    assert_eq!(summary.status, AnalysisStatus::Safe);
    assert_eq!(
        summary.applied_contracts,
        set(&["x_fresh", "x_measure", "x_free"])
    );
}

#[test]
fn uncontracted_and_refused_calls_are_not_recorded() {
    if !clang_available() {
        return;
    }

    // Uncontracted call: never applied as a contract.
    let uncontracted = analyze(
        "void f_uncontracted(size_t n) {\n\
             void *p = x_fresh(n);\n\
             unknown_callee(p);\n\
             x_free(p);\n\
         }",
        "f_uncontracted",
    );
    assert_eq!(uncontracted.status, AnalysisStatus::Unknown);
    assert!(!uncontracted.applied_contracts.contains("unknown_callee"));
    assert!(uncontracted.applied_contracts.contains("x_fresh"));
    assert!(uncontracted.applied_contracts.contains("x_free"));

    // Transfer-refused ContractCall (CTWIN-PUBLISH): storing an owned result
    // directly into a global is refused before the contract applies.
    let refused_publish = analyze(
        "static void *g_pub;\n\
         void f_refused_publish(size_t n) {\n\
             g_pub = x_alloc(n);\n\
         }",
        "f_refused_publish",
    );
    assert_eq!(refused_publish.status, AnalysisStatus::Unknown);
    assert!(
        !refused_publish.applied_contracts.contains("x_alloc"),
        "refused CTWIN-PUBLISH call must not appear in applied_contracts: {:?}",
        refused_publish.applied_contracts
    );
}

/// Every case above, replayed and pinned by
/// `locks/plugin_applied_contracts.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "plugin_applied_contracts",
        "per-case",
        "plugin_applied_contracts",
        &verdict_lock::canonical_contracts_sha256(&[("plugin_applied_contracts.qcore", CONTRACTS)]),
        &[
            (
                "six_contract_call_shapes_record_applied_contracts",
                six_contract_call_shapes_record_applied_contracts as fn(),
            ),
            (
                "admitted_nested_call_records_both_inner_and_outer_contracts",
                admitted_nested_call_records_both_inner_and_outer_contracts as fn(),
            ),
            (
                "element_store_and_element_release_record_applied_contracts",
                element_store_and_element_release_record_applied_contracts as fn(),
            ),
            (
                "sub_object_store_call_value_records_applied_contract",
                sub_object_store_call_value_records_applied_contract as fn(),
            ),
            (
                "uncontracted_and_refused_calls_are_not_recorded",
                uncontracted_and_refused_calls_are_not_recorded as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/plugin_applied_contracts.verdicts.lock"));
}
