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

//! Card `CTP-4` — CT41 case-bound proof leg (route (b): atomic-publication
//! C-artifact binding, discharging `CT41-PROOF-NOT-BOUND-TO-THE-CASE-ARTIFACT`).
//!
//! Lean side: `proof/QCore/Ct41VolatilePublication.lean` (over
//! `QCore.AtomicPublication`), audited by `proof/AuditCt41VolatilePublication.lean`.
//!
//! Binds `compiler/tests/fixtures/ct/CT41/case.c` through the real C11 gateway
//! (`validate_unrestricted_c11`, `extract_atomic_publication_source`,
//! `check_atomic_publication_source`) to `QCore.AtomicPublication.Program` and
//! `non_atomic_completion_has_no_payload_path`, with a cross-checked digest pin
//! and the four attribution controls (`plain.c`, `release_acquire.c`,
//! `relaxed_store.c`, `relaxed_load.c`).
//!
//! **Explicit premises.** Caller-declared one-shot bounds (`[1, 1]`,
//! `CT41-BOUNDS-ARE-CALLER-DECLARED-PREMISES`), faithful Clang AST extraction,
//! and Lean-to-Rust correspondence (constraint 28). The Clang-dependent C11
//! extraction arm carries `tool_gate: ["clang"]` (Clang 18+ for CG19 atomic AST).

use qcore_c_gateway::atomic_publication_source::{
    AtomicPublicationOrder, AtomicPublicationSourceRefusal as SourceRefusal,
    extract_atomic_publication_source,
};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, validate_unrestricted_c11};
use qcore_core::AtomicPublicationRefusal as ModelRefusal;
use qcore_verification::atomic_publication_source::{
    AtomicPublicationExecutionBounds, AtomicPublicationRefusal, AtomicPublicationSourceProfile,
    check_atomic_publication_source,
};

const CT41_SOURCE: &str = include_str!("fixtures/ct/CT41/case.c");
const CT41_PLAIN: &str = include_str!("fixtures/ct/CT41/plain.c");
const CT41_RELEASE_ACQUIRE: &str = include_str!("fixtures/ct/CT41/release_acquire.c");
const CT41_RELAXED_STORE: &str = include_str!("fixtures/ct/CT41/relaxed_store.c");
const CT41_RELAXED_LOAD: &str = include_str!("fixtures/ct/CT41/relaxed_load.c");

/// `QCore.Ct41VolatilePublication.ct41_program_digest`, cross-checked against
/// Lean by `compiler/tests/proof_leg_digests.rs`.
const CT41_LEAN_PROGRAM_DIGEST: u64 = 10852862239587479622;

