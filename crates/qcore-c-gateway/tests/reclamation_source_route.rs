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

//! Card CG29-RECLAMATION-SOURCE-ROUTE conformance tests.
//!
//! Verifies the fail-closed conformance boundary between C source analysis and
//! the core reclamation protocol trace checkers (`qcore_core::reclamation`):
//!
//! * Hazard-pointer and epoch-based reclamation protocols are checked over
//!   supplied traces in `qcore-core` only; there is no C source extraction
//!   route for reclamation.
//! * C source containing hazard-pointer (`hp_protect` / `hp_retire` /
//!   `hp_reclaim`) or epoch (`ebr_enter` / `ebr_exit` / `ebr_reclaim`) calls is
//!   refused fail-closed by `extract_atomic_publication_source` (`Err(...)`)
//!   and stays non-`Safe` in Route G (`analyze_unrestricted_c11`) when the
//!   reclamation helpers are uncontracted.
//! * The core reclamation trace checkers reject premature reclamation
//!   (reclaiming a protected hazard pointer, reclaiming before the two-epoch
//!   grace period, advancing past an active stalled thread, or using a racy
//!   handshake ordering) and accept properly synchronized hazard-pointer and
//!   epoch traces.
//! * Canonical one-shot atomic publication C source succeeds (`Ok(...)`) and
//!   explicitly records that reclamation is not derived.
//!
//! Every C fixture is standalone and LLP64-safe: it uses `__SIZE_TYPE__`
//! instead of plain `long`, no `typedef enum`, and no hosted `#include`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::atomic_publication_source::{
    AtomicPublicationExecutionBounds, AtomicPublicationOrder, AtomicPublicationSourceCertificate,
    AtomicPublicationSourceProfile, AtomicPublicationSourceRefusal,
    extract_atomic_publication_source,
};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult};
use qcore_core::MemoryOrder;
use qcore_core::reclamation::{
    HandshakeBasis, HandshakeOrdering, OperationContract, ProtocolCall, ProtocolRole,
    ProtocolViolation, ReclamationContract, ReclamationEvent, ReclamationProtocol,
    ReclamationRefusal, ReclamationViolation, check_epoch_trace, check_hazard_pointer_trace,
    check_reclamation,
};
use qcore_schemas::verdict::Verdict;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "invalid explicit Clang: {reason}"
            );
            eprintln!("skipping Clang-dependent reclamation-source-route test: {reason}");
            false
        }
    }
}

fn clang_atomic_ast_available() -> bool {
    if !clang_available() {
        return false;
    }
    match qcore_c_gateway::clang_version() {
        Ok(version) if version.supports_cg19_atomic_ast() => true,
        Ok(version) => {
            eprintln!(
                "skipping atomic-publication AST observation on Clang {}.{}.{}: CG19/CG29 requires Clang 18 or newer",
                version.major, version.minor, version.patch
            );
            false
        }
        Err(reason) => panic!("Clang was resolved but its release could not be detected: {reason}"),
    }
}

fn check_publication(
    source: &str,
) -> Result<AtomicPublicationSourceCertificate, AtomicPublicationSourceRefusal> {
    let outcome = extract_atomic_publication_source(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "cg29-reclamation-source-route-fixture",
        &AtomicPublicationSourceProfile {
            publisher: "publish",
            consumer: "consume",
            flag: "flag",
            payload: "payload",
        },
        AtomicPublicationExecutionBounds {
            publisher_invocations: 1,
            successful_consumer_invocations: 1,
        },
    );
    verdict_lock::record_admission(source, &outcome);
    outcome
}

