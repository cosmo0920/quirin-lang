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

//! Card `SCHED-DESTROYER-PREMISES`: `mk_http_thread_destroy`'s scheduler
//! premises are Open source truth on every row resting on it.
//!
//! Conformance test suite verifying fail-closed enforcement of scheduler
//! destroyer premises across `arm_obligations`, `contract_dependencies`,
//! `legacy_c`, and rule 51 (`RULE50-CONSUMER-COMPOSITION`):
//!
//! 1. **All seven open source-truth premises preserved verbatim**:
//!    loading a Monkey-shaped `sched_item_destroy` declaration with the seven
//!    symbolic `resource_premise(...)` clauses preserves every premise atom
//!    via `declared_premises` with none dropped, and rejects prose/malformed
//!    premises fail-closed.
//! 2. **Direct & transitive propagation + non-reaching row isolation**:
//!    - `direct_cleanup` (safe intrusive-list iteration calling
//!      `sched_item_destroy`) certifies `Safe` under the closed-empty rule-51
//!      run set and lists BOTH `sched_item_destroy` (carrying all seven
//!      premises) and `sched_thr_destroy` (rule-51 helper) in
//!      `row_dependencies.declarations`.
//!    - `transitive_cleanup` (calling `direct_cleanup` in-unit) propagates
//!      both `sched_item_destroy` and `sched_thr_destroy` transitively through
//!      `row_dependencies.summaries`.
//!    - `unrelated_alloc_free` in the same translation unit does NOT reach
//!      `sched_item_destroy` or `sched_thr_destroy`, remains `Safe`, and
//!      rechecks via `check_legacy_safety_certificate`.
//! 3. **Rule 51 helper-composition fail-closed**:
//!    when `sched_thr_destroy`'s `cb_destroy` run set is unread (`None`) or
//!    non-empty (a callback stored into `th->cb_destroy`), `direct_cleanup`
//!    and `transitive_cleanup` fail closed (`Unknown`, never `Safe`), while
//!    `unrelated_alloc_free` in the same unit remains `Safe`.
//! 4. **Unsafe iteration fails closed while preserving dependency attribution**:
//!    plain `mk_list_foreach` calling `sched_item_destroy` fails closed
//!    (`Unknown`, never `Safe`) and still attributes `sched_item_destroy` in
//!    `row_dependencies.declarations`.
//! 5. **Open-obligation carriage (`arm_obligations`)**:
//!    `FrameCarriage::row` delivers declaration-attributed open obligations
//!    (uncovered scheduler source-truth premises) to every reaching row
//!    (direct & transitive) and omits them on non-reaching rows; `Carried`
//!    never drops any of the seven premises or any open obligation;
//!    `open_description` explicitly names both the rule and open key.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `__builtin_offsetof`, `-> unit`, `ptr<mut, u8>`,
//! `resource_released(p, nonnull)`, no `#include <stddef.h>`, no plain `long`
//! at contract positions, no `typedef enum`). Contracts are synthetic trusted
//! test assumptions.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_c_gateway::arm_obligations::{Carriage, Carried, FrameCarriage, open_description};
use qcore_c_gateway::callback_member_closure::read_unit;
use qcore_c_gateway::contract_dependencies::{Recording, row_dependencies};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::member_run_facts::{RunMemberFacts, scoped};
use qcore_contract::contract_loader::{declared_premises, load_resource_contract_sources};
use qcore_gateway_rule_api::Obligation;

/// The seven open source-truth scheduler premises remaining on
/// `mk_http_thread_destroy` after `RULE50-CONSUMER-COMPOSITION` (rule 51).
const SEVEN_SCHED_PREMISES: [&str; 7] = [
    "scheduler_exact_parent_embedding",
    "scheduler_tls_params_owned",
    "scheduler_callee_live",
    "scheduler_borrowed_chain_live",
    "scheduler_valid_membership",
    "scheduler_no_later_alias_use",
    "scheduler_valgrind_request_neutral",
];

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `__builtin_offsetof`
// (no `#include <stddef.h>`), `int` scalars, no plain `long` at contract
// positions, no `typedef enum`.
const BASE_C_PRELUDE: &str = r#"
typedef __SIZE_TYPE__ size_t;
#define container_of(ptr, type, member) ({                              \
      const typeof( ((type *)0)->member ) *__mptr = (ptr);              \
      (type *)( (char *)__mptr - __builtin_offsetof(type, member) );})