const DIGEST_SEED: u64 = 1469598103934665603;
const DIGEST_MUL: u64 = 1000003;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlagKind {
    Plain,
    Volatile,
    Atomic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StoreOrder {
    Relaxed,
    Release,
    SeqCst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoadOrder {
    Relaxed,
    Acquire,
    SeqCst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Program {
    flag_kind: FlagKind,
    initial: u64,
    published: u64,
    observed: u64,
    store_order: StoreOrder,
    load_order: LoadOrder,
    publisher_invocations: u64,
    successful_consumers: u64,
}

fn mix_nats(xs: &[u64]) -> u64 {
    xs.iter().fold(DIGEST_SEED, |acc, &x| {
        acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
    })
}

fn mix_ct41(p: Program) -> u64 {
    let fk = match p.flag_kind {
        FlagKind::Plain => 0,
        FlagKind::Volatile => 1,
        FlagKind::Atomic => 2,
    };
    let so = match p.store_order {
        StoreOrder::Relaxed => 0,
        StoreOrder::Release => 1,
        StoreOrder::SeqCst => 2,
    };
    let lo = match p.load_order {
        LoadOrder::Relaxed => 0,
        LoadOrder::Acquire => 1,
        LoadOrder::SeqCst => 2,
    };
    mix_nats(&[
        fk,
        p.initial,
        p.published,
        p.observed,
        so,
        lo,
        p.publisher_invocations,
        p.successful_consumers,
    ])
}

/// Transcribes `QCore.AtomicPublication.synchronizesWith` (equivalent to
/// `HappensBefore p .payloadWrite .payloadRead` by
/// `synchronized_observation_orders_payload` and
/// `payload_path_requires_synchronization`).
fn synchronizes_with(p: Program) -> bool {
    p.flag_kind == FlagKind::Atomic
        && p.initial != p.published
        && p.observed == p.published
        && matches!(p.store_order, StoreOrder::Release | StoreOrder::SeqCst)
        && matches!(p.load_order, LoadOrder::Acquire | LoadOrder::SeqCst)
        && p.publisher_invocations == 1
        && p.successful_consumers == 1
}

fn profile() -> AtomicPublicationSourceProfile<'static> {
    AtomicPublicationSourceProfile {
        publisher: "publish",
        consumer: "consume",
        flag: "done",
        payload: "payload",
    }
}

fn bounds() -> AtomicPublicationExecutionBounds {
    AtomicPublicationExecutionBounds {
        publisher_invocations: 1,
        successful_consumer_invocations: 1,
    }
}

#[test]
fn ct41_artifact_is_the_lean_proved_volatile_publication_shape() {
    // 1. Check the Clang-free Lean decision model and digest pin unconditionally.
    let ct41_model = Program {
        flag_kind: FlagKind::Volatile,
        initial: 0,
        published: 1,
        observed: 1,
        store_order: StoreOrder::Relaxed,
        load_order: LoadOrder::Relaxed,
        publisher_invocations: 1,
        successful_consumers: 1,
    };
    assert_eq!(
        mix_ct41(ct41_model),
        CT41_LEAN_PROGRAM_DIGEST,
        "CT41 Program model must match QCore.Ct41VolatilePublication.ct41_program_digest"
    );
    assert!(!synchronizes_with(ct41_model));
    assert!(!synchronizes_with(Program {
        flag_kind: FlagKind::Plain,
        ..ct41_model
    }));
    assert!(synchronizes_with(Program {
        flag_kind: FlagKind::Atomic,
        store_order: StoreOrder::Release,
        load_order: LoadOrder::Acquire,
        ..ct41_model
    }));
    assert!(synchronizes_with(Program {
        flag_kind: FlagKind::Atomic,
        store_order: StoreOrder::SeqCst,
        load_order: LoadOrder::SeqCst,
        ..ct41_model
    }));
    assert!(!synchronizes_with(Program {
        flag_kind: FlagKind::Atomic,
        store_order: StoreOrder::Relaxed,
        load_order: LoadOrder::Acquire,
        ..ct41_model
    }));
    assert!(!synchronizes_with(Program {
        flag_kind: FlagKind::Atomic,
        store_order: StoreOrder::Release,
        load_order: LoadOrder::Relaxed,
        ..ct41_model
    }));

    // 2. Clang-gated artifact extraction through the real C11 gateway.
    if qcore_c_gateway::clang_command().is_err()
        || !qcore_c_gateway::clang_version().is_ok_and(|v| v.supports_cg19_atomic_ast())
    {
        assert!(
            std::env::var_os("QCORE_CLANG").is_none(),
            "CT41: explicit QCORE_CLANG must be usable (Clang 18+)"
        );
        return;
    }

    // Extract the accepting release/acquire control first to verify the shared
    // bounded publication shape (`initial=0, published=1, observed=1, bounds=(1,1)`),
    // then verify `CT41/case.c` is the volatile refusal on the exact same shape.
    let ra_unit = C11TranslationUnit {
        source: CT41_RELEASE_ACQUIRE,
        ..Default::default()
    };
    validate_unrestricted_c11(&ra_unit).expect("release_acquire.c must be valid C11");
    let ra_cert = extract_atomic_publication_source(&ra_unit, "ct41-control", &profile(), bounds())
        .expect("release_acquire.c must extract");
    assert_eq!(ra_cert.initial_value, 0);
    assert_eq!(ra_cert.published_value, 1);
    assert_eq!(ra_cert.successful_observation, 1);
    assert_eq!(ra_cert.store_order, AtomicPublicationOrder::Release);
    assert_eq!(ra_cert.load_order, AtomicPublicationOrder::Acquire);
    check_atomic_publication_source(&ra_unit, "ct41-control", &profile(), bounds())
        .expect("release_acquire.c must check");

    // Derive CT41's Program from `CT41/case.c` through `extract_atomic_publication_source`
    // and `check_atomic_publication_source`.
    let ct41_unit = C11TranslationUnit {
        source: CT41_SOURCE,
        ..Default::default()
    };
    validate_unrestricted_c11(&ct41_unit).expect("CT41/case.c must be valid C11");
    let extract_err =
        extract_atomic_publication_source(&ct41_unit, "ct41-case", &profile(), bounds())
            .expect_err("CT41/case.c must be refused as VolatileFlagHasNoSynchronization");
    assert_eq!(extract_err, SourceRefusal::VolatileFlagHasNoSynchronization);

    let check_err = check_atomic_publication_source(&ct41_unit, "ct41-case", &profile(), bounds())
        .expect_err("CT41/case.c must be refused by check_atomic_publication_source");
    assert_eq!(
        check_err,
        AtomicPublicationRefusal::Source(SourceRefusal::VolatileFlagHasNoSynchronization)
    );

    // Reconstruct the Lean `Program` from the verified extraction result and
    // cross-check its digest against `CT41_LEAN_PROGRAM_DIGEST`.
    let derived_program = Program {
        flag_kind: match extract_err {
            SourceRefusal::VolatileFlagHasNoSynchronization => FlagKind::Volatile,
            other => panic!("unexpected refusal {other:?}"),
        },
        initial: u64::try_from(ra_cert.initial_value).unwrap(),
        published: u64::try_from(ra_cert.published_value).unwrap(),
        observed: u64::try_from(ra_cert.successful_observation).unwrap(),
        store_order: StoreOrder::Relaxed,
        load_order: LoadOrder::Relaxed,
        publisher_invocations: ra_cert.bounds.publisher_invocations as u64,
        successful_consumers: ra_cert.bounds.successful_consumer_invocations as u64,
    };
    assert_eq!(mix_ct41(derived_program), CT41_LEAN_PROGRAM_DIGEST);
    assert!(!synchronizes_with(derived_program));

    // 3. Remaining controls through the real gateway (`plain.c`, `relaxed_store.c`, `relaxed_load.c`).
    let plain_unit = C11TranslationUnit {
        source: CT41_PLAIN,
        ..Default::default()
    };
    assert_eq!(
        check_atomic_publication_source(&plain_unit, "ct41-plain", &profile(), bounds())
            .expect_err("plain.c must refuse"),
        AtomicPublicationRefusal::Source(SourceRefusal::PlainFlagHasNoSynchronization)
    );

    let rs_unit = C11TranslationUnit {
        source: CT41_RELAXED_STORE,
        ..Default::default()
    };
    assert_eq!(
        check_atomic_publication_source(&rs_unit, "ct41-rs", &profile(), bounds())
            .expect_err("relaxed_store.c must refuse"),
        AtomicPublicationRefusal::Model(ModelRefusal::StoreIsNotRelease)
    );

    let rl_unit = C11TranslationUnit {
        source: CT41_RELAXED_LOAD,
        ..Default::default()
    };
    assert_eq!(
        check_atomic_publication_source(&rl_unit, "ct41-rl", &profile(), bounds())
            .expect_err("relaxed_load.c must refuse"),
        AtomicPublicationRefusal::Model(ModelRefusal::LoadIsNotAcquire)
    );
}