fn analyze_route_g(source: &str, entry: &str) -> UnrestrictedLegacyResult {
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        entry,
        &ResourceContracts::default(),
        &format!("entry: {entry}"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

#[test]
fn negative_hazard_pointer_c_source_refused_in_atomic_extractor_and_route_g() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Hazard-pointer protect/retire/reclaim calls in C source; `__SIZE_TYPE__`
    // keeps pointer-width slot indices LLP64/LP64-safe with no plain `long`.
    let source = r#"
typedef __SIZE_TYPE__ hp_slot_t;
void hp_protect(hp_slot_t slot, void *ptr);
void hp_retire(void *ptr);
void hp_reclaim(void *ptr);
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
    hp_retire(&payload);
    hp_reclaim(&payload);
}
int consume(void) {
    hp_protect(0, &payload);
    int seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check_publication(source),
        Err(AtomicPublicationSourceRefusal::UnsupportedPublisher),
        "hazard-pointer C source must be refused by extract_atomic_publication_source"
    );

    // Uncontracted hazard-pointer helpers in Route G must stay non-Safe.
    let route_g_source = r#"
typedef __SIZE_TYPE__ hp_slot_t;
void hp_protect(hp_slot_t slot, void *ptr);
void hp_retire(void *ptr);
void hp_reclaim(void *ptr);
int hp_entry(void *node) {
    hp_protect(0, node);
    hp_retire(node);
    hp_reclaim(node);
    return 0;
}
"#;
    let result = analyze_route_g(route_g_source, "hp_entry");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncontracted hazard-pointer calls must not be Safe in Route G: {result:?}"
    );
    assert_ne!(
        result.verdict(),
        Verdict::Safe,
        "Route G verdict for uncontracted hazard-pointer calls must not be Safe"
    );
}

#[test]
fn negative_epoch_reclamation_c_source_refused_in_atomic_extractor_and_route_g() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Epoch enter/exit/reclaim calls in C source; `__SIZE_TYPE__` keeps epoch
    // identifiers LLP64/LP64-safe with no plain `long`.
    let source = r#"
typedef __SIZE_TYPE__ ebr_epoch_t;
void ebr_enter(ebr_epoch_t tid);
void ebr_exit(ebr_epoch_t tid);
void ebr_reclaim(void *ptr);
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    ebr_enter(0);
    payload = 7;
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
    ebr_exit(0);
    ebr_reclaim(&payload);
}
int consume(void) {
    ebr_enter(1);
    int seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
    ebr_exit(1);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check_publication(source),
        Err(AtomicPublicationSourceRefusal::UnsupportedPublisher),
        "epoch-reclamation C source must be refused by extract_atomic_publication_source"
    );

    // Uncontracted epoch helpers in Route G must stay non-Safe.
    let route_g_source = r#"
typedef __SIZE_TYPE__ ebr_epoch_t;
void ebr_enter(ebr_epoch_t tid);
void ebr_exit(ebr_epoch_t tid);
void ebr_reclaim(void *ptr);
int ebr_entry(void *node) {
    ebr_enter(0);
    ebr_exit(0);
    ebr_reclaim(node);
    return 0;
}
"#;
    let result = analyze_route_g(route_g_source, "ebr_entry");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "uncontracted epoch-reclamation calls must not be Safe in Route G: {result:?}"
    );
    assert_ne!(
        result.verdict(),
        Verdict::Safe,
        "Route G verdict for uncontracted epoch-reclamation calls must not be Safe"
    );
}

