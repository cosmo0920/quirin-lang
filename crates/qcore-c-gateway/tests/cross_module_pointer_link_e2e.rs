// SPDX-License-Identifier: Apache-2.0
//
// End-to-end integration tests bridging the 4 cross-module fragment-linking cards:
// - FRAGMENT-PARTIAL-LINK (`fragment_partial_link`)
// - CROSS-MODULE-POINTER-PLACE-IDENTITY (`cross_module_place`)
// - CROSS-MODULE-POINTER-USE-SUMMARY (`cross_module_use_summary`)
// - CROSS-MODULE-POINTER-LINK (`cross_module_pointer_link`)

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::cross_module_place::{
    FieldLayoutEvidence, RecordLayoutEvidence, derive_record_field_place, unify_cross_unit_places,
};
use qcore_c_gateway::cross_module_pointer_link::{
    PlaceUnitSummaryInput, PointerLinkConfig, PointerLinkRefusal, PointerPlaceLinkVerdict,
    link_pointer_places,
};
use qcore_c_gateway::cross_module_use_summary::{
    OpenCause, PlaceUseSummary, PointerUseEvent, PointerUseKind, ThreadContext, UnitPlaceSummaries,
    UseGuardContext,
};
use qcore_c_gateway::fragment_partial_link::{
    DefinedFunctionSymbol, FragmentRow, ObligationState, PartialLinkObject, SymbolBinding,
    SymbolVisibility, WaitingObligation,
};
use qcore_schemas::verdict::Verdict;

/// Report one place's link result to the verdict lock. The inputs are built
/// here and not read from C, so the case is named instead of quoted. A linked
/// place is not a function verdict, so the lock's verdict stays `Unknown` and
/// the pinned diagnostic holds the exact result.
fn record_place(case: &str, result: Option<&PointerPlaceLinkVerdict>) {
    verdict_lock::record_running_case(case, "Unknown", vec![format!("place link: {result:?}")]);
}

fn summary_to_link_input(summary: &PlaceUseSummary) -> PlaceUnitSummaryInput {
    match summary {
        PlaceUseSummary::Open { causes } => PlaceUnitSummaryInput::Open {
            causes: causes.iter().map(|c| format!("{c:?}")).collect(),
        },
        PlaceUseSummary::Closed { events, .. } => {
            let mut stores = 0usize;
            let mut reads = 0usize;
            let mut borrows = 0usize;
            let mut releases = 0usize;
            let mut escapes = 0usize;
            let mut unsynchronized_threads = false;
            for ev in events {
                match ev.kind {
                    PointerUseKind::Store => stores += 1,
                    PointerUseKind::Read => reads += 1,
                    PointerUseKind::Borrow => borrows += 1,
                    PointerUseKind::Release => releases += 1,
                    PointerUseKind::Escape => escapes += 1,
                }
                if ev.guard.thread_context == ThreadContext::UnsynchronizedMultiThread {
                    unsynchronized_threads = true;
                }
            }
            PlaceUnitSummaryInput::Closed {
                stores,
                reads,
                borrows,
                releases,
                escapes,
                unsynchronized_threads,
            }
        }
    }
}

fn sample_record_layout(target: &str) -> RecordLayoutEvidence {
    RecordLayoutEvidence {
        record_tag: "flb_holder".into(),
        is_union: false,
        is_anonymous: false,
        target: target.into(),
        size_bytes: 16,
        align_bytes: 8,
        fields: vec![
            FieldLayoutEvidence {
                name: "buf".into(),
                offset_bytes: 0,
                size_bytes: 8,
                type_spelling: "void *".into(),
                is_bitfield: false,
                is_pointer: true,
            },
            FieldLayoutEvidence {
                name: "len".into(),
                offset_bytes: 8,
                size_bytes: 8,
                type_spelling: "unsigned long long".into(),
                is_bitfield: false,
                is_pointer: false,
            },
        ],
    }
}

