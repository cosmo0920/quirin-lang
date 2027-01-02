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

//! Card CG29-SOURCE-FRAGMENT-EXTRACTION conformance tests.
//!
//! Each test analyzes one standalone, LLP64-safe C11 program using Clang's
//! predefined `__ATOMIC_RELEASE`, `__ATOMIC_ACQUIRE`, and `__SIZE_TYPE__`
//! macros (no hosted headers, no plain `long` at contract positions, no
//! `typedef enum`) to confirm that `extract_atomic_publication_source` admits
//! only the closed one-shot atomic-publication shape and refuses loops
//! (`while`, `for`, `do`), mutex lock/unlock calls, thread create/join calls,
//! and multi-thread / extra-entry patterns fail-closed.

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
            eprintln!("skipping Clang-dependent source-fragment extraction test: {reason}");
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

fn check_with_bounds(
    source: &str,
    bounds: AtomicPublicationExecutionBounds,
) -> Result<AtomicPublicationSourceCertificate, AtomicPublicationSourceRefusal> {
    let recorded = format!("// bounds: {bounds:?}\n{source}");
    let outcome = extract_atomic_publication_source(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "cg29-source-fragment-extraction-fixture",
        &AtomicPublicationSourceProfile {
            publisher: "publish",
            consumer: "consume",
            flag: "flag",
            payload: "payload",
        },
        bounds,
    );
    verdict_lock::record_admission(&recorded, &outcome);
    outcome
}

fn check(
    source: &str,
) -> Result<AtomicPublicationSourceCertificate, AtomicPublicationSourceRefusal> {
    check_with_bounds(
        source,
        AtomicPublicationExecutionBounds {
            publisher_invocations: 1,
            successful_consumer_invocations: 1,
        },
    )
}

#[test]
fn positive_canonical_one_shot_release_acquire_publication_succeeds() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Canonical one-shot release-store / acquire-load publication; LLP64/LP64 identical.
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
    let cert = check(source).expect("canonical one-shot release-acquire publication must succeed");
    assert_eq!(cert.initial_value, 0);
    assert_eq!(cert.published_value, 1);
    assert_eq!(cert.successful_observation, 1);
    assert_eq!(cert.store_order, AtomicPublicationOrder::Release);
    assert_eq!(cert.load_order, AtomicPublicationOrder::Acquire);
    assert_eq!(
        cert.stages.reclaim,
        "not derived: reclamation is outside this route (CG29)"
    );
}

#[test]
fn negative_consumer_spin_wait_while_loop_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Spin-wait `while` loop in consumer; LLP64/LP64 identical.
    let source = r#"
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    while (!__c11_atomic_load(&flag, __ATOMIC_ACQUIRE)) {}
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::UnsupportedConsumer)
    );
}

#[test]
fn negative_consumer_do_while_loop_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Spin-wait `do`/`while` loop in consumer; LLP64/LP64 identical.
    let source = r#"
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    payload = 7;
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen;
    do {
        seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
    } while (seen != 1);
    return payload;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::UnsupportedConsumer)
    );
}

#[test]
fn negative_publisher_for_loop_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Publisher with a `for` loop; LLP64/LP64 identical.
    let source = r#"
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    for (int i = 0; i < 4; i++) {
        payload = i;
    }
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
}
int consume(void) {
    int seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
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
fn negative_publisher_mutex_lock_unlock_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Publisher calling pthread_mutex_lock / pthread_mutex_unlock; LLP64-safe
    // opaque mutex declaration with no hosted headers.
    let source = r#"
typedef struct pthread_mutex_s pthread_mutex_t;
int pthread_mutex_lock(pthread_mutex_t *mutex);
int pthread_mutex_unlock(pthread_mutex_t *mutex);
extern pthread_mutex_t lock;
static _Atomic int flag = 0;
static int payload;
void publish(void) {
    pthread_mutex_lock(&lock);
    payload = 7;
    __c11_atomic_store(&flag, 1, __ATOMIC_RELEASE);
    pthread_mutex_unlock(&lock);
}
int consume(void) {
    int seen = __c11_atomic_load(&flag, __ATOMIC_ACQUIRE);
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
fn negative_tu_pthread_create_join_runner_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // TU calling pthread_create / pthread_join to run publisher and consumer;
    // `__SIZE_TYPE__` keeps pthread_t LLP64/LP64-safe with no plain `long`.
    let source = r#"
typedef __SIZE_TYPE__ pthread_t;
int pthread_create(pthread_t *thread, const void *attr, void *(*start_routine)(void *), void *arg);
int pthread_join(pthread_t thread, void **retval);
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
static void *publish_worker(void *arg) {
    (void)arg;
    publish();
    return 0;
}
static void *consume_worker(void *arg) {
    (void)arg;
    (void)consume();
    return 0;
}
int run_threads(void) {
    pthread_t t1 = 0;
    pthread_t t2 = 0;
    pthread_create(&t1, 0, publish_worker, 0);
    pthread_create(&t2, 0, consume_worker, 0);
    pthread_join(t1, 0);
    pthread_join(t2, 0);
    return 0;
}
"#;
    assert_eq!(
        check(source),
        Err(AtomicPublicationSourceRefusal::ExtraEntryCall)
    );
}

#[test]
fn negative_multi_thread_extra_flag_and_bounds_refused_fail_closed() {
    if !clang_atomic_ast_available() {
        return;
    }
    // Extra thread touching the flag and non-unit execution bounds; LLP64-safe.
    let extra_writer = r#"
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
void third_thread(void) {
    __c11_atomic_store(&flag, 2, __ATOMIC_RELAXED);
}
"#;
    assert_eq!(
        check(extra_writer),
        Err(AtomicPublicationSourceRefusal::ExtraFlagAccess)
    );

    let canonical = r#"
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
    assert_eq!(
        check_with_bounds(
            canonical,
            AtomicPublicationExecutionBounds {
                publisher_invocations: 2,
                successful_consumer_invocations: 1,
            },
        ),
        Err(AtomicPublicationSourceRefusal::UnsupportedExecutionBounds)
    );
}

/// Every case above, replayed and pinned by
/// `locks/source_fragment_extraction.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_atomic_ast_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "source_fragment_extraction",
        "per-case",
        "source_fragment_extraction",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "positive_canonical_one_shot_release_acquire_publication_succeeds",
                positive_canonical_one_shot_release_acquire_publication_succeeds as fn(),
            ),
            (
                "negative_consumer_spin_wait_while_loop_refused_fail_closed",
                negative_consumer_spin_wait_while_loop_refused_fail_closed as fn(),
            ),
            (
                "negative_consumer_do_while_loop_refused_fail_closed",
                negative_consumer_do_while_loop_refused_fail_closed as fn(),
            ),
            (
                "negative_publisher_for_loop_refused_fail_closed",
                negative_publisher_for_loop_refused_fail_closed as fn(),
            ),
            (
                "negative_publisher_mutex_lock_unlock_refused_fail_closed",
                negative_publisher_mutex_lock_unlock_refused_fail_closed as fn(),
            ),
            (
                "negative_tu_pthread_create_join_runner_refused_fail_closed",
                negative_tu_pthread_create_join_runner_refused_fail_closed as fn(),
            ),
            (
                "negative_multi_thread_extra_flag_and_bounds_refused_fail_closed",
                negative_multi_thread_extra_flag_and_bounds_refused_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/source_fragment_extraction.verdicts.lock"
    ));
}