#[test]
fn negative_core_reclamation_checker_rejects_premature_reclamation_and_racy_handshake() {
    use ReclamationEvent as E;

    // 1. Hazard pointers: reclaiming a node while thread 0 still holds a
    //    validated hazard pointer is rejected with HazardHeld.
    let hp_premature = [
        E::Link { object: 0 },
        E::Protect {
            thread: 0,
            slot: 0,
            object: 0,
        },
        E::Validate {
            thread: 0,
            slot: 0,
            object: 0,
        },
        E::Unlink { object: 0 },
        E::Retire {
            thread: 1,
            object: 0,
        },
        E::Reclaim {
            thread: 1,
            object: 0,
        },
    ];
    assert_eq!(
        check_hazard_pointer_trace(2, 1, &hp_premature),
        Err(ProtocolViolation {
            index: 5,
            violation: ReclamationViolation::HazardHeld,
        })
    );

    // 2. Epoch-based reclamation: reclaiming after only one epoch advance
    //    (before the two-epoch grace period) is rejected with GracePeriod.
    let ebr_premature = [
        E::Link { object: 0 },
        E::Enter { thread: 0 },
        E::Unlink { object: 0 },
        E::Retire {
            thread: 1,
            object: 0,
        },
        E::Exit { thread: 0 },
        E::Advance { thread: 1 },
        E::Reclaim {
            thread: 1,
            object: 0,
        },
    ];
    assert_eq!(
        check_epoch_trace(2, &ebr_premature),
        Err(ProtocolViolation {
            index: 6,
            violation: ReclamationViolation::GracePeriod,
        })
    );

    // 3. Epoch-based reclamation: advancing the epoch while an active thread
    //    still sits in an older epoch is rejected with EpochNotQuiescent.
    let ebr_stalled = [
        E::Link { object: 0 },
        E::Enter { thread: 0 },
        E::Advance { thread: 1 },
        E::Advance { thread: 1 },
    ];
    assert_eq!(
        check_epoch_trace(2, &ebr_stalled),
        Err(ProtocolViolation {
            index: 3,
            violation: ReclamationViolation::EpochNotQuiescent,
        })
    );

    // 4. Contract layer: a relaxed handshake without seq_cst fences races and
    //    is refused fail-closed even for a valid step sequence.
    let racy_contract = ReclamationContract {
        protocol: ReclamationProtocol::HazardPointers {
            threads: 2,
            slots: 1,
        },
        operations: vec![OperationContract {
            name: "link".into(),
            role: ProtocolRole::Link,
        }],
        handshake: HandshakeOrdering {
            access_order: MemoryOrder::Relaxed,
            fences: false,
        },
    };
    let calls = [ProtocolCall {
        thread: 0,
        operation: "link".into(),
        object: Some(0),
        slot: None,
    }];
    assert_eq!(
        check_reclamation(&racy_contract, &calls),
        Err(ReclamationRefusal::HandshakeRaces)
    );
}

#[test]
fn positive_core_reclamation_checker_accepts_synchronized_hp_and_epoch_traces() {
    use ReclamationEvent as E;

    // 1. Synchronized hazard-pointer trace: protect -> validate -> unlink ->
    //    retire -> access -> clear -> reclaim.
    let hp_valid = [
        E::Link { object: 0 },
        E::Protect {
            thread: 0,
            slot: 0,
            object: 0,
        },
        E::Validate {
            thread: 0,
            slot: 0,
            object: 0,
        },
        E::Unlink { object: 0 },
        E::Retire {
            thread: 1,
            object: 0,
        },
        E::Access {
            thread: 0,
            slot: 0,
            object: 0,
        },
        E::Clear { thread: 0, slot: 0 },
        E::Reclaim {
            thread: 1,
            object: 0,
        },
    ];
    assert_eq!(check_hazard_pointer_trace(2, 1, &hp_valid), Ok(()));

    let hp_contract = ReclamationContract {
        protocol: ReclamationProtocol::HazardPointers {
            threads: 2,
            slots: 1,
        },
        operations: vec![
            OperationContract {
                name: "hp_link".into(),
                role: ProtocolRole::Link,
            },
            OperationContract {
                name: "hp_protect_validate".into(),
                role: ProtocolRole::ProtectAndValidate,
            },
            OperationContract {
                name: "hp_unlink".into(),
                role: ProtocolRole::Unlink,
            },
            OperationContract {
                name: "hp_retire".into(),
                role: ProtocolRole::Retire,
            },
            OperationContract {
                name: "hp_access".into(),
                role: ProtocolRole::Access,
            },
            OperationContract {
                name: "hp_clear".into(),
                role: ProtocolRole::Clear,
            },
            OperationContract {
                name: "hp_reclaim".into(),
                role: ProtocolRole::Reclaim,
            },
        ],
        handshake: HandshakeOrdering {
            access_order: MemoryOrder::Relaxed,
            fences: true,
        },
    };
    let hp_calls = [
        ProtocolCall {
            thread: 1,
            operation: "hp_link".into(),
            object: Some(0),
            slot: None,
        },
        ProtocolCall {
            thread: 0,
            operation: "hp_protect_validate".into(),
            object: Some(0),
            slot: Some(0),
        },
        ProtocolCall {
            thread: 1,
            operation: "hp_unlink".into(),
            object: Some(0),
            slot: None,
        },
        ProtocolCall {
            thread: 1,
            operation: "hp_retire".into(),
            object: Some(0),
            slot: None,
        },
        ProtocolCall {
            thread: 0,
            operation: "hp_access".into(),
            object: Some(0),
            slot: Some(0),
        },
        ProtocolCall {
            thread: 0,
            operation: "hp_clear".into(),
            object: None,
            slot: Some(0),
        },
        ProtocolCall {
            thread: 1,
            operation: "hp_reclaim".into(),
            object: Some(0),
            slot: None,
        },
    ];
    let hp_cert = check_reclamation(&hp_contract, &hp_calls)
        .expect("properly synchronized hazard-pointer trace must be accepted");
    assert_eq!(hp_cert.steps, 8);
    assert!(matches!(
        hp_cert.handshake,
        HandshakeBasis::ExecutionCoverage(_)
    ));
    assert!(
        hp_cert
            .assumptions
            .iter()
            .any(|a| a.contains("CG29-RECLAMATION-SOURCE-ROUTE")),
        "certificate must state that trace is supplied, not derived from C source"
    );

    // 2. Synchronized epoch-based reclamation trace: enter -> unlink -> retire
    //    -> access -> exit -> advance -> advance -> reclaim.
    let ebr_valid = [
        E::Link { object: 0 },
        E::Enter { thread: 0 },
        E::Unlink { object: 0 },
        E::Retire {
            thread: 1,
            object: 0,
        },
        E::Access {
            thread: 0,
            slot: 0,
            object: 0,
        },
        E::Exit { thread: 0 },
        E::Advance { thread: 1 },
        E::Advance { thread: 1 },
        E::Reclaim {
            thread: 1,
            object: 0,
        },
    ];
    assert_eq!(check_epoch_trace(2, &ebr_valid), Ok(()));
}

