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

//! Card FQ-73 (MEMBER-CANDIDATE-DEPENDENCIES-UNLISTED, gateway rule 13f with
//! rules 13w and 14e): a row whose verdict rests on a callback candidate's
//! contract read **at the transfer** lists that candidate among its
//! dependencies, although the deciding body never spells it.
//!
//! * Rule 13w: a registry invocation (and an element addition) decided over
//!   the candidates a registration stored.
//! * Rule 14e: a member invocation the unit's closure refuses, read through
//!   the decided registration a constructor stated on the object.
//!
//! In each positive case the candidate reaches the registration through a
//! file-scope `const` function pointer (rule 11p), so the body spells the
//! pointer, never the candidate: before the card the row's set omitted it.
//! The negative controls show a refused invocation's row does not gain the
//! candidate, and the verdicts are the ones the routes gave before.
//!
//! The `c_*` declarations below are trusted test assumptions, not facts about
//! any library: a `Safe` here is `Safe` over them and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::contract_dependencies::{Recording, RowDependencies, row_dependencies};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent FQ-73 test: {reason}");
            false
        }
    }
}

const PRELUDE: &str = "\
#include <stddef.h>
struct list { void **elems; int cnt; void (*free_cb)(void *); };
typedef int (*op_cb_t)(void *rk, void *rkq, void *rko);
struct op { int type; op_cb_t op_cb; };
void *c_alloc(__SIZE_TYPE__ n);
void c_elem_free(void *p);
void c_elem_keep(void *p);
struct list *c_list_new(int size, void (*free_cb)(void *));
void c_list_add(struct list *rl, void *elem);
void c_list_destroy(struct list *rl);
int c_handler(void *rk, void *rkq, void *rko);
int c_freeing_handler(void *rk, void *rkq, void *rko);
struct op *c_op_new_cb(int type, op_cb_t cb);
void c_op_destroy(struct op *rko);
";

const CONTRACTS: &str = "module contract;

extern fn c_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn c_elem_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn c_elem_keep(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn c_list_new(size: i32, free_cb: fnptr) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_borrowed(free_cb);
    ensures normal resource_callback_registered(free_cb, result);
    ensures normal resource_return_owned(nonnull);
};

extern fn c_list_add(rl: ptr<mut, u8>, elem: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rl);
    ensures normal resource_borrowed(elem);
    ensures normal resource_element_added(elem, rl);
    ensures normal resource_return_none();
};

extern fn c_list_destroy(rl: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rl);
    ensures normal resource_callback_registry_invoked(rl, element);
    ensures normal resource_elements_dropped(rl);
    ensures normal resource_callback_unregistered(rl);
    ensures normal resource_released_if_constructed(rl);
    ensures normal resource_return_none();
};

extern fn c_handler(rk: ptr<mut, u8>, rkq: ptr<mut, u8>, rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(rk);
    ensures normal resource_borrowed(rkq);
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};

extern fn c_freeing_handler(rk: ptr<mut, u8>, rkq: ptr<mut, u8>, rko: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(rk, nonnull);
    ensures normal resource_borrowed(rkq);
    ensures normal resource_borrowed(rko);
    ensures normal resource_return_none();
};

extern fn c_op_new_cb(type: i32, cb: fnptr) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(type);
    ensures normal resource_borrowed(cb);
    ensures normal resource_callback_member_registered(result, op.op_cb, cb);
    ensures normal resource_return_owned(nonnull);
};

extern fn c_op_destroy(rko: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(rko, nonnull);
    ensures normal resource_callback_member_invoked(rko, op.op_cb, _, _, rko);
    ensures normal resource_return_none();
};
";

const REGISTRY_RELEASING: &str = "\
static void (*const freer)(void *) = c_elem_free;
void site_const(void) { struct list *l = c_list_new(0, freer); char *p = c_alloc(8); \
if (!p) { c_list_destroy(l); return; } c_list_add(l, p); c_list_destroy(l); }";

const REGISTRY_IDENTITY: &str = "\
static void (*const keeper)(void *) = c_elem_keep;
void site_keep(void) { struct list *l = c_list_new(0, keeper); c_list_destroy(l); }";

