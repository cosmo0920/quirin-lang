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

//! Card **W43-RETURN-ACCESS-OPERANDS**: access-only `return` expressions over
//! top-level qualified pointer declarators (`const T * const p`, `T * const p`,
//! `T * restrict p`) and null-checked bound-untracked roots (`return r->x;`,
//! `return r->b->x;`), together with fail-closed negative controls (`volatile`
//! and `_Atomic` pointers, freed root, unchecked nullable root, returning an
//! owned/tracked pointer).
//!
//! All synthetic C types use `int` and `void *` (identical width on LP64 Linux
//! and LLP64 Windows; no hosted headers, no line-number pins).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const NULLABLE_ALLOC_CONTRACT: &str = "\
module contract;

extern fn q_alloc_nullable() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &[
            (
                "q_base.qcore".to_owned(),
                include_str!("fixtures/contracts/q_base.qv").to_owned(),
            ),
            (
                "r_return_call.qcore".to_owned(),
                include_str!("fixtures/contracts/r_return_call.qv").to_owned(),
            ),
            (
                "q_alloc_nullable.qcore".to_owned(),
                NULLABLE_ALLOC_CONTRACT.to_owned(),
            ),
        ]
        .into_iter()
        .collect(),
    )
    .expect("test contracts must load")
}

fn analyze(source: &str, function: &str, contracts: &ResourceContracts) -> AnalysisStatus {
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        function,
        contracts,
        &format!("entry: {function}"),
    )
    .unwrap_or_else(|err| panic!("fixture `{function}` rejected by Clang: {err:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate must recheck cleanly");
            AnalysisStatus::Safe
        }
        UnrestrictedLegacyResult::Unsafe(_) => AnalysisStatus::Unsafe,
        UnrestrictedLegacyResult::Unknown { .. } => AnalysisStatus::Unknown,
    }
}

#[test]
fn const_and_restrict_pointer_declarators_in_access_only_returns_certify() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let contracts = contracts();
    let source = "\
        struct item { const struct item * const next; int x; };\n\
        typedef struct item item_t;\n\
        \n\
        int read_const_const_direct(const struct item * const p) {\n\
            if (!p) { return 0; }\n\
            return p->x;\n\
        }\n\
        \n\
        int read_const_const_chain(const struct item * const p) {\n\
            if (!p) { return 0; }\n\
            return p->next->x;\n\
        }\n\
        \n\
        int read_mut_const_chain(struct item * const p) {\n\
            if (!p) { return 0; }\n\
            return p->next->x;\n\
        }\n\
        \n\
        int read_restrict_chain(struct item * restrict p) {\n\
            if (!p) { return 0; }\n\
            return p->next->x;\n\
        }\n\
        \n\
        int read_typedef_const_const_chain(const item_t * const item) {\n\
            if (!item) { return 0; }\n\
            return item->next->x;\n\
        }\n";

    for function in [
        "read_const_const_direct",
        "read_const_const_chain",
        "read_mut_const_chain",
        "read_restrict_chain",
        "read_typedef_const_const_chain",
    ] {
        assert_eq!(
            analyze(source, function, &contracts),
            AnalysisStatus::Safe,
            "expected `{function}` to certify Safe"
        );
    }
}

#[test]
fn bound_untracked_root_access_only_returns_certify() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let contracts = contracts();
    let header = "\
        struct inner { int x; };\n\
        struct outer { struct inner *b; int x; };\n";
    let cases = [
        (
            "bound_untracked_direct",
            "int bound_untracked_direct(struct outer *r) { if (!r) { return 0; } return r->x; }",
        ),
        (
            "bound_untracked_chain",
            "int bound_untracked_chain(struct outer *r) { if (!r) { return 0; } return r->b->x; }",
        ),
        (
            "bound_untracked_const_local",
            "int bound_untracked_const_local(const struct outer * const r) { if (!r) { return 0; } return r->b->x; }",
        ),
    ];

    for (function, body) in cases {
        let source = format!("{header}\n{body}\n");
        assert_eq!(
            analyze(&source, function, &contracts),
            AnalysisStatus::Safe,
            "expected `{function}` to certify Safe"
        );
    }
}

#[test]
fn negative_controls_stay_fail_closed() {
    if qcore_c_gateway::clang_command().is_err() {
        return;
    }
    let contracts = contracts();
    let source = "\
        void *q_alloc(void);\n\
        void *q_alloc_nullable(void);\n\
        void q_free(void *p);\n\
        struct inner { int x; };\n\
        struct item { struct inner *b; int x; };\n\
        \n\
        int volatile_pointer_chain(struct item * volatile p) {\n\
            if (!p) { return 0; }\n\
            return p->b->x;\n\
        }\n\
        \n\
        int atomic_pointer_chain(struct item * _Atomic p) {\n\
            if (!p) { return 0; }\n\
            return p->b->x;\n\
        }\n\
        \n\
        int volatile_pointee_const_ptr(volatile struct item * const p) {\n\
            if (!p) { return 0; }\n\
            return p->b->x;\n\
        }\n\
        \n\
        int freed_root_return(void) {\n\
            struct item *p = (struct item *)q_alloc();\n\
            q_free(p);\n\
            return p->x;\n\
        }\n\
        \n\
        int unchecked_nullable_root_return(void) {\n\
            struct item *p = (struct item *)q_alloc_nullable();\n\
            int v = p->x;\n\
            q_free(p);\n\
            return v;\n\
        }\n\
        \n\
        int null_local_root_return(void) {\n\
            struct item *r = 0;\n\
            return r->x;\n\
        }\n\
        \n\
        struct inner *return_pointer_from_tracked_root(void) {\n\
            struct item *p = (struct item *)q_alloc();\n\
            return p->b;\n\
        }\n";

    // Qualified volatile/_Atomic pointers must refuse fail-closed (never Safe).
    for function in [
        "volatile_pointer_chain",
        "atomic_pointer_chain",
        "volatile_pointee_const_ptr",
    ] {
        assert_ne!(
            analyze(source, function, &contracts),
            AnalysisStatus::Safe,
            "expected `{function}` to stay non-Safe (fail-closed)"
        );
    }

    // Freed root, unchecked nullable root, null local, and returning a pointer
    // from a tracked root must never certify Safe.
    for function in [
        "freed_root_return",
        "unchecked_nullable_root_return",
        "null_local_root_return",
        "return_pointer_from_tracked_root",
    ] {
        assert_ne!(
            analyze(source, function, &contracts),
            AnalysisStatus::Safe,
            "expected `{function}` to NOT certify Safe"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/return_access_operands.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_access_operands",
        "per-case",
        "return_access_operands",
        &verdict_lock::canonical_contracts_sha256(&[
            ("q_base.qcore", include_str!("fixtures/contracts/q_base.qv")),
            (
                "r_return_call.qcore",
                include_str!("fixtures/contracts/r_return_call.qv"),
            ),
            ("q_alloc_nullable.qcore", NULLABLE_ALLOC_CONTRACT),
        ]),
        &[
            (
                "const_and_restrict_pointer_declarators_in_access_only_returns_certify",
                const_and_restrict_pointer_declarators_in_access_only_returns_certify as fn(),
            ),
            (
                "bound_untracked_root_access_only_returns_certify",
                bound_untracked_root_access_only_returns_certify as fn(),
            ),
            (
                "negative_controls_stay_fail_closed",
                negative_controls_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/return_access_operands.verdicts.lock"));
}