#[test]
fn positive_canonical_atomic_publication_source_succeeds_without_reclamation() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Canonical one-shot release/acquire publication with no reclamation calls;
    // LLP64/LP64 identical.
    let source = r#"
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    let cert = check_publication(source)
        .expect("canonical one-shot release-acquire publication must succeed");
    assert_eq!(cert.initial_value, 0);
    assert_eq!(cert.published_value, 1);
    assert_eq!(cert.store_order, AtomicPublicationOrder::Release);
    assert_eq!(cert.load_order, AtomicPublicationOrder::Acquire);
    assert_eq!(
        cert.stages.reclaim,
        "not derived: reclamation is outside this route (CG29)"
    );
}

/// Every case above, replayed and pinned by
/// `locks/reclamation_source_route.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_atomic_ast_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "reclamation_source_route",
        "per-case",
        "reclamation_source_route",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "negative_hazard_pointer_c_source_refused_in_atomic_extractor_and_route_g",
                negative_hazard_pointer_c_source_refused_in_atomic_extractor_and_route_g as fn(),
            ),
            (
                "negative_epoch_reclamation_c_source_refused_in_atomic_extractor_and_route_g",
                negative_epoch_reclamation_c_source_refused_in_atomic_extractor_and_route_g
                    as fn(),
            ),
            (
                "negative_core_reclamation_checker_rejects_premature_reclamation_and_racy_handshake",
                negative_core_reclamation_checker_rejects_premature_reclamation_and_racy_handshake
                    as fn(),
            ),
            (
                "positive_core_reclamation_checker_accepts_synchronized_hp_and_epoch_traces",
                positive_core_reclamation_checker_accepts_synchronized_hp_and_epoch_traces
                    as fn(),
            ),
            (
                "positive_canonical_atomic_publication_source_succeeds_without_reclamation",
                positive_canonical_atomic_publication_source_succeeds_without_reclamation as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/reclamation_source_route.verdicts.lock"));
}
