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

//! Card `CALLBACK-REQUIREMENT-BESIDE-DROP`:
//! a callback slot candidate requiring the dropped or released object to remain
//! live (`resource_owned`) is folded fail-closed into the call's custody mode
//! rather than silently dropped, so:
//!
//! Negative fail-closed controls:
//! 1. `callback_contracts::fold_requirement` never drops a requirement back to
//!    `Borrowed`, tightens nullability on held modes (`Released`/`Owned`/
//!    `Consumed`/`Stored`), and returns `None` (`callback-requirement-unfolded`)
//!    on unfoldable modes (`Out`, `Removed`, `ReleasedIfHeap`).
//! 2. Beside a reference drop (`resource_borrowed(o)` +
//!    `resource_reference_dropped(o, nullable)` +
//!    `resource_callback_slot_invoked(o, obj_st.on_free, o)`):
//!    - a candidate requiring `resource_owned(o, nonnull)` refuses fail-closed
//!      (`AnalysisStatus::Unknown`, `reference-drop-unheld`, never `Safe`) on
//!      both a last drop (`once`) and a non-last drop (`twice`);
//!    - a candidate requiring `resource_owned(o, nullable)` refuses fail-closed
//!      (`AnalysisStatus::Unknown`, `reference-drop-unheld`, never `Safe`);
//!    - a candidate with a member-path state refuses fail-closed
//!      (`AnalysisStatus::Unknown`, `callback-beside-drop`, never `Safe`);
//!    - a candidate releasing the dropped object refuses fail-closed
//!      (`AnalysisStatus::Unknown`, `callback-`, never `Safe`).
//! 3. Beside or after a heap ownership release (`resource_released(b, nullable)`
//!    + `resource_callback_slot_invoked(b, box_st.on_release, b)`):
//!    - a candidate requiring `resource_owned(b, nonnull)` strengthens the
//!      nullable release to non-null, so calling `box_release(b)` without a
//!      null check stays strictly non-`Safe`;
//!    - invoking a callback requiring `resource_owned(b, nonnull)` *after*
//!      `box_release(b)` stays strictly non-`Safe`;
//!    - invoking a callback requiring `resource_owned(o, nonnull)` *after*
//!      `obj_put(o)` stays strictly non-`Safe`.
//!
//! Positive controls:
//! 4. Invoking a contracted borrowed helper (`resource_borrowed`) on the live
//!    object *before* dropping a reference-counted object or releasing a
//!    heap-owned object (with a borrowed identity callback in the slot)
//!    certifies `AnalysisStatus::Safe` and passes
//!    `check_legacy_safety_certificate`.
//!
//! All C fixtures are strictly LLP64-safe (no plain `long` at contract
//! positions, no `typedef enum`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::callback_contracts::fold_requirement;
use qcore_c_gateway::callback_member_closure::{MemberFacts, read_unit};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
};
use qcore_c_gateway::member_run_facts::{DeclaredStore, RunMemberFacts, declarations_unit, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::callback::CallbackClause;
use qcore_schemas::contract::{ResourceContracts, ResourceParameterMode};

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CALLBACK-REQUIREMENT-BESIDE-DROP test: {reason}");
            false
        }
    }
}

const CONTRACTS_QV: &str = "\
module contract;

extern fn obj_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn obj_keep(o: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_reference_kept(o);
    ensures normal resource_return_none();
};

extern fn obj_inspect(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_return_none();
};

extern fn obj_set_on_free(o: ptr<mut, u8>, cb: fnptr) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_borrowed(cb);
    ensures normal resource_callback_slot_registered(o, obj_st.on_free, cb);
    ensures normal resource_return_none();
};

extern fn obj_put(o: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_reference_dropped(o, nullable);
    ensures normal resource_callback_slot_invoked(o, obj_st.on_free, o);
    ensures normal resource_return_none();
};

extern fn on_free_ok(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_return_none();
};

extern fn on_free_live(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(o, nonnull);
    ensures normal resource_return_none();
};

extern fn on_free_live_nullable(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(o, nullable);
    ensures normal resource_return_none();
};

extern fn on_free_payload(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_return_none();
    quant live #o: obj.payload |-> #released;
};

extern fn on_free_releasing(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(o, nonnull);
    ensures normal resource_return_none();
};

