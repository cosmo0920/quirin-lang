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

//! Integration tests for card **CROSS-MODULE-POINTER-LINK**
//! (`qcore_c_gateway::pointer_place_link`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeSet;

use qcore_c_gateway::pointer_place_identity::{
    CompleteRecordLayout, FieldPathStep, GlobalLinkage, GlobalPlaceEvidence, PointerPlaceIdentity,
    RecordFieldPlaceEvidence, RecordKind, RelocationKind, UnitRecordLayouts, match_global_place,
    match_record_field_place,
};
use qcore_c_gateway::pointer_place_link::{
    LinkPointerPlaceConfig, PointerPlaceLinkDecision, PointerPlaceLinkRefusal,
    is_general_purpose_record, link_pointer_place_opt, link_pointer_places,
};
use qcore_c_gateway::pointer_place_summary::{
    GuardContext, PlaceUseKind, PlaceUseSite, SummaryOpenCause, ThreadContext,
    UnitPointerPlaceSummary,
};
use qcore_schemas::verdict::Verdict;

const TARGET: &str = "x86_64-unknown-linux-gnu";
const CONFIG_ID: &str = "cfg-default";

/// Links the place, and reports the case to the lock replay.
fn link_pointer_place(
    config: &LinkPointerPlaceConfig,
    place: &PointerPlaceIdentity,
    summaries: &[UnitPointerPlaceSummary],
) -> PointerPlaceLinkDecision {
    let decision =
        qcore_c_gateway::pointer_place_link::link_pointer_place(config, place, summaries);
    verdict_lock::record_running_case(
        &format!("{config:#?}\n{place:#?}\n{summaries:#?}"),
        &format!("{:?}", decision.verdict),
        decision
            .refusal()
            .map(|refusal| format!("{refusal:?}"))
            .into_iter()
            .collect(),
    );
    decision
}

fn make_record_place(record_tag: &str, field_name: &str) -> PointerPlaceIdentity {
    let mut layouts = UnitRecordLayouts::new();
    let layout_text = format!("0 | {record_tag}\n0 |   void * {field_name}\n[sizeof=8, align=8]");
    layouts.insert_complete(CompleteRecordLayout::from_canonical_text(
        record_tag,
        RecordKind::Struct,
        false,
        layout_text,
        8,
        8,
        BTreeSet::new(),
    ));
    let ev = |unit: &str| RecordFieldPlaceEvidence {
        unit_id: unit.to_owned(),
        target: TARGET.to_owned(),
        config_id: CONFIG_ID.to_owned(),
        record_tag: record_tag.to_owned(),
        field_path: vec![FieldPathStep {
            field_name: field_name.to_owned(),
            enclosing_record_tag: record_tag.to_owned(),
            offset_bytes: 0,
            size_bytes: 8,
            canonical_type: "void *".to_owned(),
            is_bitfield: false,
            via_record_cast: false,
        }],
        layouts: layouts.clone(),
    };
    match_record_field_place(&ev("owner.c"), &ev("reader.c"))
        .expect("matching record field place should succeed")
}

fn make_global_place(symbol: &str) -> PointerPlaceIdentity {
    let ev = |unit: &str| GlobalPlaceEvidence {
        unit_id: unit.to_owned(),
        symbol: symbol.to_owned(),
        home_unit: "home.c".to_owned(),
        target: TARGET.to_owned(),
        config_id: CONFIG_ID.to_owned(),
        canonical_type: "void *".to_owned(),
        size_bytes: 8,
        linkage: GlobalLinkage::ExternalStrong,
        external_definition_count: 1,
        relocation: RelocationKind::StaticLinked,
        referenced_records: BTreeSet::new(),
        layouts: UnitRecordLayouts::new(),
    };
    match_global_place(&ev("home.c"), &ev("reader.c"))
        .expect("matching global place should succeed")
}

fn use_site(
    function: &str,
    line: u32,
    kind: PlaceUseKind,
    guard: GuardContext,
    thread: ThreadContext,
) -> PlaceUseSite {
    PlaceUseSite {
        function: function.to_owned(),
        line,
        kind,
        guard,
        thread,
        source_digest: format!("sha256-{function}-{line}"),
    }
}