const MEMBER_IDENTITY: &str = "\
static const op_cb_t chosen = c_handler;
void make_and_destroy(void) { struct op *o = c_op_new_cb(2, chosen); c_op_destroy(o); }";

const MEMBER_EFFECTFUL: &str = "\
static const op_cb_t chosen = c_freeing_handler;
void make_and_destroy(void) { struct op *o = c_op_new_cb(2, chosen); c_op_destroy(o); }";

/// Every case of the suite: (lock id, source, entry).
const CASES: [(&str, &str, &str); 4] = [
    ("registry_releasing", REGISTRY_RELEASING, "site_const"),
    ("registry_identity", REGISTRY_IDENTITY, "site_keep"),
    ("member_identity", MEMBER_IDENTITY, "make_and_destroy"),
    ("member_effectful", MEMBER_EFFECTFUL, "make_and_destroy"),
];

fn environment() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "transfer_candidates.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load")
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    }
}

/// The entry row of `PRELUDE + source` (the last function the source
/// defines), its status and its dependency set.
fn row(source: &str, entry: &str) -> (AnalysisStatus, Vec<String>, RowDependencies) {
    let environment = environment();
    let text = format!("{PRELUDE}\n{source}\n");
    let recording = Recording::start();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &environment,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let record = recording.finish();
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome);
    let function = &summary.functions[entry];
    let diagnostics = function
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}"),
        })
        .collect();
    let mut dependencies = row_dependencies(&record, summary, &environment);
    (
        function.status,
        diagnostics,
        dependencies.remove(entry).expect("the entry's row"),
    )
}

/// Rule 13w: the registry invocation at the destroy, decided over the
/// releasing candidate the registration stored, and the addition whose
/// custody that candidate decides: the row is `Safe` and lists the candidate.
#[test]
fn a_decided_registry_invocation_lists_its_candidates() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics, dependencies) = row(REGISTRY_RELEASING, "site_const");
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    for name in ["c_list_new", "c_list_destroy", "c_list_add", "c_elem_free"] {
        assert!(
            dependencies.declarations.contains(name),
            "{name}: {dependencies:?}"
        );
    }
    // An identity candidate decides the invocation alike, and is listed.
    let (status, diagnostics, dependencies) = row(REGISTRY_IDENTITY, "site_keep");
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert!(
        dependencies.declarations.contains("c_elem_keep"),
        "{dependencies:?}"
    );
}

/// Rule 14e: the member invocation at the destroy, read through the
/// registration the constructor stated on the object: the row is `Safe` and
/// lists the registered candidate.
#[test]
fn a_member_read_through_a_decided_registration_lists_its_candidates() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics, dependencies) = row(MEMBER_IDENTITY, "make_and_destroy");
    assert_eq!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    for name in ["c_op_new_cb", "c_op_destroy", "c_handler"] {
        assert!(
            dependencies.declarations.contains(name),
            "{name}: {dependencies:?}"
        );
    }
}

/// Controls: an effectful registered candidate refuses at the member
/// invocation, and the refused row does not rest on it; the verdict is never
/// `Safe`.
#[test]
fn a_refused_member_invocation_is_never_safe() {
    if !clang_available() {
        return;
    }
    let (status, diagnostics, dependencies) = row(MEMBER_EFFECTFUL, "make_and_destroy");
    assert_ne!(status, AnalysisStatus::Safe, "{diagnostics:?}");
    assert!(
        !dependencies.declarations.contains("c_freeing_handler"),
        "{dependencies:?}"
    );
}

/// The fixture rows' verdicts and diagnostics, pinned by
/// `locks/transfer_candidate_dependencies.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("transfer_candidates.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("transfer_candidate_dependencies");
    for (id, source, entry) in CASES {
        let (status, diagnostics, _) = row(source, entry);
        let verdict = match status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            id,
            entry,
            "transfer_candidates",
            &contracts_sha,
            &format!("{PRELUDE}\n{source}\n"),
            verdict,
            diagnostics,
        );
    }
    session.verify_or_emit(include_str!(
        "locks/transfer_candidate_dependencies.verdicts.lock"
    ));
}