struct mk_list { struct mk_list *prev, *next; };
#define mk_list_foreach(curr, head) \
    for (curr = (head)->next; curr != (head); curr = curr->next)
#define mk_list_foreach_safe(curr, n, head) \
    for (curr = (head)->next, n = curr->next; curr != (head); curr = n, n = curr->next)
#define mk_list_entry(ptr, type, member) container_of(ptr, type, member)

void *q_alloc(size_t n);
void q_free(void *p);

struct sched_coro { int state; };
struct sched_thr {
    struct sched_coro *caller;
    struct sched_coro *callee;
    void *data;
    void (*cb_destroy)(void *);
};
struct sched_session { void *conn; };
struct sched_item {
    int close;
    struct sched_session *session;
    void *request;
    struct sched_thr *parent;
    struct mk_list _head;
};
struct sched_queue {
    struct mk_list items;
    int total;
};

int sched_item_destroy(struct sched_item *mth);
void sched_thr_destroy(struct sched_thr *th);
"#;

const BASE_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn sched_thr_destroy(th: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_callback_member_invoked(th, sched_thr.cb_destroy, _);
    ensures normal resource_released(th, nonnull);
    ensures normal resource_return_none();
    quant live #th: sched_thr.callee |-> #stale;
    quant live #th: sched_thr.caller |-> #kept;
    quant live #th: sched_thr.data |-> #kept;
};