fn make_unit(unit_id: &str) -> UnitPointerPlaceSummary {
    UnitPointerPlaceSummary::new(unit_id, TARGET, CONFIG_ID)
}

fn owner_summary(
    unit_id: &str,
    place: &PointerPlaceIdentity,
    guard: GuardContext,
    thread: ThreadContext,
) -> UnitPointerPlaceSummary {
    let mut s = make_unit(unit_id);
    s.record_use(
        place.clone(),
        use_site("init_field", 10, PlaceUseKind::Store, guard.clone(), thread),
    );
    s.record_use(
        place.clone(),
        use_site("free_field", 42, PlaceUseKind::Release, guard, thread),
    );
    s
}

fn reader_summary(
    unit_id: &str,
    place: &PointerPlaceIdentity,
    guard: GuardContext,
    thread: ThreadContext,
) -> UnitPointerPlaceSummary {
    let mut s = make_unit(unit_id);
    s.record_use(
        place.clone(),
        use_site(
            "inspect_field",
            20,
            PlaceUseKind::Read,
            guard.clone(),
            thread,
        ),
    );
    s.record_use(
        place.clone(),
        use_site("borrow_field", 28, PlaceUseKind::Borrow, guard, thread),
    );
    s
}

#[test]
fn opt_in_off_is_byte_identical_noop() {
    let place = make_record_place("struct rd_kafka_broker_s", "rkb_logname");
    let owner = owner_summary(
        "rdkafka_broker.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let reader = reader_summary(
        "rdkafka_log.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let summaries = vec![owner, reader];

    let cfg = LinkPointerPlaceConfig {
        enabled: false,
        has_runtime_plugins: false,
        closed_units: ["rdkafka_broker.c", "rdkafka_log.c"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        extra_general_purpose_records: BTreeSet::new(),
    };

    assert!(link_pointer_places(&cfg, std::slice::from_ref(&place), &summaries).is_empty());
    assert_eq!(link_pointer_place_opt(&cfg, &place, &summaries), None);

    let decision = link_pointer_place(&cfg, &place, &summaries);
    assert!(decision.is_unknown());
    assert_eq!(decision.verdict, Verdict::Unknown);
    assert_eq!(
        decision.refusal(),
        Some(&PointerPlaceLinkRefusal::OptInDisabled)
    );
}

#[test]
fn single_owner_with_cross_unit_readers_discharges_safe() {
    let place = make_record_place("struct rd_kafka_broker_s", "rkb_logname");
    let owner = owner_summary(
        "rdkafka_broker.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let reader_a = reader_summary(
        "rdkafka_log.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let reader_b = reader_summary(
        "rdkafka_stats.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let unrelated = make_unit("rdkafka_misc.c");

    let cfg = LinkPointerPlaceConfig::enabled_closed_world([
        "rdkafka_broker.c",
        "rdkafka_log.c",
        "rdkafka_stats.c",
        "rdkafka_misc.c",
    ]);
    let decision = link_pointer_place(&cfg, &place, &[owner, reader_a, reader_b, unrelated]);

    assert!(decision.is_safe());
    assert_eq!(decision.verdict, Verdict::Safe);
    assert_eq!(decision.owner_unit.as_deref(), Some("rdkafka_broker.c"));
    assert_eq!(
        decision.reader_units,
        ["rdkafka_log.c", "rdkafka_stats.c"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert_eq!(decision.refusal(), None);
}

#[test]
fn single_owner_with_guarded_worker_readers_discharges_safe() {
    let place = make_record_place("struct rd_kafka_msgbatch_s", "rktp");
    let owner = owner_summary(
        "rdkafka_msg.c",
        &place,
        GuardContext::guarded(["rkb_lock"]),
        ThreadContext::Worker,
    );
    let reader = reader_summary(
        "rdkafka_broker.c",
        &place,
        GuardContext::guarded(["rkb_lock", "extra_lock"]),
        ThreadContext::Worker,
    );

    let cfg = LinkPointerPlaceConfig::enabled_closed_world(["rdkafka_msg.c", "rdkafka_broker.c"]);
    let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
    assert!(decision.is_safe());
    assert_eq!(decision.verdict, Verdict::Safe);
    assert_eq!(decision.owner_unit.as_deref(), Some("rdkafka_msg.c"));
}

#[test]
fn open_unit_and_unit_wide_open_stay_unknown() {
    let place = make_record_place("struct flb_chunk", "buf");
    let owner = owner_summary(
        "flb_chunk.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let mut open_place = reader_summary(
        "flb_out.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    open_place.mark_place_open(place.clone(), SummaryOpenCause::RecordCast);

    let cfg = LinkPointerPlaceConfig::enabled_closed_world(["flb_chunk.c", "flb_out.c"]);
    let decision = link_pointer_place(&cfg, &place, &[owner.clone(), open_place]);
    assert!(decision.is_unknown());
    assert_eq!(
        decision.refusal(),
        Some(&PointerPlaceLinkRefusal::OpenUnitSummary {
            unit_id: "flb_out.c".to_owned(),
            causes: vec![SummaryOpenCause::RecordCast],
        })
    );

    let mut asm_unit = make_unit("flb_asm.c");
    asm_unit.mark_unit_open(SummaryOpenCause::InlineAsm);
    let cfg_asm = LinkPointerPlaceConfig::enabled_closed_world(["flb_chunk.c", "flb_asm.c"]);
    let decision_asm = link_pointer_place(&cfg_asm, &place, &[owner, asm_unit]);
    assert!(decision_asm.is_unknown());
    assert_eq!(
        decision_asm.refusal(),
        Some(&PointerPlaceLinkRefusal::OpenUnitSummary {
            unit_id: "flb_asm.c".to_owned(),
            causes: vec![SummaryOpenCause::InlineAsm],
        })
    );
}

#[test]
fn missing_unit_stays_unknown() {
    let place = make_record_place("struct flb_chunk", "buf");
    let owner = owner_summary(
        "flb_chunk.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let cfg =
        LinkPointerPlaceConfig::enabled_closed_world(["flb_chunk.c", "z_missing.c", "a_missing.c"]);
    let decision = link_pointer_place(&cfg, &place, &[owner]);
    assert!(decision.is_unknown());
    assert_eq!(
        decision.refusal(),
        Some(&PointerPlaceLinkRefusal::MissingUnitsInClosedSet {
            missing_units: vec!["a_missing.c".to_owned(), "z_missing.c".to_owned()],
        })
    );
}

#[test]
fn runtime_plugin_stays_unknown() {
    let place = make_record_place("struct flb_chunk", "buf");
    let owner = owner_summary(
        "flb_chunk.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let reader = reader_summary(
        "flb_out.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let mut cfg = LinkPointerPlaceConfig::enabled_closed_world(["flb_chunk.c", "flb_out.c"]);
    cfg.has_runtime_plugins = true;

    let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
    assert!(decision.is_unknown());
    assert_eq!(
        decision.refusal(),
        Some(&PointerPlaceLinkRefusal::RuntimePluginCanNamePlace)
    );
}

#[test]
fn general_purpose_records_refused_fail_closed() {
    let cases = [
        ("struct mk_ptr_t", "data"),
        ("struct rd_chariov_s", "ptr"),
        ("struct mk_list", "next"),
        ("struct cfl_list", "next"),
        ("struct list_head", "prev"),
        ("struct iovec", "iov_base"),
    ];
    for (tag, field) in cases {
        let place = make_record_place(tag, field);
        assert!(is_general_purpose_record(&place, &BTreeSet::new()));
        let owner = owner_summary(
            "owner.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let reader = reader_summary(
            "reader.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        );
        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "reader.c"]);
        let decision = link_pointer_place(&cfg, &place, &[owner, reader]);
        assert!(decision.is_unknown());
        assert_eq!(
            decision.refusal(),
            Some(&PointerPlaceLinkRefusal::GeneralPurposeRecordRefused {
                record_tag: tag.to_owned(),
                field_path: field.to_owned(),
            })
        );
    }
}

#[test]
fn cross_unit_conflicting_release_and_store_stay_unknown_never_unsafe() {
    let place = make_record_place("struct flb_task", "payload");
    let mut storer = make_unit("producer.c");
    storer.record_use(
        place.clone(),
        use_site(
            "make_task",
            12,
            PlaceUseKind::Store,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        ),
    );
    let mut releaser = make_unit("consumer.c");
    releaser.record_use(
        place.clone(),
        use_site(
            "destroy_task",
            33,
            PlaceUseKind::Release,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        ),
    );

    let cfg = LinkPointerPlaceConfig::enabled_closed_world(["producer.c", "consumer.c"]);
    let rel_decision = link_pointer_place(&cfg, &place, &[storer, releaser]);
    assert!(rel_decision.is_unknown());
    assert_ne!(rel_decision.verdict, Verdict::Unsafe);
    assert_eq!(
        rel_decision.refusal(),
        Some(&PointerPlaceLinkRefusal::CrossUnitRelease {
            owner_unit: "producer.c".to_owned(),
            releasing_units: vec!["consumer.c".to_owned()],
        })
    );

    let owner = owner_summary(
        "owner.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let mut writer2 = make_unit("writer2.c");
    writer2.record_use(
        place.clone(),
        use_site(
            "overwrite",
            15,
            PlaceUseKind::Store,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        ),
    );
    let cfg_store = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "writer2.c"]);
    let store_decision = link_pointer_place(&cfg_store, &place, &[owner, writer2]);
    assert!(store_decision.is_unknown());
    assert_ne!(store_decision.verdict, Verdict::Unsafe);
    assert_eq!(
        store_decision.refusal(),
        Some(&PointerPlaceLinkRefusal::MultipleStoringUnits {
            units: vec!["owner.c".to_owned(), "writer2.c".to_owned()],
        })
    );
}

#[test]
fn digest_tamper_escape_global_and_unguarded_worker_stay_unknown() {
    let place = make_record_place("struct flb_chunk", "buf");

    // Tampered digest.
    let mut tampered = owner_summary(
        "owner.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    tampered.summary_digest = "0000deadbeef".to_owned();
    let cfg_one = LinkPointerPlaceConfig::enabled_closed_world(["owner.c"]);
    assert_eq!(
        link_pointer_place(&cfg_one, &place, &[tampered]).refusal(),
        Some(&PointerPlaceLinkRefusal::DigestVerificationFailed {
            unit_id: "owner.c".to_owned(),
        })
    );

    // Escape.
    let owner = owner_summary(
        "owner.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let mut escaper = make_unit("escaper.c");
    escaper.record_use(
        place.clone(),
        use_site(
            "leak_ptr",
            99,
            PlaceUseKind::Escape,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        ),
    );
    let cfg_two = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "escaper.c"]);
    assert_eq!(
        link_pointer_place(&cfg_two, &place, &[owner.clone(), escaper]).refusal(),
        Some(&PointerPlaceLinkRefusal::PlaceEscapes {
            units: vec!["escaper.c".to_owned()],
        })
    );

    // Unguarded worker access.
    let worker = reader_summary(
        "worker.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::Worker,
    );
    let cfg_worker = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "worker.c"]);
    assert!(matches!(
        link_pointer_place(&cfg_worker, &place, &[owner, worker]).refusal(),
        Some(PointerPlaceLinkRefusal::UnguardedConcurrentAccess { .. })
    ));

    // Global place outside first slice.
    let global = make_global_place("g_shared_ctx");
    let home = owner_summary(
        "home.c",
        &global,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );
    let cfg_global = LinkPointerPlaceConfig::enabled_closed_world(["home.c"]);
    assert_eq!(
        link_pointer_place(&cfg_global, &global, &[home]).refusal(),
        Some(&PointerPlaceLinkRefusal::UnsupportedPlaceKind {
            kind: "global".to_owned(),
        })
    );
}

#[test]
fn monotonicity_adding_unit_never_promotes_unknown_to_safe() {
    let place = make_record_place("struct flb_chunk", "buf");
    let owner = owner_summary(
        "owner.c",
        &place,
        GuardContext::Unguarded,
        ThreadContext::MainInit,
    );

    let extra_candidates = [
        make_unit("extra_empty.c"),
        reader_summary(
            "extra_reader.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        ),
        owner_summary(
            "extra_owner.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::MainInit,
        ),
        {
            let mut open = make_unit("extra_open.c");
            open.mark_unit_open(SummaryOpenCause::IndirectCall);
            open
        },
    ];

    let mut unknown_cases: Vec<(&str, LinkPointerPlaceConfig, Vec<UnitPointerPlaceSummary>)> =
        Vec::new();

    {
        let mut cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c"]);
        cfg.has_runtime_plugins = true;
        unknown_cases.push(("runtime_plugins", cfg, vec![owner.clone()]));
    }
    {
        let mut bad = make_unit("bad.c");
        bad.mark_place_open(place.clone(), SummaryOpenCause::UnreadableMacro);
        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "bad.c"]);
        unknown_cases.push(("open_unit", cfg, vec![owner.clone(), bad]));
    }
    {
        let mut second_store = make_unit("second_store.c");
        second_store.record_use(
            place.clone(),
            use_site(
                "store2",
                5,
                PlaceUseKind::Store,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );
        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "second_store.c"]);
        unknown_cases.push(("conflicting_store", cfg, vec![owner.clone(), second_store]));
    }
    {
        let mut second_rel = make_unit("second_rel.c");
        second_rel.record_use(
            place.clone(),
            use_site(
                "rel2",
                7,
                PlaceUseKind::Release,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );
        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "second_rel.c"]);
        unknown_cases.push(("cross_unit_release", cfg, vec![owner.clone(), second_rel]));
    }
    {
        let mut esc = make_unit("esc.c");
        esc.record_use(
            place.clone(),
            use_site(
                "esc",
                9,
                PlaceUseKind::Escape,
                GuardContext::Unguarded,
                ThreadContext::MainInit,
            ),
        );
        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "esc.c"]);
        unknown_cases.push(("escape", cfg, vec![owner.clone(), esc]));
    }
    {
        let worker = reader_summary(
            "worker.c",
            &place,
            GuardContext::Unguarded,
            ThreadContext::Worker,
        );
        let cfg = LinkPointerPlaceConfig::enabled_closed_world(["owner.c", "worker.c"]);
        unknown_cases.push(("unguarded_worker", cfg, vec![owner.clone(), worker]));
    }

    for (label, base_cfg, base_summaries) in unknown_cases {
        let before = link_pointer_place(&base_cfg, &place, &base_summaries);
        assert!(before.is_unknown(), "base `{label}` must be Unknown");

        for extra in &extra_candidates {
            let mut next_cfg = base_cfg.clone();
            next_cfg.closed_units.insert(extra.unit_id.clone());
            let mut next_summaries = base_summaries.clone();
            next_summaries.push(extra.clone());

            let after = link_pointer_place(&next_cfg, &place, &next_summaries);
            assert!(
                after.is_unknown(),
                "monotonicity violated for `{label}` after adding `{}`: {:?}",
                extra.unit_id,
                after
            );
            assert_ne!(after.verdict, Verdict::Unsafe);
        }
    }
}