#[test]
fn end_to_end_place_identity_use_summary_and_closed_world_pointer_link() {
    let layout_owner = sample_record_layout("x86_64-pc-linux-gnu");
    let layout_teardown = sample_record_layout("x86_64-pc-linux-gnu");
    let place_owner =
        derive_record_field_place(&layout_owner, "buf", false).expect("owner place valid");
    let place_teardown =
        derive_record_field_place(&layout_teardown, "buf", false).expect("teardown place valid");
    let unified = unify_cross_unit_places(&place_owner, &place_teardown)
        .expect("identical cross-unit places unify");
    let key = unified.canonical_key().to_owned();

    let mut owner_unit = UnitPlaceSummaries::new("owner.c", "sha-owner");
    owner_unit.record_event(
        &key,
        PointerUseEvent {
            unit_label: "owner.c".into(),
            function: "holder_init".into(),
            line: 12,
            kind: PointerUseKind::Store,
            guard: UseGuardContext {
                guard_condition: None,
                thread_context: ThreadContext::SingleThreaded,
            },
            source_digest: "ev-store".into(),
        },
    );

    let mut reader_unit = UnitPlaceSummaries::new("reader.c", "sha-reader");
    reader_unit.record_event(
        &key,
        PointerUseEvent {
            unit_label: "reader.c".into(),
            function: "holder_read".into(),
            line: 25,
            kind: PointerUseKind::Borrow,
            guard: UseGuardContext {
                guard_condition: Some("h->buf != NULL".into()),
                thread_context: ThreadContext::SingleThreaded,
            },
            source_digest: "ev-borrow".into(),
        },
    );

    let mut teardown_unit = UnitPlaceSummaries::new("teardown.c", "sha-teardown");
    teardown_unit.record_event(
        &key,
        PointerUseEvent {
            unit_label: "teardown.c".into(),
            function: "holder_destroy".into(),
            line: 40,
            kind: PointerUseKind::Release,
            guard: UseGuardContext {
                guard_condition: None,
                thread_context: ThreadContext::SingleThreaded,
            },
            source_digest: "ev-release".into(),
        },
    );

    let mut per_unit: BTreeMap<String, BTreeMap<String, PlaceUnitSummaryInput>> = BTreeMap::new();
    for u in [&owner_unit, &reader_unit, &teardown_unit] {
        per_unit.insert(
            u.unit_label.clone(),
            u.places
                .iter()
                .map(|(k, v)| (k.clone(), summary_to_link_input(v)))
                .collect(),
        );
    }

    let closed_units: BTreeSet<String> = ["owner.c", "reader.c", "teardown.c"]
        .into_iter()
        .map(str::to_owned)
        .collect();

    // 1. Disabled (opt-in off) produces empty map (byte-identical routes).
    let off = link_pointer_places(
        &PointerLinkConfig {
            enabled: false,
            runtime_plugins_present: false,
            closed_units: closed_units.clone(),
        },
        &per_unit,
    );
    record_place("disabled", off.get(&key));
    assert!(off.is_empty());

    // 2. Enabled on closed world with 1 storing owner + 1 releaser + 1 borrower -> Discharged.
    let on = link_pointer_places(
        &PointerLinkConfig {
            enabled: true,
            runtime_plugins_present: false,
            closed_units: closed_units.clone(),
        },
        &per_unit,
    );
    record_place("closed units", on.get(&key));
    assert_eq!(
        on.get(&key),
        Some(
            &PointerPlaceLinkVerdict::DischargedSingleOwnerSingleReleaser {
                place_key: key.clone(),
                owner_unit: "owner.c".into(),
                releaser_unit: "teardown.c".into(),
            }
        )
    );

    // 3. Runtime-loaded plugin (`dlopen`) forces Unknown.
    let dlopen = link_pointer_places(
        &PointerLinkConfig {
            enabled: true,
            runtime_plugins_present: true,
            closed_units: closed_units.clone(),
        },
        &per_unit,
    );
    record_place("runtime plugin", dlopen.get(&key));
    assert_eq!(
        dlopen.get(&key),
        Some(&PointerPlaceLinkVerdict::Unknown {
            place_key: key.clone(),
            reason: PointerLinkRefusal::RuntimePluginCanNamePlace,
        })
    );

    // 4. Marking reader.c Open (e.g. PointerCast) forces Unknown.
    reader_unit.mark_open(&key, OpenCause::PointerCast);
    per_unit.insert(
        "reader.c".into(),
        reader_unit
            .places
            .iter()
            .map(|(k, v)| (k.clone(), summary_to_link_input(v)))
            .collect(),
    );
    let opened = link_pointer_places(
        &PointerLinkConfig {
            enabled: true,
            runtime_plugins_present: false,
            closed_units,
        },
        &per_unit,
    );
    record_place("open reader", opened.get(&key));
    assert!(matches!(
        opened.get(&key),
        Some(PointerPlaceLinkVerdict::Unknown {
            reason: PointerLinkRefusal::OpenUnitSummary { unit, .. },
            ..
        }) if unit == "reader.c"
    ));
}

