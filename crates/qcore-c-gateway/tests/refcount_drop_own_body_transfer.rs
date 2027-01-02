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

//! Card `REFCOUNT-DROP-OWN-BODY-TRANSFER`:
//! fail-closed handling of a declared reference-drop function's own body vs.
//! caller-side discharge through the declared drop contract (§C04.17 "The
//! transfer", gateway rules 13b and 13c).
//!
//! Negative fail-closed controls:
//! 1. Pure decision table (`reference_count::decide_drop`): dropping an
//!    unbound formal refuses with `reference-drop-unheld`; dropping past an
//!    acquired family's final drop is `OverDrop`.
//! 2. A declared drop function's own body that calls `q_free(obj)` directly on
//!    its parameter without incoming-reference transfer stays strictly
//!    non-`Safe` (`AnalysisStatus::Unknown`), and rule 13c withdraws its
//!    reference contract so callers calling it fail closed with
//!    `reference-withdrawn`.
//! 3. A declared drop function's own body that forwards `obj` to another
//!    declared drop (`obj_drop_inner(obj)`) or double-drops `obj` stays
//!    strictly non-`Safe` (`AnalysisStatus::Unknown`, `reference-drop-unheld`),
//!    because route G starts every body with its formals unbound.
//! 4. A declared drop function's own body that decrements `obj->refcnt` and
//!    calls `q_free(obj)` stays strictly non-`Safe` (`AnalysisStatus::Unknown`).
//! 5. A caller that acquires via `obj_new()` and calls `obj_put(obj)` twice
//!    stays strictly non-`Safe` (`DoubleRelease`).
//! 6. A caller that acquires via `obj_new()` and omits `obj_put(obj)` (or
//!    calls `obj_keep(obj)` and drops only once) stays strictly non-`Safe`
//!    (`Leak`).
//!
//! Positive controls:
//! 7. A caller that acquires via `obj_new()` and releases via extern declared
//!    `obj_put(obj)` certifies `AnalysisStatus::Safe` and passes
//!    `check_legacy_safety_certificate`.
//! 8. A caller that acquires via `obj_new()` and releases via a unit-defined
//!    forwarding declared drop `void obj_put(void *obj) { if (!obj) return;
//!    obj_drop_inner(obj); }` certifies `AnalysisStatus::Safe` while
//!    `obj_put`'s own row stays fail-closed `AnalysisStatus::Unknown`
//!    (`reference-drop-unheld`).
//! 9. A caller that acquires via `obj_new()`, calls `obj_keep(obj)`, and
//!    releases twice via `obj_put(obj)` certifies `AnalysisStatus::Safe`.
//!
//! All C fixtures are strictly LLP64-safe (no plain `long` at contract
//! positions, no `typedef enum`, `__SIZE_TYPE__` for `size_t`). Synthetic
//! trusted test contracts use the `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_c_gateway::reference_count::{Binding, DropDecision, Held, UNHELD, decide_drop};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn obj_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};

extern fn obj_keep(obj: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_reference_kept(obj);
    ensures normal resource_return_alias(obj, nonnull);
};

extern fn obj_use(obj: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_return_none();
};

extern fn obj_drop_inner(obj: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_reference_dropped(obj);
    ensures normal resource_return_none();
};

extern fn obj_put(obj: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_reference_dropped(obj, nullable);
    ensures normal resource_return_none();
};

extern fn obj_put_direct_free(obj: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_reference_dropped(obj);
    ensures normal resource_return_none();
};

extern fn obj_put_refcnt_free(obj: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_reference_dropped(obj);
    ensures normal resource_return_none();
};
";

// LLP64-safe prelude: __SIZE_TYPE__ for size_t, no plain `long`, no `typedef enum`.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
struct ref_obj { int refcnt; };
void q_free(void *p);
void *obj_new(void);
void *obj_keep(void *obj);
void obj_use(void *obj);
void obj_drop_inner(void *obj);
void obj_put(void *obj);
void obj_put_direct_free(void *obj);
void obj_put_refcnt_free(void *obj);
";

fn load_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "refcount_drop_own_body_transfer.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("REFCOUNT-DROP-OWN-BODY-TRANSFER .qv module must load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent REFCOUNT-DROP-OWN-BODY-TRANSFER test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

impl Row {
    fn is_safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn is_unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn mentions(&self, needle: &str) -> bool {
        self.diagnostics.iter().any(|d| d.contains(needle))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn analyze_unit(source: &str, entry: &str) -> BTreeMap<String, Row> {
    let text = format!("{PRELUDE}\n{source}\n");
    let contracts = load_contracts();
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &contracts,
        &format!("entry: {entry}"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result must recheck");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            (
                name.clone(),
                Row {
                    status: row.status,
                    diagnostics: row
                        .diagnostics
                        .iter()
                        .map(|d| match &d.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                description.clone()
                            }
                            other => format!("{other:?}"),
                        })
                        .collect(),
                },
            )
        })
        .collect()
}