extern fn box_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn box_inspect(b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};

extern fn box_need_live(b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(b, nonnull);
    ensures normal resource_return_none();
};

extern fn box_set_on_release(b: ptr<mut, u8>, cb: fnptr) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_borrowed(cb);
    ensures normal resource_callback_slot_registered(b, box_st.on_release, cb);
    ensures normal resource_return_none();
};

extern fn box_release(b: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(b, nullable);
    ensures normal resource_callback_slot_invoked(b, box_st.on_release, b);
    ensures normal resource_return_none();
};

extern fn on_release_ok(b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};

extern fn on_release_live(b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(b, nonnull);
    ensures normal resource_return_none();
};
";

// LLP64-safe C declarations: only `int` and pointer types at contract
// positions, no plain `long`, no `typedef enum`.
const HEADERS: &str = "\
struct obj { int tag; struct obj *payload; };
struct obj *obj_new(void);
void obj_keep(struct obj *o);
int obj_inspect(struct obj *o);
void obj_set_on_free(struct obj *o, int (*cb)(struct obj *));
void obj_put(struct obj *o);
int on_free_ok(struct obj *o);
int on_free_live(struct obj *o);
int on_free_live_nullable(struct obj *o);
int on_free_payload(struct obj *o);
int on_free_releasing(struct obj *o);

struct box_obj { int tag; };
struct box_obj *box_new(void);
int box_inspect(struct box_obj *b);
int box_need_live(struct box_obj *b);
void box_set_on_release(struct box_obj *b, int (*cb)(struct box_obj *));
void box_release(struct box_obj *b);
int on_release_ok(struct box_obj *b);
int on_release_live(struct box_obj *b);
";

const BODY: &str = "\
void drop_once(void) {
    struct obj *o = obj_new();
    if (!o) return;
    obj_put(o);
}

void drop_twice(void) {
    struct obj *o = obj_new();
    if (!o) return;
    obj_keep(o);
    obj_put(o);
    obj_put(o);
}

int inspect_before_drop_once(void) {
    struct obj *o = obj_new();
    if (!o) return 0;
    int v = obj_inspect(o);
    obj_put(o);
    return v;
}

int inspect_before_drop_twice(void) {
    struct obj *o = obj_new();
    if (!o) return 0;
    obj_keep(o);
    int v = obj_inspect(o);
    obj_put(o);
    obj_put(o);
    return v;
}

void callback_after_drop(void) {
    struct obj *o = obj_new();
    if (!o) return;
    obj_put(o);
    (void)on_free_live(o);
}

void release_unchecked(void) {
    struct box_obj *b = box_new();
    box_release(b);
}

void callback_after_release(void) {
    struct box_obj *b = box_new();
    if (!b) return;
    box_release(b);
    (void)box_need_live(b);
}

int inspect_before_release(void) {
    struct box_obj *b = box_new();
    if (!b) return 0;
    int v = box_inspect(b);
    box_release(b);
    return v;
}
";

fn load_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "callback_beside_drop.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("CALLBACK-REQUIREMENT-BESIDE-DROP .qv module must load")
}

fn declared_stores(contracts: &ResourceContracts) -> MemberFacts {
    let mut stores = Vec::new();
    for (name, declaration) in contracts.retaining() {
        for clause in &declaration.callbacks {
            if let CallbackClause::MemberRegistered {
                member, callback, ..
            } = clause
            {
                stores.push(DeclaredStore::Parameter {
                    member: member.spelling(),
                    function: name.clone(),
                    index: *callback,
                });
            }
        }
    }
    stores.sort();
    declarations_unit(&stores)
}

fn unit_facts(body: &str) -> MemberFacts {
    let text = format!("{HEADERS}{body}");
    read_unit(
        &text,
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
    )
    .unwrap_or_else(|error| panic!("read_unit failed: {error}\n{text}"))
}

fn run_with_registrations(
    contracts: &ResourceContracts,
    obj_candidate: &str,
    box_candidate: &str,
) -> Arc<RunMemberFacts> {
    let registrar = format!(
        "void reg_slots(struct obj *o, struct box_obj *b) {{\n\
             obj_set_on_free(o, {obj_candidate});\n\
             box_set_on_release(b, {box_candidate});\n\
         }}\n"
    );
    Arc::new(RunMemberFacts::new(
        vec![
            unit_facts(&registrar),
            unit_facts(BODY),
            declared_stores(contracts),
        ],
        BTreeMap::new(),
    ))
}

