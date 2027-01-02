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

//! Card **CG18-FOOTPRINT-CONSUMERS**: conformance boundary for core
//! footprint/disjointness premises (`qcore_core::disjoint_footprint`,
//! `qcore_core::footprint_mutex`) and gateway alias/footprint consumers
//! (`qcore_c_gateway`).
//!
//! * **Negative fail-closed controls:**
//!   1. Core footprint disjointness refuses two distinct allocations (formal
//!      pointers `p` and `q`) without `DeclareFreshAllocation`
//!      (`P-DISTINCT-ALLOCATIONS-DISJOINT`), refuses overlapping byte ranges,
//!      refuses punned views (M22), refuses overlapping or unpremised
//!      cross-allocation `ByteCopy` (M26), and refuses underived or unpremised
//!      mutex-invariant compositions (W08).
//!   2. Gateway custody keeps potential double-free across possibly-aliasing
//!      formal pointers (`q_free(p); q_free(q);`), post-release borrow across
//!      possibly-aliasing formals (`q_free(p); q_observe(q);`), and unsequenced
//!      cross-object member writes non-`Safe`.
//! * **Positive controls:**
//!   1. Core disjointness certifies disjoint slices/fields on one allocation
//!      and fresh cross-allocation pairs with rechecked certificates; derived
//!      mutex footprints discharge `DeclaredFootprintShape`.
//!   2. Gateway custody certifies distinct local objects (`int a = 0; int b = 0;`),
//!      distinct struct members on the same object (`p->x = p->y++;`),
//!      distinct fresh allocations (`void *p = q_alloc(); void *q = q_alloc();
//!      q_free(p); q_free(q);`), and pointer-inequality-guarded formals
//!      (`if (p != q) { q_free(p); q_observe(q); } else { q_free(p); }`) as
//!      `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `clang_gap::DECLARATIONS`,
//! no plain `long` at contract positions, no `typedef enum`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;
use qcore_core::concurrency::{AccessFootprint, AccessKind, ConcurrencyAssumption, FULL_ACCESS};
use qcore_core::disjoint_footprint::{
    ElementShape, FieldLayout, FieldStorage, FootprintAssumption, FootprintDiagnostic,
    FootprintEvent, FootprintProgram, LayoutContract, UnsupportedFootprint, ViewKind,
    check_disjoint_footprint_program, recheck_disjoint_footprint_certificate,
};
use qcore_core::footprint_mutex::{
    ComposedAssumption, CompositionDiagnostic, compose_footprints_with_mutex_invariant,
};
use qcore_core::mutex_invariant::{
    InvariantWitness, MutexInvariantEvent, MutexInvariantProgram, ShareGrant,
};

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

// LLP64-safe struct declaration (no plain `long`, no `typedef enum`).
const PAIR_DECL: &str = "struct cg18_pair { int x; int y; };\n";

fn gs(source: &str) -> G {
    g(&format!("{PAIR_DECL}{source}"))
}

fn fp(resource: u32, start: u32, end: u32) -> AccessFootprint {
    AccessFootprint::new(resource, start, end)
}