/// Every case above, replayed and pinned by `locks/pointer_place_link.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(true) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "pointer_place_link",
        "place",
        "none",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "opt_in_off_is_byte_identical_noop",
                opt_in_off_is_byte_identical_noop as fn(),
            ),
            (
                "single_owner_with_cross_unit_readers_discharges_safe",
                single_owner_with_cross_unit_readers_discharges_safe as fn(),
            ),
            (
                "single_owner_with_guarded_worker_readers_discharges_safe",
                single_owner_with_guarded_worker_readers_discharges_safe as fn(),
            ),
            (
                "open_unit_and_unit_wide_open_stay_unknown",
                open_unit_and_unit_wide_open_stay_unknown as fn(),
            ),
            (
                "missing_unit_stays_unknown",
                missing_unit_stays_unknown as fn(),
            ),
            (
                "runtime_plugin_stays_unknown",
                runtime_plugin_stays_unknown as fn(),
            ),
            (
                "general_purpose_records_refused_fail_closed",
                general_purpose_records_refused_fail_closed as fn(),
            ),
            (
                "cross_unit_conflicting_release_and_store_stay_unknown_never_unsafe",
                cross_unit_conflicting_release_and_store_stay_unknown_never_unsafe as fn(),
            ),
            (
                "digest_tamper_escape_global_and_unguarded_worker_stay_unknown",
                digest_tamper_escape_global_and_unguarded_worker_stay_unknown as fn(),
            ),
            (
                "monotonicity_adding_unit_never_promotes_unknown_to_safe",
                monotonicity_adding_unit_never_promotes_unknown_to_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/pointer_place_link.verdicts.lock"));
}