fn analyze_fn(
    contracts: &ResourceContracts,
    run: Arc<RunMemberFacts>,
    name: &str,
) -> UnrestrictedLegacyResult {
    let text = format!("{HEADERS}{BODY}");
    scoped(Some(run), || {
        verdict_lock::analyze_recorded_c11(
            &C11TranslationUnit {
                source: &text,
                ..Default::default()
            },
            name,
            contracts,
            &format!("entry: {name}; contracts: the case's own set"),
        )
    })
    .unwrap_or_else(|error| panic!("analysis failed for `{name}`: {error:?}"))
}

fn status_and_refusals(
    outcome: &UnrestrictedLegacyResult,
    name: &str,
) -> (AnalysisStatus, Vec<String>) {
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary present")
        }
    };
    let row = &summary.functions[name];
    let refusals = row
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect();
    (row.status, refusals)
}

#[test]
fn requirement_fold_never_drops_and_refuses_unfoldable_positions() {
    use ResourceParameterMode as M;

    // Borrowed folds into Owned with the candidate's nullability.
    assert_eq!(
        fold_requirement(M::Borrowed, false),
        Some(M::Owned { nullable: false })
    );
    assert_eq!(
        fold_requirement(M::Borrowed, true),
        Some(M::Owned { nullable: true })
    );

    // Held modes preserve their custody kind and tighten nullability.
    assert_eq!(
        fold_requirement(M::Released { nullable: true }, false),
        Some(M::Released { nullable: false })
    );
    assert_eq!(
        fold_requirement(M::Released { nullable: true }, true),
        Some(M::Released { nullable: true })
    );
    assert_eq!(
        fold_requirement(M::Owned { nullable: true }, false),
        Some(M::Owned { nullable: false })
    );
    assert_eq!(
        fold_requirement(M::Consumed { nullable: true }, false),
        Some(M::Consumed { nullable: false })
    );
    assert_eq!(
        fold_requirement(
            M::Stored {
                owner_parameter: 0,
                nullable: true,
            },
            false,
        ),
        Some(M::Stored {
            owner_parameter: 0,
            nullable: false,
        })
    );

    // Unfoldable modes refuse fail-closed (`None`), never silently dropping
    // the candidate's liveness requirement.
    for nullable in [false, true] {
        assert_eq!(fold_requirement(M::Out { nullable: false }, nullable), None);
        assert_eq!(fold_requirement(M::Out { nullable: true }, nullable), None);
        assert_eq!(
            fold_requirement(
                M::Removed {
                    owner_parameter: 0,
                    nullable: false,
                },
                nullable,
            ),
            None
        );
        assert_eq!(
            fold_requirement(M::ReleasedIfHeap { nullable: true }, nullable),
            None
        );
    }
}

#[test]
fn callback_requirement_beside_reference_drop_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();

    for name in ["drop_once", "drop_twice"] {
        // Negative control 1: candidate requires `resource_owned(o, nonnull)`.
        let run = run_with_registrations(&contracts, "on_free_live", "on_release_ok");
        let outcome = analyze_fn(&contracts, run, name);
        let (status, refusals) = status_and_refusals(&outcome, name);
        assert_eq!(status, AnalysisStatus::Unknown, "{name}: {refusals:?}");
        assert!(
            refusals.iter().any(|r| r.contains("reference-drop-unheld")),
            "{name} expected reference-drop-unheld, got {refusals:?}"
        );

        // Negative control 2: candidate requires `resource_owned(o, nullable)`.
        let run = run_with_registrations(&contracts, "on_free_live_nullable", "on_release_ok");
        let outcome = analyze_fn(&contracts, run, name);
        let (status, refusals) = status_and_refusals(&outcome, name);
        assert_eq!(status, AnalysisStatus::Unknown, "{name}: {refusals:?}");
        assert!(
            refusals.iter().any(|r| r.contains("reference-drop-unheld")),
            "{name} expected reference-drop-unheld, got {refusals:?}"
        );

        // Negative control 3: candidate states a member-path effect on `o`.
        let run = run_with_registrations(&contracts, "on_free_payload", "on_release_ok");
        let outcome = analyze_fn(&contracts, run, name);
        let (status, refusals) = status_and_refusals(&outcome, name);
        assert_eq!(status, AnalysisStatus::Unknown, "{name}: {refusals:?}");
        assert!(
            refusals.iter().any(|r| r.contains("callback-beside-drop")),
            "{name} expected callback-beside-drop, got {refusals:?}"
        );

        // Negative control 4: candidate releases `o`.
        let run = run_with_registrations(&contracts, "on_free_releasing", "on_release_ok");
        let outcome = analyze_fn(&contracts, run, name);
        let (status, refusals) = status_and_refusals(&outcome, name);
        assert_eq!(status, AnalysisStatus::Unknown, "{name}: {refusals:?}");
        assert!(
            refusals
                .iter()
                .any(|r| r.contains("on_free_releasing") && r.contains("callback-")),
            "{name} expected callback refusal for on_free_releasing, got {refusals:?}"
        );
    }
}