fn single_mutex_program(resources: &[u32]) -> MutexInvariantProgram {
    let mut events = Vec::new();
    for (index, &resource) in resources.iter().enumerate() {
        let mutex = index as u32 + 1;
        let guard = 10 + mutex;
        events.push(MutexInvariantEvent::CreateMutex {
            task: 0,
            mutex,
            protects: vec![fp(resource, 0, 8)],
            invariant: 5,
        });
        events.push(MutexInvariantEvent::Lock {
            task: 0,
            mutex,
            guard,
        });
        events.push(MutexInvariantEvent::OpenInvariant { task: 0, guard });
        events.push(MutexInvariantEvent::Access {
            task: 0,
            footprint: fp(resource, 0, 4),
            kind: AccessKind::Write,
            guard: Some(guard),
        });
        events.push(MutexInvariantEvent::CloseInvariant {
            task: 0,
            guard,
            witness: InvariantWitness::Declared { invariant: 5 },
        });
        events.push(MutexInvariantEvent::Unlock { task: 0, guard });
        events.push(MutexInvariantEvent::DestroyMutex { task: 0, mutex });
    }
    MutexInvariantProgram {
        initial_shares: resources
            .iter()
            .map(|&resource| ShareGrant {
                task: 0,
                footprint: fp(resource, 0, 8),
                share: FULL_ACCESS,
            })
            .collect(),
        events,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: core footprint disjointness & consumers
// ---------------------------------------------------------------------------

#[test]
fn core_disjointness_refuses_two_formal_allocations_without_distinctness_premise() {
    let program = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 1,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::Allocate {
                alloc: 2,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::DeriveSlice {
                handle: 10,
                alloc: 1,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveSlice {
                handle: 11,
                alloc: 2,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::AssertDisjoint {
                left: 10,
                right: 11,
            },
        ],
    };
    let diagnostics = check_disjoint_footprint_program(&program)
        .expect_err("two allocations without P-DISTINCT-ALLOCATIONS-DISJOINT must refuse");
    assert!(
        diagnostics.iter().any(|d| matches!(
            d,
            FootprintDiagnostic::CrossAllocationDisjointnessUnsupported {
                left: 1,
                right: 2,
                ..
            }
        )),
        "expected CrossAllocationDisjointnessUnsupported, got {diagnostics:?}"
    );
}

#[test]
fn core_disjointness_refuses_overlapping_byte_ranges_and_overlapping_memcpy() {
    let overlap_assert = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 1,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 16,
            },
            FootprintEvent::DeriveSlice {
                handle: 10,
                alloc: 1,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveSlice {
                handle: 11,
                alloc: 1,
                generation: 1,
                elem_offset: 4,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::AssertDisjoint {
                left: 10,
                right: 11,
            },
        ],
    };
    let diagnostics = check_disjoint_footprint_program(&overlap_assert)
        .expect_err("overlapping byte ranges [0,8) and [4,12) must refuse");
    assert!(
        diagnostics.iter().any(|d| matches!(
            d,
            FootprintDiagnostic::OverlappingFootprints {
                left: 10,
                right: 11,
                ..
            }
        )),
        "expected OverlappingFootprints, got {diagnostics:?}"
    );

    let overlap_copy = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 1,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 16,
            },
            FootprintEvent::DeriveSlice {
                handle: 10,
                alloc: 1,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveSlice {
                handle: 11,
                alloc: 1,
                generation: 1,
                elem_offset: 2,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::ByteCopy {
                destination: 10,
                source: 11,
                bytes: 4,
                may_overlap: false,
            },
        ],
    };
    let copy_diags = check_disjoint_footprint_program(&overlap_copy)
        .expect_err("overlapping memcpy must refuse fail-closed");
    assert!(
        copy_diags.iter().any(|d| matches!(
            d,
            FootprintDiagnostic::UnsupportedFootprintConstruct {
                construct: UnsupportedFootprint::OverlappingCopy,
                ..
            }
        )),
        "expected OverlappingCopy refusal, got {copy_diags:?}"
    );
}

#[test]
fn core_unmodeled_consumer_evidence_refuses_m22_m26_and_w08() {
    // M22: type-punned view refuses fail-closed.
    let punned = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 1,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::DeriveSlice {
                handle: 10,
                alloc: 1,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveView {
                handle: 11,
                base: 10,
                view: ViewKind::Punned,
            },
        ],
    };
    let punned_diags =
        check_disjoint_footprint_program(&punned).expect_err("punned view must refuse fail-closed");
    assert!(
        punned_diags.iter().any(|d| matches!(
            d,
            FootprintDiagnostic::UnsupportedFootprintConstruct {
                construct: UnsupportedFootprint::TypePunnedAlias,
                ..
            }
        )),
        "expected TypePunnedAlias refusal, got {punned_diags:?}"
    );

    // M26: cross-allocation memcpy without P-DISTINCT-ALLOCATIONS-DISJOINT refuses.
    let unpremised_copy = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 1,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::Allocate {
                alloc: 2,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::DeriveSlice {
                handle: 10,
                alloc: 1,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveSlice {
                handle: 11,
                alloc: 2,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::ByteCopy {
                destination: 10,
                source: 11,
                bytes: 8,
                may_overlap: false,
            },
        ],
    };
    let cross_copy_diags = check_disjoint_footprint_program(&unpremised_copy)
        .expect_err("cross-allocation memcpy without fresh premise must refuse");
    assert!(
        cross_copy_diags.iter().any(|d| matches!(
            d,
            FootprintDiagnostic::CrossAllocationDisjointnessUnsupported {
                left: 1,
                right: 2,
                ..
            }
        )),
        "expected CrossAllocationDisjointnessUnsupported, got {cross_copy_diags:?}"
    );

    // W08: mutex-invariant composition refuses underived intervals and
    // unpremised cross-allocation pairs.
    let mutex_one = single_mutex_program(&[7]);
    let missing_slice = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 7,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::DeriveSlice {
                handle: 100,
                alloc: 7,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
        ],
    };
    let underived = compose_footprints_with_mutex_invariant(&missing_slice, &mutex_one)
        .expect_err("mutex composition with an underived interval [0,4) must refuse");
    assert!(
        underived
            .iter()
            .any(|d| matches!(d, CompositionDiagnostic::UnderivedFootprint { .. })),
        "expected UnderivedFootprint, got {underived:?}"
    );

    let mutex_two = single_mutex_program(&[7, 8]);
    let unpremised_two = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 7,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::DeriveSlice {
                handle: 100,
                alloc: 7,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveSlice {
                handle: 101,
                alloc: 7,
                generation: 1,
                elem_offset: 0,
                elem_count: 4,
                declared_bytes: None,
            },
            FootprintEvent::Allocate {
                alloc: 8,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::DeriveSlice {
                handle: 110,
                alloc: 8,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveSlice {
                handle: 111,
                alloc: 8,
                generation: 1,
                elem_offset: 0,
                elem_count: 4,
                declared_bytes: None,
            },
        ],
    };
    let cross_mutex = compose_footprints_with_mutex_invariant(&unpremised_two, &mutex_two)
        .expect_err("mutex composition across two unpremised allocations must refuse");
    assert!(
        cross_mutex.iter().any(|d| matches!(
            d,
            CompositionDiagnostic::CrossAllocationWithoutPremise { left: 7, right: 8 }
        )),
        "expected CrossAllocationWithoutPremise, got {cross_mutex:?}"
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: gateway custody & cross-object formals
// ---------------------------------------------------------------------------

#[test]
fn gateway_keeps_possibly_aliasing_formal_double_free_and_cross_object_writes_non_safe() {
    if !clang_available() {
        return;
    }
    for (label, source) in [
        (
            "double_free_possibly_aliasing_struct_formals",
            "void subject(struct cg18_pair *p, struct cg18_pair *q) { q_free(p); q_free(q); }",
        ),
        (
            "release_then_borrow_possibly_aliasing_struct_formals",
            "void subject(struct cg18_pair *p, struct cg18_pair *q) { q_free(p); q_observe(q); }",
        ),
        (
            "unsequenced_cross_object_member_write",
            "int subject(struct cg18_pair *p, struct cg18_pair *q) { p->x = q->y++; return 0; }",
        ),
        (
            "unsequenced_cross_object_restrict_formals_still_refused",
            "int subject(struct cg18_pair *restrict p, struct cg18_pair *restrict q) { p->x = q->y++; return 0; }",
        ),
    ] {
        let run = gs(source);
        assert!(
            !run.safe(),
            "{label}: possibly-aliasing formals must stay non-Safe, got {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: proved disjoint accesses & fresh allocations certify Safe
// ---------------------------------------------------------------------------

#[test]
fn core_disjoint_fields_and_fresh_allocations_certify_and_recheck() {
    let same_struct = FootprintProgram {
        layout_contracts: vec![LayoutContract {
            record: 0,
            size: 8,
            fields: vec![
                FieldLayout {
                    field: 0,
                    byte_offset: 0,
                    byte_size: 4,
                    storage: FieldStorage::Addressable,
                },
                FieldLayout {
                    field: 1,
                    byte_offset: 4,
                    byte_size: 4,
                    storage: FieldStorage::Addressable,
                },
            ],
        }],
        events: vec![
            FootprintEvent::Allocate {
                alloc: 1,
                generation: 1,
                shape: ElementShape::Record { record: 0 },
                count: 1,
            },
            FootprintEvent::DeriveSlice {
                handle: 10,
                alloc: 1,
                generation: 1,
                elem_offset: 0,
                elem_count: 1,
                declared_bytes: None,
            },
            FootprintEvent::DeriveField {
                handle: 20,
                base: 10,
                field: 0,
            },
            FootprintEvent::DeriveField {
                handle: 21,
                base: 10,
                field: 1,
            },
            FootprintEvent::AssertDisjoint {
                left: 20,
                right: 21,
            },
        ],
    };
    let cert = check_disjoint_footprint_program(&same_struct)
        .expect("distinct fields of one struct object must certify");
    recheck_disjoint_footprint_certificate(&same_struct, &cert)
        .expect("same-struct disjointness certificate must recheck");
    assert!(
        !cert
            .assumptions
            .contains(&FootprintAssumption::DistinctAllocationsDisjoint)
    );

    // Derived mutex footprint on one allocation discharges DeclaredFootprintShape.
    let mutex_one = single_mutex_program(&[7]);
    let derived_one = FootprintProgram {
        layout_contracts: Vec::new(),
        events: vec![
            FootprintEvent::Allocate {
                alloc: 7,
                generation: 1,
                shape: ElementShape::Scalar { size: 1 },
                count: 8,
            },
            FootprintEvent::DeriveSlice {
                handle: 100,
                alloc: 7,
                generation: 1,
                elem_offset: 0,
                elem_count: 8,
                declared_bytes: None,
            },
            FootprintEvent::DeriveSlice {
                handle: 101,
                alloc: 7,
                generation: 1,
                elem_offset: 0,
                elem_count: 4,
                declared_bytes: None,
            },
        ],
    };
    let composed = compose_footprints_with_mutex_invariant(&derived_one, &mutex_one)
        .expect("derived single-allocation mutex footprint must compose");
    assert!(!composed.assumptions.contains(&ComposedAssumption::Mutex(
        ConcurrencyAssumption::DeclaredFootprintShape
    )));
}

#[test]
fn gateway_positive_controls_distinct_locals_members_guarded_and_fresh_allocs_certify_safe() {
    if !clang_available() {
        return;
    }
    for (label, source) in [
        (
            "distinct_local_objects",
            "int subject(void) { int a = 0; int b = 0; a = 1; b = 2; return a + b; }",
        ),
        (
            "distinct_struct_members_same_object",
            "int subject(struct cg18_pair *p) { p->x = p->y++; return 0; }",
        ),
        (
            "distinct_fresh_allocations",
            "void subject(void) { void *p = q_alloc(); void *q = q_alloc(); q_free(p); q_free(q); }",
        ),
        (
            "guarded_distinct_formals_release_and_borrow",
            "void subject(struct cg18_pair *p, struct cg18_pair *q) { if (p != q) { q_free(p); q_observe(q); } else { q_free(p); } }",
        ),
    ] {
        let run = gs(source);
        assert!(run.safe(), "{label}: expected Safe, got {run:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/footprint_consumer_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("footprint_consumer_boundary","subject","footprint_consumer_boundary",&{
        let sources = clang_gap::contract_sources();
        let sources = sources
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect::<Vec<_>>();
        verdict_lock::canonical_contracts_sha256(&sources)
    },&[("core_disjointness_refuses_two_formal_allocations_without_distinctness_premise", core_disjointness_refuses_two_formal_allocations_without_distinctness_premise as fn()),("core_disjointness_refuses_overlapping_byte_ranges_and_overlapping_memcpy", core_disjointness_refuses_overlapping_byte_ranges_and_overlapping_memcpy as fn()),("core_unmodeled_consumer_evidence_refuses_m22_m26_and_w08", core_unmodeled_consumer_evidence_refuses_m22_m26_and_w08 as fn()),("gateway_keeps_possibly_aliasing_formal_double_free_and_cross_object_writes_non_safe", gateway_keeps_possibly_aliasing_formal_double_free_and_cross_object_writes_non_safe as fn()),("core_disjoint_fields_and_fresh_allocations_certify_and_recheck", core_disjoint_fields_and_fresh_allocations_certify_and_recheck as fn()),("gateway_positive_controls_distinct_locals_members_guarded_and_fresh_allocs_certify_safe", gateway_positive_controls_distinct_locals_members_guarded_and_fresh_allocs_certify_safe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/footprint_consumer_boundary.verdicts.lock"
    ));
}
