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

//! Card CG29-ARITHMETIC-RMW-VALUE-DOMAIN conformance tests.
//!
//! Each test analyzes one standalone, LLP64-safe C11 program using Clang's
//! predefined `__ATOMIC_RELEASE` / `__ATOMIC_ACQUIRE` macros (no hosted
//! headers, no plain `long` at contract positions, no `typedef enum`) to
//! confirm that arithmetic read-modify-write, exchange, and compare-exchange
//! operations on the publication flag are refused fail-closed by
//! `extract_atomic_publication_source`, while canonical release-store /
//! acquire-load publication succeeds.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::atomic_publication_source::{
    AtomicPublicationExecutionBounds, AtomicPublicationOrder, AtomicPublicationSourceCertificate,
    AtomicPublicationSourceProfile, AtomicPublicationSourceRefusal,
    extract_atomic_publication_source,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;

fn clang_atomic_ast_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => {}
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "invalid explicit Clang: {reason}"
            );
            eprintln!("skipping Clang-dependent arithmetic-RMW test: {reason}");
            return false;
        }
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

fn check(
    source: &str,
) -> Result<AtomicPublicationSourceCertificate, AtomicPublicationSourceRefusal> {
    let outcome = extract_atomic_publication_source(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "cg29-arithmetic-rmw-value-domain-fixture",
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

#[test]
fn positive_canonical_c11_release_store_acquire_load_succeeds() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Canonical C11 release-store / acquire-load publication; LLP64/LP64 identical.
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
    let cert = check(source).expect("canonical C11 release-store / acquire-load must succeed");
    assert_eq!(cert.initial_value, 0);
    assert_eq!(cert.published_value, 1);
    assert_eq!(cert.successful_observation, 1);
    assert_eq!(cert.store_order, AtomicPublicationOrder::Release);
    assert_eq!(cert.load_order, AtomicPublicationOrder::Acquire);
}

#[test]
fn positive_canonical_gnu_release_store_acquire_load_succeeds() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Canonical GNU __atomic_store_n / __atomic_load_n publication on a
    // non-_Atomic static int flag; LLP64/LP64 identical.
    let source = r#"
static int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __atomic_store_n(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __atomic_load_n(&flag, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    let cert = check(source).expect("canonical GNU release-store / acquire-load must succeed");
    assert_eq!(cert.initial_value, 0);
    assert_eq!(cert.published_value, 1);
    assert_eq!(cert.successful_observation, 1);
    assert_eq!(cert.store_order, AtomicPublicationOrder::Release);
    assert_eq!(cert.load_order, AtomicPublicationOrder::Acquire);
}

#[test]
fn negative_publisher_c11_atomic_fetch_add_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_fetch_add(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::NamedAtomicRefusal(
            "atomic `__c11_atomic_fetch_add` is routed to the weak-memory model but is not a publication shape this route decides (CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD)".into()
        ))
    );
}

#[test]
fn negative_publisher_gnu_atomic_fetch_add_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __atomic_fetch_add(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __atomic_load_n(&flag, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::NamedAtomicRefusal(
            "atomic `__atomic_fetch_add` is routed to the weak-memory model but is not a publication shape this route decides (CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD)".into()
        ))
    );
}

#[test]
fn negative_consumer_c11_atomic_fetch_sub_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_fetch_sub(&flag, 0, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::NamedAtomicRefusal(
            "atomic `__c11_atomic_fetch_sub` is routed to the weak-memory model but is not a publication shape this route decides (CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD)".into()
        ))
    );
}

#[test]
fn negative_publisher_c11_atomic_exchange_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_exchange(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::NamedAtomicRefusal(
            "atomic `__c11_atomic_exchange` is routed to the weak-memory model but is not a publication shape this route decides (CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD)".into()
        ))
    );
}

#[test]
fn negative_publisher_gnu_atomic_compare_exchange_n_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static int flag = 0;
static int expected = 0;
static int payload;
void publish(void) {
    payload = 7;
    __atomic_compare_exchange_n(&flag, &expected, 1, 0, __ATOMIC_RELEASE, __ATOMIC_RELAXED);
}
int consume(void) {
    int seen = __atomic_load_n(&flag, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::NamedAtomicRefusal(
            "atomic `__atomic_compare_exchange_n` is routed to the weak-memory model but is not a publication shape this route decides (CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD)".into()
        ))
    );
}

/// Every case above, replayed and pinned by
/// `locks/arithmetic_rmw_value_domain.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_atomic_ast_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "arithmetic_rmw_value_domain",
        "per-case",
        "arithmetic_rmw_value_domain",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "positive_canonical_c11_release_store_acquire_load_succeeds",
                positive_canonical_c11_release_store_acquire_load_succeeds as fn(),
            ),
            (
                "positive_canonical_gnu_release_store_acquire_load_succeeds",
                positive_canonical_gnu_release_store_acquire_load_succeeds as fn(),
            ),
            (
                "negative_publisher_c11_atomic_fetch_add_refused_fail_closed",
                negative_publisher_c11_atomic_fetch_add_refused_fail_closed as fn(),
            ),
            (
                "negative_publisher_gnu_atomic_fetch_add_refused_fail_closed",
                negative_publisher_gnu_atomic_fetch_add_refused_fail_closed as fn(),
            ),
            (
                "negative_consumer_c11_atomic_fetch_sub_refused_fail_closed",
                negative_consumer_c11_atomic_fetch_sub_refused_fail_closed as fn(),
            ),
            (
                "negative_publisher_c11_atomic_exchange_refused_fail_closed",
                negative_publisher_c11_atomic_exchange_refused_fail_closed as fn(),
            ),
            (
                "negative_publisher_gnu_atomic_compare_exchange_n_refused_fail_closed",
                negative_publisher_gnu_atomic_compare_exchange_n_refused_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/arithmetic_rmw_value_domain.verdicts.lock"
    ));
}
