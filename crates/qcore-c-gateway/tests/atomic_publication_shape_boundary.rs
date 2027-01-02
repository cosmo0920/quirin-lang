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

//! Card CG19-PUBLICATION-ONE-FLAG-ONE-PAYLOAD conformance tests.
//!
//! Each test analyzes one standalone, LLP64-safe C11 program using Clang's
//! predefined `__ATOMIC_RELEASE` / `__ATOMIC_ACQUIRE` macros (no hosted
//! headers, no plain `long`, no `typedef enum`) to confirm the exact shape
//! boundary enforced by `extract_atomic_publication_source`.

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
            eprintln!("skipping Clang-dependent atomic publication test: {reason}");
            return false;
        }
    }
    match qcore_c_gateway::clang_version() {
        Ok(version) if version.supports_cg19_atomic_ast() => true,
        Ok(version) => {
            eprintln!(
                "skipping atomic-publication AST observation on Clang {}.{}.{}: CG19 requires Clang 18 or newer",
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
        "cg19-shape-boundary-fixture",
        &AtomicPublicationSourceProfile {
            publisher: "publish",
            consumer: "consume",
            flag: "done",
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
fn positive_canonical_one_static_int_flag_one_static_int_payload() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Canonical 1-static-`_Atomic int` flag + 1-static-uninitialized-`int`
    // payload with release store and acquire load; LLP64/LP64 identical.
    let source = r#"
static _Atomic int done = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    let cert = check(source).expect("canonical one-flag one-payload protocol must be admitted");
    assert_eq!(cert.initial_value, 0);
    assert_eq!(cert.published_value, 1);
    assert_eq!(cert.successful_observation, 1);
    assert_eq!(cert.store_order, AtomicPublicationOrder::Release);
    assert_eq!(cert.load_order, AtomicPublicationOrder::Acquire);
}

#[test]
fn negative_struct_payload_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
struct payload_box {
    int value;
};
static _Atomic int done = 0;
static struct payload_box payload;
void publish(void) {
    payload.value = 7;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload.value;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::PayloadMustBeStaticInt)
    );
}

#[test]
fn negative_pointer_payload_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int done = 0;
static int cell = 7;
static int *payload;
void publish(void) {
    payload = &cell;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return *payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::PayloadMustBeStaticInt)
    );
}

#[test]
fn negative_two_static_flags_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int done = 0;
static _Atomic int done2 = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
    __c11_atomic_store(&done2, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    int seen2 = __c11_atomic_load(&done2, __ATOMIC_ACQUIRE);
    if (seen != 1 || seen2 != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::UnsupportedPublisher)
    );
}

#[test]
fn negative_preinitialized_static_payload_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int done = 0;
static int payload = 3;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::PayloadMustBeStaticInt)
    );
}

#[test]
fn negative_extra_publisher_statement_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int done = 0;
static int payload;
static int side_effect;
void publish(void) {
    side_effect = 1;
    payload = 7;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::UnsupportedPublisher)
    );
}

#[test]
fn negative_non_static_flag_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
_Atomic int done = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::FlagMustBeStatic)
    );
}

#[test]
fn negative_extra_consumer_statement_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    let source = r#"
static _Atomic int done = 0;
static int payload;
static int observed_count;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&done, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&done, __ATOMIC_ACQUIRE);
    observed_count = seen;
    if (seen != 1) return 0;
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::UnsupportedConsumer)
    );
}

/// Every case above, replayed and pinned by
/// `locks/atomic_publication_shape_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_atomic_ast_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "atomic_publication_shape_boundary",
        "per-case",
        "atomic_publication_shape_boundary",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "positive_canonical_one_static_int_flag_one_static_int_payload",
                positive_canonical_one_static_int_flag_one_static_int_payload as fn(),
            ),
            (
                "negative_struct_payload_refused_fail_closed",
                negative_struct_payload_refused_fail_closed as fn(),
            ),
            (
                "negative_pointer_payload_refused_fail_closed",
                negative_pointer_payload_refused_fail_closed as fn(),
            ),
            (
                "negative_two_static_flags_refused_fail_closed",
                negative_two_static_flags_refused_fail_closed as fn(),
            ),
            (
                "negative_preinitialized_static_payload_refused_fail_closed",
                negative_preinitialized_static_payload_refused_fail_closed as fn(),
            ),
            (
                "negative_extra_publisher_statement_refused_fail_closed",
                negative_extra_publisher_statement_refused_fail_closed as fn(),
            ),
            (
                "negative_non_static_flag_refused_fail_closed",
                negative_non_static_flag_refused_fail_closed as fn(),
            ),
            (
                "negative_extra_consumer_statement_refused_fail_closed",
                negative_extra_consumer_statement_refused_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/atomic_publication_shape_boundary.verdicts.lock"
    ));
}
