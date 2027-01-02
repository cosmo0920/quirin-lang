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

//! Card `BORROW-ENDING-PRECISION` (gateway rule 12y):
//! Without a read-only vs. mutating distinction on borrowed positions or a
//! may-alias frame clause for other pointer actuals, rule 12y ends a live
//! borrow at every call or store that names a non-scalar root outside the
//! borrow's admitted family (or any unread/unseen actual), keeping subsequent
//! uses fail-closed (`Unknown`, `interior-borrow-ended`) rather than unsoundly
//! extending the borrow.
//!
//! Coverage:
//! 1. **Preservation within admitted family (`Safe`)**: calls and scalar member
//!    stores naming only the borrow itself, declared scalars, or a scalar-only
//!    callee keep the borrow live and recheck via `check_legacy_safety_certificate`.
//! 2. **Preservation across alias in same family (`Safe`)**: a call naming an
//!    alias of the borrow shares its take key and preserves the borrow.
//! 3. **Preservation across nested child borrow (`Safe`)**: taking a nested
//!    borrow from a live borrow and calling through the child keeps the parent
//!    borrow live.
//! 4. **Termination at unrelated pointer call (`Unknown`, `interior-borrow-ended`)**:
//!    a call naming an unrelated allocated pointer ends the borrow.
//! 5. **Termination at parent call (`Unknown`, `interior-borrow-ended`)**:
//!    a call naming the owning parent ends the borrow (matching the
//!    `rdkafka_partition.c` and `flb_output_name`/`flb_input_name` shape).
//! 6. **Termination at outside-family stores (`Unknown`, `interior-borrow-ended`)**:
//!    a store through an unrelated pointer or through the owning parent ends
//!    the borrow.
//! 7. **Termination at sibling borrow take (`Unknown`, `interior-borrow-ended`)**:
//!    taking a second borrow from the same parent ends the earlier borrow.
//! 8. **Termination at parent release (`Unknown`, `interior-borrow-ended`)**:
//!    releasing the parent ends the borrow.
//! 9. **Termination at call with unseen pointer actual (`Unknown`, `interior-borrow-ended`)**:
//!    a call whose pointer actual has no named root (`NULL`/`0`) triggers
//!    `Mutation::Unseen` and ends every live borrow.
//! 10. **Branch-join fail-closed soundness (`Unknown`, `interior-borrow-ended`)**:
//!     ending a borrow on one branch of an `if` keeps it ended after the join.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` for scalars,
// no plain `long` at contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef struct bep_box {
    int tag;
    int count;
} bep_box;

bep_box *bep_alloc(size_t n);
void bep_free(bep_box *p);
bep_box *bep_borrow(bep_box *parent);
void bep_use(bep_box *p);
void bep_use_int(bep_box *p, int flag);
void bep_scalar_only(int flag);
";

const CONTRACTS_QV: &str = "\
module contract;

extern fn bep_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn bep_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn bep_borrow(parent: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(parent);
    ensures normal resource_return_borrowed_from(parent, nonnull);
};

extern fn bep_use(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn bep_use_int(p: ptr<mut, u8>, flag: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
};

extern fn bep_scalar_only(flag: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "borrow_ending_precision.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic borrow-ending-precision contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent borrow-ending-precision test: {reason}");
            false
        }
    }
}

fn analyze_entry(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &env,
    )
    .expect("fixture compiles")
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary present")
        }
    };
    program
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing summary for `{entry}`"))
        .clone()
}

fn diagnostic_descriptions(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

fn assert_safe(body: &str, entry: &str) {
    let result = analyze_entry(body, entry);
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        let summary = function_summary(&result, entry);
        panic!(
            "expected Safe for `{entry}`, got {:?} with diagnostics {:?}",
            summary.status,
            diagnostic_descriptions(&summary)
        );
    };
    check_legacy_safety_certificate(certificate).expect("Safe certificate rechecks");
}

fn assert_borrow_ended_unknown(body: &str, entry: &str) {
    let result = analyze_entry(body, entry);
    let summary = function_summary(&result, entry);
    let descriptions = diagnostic_descriptions(&summary);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "expected fail-closed Unknown for `{entry}`, got {:?} with diagnostics {:?}",
        summary.status,
        descriptions
    );
    assert!(
        descriptions
            .iter()
            .any(|desc| desc.contains("interior-borrow-ended")),
        "expected `interior-borrow-ended` diagnostic for `{entry}`, got {:?}",
        descriptions
    );
}