#[test]
fn callback_requirement_beside_or_after_release_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();

    // Negative control 5: candidate requires `resource_owned(b, nonnull)`
    // beside `resource_released(b, nullable)` -> strengthens to non-null, so
    // releasing an unchecked nullable pointer stays non-Safe.
    let run = run_with_registrations(&contracts, "on_free_ok", "on_release_live");
    let outcome = analyze_fn(&contracts, run, "release_unchecked");
    let (status, refusals) = status_and_refusals(&outcome, "release_unchecked");
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "unchecked nullable release with nonnull callback requirement must stay non-Safe: {refusals:?}"
    );

    // Negative control 6: invoking a callback requiring `resource_owned(b, nonnull)`
    // *after* `box_release(b)` stays strictly non-Safe.
    let run = run_with_registrations(&contracts, "on_free_ok", "on_release_ok");
    let outcome = analyze_fn(&contracts, run, "callback_after_release");
    let (status, refusals) = status_and_refusals(&outcome, "callback_after_release");
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "callback requiring live object after release must stay non-Safe: {refusals:?}"
    );

    // Negative control 7: invoking a callback requiring `resource_owned(o, nonnull)`
    // *after* `obj_put(o)` stays strictly non-Safe.
    let run = run_with_registrations(&contracts, "on_free_ok", "on_release_ok");
    let outcome = analyze_fn(&contracts, run, "callback_after_drop");
    let (status, refusals) = status_and_refusals(&outcome, "callback_after_drop");
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "callback requiring live object after reference drop must stay non-Safe: {refusals:?}"
    );
}

#[test]
fn borrowed_helper_before_release_and_identity_slot_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();

    for name in [
        "drop_once",
        "drop_twice",
        "inspect_before_drop_once",
        "inspect_before_drop_twice",
        "inspect_before_release",
    ] {
        let run = run_with_registrations(&contracts, "on_free_ok", "on_release_ok");
        let outcome = analyze_fn(&contracts, run, name);
        let (status, refusals) = status_and_refusals(&outcome, name);
        assert_eq!(status, AnalysisStatus::Safe, "{name}: {refusals:?}");
        assert!(
            refusals.is_empty(),
            "{name} must have no refusals: {refusals:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/callback_requirement_beside_drop.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callback_requirement_beside_drop",
        "per-case",
        "callback_requirement_beside_drop",
        &verdict_lock::canonical_contracts_sha256(&[("callback_beside_drop.qv", CONTRACTS_QV)]),
        &[
            (
                "requirement_fold_never_drops_and_refuses_unfoldable_positions",
                requirement_fold_never_drops_and_refuses_unfoldable_positions as fn(),
            ),
            (
                "callback_requirement_beside_reference_drop_refuses_fail_closed",
                callback_requirement_beside_reference_drop_refuses_fail_closed as fn(),
            ),
            (
                "callback_requirement_beside_or_after_release_stays_non_safe",
                callback_requirement_beside_or_after_release_stays_non_safe as fn(),
            ),
            (
                "borrowed_helper_before_release_and_identity_slot_certify_safe",
                borrowed_helper_before_release_and_identity_slot_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_requirement_beside_drop.verdicts.lock"
    ));
}