#[test]
fn partial_link_order_independent_across_all_three_unit_permutations() {
    let layout_sha = sample_record_layout("x86_64-pc-linux-gnu").layout_sha256();

    let mut a = PartialLinkObject::default();
    a.rows.insert(
        "caller.c::entry".into(),
        FragmentRow {
            qualified_name: "caller.c::entry".into(),
            base_verdict: Verdict::Safe,
            obligations: vec![WaitingObligation {
                obligation_id: "ob-1".into(),
                symbol: "helper_mid".into(),
                expected_target: "x86_64-pc-linux-gnu".into(),
                expected_signature: "int(void *)".into(),
                expected_layout_sha256: layout_sha.clone(),
                state: ObligationState::Undefined {
                    symbol: "helper_mid".into(),
                },
            }],
        },
    );
    a.undefined.insert("helper_mid".into());

    let mut b = PartialLinkObject::default();
    b.defined.insert(
        "helper_mid".into(),
        DefinedFunctionSymbol {
            symbol: "helper_mid".into(),
            home_unit: "mid.c".into(),
            target: "x86_64-pc-linux-gnu".into(),
            binding: SymbolBinding::External,
            visibility: SymbolVisibility::Default,
            signature: "int(void *)".into(),
            layout_sha256: layout_sha.clone(),
            summary_digest: "sum-mid".into(),
            discharges_obligation: true,
        },
    );

    let mut c = PartialLinkObject::default();
    c.rows.insert(
        "other.c::leaf".into(),
        FragmentRow {
            qualified_name: "other.c::leaf".into(),
            base_verdict: Verdict::Safe,
            obligations: vec![],
        },
    );

    // Partial link before `mid.c` arrives must NOT publish Safe for `caller.c::entry`.
    let ac = PartialLinkObject::merge(&a, &c);
    let waiting = ac.partial_verdict("caller.c::entry");
    verdict_lock::record_running_case("partial link", &format!("{waiting:?}"), Vec::new());
    assert_eq!(waiting, Verdict::Unknown);

    // All 6 merge orders produce the exact same final result.
    let perms = [
        PartialLinkObject::merge(&PartialLinkObject::merge(&a, &b), &c),
        PartialLinkObject::merge(&PartialLinkObject::merge(&a, &c), &b),
        PartialLinkObject::merge(&PartialLinkObject::merge(&b, &a), &c),
        PartialLinkObject::merge(&PartialLinkObject::merge(&b, &c), &a),
        PartialLinkObject::merge(&PartialLinkObject::merge(&c, &a), &b),
        PartialLinkObject::merge(&PartialLinkObject::merge(&c, &b), &a),
    ];
    for p in &perms[1..] {
        assert_eq!(p, &perms[0]);
    }
    let final_verdicts = perms[0].finalize_no_undefined();
    for (row, verdict) in &final_verdicts {
        verdict_lock::record_running_case(row, &format!("{verdict:?}"), Vec::new());
    }
    assert_eq!(final_verdicts["caller.c::entry"], Verdict::Safe);
    assert_eq!(final_verdicts["other.c::leaf"], Verdict::Safe);
}

/// Every linked case's verdict, pinned by
/// `locks/cross_module_pointer_link_e2e.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[]);
    let session = verdict_lock::replay_suite(
        "cross_module_pointer_link_e2e",
        "test",
        "none",
        &contracts_sha,
        &[
            (
                "end_to_end_place_identity_use_summary_and_closed_world_pointer_link",
                end_to_end_place_identity_use_summary_and_closed_world_pointer_link as fn(),
            ),
            (
                "partial_link_order_independent_across_all_three_unit_permutations",
                partial_link_order_independent_across_all_three_unit_permutations as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!(
        "locks/cross_module_pointer_link_e2e.verdicts.lock"
    ));
}