#[test]
fn borrow_preserved_across_in_family_call_store_and_scalars() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "\
void preserved_in_family(void) {
    int flag = 7;
    bep_box *p = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    bep_use(b);
    b->tag = 1;
    bep_use_int(b, flag);
    bep_scalar_only(flag);
    bep_use(b);
    bep_free(p);
}
",
        "preserved_in_family",
    );
}

#[test]
fn borrow_preserved_across_alias_in_same_family() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "\
void preserved_across_alias(void) {
    bep_box *p = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    bep_box *alias = b;
    bep_use(alias);
    bep_use(b);
    bep_free(p);
}
",
        "preserved_across_alias",
    );
}

#[test]
fn borrow_preserved_across_nested_child_borrow() {
    if !clang_available() {
        return;
    }
    assert_safe(
        "\
void preserved_nested_child(void) {
    bep_box *p = bep_alloc(16);
    bep_box *b1 = bep_borrow(p);
    bep_box *b2 = bep_borrow(b1);
    bep_use(b2);
    bep_use(b1);
    bep_free(p);
}
",
        "preserved_nested_child",
    );
}

#[test]
fn borrow_ended_by_unrelated_pointer_call() {
    if !clang_available() {
        return;
    }
    assert_borrow_ended_unknown(
        "\
void ended_by_unrelated_call(void) {
    bep_box *p = bep_alloc(16);
    bep_box *other = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    bep_use(other);
    bep_use(b);
    bep_free(other);
    bep_free(p);
}
",
        "ended_by_unrelated_call",
    );
}

#[test]
fn borrow_ended_by_parent_call() {
    if !clang_available() {
        return;
    }
    assert_borrow_ended_unknown(
        "\
void ended_by_parent_call(void) {
    bep_box *p = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    bep_use(p);
    bep_use(b);
    bep_free(p);
}
",
        "ended_by_parent_call",
    );
}

#[test]
fn borrow_ended_by_outside_family_stores() {
    if !clang_available() {
        return;
    }
    assert_borrow_ended_unknown(
        "\
void ended_by_unrelated_store(void) {
    bep_box *p = bep_alloc(16);
    bep_box *other = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    other->tag = 1;
    bep_use(b);
    bep_free(other);
    bep_free(p);
}
",
        "ended_by_unrelated_store",
    );
    assert_borrow_ended_unknown(
        "\
void ended_by_parent_store(void) {
    bep_box *p = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    p->tag = 1;
    bep_use(b);
    bep_free(p);
}
",
        "ended_by_parent_store",
    );
}

#[test]
fn borrow_ended_by_sibling_borrow_take() {
    if !clang_available() {
        return;
    }
    assert_borrow_ended_unknown(
        "\
void ended_by_sibling_take(void) {
    bep_box *p = bep_alloc(16);
    bep_box *b1 = bep_borrow(p);
    bep_box *b2 = bep_borrow(p);
    bep_use(b2);
    bep_use(b1);
    bep_free(p);
}
",
        "ended_by_sibling_take",
    );
}

#[test]
fn borrow_ended_by_parent_release() {
    if !clang_available() {
        return;
    }
    assert_borrow_ended_unknown(
        "\
void ended_by_parent_release(void) {
    bep_box *p = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    bep_free(p);
    bep_use(b);
}
",
        "ended_by_parent_release",
    );
}

#[test]
fn borrow_ended_by_call_with_unseen_actual() {
    if !clang_available() {
        return;
    }
    assert_borrow_ended_unknown(
        "\
void ended_by_unseen_actual(void) {
    bep_box *p = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    bep_use((bep_box *)0);
    bep_use(b);
    bep_free(p);
}
",
        "ended_by_unseen_actual",
    );
}

#[test]
fn borrow_ended_on_one_branch_stays_ended_after_join() {
    if !clang_available() {
        return;
    }
    assert_borrow_ended_unknown(
        "\
void ended_on_one_branch(int cond) {
    bep_box *p = bep_alloc(16);
    bep_box *other = bep_alloc(16);
    bep_box *b = bep_borrow(p);
    if (cond) {
        bep_use(other);
    }
    bep_use(b);
    bep_free(other);
    bep_free(p);
}
",
        "ended_on_one_branch",
    );
}