fn analyze_one(source: &str, entry: &str) -> Row {
    let mut rows = analyze_unit(source, entry);
    rows.remove(entry)
        .unwrap_or_else(|| panic!("no row `{entry}` in {rows:?}"))
}

// ---------------------------------------------------------------------------
// 1. Pure decision-table controls (mirroring QCore.RefcountDropOwnBodyTransfer)
// ---------------------------------------------------------------------------

#[test]
fn pure_drop_table_refuses_unbound_formal_and_flags_overdrop() {
    assert_eq!(decide_drop(Binding::Unbound), DropDecision::Refuse(UNHELD));
    assert_eq!(decide_drop(Binding::Freed), DropDecision::OverDrop);
    assert_eq!(
        decide_drop(Binding::Family {
            held: Held::Known(1),
            handed: false,
        }),
        DropDecision::Final
    );
    assert_eq!(
        decide_drop(Binding::Family {
            held: Held::Known(2),
            handed: false,
        }),
        DropDecision::Decrement
    );
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: declared drop's own body
// ---------------------------------------------------------------------------

#[test]
fn declared_drop_own_body_calling_q_free_directly_stays_non_safe_and_withdraws() {
    if !clang_available() {
        return;
    }
    // Own body calls `q_free(obj)` directly on its parameter without incoming
    // reference transfer: must fail closed (Unknown, never Safe).
    let own = analyze_one(
        "void obj_put_direct_free(void *obj) { q_free(obj); }",
        "obj_put_direct_free",
    );
    assert!(
        !own.is_safe() && own.is_unknown(),
        "direct-free drop own body must stay non-Safe Unknown: {own:?}"
    );

    // Caller calling `obj_put_direct_free` in the same unit must also fail
    // closed because rule 13c withdraws a drop body that never touches a
    // refcount member or forwards to a declared drop.
    let rows = analyze_unit(
        "void obj_put_direct_free(void *obj) { q_free(obj); }\n\
         void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_put_direct_free(obj);\n\
         }",
        "caller",
    );
    assert!(
        !rows["caller"].is_safe()
            && rows["caller"].is_unknown()
            && rows["caller"].mentions("reference-withdrawn"),
        "caller of direct-free drop must fail closed with reference-withdrawn: {rows:?}"
    );
    assert!(
        !rows["obj_put_direct_free"].is_safe() && rows["obj_put_direct_free"].is_unknown(),
        "direct-free drop own row must stay non-Safe Unknown: {rows:?}"
    );
}

#[test]
fn declared_drop_own_body_forwarding_or_double_dropping_stays_non_safe() {
    if !clang_available() {
        return;
    }
    // Forwarding own body: formal starts unbound, so forwarding to
    // `obj_drop_inner(obj)` refuses with `reference-drop-unheld`.
    let forward = analyze_one(
        "void obj_put(void *obj) { if (!obj) return; obj_drop_inner(obj); }",
        "obj_put",
    );
    assert!(
        !forward.is_safe() && forward.is_unknown() && forward.mentions("reference-drop-unheld"),
        "forwarding drop own body must refuse with reference-drop-unheld: {forward:?}"
    );

    // Double-dropping own body: must never be silently certified Safe.
    let double_drop = analyze_one(
        "void obj_put(void *obj) {\n\
             if (!obj) return;\n\
             obj_drop_inner(obj);\n\
             obj_drop_inner(obj);\n\
         }",
        "obj_put",
    );
    assert!(
        !double_drop.is_safe() && double_drop.is_unknown(),
        "double-dropping own body must stay non-Safe Unknown: {double_drop:?}"
    );
}

#[test]
fn declared_drop_own_body_refcnt_decrement_and_q_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    // Decrementing `refcnt` and calling `q_free(obj)` on the unbound formal:
    // own body must fail closed (Unknown, never Safe).
    let own = analyze_one(
        "void obj_put_refcnt_free(void *obj) {\n\
             struct ref_obj *r = (struct ref_obj *)obj;\n\
             if (--r->refcnt == 0) q_free(obj);\n\
         }",
        "obj_put_refcnt_free",
    );
    assert!(
        !own.is_safe() && own.is_unknown(),
        "refcnt-decrement + q_free own body must stay non-Safe Unknown: {own:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: caller-side double-drop and omitted drop
// ---------------------------------------------------------------------------

#[test]
fn caller_calling_obj_put_twice_or_omitting_obj_put_stays_non_safe() {
    if !clang_available() {
        return;
    }
    // Double drop with extern `obj_put`.
    let double_extern = analyze_one(
        "void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_put(obj);\n\
             obj_put(obj);\n\
         }",
        "caller",
    );
    assert!(
        !double_extern.is_safe() && double_extern.mentions("DoubleRelease"),
        "caller double-dropping via extern obj_put must stay non-Safe: {double_extern:?}"
    );

    // Double drop with unit-defined forwarding `obj_put`.
    let double_wrapped = analyze_unit(
        "void obj_put(void *obj) { if (!obj) return; obj_drop_inner(obj); }\n\
         void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_put(obj);\n\
             obj_put(obj);\n\
         }",
        "caller",
    );
    assert!(
        !double_wrapped["caller"].is_safe() && double_wrapped["caller"].mentions("DoubleRelease"),
        "caller double-dropping via forwarding obj_put must stay non-Safe: {double_wrapped:?}"
    );

    // Omitted `obj_put` (leak).
    let omitted = analyze_one(
        "void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_use(obj);\n\
         }",
        "caller",
    );
    assert!(
        !omitted.is_safe() && omitted.mentions("Leak"),
        "caller omitting obj_put must stay non-Safe Leak: {omitted:?}"
    );

    // Extra `obj_keep` with only one `obj_put` (still owes 1 reference -> leak).
    let under_dropped = analyze_one(
        "void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_keep(obj);\n\
             obj_put(obj);\n\
         }",
        "caller",
    );
    assert!(
        !under_dropped.is_safe() && under_dropped.mentions("Leak"),
        "caller keeping +1 and dropping once must stay non-Safe Leak: {under_dropped:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive controls: caller acquiring via obj_new and releasing via obj_put
// ---------------------------------------------------------------------------

#[test]
fn caller_acquiring_via_obj_new_and_releasing_via_declared_obj_put_certifies_safe() {
    if !clang_available() {
        return;
    }
    // Positive 1: extern declared `obj_put`.
    let extern_drop = analyze_one(
        "void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_use(obj);\n\
             obj_put(obj);\n\
         }",
        "caller",
    );
    assert!(
        extern_drop.is_safe(),
        "balanced obj_new + extern obj_put must certify Safe: {extern_drop:?}"
    );

    // Positive 2: unit-defined forwarding declared `obj_put` certifies caller
    // Safe while `obj_put`'s own body stays fail-closed Unknown.
    let wrapped = analyze_unit(
        "void obj_put(void *obj) { if (!obj) return; obj_drop_inner(obj); }\n\
         void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_use(obj);\n\
             obj_put(obj);\n\
         }",
        "caller",
    );
    assert!(
        wrapped["caller"].is_safe(),
        "balanced obj_new + forwarding obj_put must certify caller Safe: {wrapped:?}"
    );
    assert!(
        !wrapped["obj_put"].is_safe()
            && wrapped["obj_put"].is_unknown()
            && wrapped["obj_put"].mentions("reference-drop-unheld"),
        "forwarding obj_put own body must remain fail-closed Unknown: {wrapped:?}"
    );

    // Positive 3: `obj_new` + `obj_keep` (+1) + two `obj_put` calls certifies Safe.
    let kept_balanced = analyze_one(
        "void caller(void) {\n\
             void *obj = obj_new();\n\
             if (!obj) return;\n\
             obj_keep(obj);\n\
             obj_put(obj);\n\
             obj_put(obj);\n\
         }",
        "caller",
    );
    assert!(
        kept_balanced.is_safe(),
        "balanced obj_new + obj_keep + 2x obj_put must certify Safe: {kept_balanced:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/refcount_drop_own_body_transfer.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refcount_drop_own_body_transfer",
        "per-case",
        "refcount_drop_own_body_transfer",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refcount_drop_own_body_transfer.qv",
            CONTRACTS_QV,
        )]),
        &[
            (
                "pure_drop_table_refuses_unbound_formal_and_flags_overdrop",
                pure_drop_table_refuses_unbound_formal_and_flags_overdrop as fn(),
            ),
            (
                "declared_drop_own_body_calling_q_free_directly_stays_non_safe_and_withdraws",
                declared_drop_own_body_calling_q_free_directly_stays_non_safe_and_withdraws
                    as fn(),
            ),
            (
                "declared_drop_own_body_forwarding_or_double_dropping_stays_non_safe",
                declared_drop_own_body_forwarding_or_double_dropping_stays_non_safe as fn(),
            ),
            (
                "declared_drop_own_body_refcnt_decrement_and_q_free_stays_non_safe",
                declared_drop_own_body_refcnt_decrement_and_q_free_stays_non_safe as fn(),
            ),
            (
                "caller_calling_obj_put_twice_or_omitting_obj_put_stays_non_safe",
                caller_calling_obj_put_twice_or_omitting_obj_put_stays_non_safe as fn(),
            ),
            (
                "caller_acquiring_via_obj_new_and_releasing_via_declared_obj_put_certifies_safe",
                caller_acquiring_via_obj_new_and_releasing_via_declared_obj_put_certifies_safe
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/refcount_drop_own_body_transfer.verdicts.lock"
    ));
}
