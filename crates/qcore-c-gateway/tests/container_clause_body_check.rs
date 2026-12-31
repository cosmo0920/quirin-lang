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

//! Card **W45-CONTAINER-CLAUSE-BODY-CHECK**: per-path body check for declared
//! container clauses (`resource_published` and `resource_unpublished`, §C04.8),
//! wired as the third §C06.4 refutation arm alongside counted-user and
//! custody-duty refutations.
//!
//! Fixtures use `host_abi::size_t_declaration!()` so declarations read
//! identically on Windows (LLP64) and Linux (LP64).

#[path = "support/host_abi.rs"]
mod host_abi;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::container_body_check::{
    ContainerBodyVerdict, PathOutcome, check_function_source, combine_path_outcomes,
};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    analyze_legacy_c_translation_unit, refuted_contract,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract_refutation::{
    ContractRefutation, RefutationKind, RefutationTable, insert_refutation,
};

const CONTRACTS: &str = r#"module contract;

extern fn t_malloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn t_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn mk_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn mk_list_del(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};

extern fn cfl_list_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn cfl_list_del(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};

extern fn bad_noop_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn bad_noop_del(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};

extern fn bad_link_instead_of_unlink(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};

extern fn bad_early_return_add(entry: ptr<mut, u8>, head: ptr<mut, u8>, skip: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_borrowed(skip);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn opaque_add(entry: ptr<mut, u8>, head: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_borrowed(head);
    ensures normal resource_published(entry, head);
    ensures normal resource_return_none();
};

extern fn opaque_del(entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_unpublished(entry);
    ensures normal resource_return_none();
};
"#;

const PRELUDE: &str = concat!(
    host_abi::size_t_declaration!(),
    r#"
#define NULL ((void *)0)

struct mk_list {
    struct mk_list *prev;
    struct mk_list *next;
};

struct cfl_list {
    struct cfl_list *prev;
    struct cfl_list *next;
};

struct t_node {
    struct mk_list _head;
    int value;
};

struct t_queue {
    struct mk_list items;
};

void *t_malloc(size_t size);
void t_free(void *p);
void external_opaque_hook(struct mk_list *entry, struct mk_list *head);
void external_opaque_del_hook(struct mk_list *entry);
"#
);

/// The LP64 `size_t` line: the lock hashes this spelling on every host.
const LP64_SIZE_T_DECLARATION: &str = "typedef unsigned long size_t;\n";

fn analyze(source: &str, entry: &str, contracts: &ResourceContracts) -> LegacyProgramSummary {
    let summary =
        analyze_legacy_c_translation_unit(source, entry, contracts).expect("the unit analyses");
    let row = &summary.functions[entry];
    verdict_lock::record_running_case(
        &source.replace(host_abi::size_t_declaration!(), LP64_SIZE_T_DECLARATION),
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect::<Vec<_>>(),
    );
    summary
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "container_body_check.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("container body check contracts load")
}

#[test]
fn genuine_mk_list_add_and_cfl_list_add_bodies_are_verified() {
    let env = contracts();
    let src = format!(
        "{PRELUDE}
static inline void __mk_list_add(struct mk_list *_new, struct mk_list *prev, struct mk_list *next)
{{
    next->prev = _new;
    _new->next = next;
    _new->prev = prev;
    prev->next = _new;
}}
static inline void mk_list_add(struct mk_list *_new, struct mk_list *head)
{{
    __mk_list_add(_new, head->prev, head);
}}
static inline void __cfl_list_add(struct cfl_list *_new, struct cfl_list *prev, struct cfl_list *next)
{{
    next->prev = _new;
    _new->next = next;
    _new->prev = prev;
    prev->next = _new;
}}
static inline void cfl_list_add(struct cfl_list *_new, struct cfl_list *head)
{{
    __cfl_list_add(_new, head->prev, head);
}}
"
    );

    let mk = check_function_source(&src, "mk_list_add", &env);
    assert_eq!(mk.len(), 1);
    assert_eq!(mk[0].verdict, ContainerBodyVerdict::Verified, "{mk:?}");

    let cfl = check_function_source(&src, "cfl_list_add", &env);
    assert_eq!(cfl.len(), 1);
    assert_eq!(cfl[0].verdict, ContainerBodyVerdict::Verified, "{cfl:?}");
}

#[test]
fn genuine_mk_list_del_and_cfl_list_del_bodies_are_verified() {
    let env = contracts();
    let src = format!(
        "{PRELUDE}
static inline void __mk_list_del(struct mk_list *prev, struct mk_list *next)
{{
    prev->next = next;
    next->prev = prev;
}}
static inline void mk_list_del(struct mk_list *entry)
{{
    __mk_list_del(entry->prev, entry->next);
    entry->prev = NULL;
    entry->next = NULL;
}}
static inline void cfl_list_del(struct cfl_list *entry)
{{
    entry->prev->next = entry->next;
    entry->next->prev = entry->prev;
    entry->prev = 0;
    entry->next = 0;
}}
"
    );

    let mk = check_function_source(&src, "mk_list_del", &env);
    assert_eq!(mk.len(), 1);
    assert_eq!(mk[0].verdict, ContainerBodyVerdict::Verified, "{mk:?}");

    let cfl = check_function_source(&src, "cfl_list_del", &env);
    assert_eq!(cfl.len(), 1);
    assert_eq!(cfl[0].verdict, ContainerBodyVerdict::Verified, "{cfl:?}");
}

#[test]
fn contradicting_container_bodies_are_refuted() {
    let env = contracts();
    let src = format!(
        "{PRELUDE}
static inline void __mk_list_add(struct mk_list *_new, struct mk_list *prev, struct mk_list *next)
{{
    next->prev = _new;
    _new->next = next;
    _new->prev = prev;
    prev->next = _new;
}}
void bad_noop_add(struct mk_list *entry, struct mk_list *head)
{{
    (void)entry;
    (void)head;
}}
void bad_noop_del(struct mk_list *entry)
{{
    (void)entry;
}}
void bad_link_instead_of_unlink(struct mk_list *entry, struct mk_list *head)
{{
    __mk_list_add(entry, head->prev, head);
}}
void bad_early_return_add(struct mk_list *entry, struct mk_list *head, int skip)
{{
    if (skip) {{
        return;
    }}
    __mk_list_add(entry, head->prev, head);
}}
"
    );

    for name in [
        "bad_noop_add",
        "bad_noop_del",
        "bad_link_instead_of_unlink",
        "bad_early_return_add",
    ] {
        let res = check_function_source(&src, name, &env);
        assert_eq!(res.len(), 1, "{name}: {res:?}");
        assert_eq!(
            res[0].verdict,
            ContainerBodyVerdict::Refuted,
            "{name}: {res:?}"
        );
    }
}

#[test]
fn complex_or_opaque_bodies_stay_undecided_fail_closed() {
    let env = contracts();
    let src = format!(
        "{PRELUDE}
void opaque_add(struct mk_list *entry, struct mk_list *head)
{{
    external_opaque_hook(entry, head);
}}
void opaque_del(struct mk_list *entry)
{{
    external_opaque_del_hook(entry);
}}
"
    );

    let add = check_function_source(&src, "opaque_add", &env);
    assert_eq!(add.len(), 1);
    assert_eq!(add[0].verdict, ContainerBodyVerdict::Undecided, "{add:?}");

    let del = check_function_source(&src, "opaque_del", &env);
    assert_eq!(del.len(), 1);
    assert_eq!(del[0].verdict, ContainerBodyVerdict::Undecided, "{del:?}");

    // Pure combinator parity with Lean `QCore.ContainerClauseBodyCheck.checkPaths`.
    assert_eq!(combine_path_outcomes(&[]), ContainerBodyVerdict::Undecided);
    assert_eq!(
        combine_path_outcomes(&[PathOutcome::Opaque]),
        ContainerBodyVerdict::Undecided
    );
    assert_eq!(
        combine_path_outcomes(&[PathOutcome::Opaque, PathOutcome::Satisfied]),
        ContainerBodyVerdict::Undecided
    );
    assert_eq!(
        combine_path_outcomes(&[PathOutcome::Satisfied, PathOutcome::Satisfied]),
        ContainerBodyVerdict::Verified
    );
    assert_eq!(
        combine_path_outcomes(&[PathOutcome::Contradicted, PathOutcome::Satisfied]),
        ContainerBodyVerdict::Refuted
    );
}

#[test]
fn refuted_container_contract_withdraws_callers_same_unit_and_cross_unit() {
    let env = contracts();

    // Unit 1: defines `bad_noop_add` (contradicts `resource_published`) and a
    // same-unit caller `same_unit_caller`.
    let defining_unit = format!(
        "{PRELUDE}
void bad_noop_add(struct mk_list *entry, struct mk_list *head)
{{
    (void)entry;
    (void)head;
}}

void same_unit_caller(struct t_queue *q)
{{
    struct t_node *n;

    n = t_malloc(sizeof(struct t_node));
    if (!n) {{
        return;
    }}
    bad_noop_add(&n->_head, &q->items);
}}
"
    );

    let def_summary = analyze(&defining_unit, "same_unit_caller", &env);

    // Defining row records the third refutation arm (`ContainerClause`).
    let bad_row = &def_summary.functions["bad_noop_add"];
    assert!(
        bad_row
            .refutations
            .iter()
            .any(|r| r.kind == RefutationKind::ContainerClause),
        "expected ContainerClause refutation on bad_noop_add: {:?}",
        bad_row.refutations
    );

    // Same-unit caller is held Unknown with `contract-refuted-by-body` (`stale-evidence`).
    let same_caller = &def_summary.functions["same_unit_caller"];
    assert_eq!(
        same_caller.status,
        AnalysisStatus::Unknown,
        "{same_caller:?}"
    );
    assert!(
        same_caller.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if refuted_contract::held_call(description) == Some("bad_noop_add")
        )),
        "same-unit caller must be held for bad_noop_add: {:?}",
        same_caller.diagnostics
    );

    // Unit 2: cross-unit caller that only sees the declaration of `bad_noop_add`.
    let caller_unit = format!(
        "{PRELUDE}
void bad_noop_add(struct mk_list *entry, struct mk_list *head);

void cross_unit_caller(struct t_queue *q)
{{
    struct t_node *n;

    n = t_malloc(sizeof(struct t_node));
    if (!n) {{
        return;
    }}
    bad_noop_add(&n->_head, &q->items);
}}
"
    );

    // Phase 1 (empty table): before withdrawal, the external declaration serves.
    let phase1 = analyze(&caller_unit, "cross_unit_caller", &env);
    assert_eq!(
        phase1.functions["cross_unit_caller"].status,
        AnalysisStatus::Safe,
        "before withdrawal, external declaration serves: {:?}",
        phase1.functions["cross_unit_caller"].diagnostics
    );

    // Build refutation table from defining unit's `ContainerClause` refutation.
    let mut table = RefutationTable::new();
    for refutation in &bad_row.refutations {
        insert_refutation(
            &mut table,
            "bad_noop_add",
            ContractRefutation {
                unit: "def.c".to_owned(),
                kind: refutation.kind,
                clause: refutation.clause.clone(),
                origin: Some(format!("def.c:{}", refutation.line)),
                reason: refutation.reason.clone(),
            },
        );
    }
    let mut phase2_env = env.clone();
    phase2_env.set_refuted_by_body(&table);

    // Phase 2 (table applied): cross-unit caller is held Unknown (`contract-refuted-by-body`).
    let phase2 = analyze(&caller_unit, "cross_unit_caller", &phase2_env);
    let cross_caller = &phase2.functions["cross_unit_caller"];
    assert_eq!(
        cross_caller.status,
        AnalysisStatus::Unknown,
        "after withdrawal, cross-unit caller must be held Unknown: {cross_caller:?}"
    );
    assert!(
        cross_caller.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if refuted_contract::held_call(description) == Some("bad_noop_add")
        )),
        "cross-unit caller must record held-call diagnostic: {:?}",
        cross_caller.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/container_clause_body_check.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "container_clause_body_check",
        "per-case",
        "container_clause_body_check",
        &verdict_lock::canonical_contracts_sha256(&[("container_clause_body_check.qv", CONTRACTS)]),
        &[
            (
                "genuine_mk_list_add_and_cfl_list_add_bodies_are_verified",
                genuine_mk_list_add_and_cfl_list_add_bodies_are_verified as fn(),
            ),
            (
                "genuine_mk_list_del_and_cfl_list_del_bodies_are_verified",
                genuine_mk_list_del_and_cfl_list_del_bodies_are_verified as fn(),
            ),
            (
                "contradicting_container_bodies_are_refuted",
                contradicting_container_bodies_are_refuted as fn(),
            ),
            (
                "complex_or_opaque_bodies_stay_undecided_fail_closed",
                complex_or_opaque_bodies_stay_undecided_fail_closed as fn(),
            ),
            (
                "refuted_container_contract_withdraws_callers_same_unit_and_cross_unit",
                refuted_container_contract_withdraws_callers_same_unit_and_cross_unit as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/container_clause_body_check.verdicts.lock"
    ));
}