extern fn sched_item_destroy(mth: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_premise(scheduler_exact_parent_embedding, #concurrent |-> #inert);
    requires resource_premise(scheduler_tls_params_owned, #concurrent |-> #inert);
    requires resource_premise(scheduler_callee_live, #concurrent |-> #inert);
    requires resource_premise(scheduler_borrowed_chain_live, #concurrent |-> #inert);
    requires resource_premise(scheduler_valid_membership, #concurrent |-> #inert);
    requires resource_premise(scheduler_no_later_alias_use, #concurrent |-> #inert);
    requires resource_premise(scheduler_valgrind_request_neutral, #concurrent |-> #inert);
    ensures normal resource_unpublished(mth, _head);
    ensures normal resource_released(mth, nonnull);
    ensures normal resource_return_none();
    ensures normal resource_member_helper(mth, sched_item.parent, sched_thr_destroy);
    quant live #mth: sched_item.parent |-> #stale;
    quant live #mth: sched_item.session |-> #kept;
    quant live #mth: sched_item.request |-> #kept;
};
";

fn load_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "sched_destroyer.qv".to_owned(),
        BASE_CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic scheduler destroyer contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent SCHED-DESTROYER-PREMISES test: {reason}");
            false
        }
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary present")
        }
    }
}

fn run_facts_of(source: &str) -> Arc<RunMemberFacts> {
    let facts = read_unit(
        source,
        &C11TranslationUnit {
            source,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
    )
    .unwrap_or_else(|error| panic!("read_unit failed: {error}\n{source}"));
    Arc::new(RunMemberFacts::new(vec![facts], BTreeMap::new()))
}

// ============================================================================
// 1. Premise preservation and fail-closed loader checks (no Clang needed)
// ============================================================================

#[test]
fn destroyer_declaration_preserves_all_seven_open_scheduler_premises() {
    let contracts = load_contracts();
    let premises = declared_premises(&contracts).expect("declared_premises parses");
    let destroyer_premises = premises
        .get("sched_item_destroy")
        .expect("sched_item_destroy premises present");
    let names: Vec<&str> = destroyer_premises
        .iter()
        .map(|premise| premise.name.as_str())
        .collect();
    assert_eq!(names, SEVEN_SCHED_PREMISES.to_vec());

    // Helper declaration carries no silently-copied destroyer premises of its own.
    assert!(!premises.contains_key("sched_thr_destroy"));
    assert!(!premises.contains_key("q_free"));

    // Rule 51 helper clause stays attached strictly to the `#stale` parent state.
    let retaining = contracts
        .retaining_contract("sched_item_destroy")
        .expect("retaining contract present");
    let parent = retaining
        .member_paths
        .iter()
        .find(|state| state.member.path == "parent")
        .expect("parent member state present");
    assert_eq!(parent.helper.as_deref(), Some("sched_thr_destroy"));
}

#[test]
fn prose_or_duplicate_scheduler_premise_is_rejected_fail_closed() {
    let prose = "\
module contract;
extern fn bad_destroy(mth: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_premise(scheduler_exact_parent_embedding, \"prose sentence\");
    ensures normal resource_released(mth, nonnull);
    ensures normal resource_return_none();
};
";
    assert!(
        load_resource_contract_sources(&BTreeMap::from([("prose.qv".to_owned(), prose.to_owned())]))
            .is_err(),
        "prose premise must be rejected fail-closed"
    );

    let duplicate = "\
module contract;
extern fn dup_destroy(mth: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_premise(scheduler_callee_live, #concurrent |-> #inert);
    requires resource_premise(scheduler_callee_live, #concurrent |-> #inert);
    ensures normal resource_released(mth, nonnull);
    ensures normal resource_return_none();
};
";
    assert!(
        load_resource_contract_sources(&BTreeMap::from([(
            "dup.qv".to_owned(),
            duplicate.to_owned(),
        )]))
        .is_err(),
        "duplicate premise atom must be rejected fail-closed"
    );
}

// ============================================================================
// 2. Open-obligation fail-closed carriage (`arm_obligations`)
// ============================================================================

#[test]
fn open_scheduler_obligations_propagate_only_to_reaching_rows_and_never_drop() {
    let open_obligations: Vec<Obligation> = SEVEN_SCHED_PREMISES
        .iter()
        .map(|name| Obligation::Open((*name).to_owned()))
        .collect();
    let destroyer_carried = Carried::of("34", &open_obligations);

    assert_eq!(destroyer_carried.open.len(), 7);
    assert!(destroyer_carried.premises.is_empty());
    for name in SEVEN_SCHED_PREMISES {
        let carriage = Carriage {
            rule: "34".to_owned(),
            name: name.to_owned(),
        };
        assert!(destroyer_carried.open.contains(&carriage));
        let desc = open_description(&carriage);
        assert!(desc.contains("34"), "description must cite rule: {desc}");
        assert!(desc.contains(name), "description must cite premise: {desc}");
    }

    let mut frame = FrameCarriage::default();
    frame
        .declarations
        .insert("sched_item_destroy".to_owned(), destroyer_carried.clone());

    // Direct and transitive consumers reach `sched_item_destroy`.
    let reaching_row = frame.row(|decl| decl == "sched_item_destroy");
    assert_eq!(reaching_row.open.len(), 7);
    assert_eq!(reaching_row, destroyer_carried);

    // A non-reaching row in the same unit receives no destroyer obligations.
    let non_reaching_row = frame.row(|_| false);
    assert!(non_reaching_row.is_empty());

    // Union (`extend`) with additional premises never erases open obligations.
    let mut combined = reaching_row;
    combined.extend(Carried::of(
        "51",
        &[Obligation::Premise("P-CG22-MEMBER-CLOSED-WORLD".to_owned())],
    ));
    assert_eq!(combined.open.len(), 7);
    assert_eq!(combined.premises.len(), 1);
}

// ============================================================================
// 3. Direct, transitive, and non-reaching rows under Clang gateway analysis
// ============================================================================

const MULTI_ROW_UNIT: &str = r#"
static int direct_cleanup(struct sched_queue *q)
{
    int count = 0;
    struct mk_list *head;
    struct mk_list *tmp;
    struct sched_item *mth;

    mk_list_foreach_safe(head, tmp, &q->items) {
        mth = mk_list_entry(head, struct sched_item, _head);
        sched_item_destroy(mth);
        count++;
    }
    return count;
}

int transitive_cleanup(struct sched_queue *q)
{
    return direct_cleanup(q);
}

int unrelated_alloc_free(void)
{
    void *p = q_alloc(sizeof(struct sched_item));
    q_free(p);
    return 0;
}
"#;

#[test]
fn direct_and_transitive_rows_carry_destroyer_premises_while_non_reaching_row_is_unaffected() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let premises = declared_premises(&contracts).expect("declared_premises parses");
    let source = format!("{BASE_C_PRELUDE}\n{MULTI_ROW_UNIT}");
    let run = run_facts_of(&source);

    // Analyze `transitive_cleanup` (which pulls in `direct_cleanup` and
    // `unrelated_alloc_free` in the same translation unit).
    let recording = Recording::start();
    let outcome = scoped(Some(Arc::clone(&run)), || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                dialect: CCompilerDialect::Gnu17,
                ..Default::default()
            },
            "transitive_cleanup",
            &contracts,
        )
    })
    .unwrap_or_else(|error| panic!("valid fixture rejected: {error:?}\n{source}"));
    let record = recording.finish();
    let summary = summary_of(&outcome);
    let deps = row_dependencies(&record, summary, &contracts);

    // 1. `direct_cleanup`: Safe under the closed-empty run set and explicitly
    //    depends on both `sched_item_destroy` (7 premises) and `sched_thr_destroy`.
    assert_eq!(summary.functions["direct_cleanup"].status, AnalysisStatus::Safe);
    let direct_deps = &deps["direct_cleanup"];
    assert!(
        direct_deps.declarations.contains("sched_item_destroy"),
        "direct_cleanup must list sched_item_destroy: {direct_deps:?}"
    );
    assert!(
        direct_deps.declarations.contains("sched_thr_destroy"),
        "direct_cleanup must list rule-51 helper sched_thr_destroy: {direct_deps:?}"
    );
    let direct_premises: BTreeSet<&str> = direct_deps
        .declarations
        .iter()
        .flat_map(|decl| premises.get(decl).into_iter().flatten())
        .map(|p| p.name.as_str())
        .collect();
    for expected in SEVEN_SCHED_PREMISES {
        assert!(
            direct_premises.contains(expected),
            "direct_cleanup missing open premise `{expected}`: {direct_premises:?}"
        );
    }

    // 2. `transitive_cleanup`: Safe and transitively inherits `sched_item_destroy`
    //    and `sched_thr_destroy` via `direct_cleanup`.
    assert_eq!(
        summary.functions["transitive_cleanup"].status,
        AnalysisStatus::Safe
    );
    let trans_deps = &deps["transitive_cleanup"];
    assert!(
        trans_deps.summaries.contains("direct_cleanup"),
        "transitive_cleanup must record in-unit summary direct_cleanup: {trans_deps:?}"
    );
    assert!(
        trans_deps.declarations.contains("sched_item_destroy"),
        "transitive_cleanup must transitively list sched_item_destroy: {trans_deps:?}"
    );
    assert!(
        trans_deps.declarations.contains("sched_thr_destroy"),
        "transitive_cleanup must transitively list sched_thr_destroy: {trans_deps:?}"
    );

    // 3. `unrelated_alloc_free`: Safe and completely isolated from the destroyer
    //    and its seven premises.
    assert_eq!(
        summary.functions["unrelated_alloc_free"].status,
        AnalysisStatus::Safe
    );
    let unrelated_deps = &deps["unrelated_alloc_free"];
    assert!(
        !unrelated_deps.declarations.contains("sched_item_destroy"),
        "non-reaching row must not carry sched_item_destroy: {unrelated_deps:?}"
    );
    assert!(
        !unrelated_deps.declarations.contains("sched_thr_destroy"),
        "non-reaching row must not carry sched_thr_destroy: {unrelated_deps:?}"
    );
    let unrelated_premises: BTreeSet<&str> = unrelated_deps
        .declarations
        .iter()
        .flat_map(|decl| premises.get(decl).into_iter().flatten())
        .map(|p| p.name.as_str())
        .collect();
    assert!(
        unrelated_premises.is_empty(),
        "non-reaching row must carry zero scheduler premises: {unrelated_premises:?}"
    );

    // Recheck the Safe certificate for a standalone non-reaching unit under
    // the same contract environment (no run facts needed).
    let standalone_unrelated = format!(
        "{BASE_C_PRELUDE}\nint unrelated_alloc_free(void) {{ void *p = q_alloc(sizeof(struct sched_item)); q_free(p); return 0; }}\n"
    );
    let unrelated_outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &standalone_unrelated,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        "unrelated_alloc_free",
        &contracts,
    )
    .expect("unrelated_alloc_free analyzes cleanly");
    match unrelated_outcome {
        UnrestrictedLegacyResult::Safe(cert) => {
            check_legacy_safety_certificate(&cert).expect("non-reaching certificate rechecks");
        }
        other => panic!("expected Safe for unrelated_alloc_free, got {other:?}"),
    }
}

// ============================================================================
// 4. Rule 51 fail-closed when run facts are missing or cb_destroy is non-empty
// ============================================================================

#[test]
fn missing_or_nonempty_cb_destroy_run_set_keeps_reaching_rows_unknown_and_non_reaching_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let source_no_cb = format!("{BASE_C_PRELUDE}\n{MULTI_ROW_UNIT}");

    // Case A: no run facts (unread) -> reaching rows fail closed (Unknown),
    // non-reaching row stays Safe.
    let outcome_unread = scoped(None, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source_no_cb,
                dialect: CCompilerDialect::Gnu17,
                ..Default::default()
            },
            "transitive_cleanup",
            &contracts,
        )
    })
    .expect("analysis returns summary");
    let summary_unread = summary_of(&outcome_unread);
    assert_eq!(
        summary_unread.functions["direct_cleanup"].status,
        AnalysisStatus::Unknown
    );
    assert_eq!(
        summary_unread.functions["transitive_cleanup"].status,
        AnalysisStatus::Unknown
    );
    assert_eq!(
        summary_unread.functions["unrelated_alloc_free"].status,
        AnalysisStatus::Safe
    );

    // Case B: non-empty cb_destroy run set (a store into `th->cb_destroy`) ->
    // reaching rows fail closed (Unknown), non-reaching row stays Safe.
    let cb_writer = r#"
static void custom_destroy_cb(void *data) { (void) data; }
static void register_cb(struct sched_thr *th) { th->cb_destroy = custom_destroy_cb; }
"#;
    let source_with_cb = format!("{BASE_C_PRELUDE}\n{cb_writer}\n{MULTI_ROW_UNIT}");
    let run_with_cb = run_facts_of(&source_with_cb);
    let outcome_nonempty = scoped(Some(run_with_cb), || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source_with_cb,
                dialect: CCompilerDialect::Gnu17,
                ..Default::default()
            },
            "transitive_cleanup",
            &contracts,
        )
    })
    .expect("analysis returns summary");
    let summary_nonempty = summary_of(&outcome_nonempty);
    assert_eq!(
        summary_nonempty.functions["direct_cleanup"].status,
        AnalysisStatus::Unknown
    );
    assert_eq!(
        summary_nonempty.functions["transitive_cleanup"].status,
        AnalysisStatus::Unknown
    );
    assert_eq!(
        summary_nonempty.functions["unrelated_alloc_free"].status,
        AnalysisStatus::Safe
    );
}

// ============================================================================
// 5. Unsafe iteration fails closed while retaining destroyer dependency
// ============================================================================

#[test]
fn plain_foreach_destroyer_call_fails_closed_and_retains_dependency() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let body = r#"
int unsafe_iter_cleanup(struct sched_queue *q)
{
    struct mk_list *head;
    struct sched_item *mth;
    mk_list_foreach(head, &q->items) {
        mth = mk_list_entry(head, struct sched_item, _head);
        sched_item_destroy(mth);
    }
    return 0;
}
"#;
    let source = format!("{BASE_C_PRELUDE}\n{body}");
    let run = run_facts_of(&source);
    let recording = Recording::start();
    let outcome = scoped(Some(run), || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                dialect: CCompilerDialect::Gnu17,
                ..Default::default()
            },
            "unsafe_iter_cleanup",
            &contracts,
        )
    })
    .expect("analysis returns summary");
    let record = recording.finish();
    let summary = summary_of(&outcome);
    let row = &summary.functions["unsafe_iter_cleanup"];
    assert_eq!(row.status, AnalysisStatus::Unknown);
    assert!(
        row.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Unsupported { .. })),
        "expected Unsupported diagnostic on unsafe iteration: {:?}",
        row.diagnostics
    );

    let deps = row_dependencies(&record, summary, &contracts);
    assert!(
        deps["unsafe_iter_cleanup"]
            .declarations
            .contains("sched_item_destroy"),
        "failing row must still attribute sched_item_destroy: {:?}",
        deps["unsafe_iter_cleanup"]
    );
}
