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

//! Card W45-FB-LIST-FINITENESS-PREMISE: the list-length decision and its
//! mechanical binding to `proof/QCore/ListLengthBound.lean`.

use super::*;

const LEAN: &str = include_str!("../../../../proof/QCore/ListLengthBound.lean");

/// The Lean `decideVectors` rows: gates and code.
fn lean_vectors() -> Vec<(Vec<bool>, String)> {
    let table = LEAN
        .split("def decideVectors : List (List Bool × String) := [")
        .nth(1)
        .expect("table header");
    let table = &table[..table.find("\n]").expect("end of table")];
    table
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("(["))
        .map(|row| {
            let row = row.trim_end_matches(',');
            let row = &row[1..row.len() - 1];
            let close = row.find(']').expect("gates");
            let gates = row[1..close]
                .split(',')
                .map(|cell| match cell.trim() {
                    "true" => true,
                    "false" => false,
                    other => panic!("not a Bool: {other}"),
                })
                .collect();
            let code = row[close + 1..]
                .trim_start_matches([',', ' '])
                .trim_matches('"')
                .to_owned();
            (gates, code)
        })
        .collect()
}

#[test]
fn the_decide_vectors_hold_and_match_the_lean_table() {
    for (gates, code) in LIST_DECIDE_VECTORS {
        assert_eq!(
            decide(&vector_shape(*gates)).map_or("admitted", ListRefusal::code),
            *code,
            "{gates:?}"
        );
    }
    let rust = LIST_DECIDE_VECTORS
        .iter()
        .map(|(gates, code)| (gates.to_vec(), (*code).to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(lean_vectors(), rust);
}

#[test]
fn every_refusal_code_is_the_lean_code() {
    for refusal in [
        ListRefusal::NotAListTraversal,
        ListRefusal::CursorWritten,
        ListRefusal::HeadNotMember,
        ListRefusal::HeadRootNotStable,
        ListRefusal::PremiseNotDeclared,
        ListRefusal::OpaqueControl,
        ListRefusal::LabelInLoop,
        ListRefusal::FrameWritesLinks,
        ListRefusal::FrameWritesHead,
        ListRefusal::FrameIndirectCall,
        ListRefusal::FrameCalleeUndefined,
    ] {
        assert!(
            LEAN.contains(&format!("=> \"{}\"", refusal.code())),
            "{refusal:?} has no Lean code"
        );
    }
}

/// Every shape (all 2048): admitted only when every gate passes, the theorem
/// `an_admitted_shape_meets_the_premises`.
#[test]
fn an_admitted_shape_meets_the_premises() {
    for bits in 0u16..2048 {
        let flag = |n: u16| bits & (1 << n) != 0;
        let gates = [
            flag(0),
            flag(1),
            flag(2),
            flag(3),
            flag(4),
            flag(5),
            flag(6),
            flag(7),
            flag(8),
            flag(9),
            flag(10),
        ];
        let shape = vector_shape(gates);
        let admitted = shape.list_traversal
            && shape.cursor_stable
            && shape.head_member
            && shape.head_root_stable
            && shape.premise_declared
            && !shape.opaque_control
            && !shape.label_in_loop
            && !shape.frame_writes_links
            && !shape.frame_writes_head
            && !shape.frame_indirect_call
            && !shape.frame_callee_undefined;
        assert_eq!(decide(&shape).is_none(), admitted, "{shape:?}");
    }
}

#[test]
fn type_spellings_classify_link_writes() {
    assert!(list_node("struct mk_list"));
    assert!(list_node("const struct cfl_list"));
    assert!(list_pointer("struct mk_list *"));
    assert!(list_pointer("struct cfl_list *const"));
    assert!(!list_pointer("struct mk_list **"));
    assert!(record("struct flb_time"));
    assert!(record("union value"));
    assert!(!record("struct flb_time *"));
    assert!(character("unsigned char"));
    assert!(!character("unsigned char *"));
    assert_eq!(
        pointee_tag("struct flb_config *").as_deref(),
        Some("flb_config")
    );
    assert_eq!(
        pointee_tag("const struct flb_config *").as_deref(),
        Some("flb_config")
    );
    assert_eq!(pointee_tag("struct flb_config **"), None);
}

/// Card RUST-SIDE-CONTRACT-MIGRATION phase 2 (parity): quirin-provider-libc's
/// frame-effect module binds exactly the C library names of the former Rust
/// table `READ_ONLY_LIBRARY` (base 6940d59db), and the builtin stays.
#[test]
fn the_declared_library_is_the_former_table() {
    const FORMER_TABLE: [&str; 8] = [
        "__builtin_expect",
        "memcmp",
        "strcasecmp",
        "strcmp",
        "strlen",
        "strncasecmp",
        "strncmp",
        "strnlen",
    ];
    let library = ReadOnlyLibrary::declared();
    assert_eq!(library.refusal(), None);
    let mut admitted: Vec<&str> = library.callees().iter().map(String::as_str).collect();
    admitted.extend(
        crate::value_identity_builtins::declared()
            .entries()
            .iter()
            .filter(|(_, fact)| fact.result_is_argument == 0 && fact.arity == 2)
            .map(|(name, _)| name.as_str()),
    );
    admitted.sort_unstable();
    assert_eq!(admitted, FORMER_TABLE);
    for name in FORMER_TABLE {
        assert!(library.admits(name), "{name}");
    }
    assert!(!library.admits("memset"));
}

/// The gateway reads the provider's reviewed text: its digest is the one
/// quirin-provider-libc's `contract-inventory.lock` records.
#[test]
fn the_frame_effect_module_is_the_locked_one() {
    let lock: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../providers/quirin-provider-libc/contract-inventory.lock"
    ))
    .unwrap();
    assert_eq!(lock["crate"], "quirin-provider-libc");
    assert_eq!(
        lock["files"][LIBC_FRAME_EFFECTS_MODULE]["sha256"].as_str(),
        Some(qcore_schemas::digest::sha256_hex(LIBC_FRAME_EFFECTS.as_bytes()).as_str())
    );
}

/// A refused module admits no library function, and the refusal reaches the
/// frame's detail; the builtin is not a declaration and stays admitted.
#[test]
fn a_refused_module_admits_no_library_function() {
    let refused = ReadOnlyLibrary::from_modules(&[
        LIBC_FRAME_EFFECTS,
        "module contract;\nextern fn frame_effect_strlen() -> unit\ncontract { ensures normal callee == \"strlen\"; ensures normal object_writes == 0; };\n",
    ]);
    assert_eq!(refused.refusal(), Some("frame-effect-duplicate"));
    assert!(refused.callees().is_empty());
    assert!(!refused.admits("strlen"));
    assert!(refused.admits("__builtin_expect"));
    let local = FrameSummary {
        callees: BTreeSet::from(["strlen".to_owned()]),
        ..FrameSummary::default()
    };
    let frame = compose(&local, &BTreeMap::new(), &refused, false, &[]);
    assert!(frame.library.is_empty());
    assert!(
        frame
            .undefined
            .as_deref()
            .is_some_and(|detail| detail.contains("frame-effect-duplicate")),
        "{:?}",
        frame.undefined
    );
    let frame = compose(
        &local,
        &BTreeMap::new(),
        ReadOnlyLibrary::declared(),
        false,
        &[],
    );
    assert_eq!(frame.library, ["strlen"]);
    assert_eq!(frame.undefined, None);
}

/// The Lean `unlinkCurrentVectors` rows: five gates and expected Bool.
fn lean_unlink_vectors() -> Vec<(Vec<bool>, bool)> {
    let table = LEAN
        .split("def unlinkCurrentVectors : List (List Bool × Bool) := [")
        .nth(1)
        .expect("unlinkCurrentVectors table header");
    let table = &table[..table
        .find("\n]")
        .expect("end of unlinkCurrentVectors table")];
    table
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("(["))
        .map(|row| {
            let row = row.trim_end_matches(',');
            let row = &row[1..row.len() - 1];
            let close = row.find(']').expect("gates");
            let gates = row[1..close]
                .split(',')
                .map(|cell| match cell.trim() {
                    "true" => true,
                    "false" => false,
                    other => panic!("not a Bool: {other}"),
                })
                .collect();
            let expected = match row[close + 1..].trim_start_matches([',', ' ']) {
                "true" => true,
                "false" => false,
                other => panic!("not a Bool: {other}"),
            };
            (gates, expected)
        })
        .collect()
}

/// Card W45-FB-LIST-UNLINK-CURRENT-FRAME: the unlink-current gate vectors
/// match `proof/QCore/ListLengthBound.lean` and cover all 32 gate states.
#[test]
fn the_unlink_current_vectors_hold_and_match_the_lean_table() {
    for (gates, expected) in UNLINK_CURRENT_VECTORS {
        assert_eq!(
            unlink_current_admitted(&unlink_vector_shape(*gates)),
            *expected,
            "{gates:?}"
        );
    }
    let rust = UNLINK_CURRENT_VECTORS
        .iter()
        .map(|(gates, expected)| (gates.to_vec(), *expected))
        .collect::<Vec<_>>();
    assert_eq!(lean_unlink_vectors(), rust);
    for bits in 0u8..32 {
        let flag = |n: u8| bits & (1 << n) != 0;
        let shape = unlink_vector_shape([flag(0), flag(1), flag(2), flag(3), flag(4)]);
        assert_eq!(
            unlink_current_admitted(&shape),
            bits == 0b11111,
            "{shape:?}"
        );
    }
}

/// Card W45-FB-LIST-UNLINK-CURRENT-FRAME: `compose` excuses a checked unlink
/// primitive only for a `_safe` traversal when it runs at most once per
/// iteration and no other call writes links.
#[test]
fn compose_admits_checked_unlink_only_when_safe_and_single() {
    let mut summaries = BTreeMap::new();
    summaries.insert(
        "__mk_list_del".to_owned(),
        FrameSummary {
            link_write: Some("a write to a list pointer `next` (`struct mk_list *`)".into()),
            unlink_role: Some(UnlinkRole::PairHelper),
            ..FrameSummary::default()
        },
    );
    summaries.insert(
        "mk_list_del".to_owned(),
        FrameSummary {
            link_write: Some("a write to a list pointer `prev` (`struct mk_list *`)".into()),
            callees: BTreeSet::from(["__mk_list_del".to_owned()]),
            unlink_role: Some(UnlinkRole::DelegatesToPair("__mk_list_del".to_owned())),
            ..FrameSummary::default()
        },
    );
    let single_unlink = FrameSummary {
        current_node_calls: BTreeSet::from(["mk_list_del".to_owned()]),
        ..FrameSummary::default()
    };
    let library = ReadOnlyLibrary::declared();
    // Safe traversal with a single checked unlink-current call -> admitted.
    let admitted = compose(&single_unlink, &summaries, library, true, &[]);
    assert_eq!(admitted.link_write, None);
    assert_eq!(admitted.functions, ["__mk_list_del", "mk_list_del"]);
    // Non-safe traversal -> refused.
    let non_safe = compose(&single_unlink, &summaries, library, false, &[]);
    assert!(non_safe.link_write.is_some());
    // Repeated sequential unlink on the same iteration -> refused.
    let repeated = FrameSummary {
        current_node_calls: BTreeSet::from(["mk_list_del".to_owned()]),
        sequential_current_node_pairs: BTreeSet::from([(
            "mk_list_del".to_owned(),
            "mk_list_del".to_owned(),
        )]),
        ..FrameSummary::default()
    };
    assert!(
        compose(&repeated, &summaries, library, true, &[])
            .link_write
            .is_some()
    );
    // Unlinking current node AND another node (`mk_list_del` in `callees`) -> refused.
    let with_other_unlink = FrameSummary {
        current_node_calls: BTreeSet::from(["mk_list_del".to_owned()]),
        callees: BTreeSet::from(["mk_list_del".to_owned()]),
        ..FrameSummary::default()
    };
    assert!(
        compose(&with_other_unlink, &summaries, library, true, &[])
            .link_write
            .is_some()
    );
}

/// Card W45-FB-LIST-HEAD-MEMBER-CHAIN: `compose` refuses a multi-hop head
/// when the loop or any transitive callee writes or addresses an intermediate
/// pointer field or performs an indirect write to an intermediate pointer type.
#[test]
fn compose_checks_intermediate_head_pointer_fields() {
    let intermediates = vec![
        IntermediatePointer {
            owner_tag: "chunk".to_owned(),
            field: "in".to_owned(),
            pointer_type: "struct input *".to_owned(),
        },
        IntermediatePointer {
            owner_tag: "input".to_owned(),
            field: "config".to_owned(),
            pointer_type: "struct config *".to_owned(),
        },
    ];
    let library = ReadOnlyLibrary::declared();

    // Unrelated field write -> admitted.
    let unrelated = FrameSummary {
        written_ptr_fields: BTreeMap::from([(
            "other".to_owned(),
            "a write to pointer field `other` (`struct other *`)".to_owned(),
        )]),
        ..FrameSummary::default()
    };
    assert_eq!(
        compose(&unrelated, &BTreeMap::new(), library, false, &intermediates).head_write,
        None
    );

    // Direct write to intermediate field `in` in the loop -> refused.
    let direct_write = FrameSummary {
        written_ptr_fields: BTreeMap::from([(
            "in".to_owned(),
            "a write to pointer field `in` (`struct input *`)".to_owned(),
        )]),
        ..FrameSummary::default()
    };
    assert!(
        compose(
            &direct_write,
            &BTreeMap::new(),
            library,
            false,
            &intermediates
        )
        .head_write
        .as_deref()
        .is_some_and(|w| w.contains("`in`") && w.contains("in the loop"))
    );

    // Address-of intermediate field `config` in a callee -> refused.
    let mut summaries = BTreeMap::new();
    summaries.insert(
        "take_cfg".to_owned(),
        FrameSummary {
            addressed_ptr_fields: BTreeMap::from([(
                "config".to_owned(),
                "taking the address of pointer field `config` (`struct config *`)".to_owned(),
            )]),
            ..FrameSummary::default()
        },
    );
    let caller = FrameSummary {
        callees: BTreeSet::from(["take_cfg".to_owned()]),
        ..FrameSummary::default()
    };
    assert!(
        compose(&caller, &summaries, library, false, &intermediates)
            .head_write
            .as_deref()
            .is_some_and(|w| w.contains("`config`") && w.contains("`take_cfg`"))
    );

    // Indirect write `*pp = ...` of matching pointer type `struct config *` -> refused.
    let indirect = FrameSummary {
        written_ptr_types: BTreeMap::from([(
            "struct config *".to_owned(),
            "an indirect write to a pointer of type `struct config *`".to_owned(),
        )]),
        ..FrameSummary::default()
    };
    assert!(
        compose(&indirect, &BTreeMap::new(), library, false, &intermediates)
            .head_write
            .is_some()
    );
    // Same indirect write on a single-hop head `&config->outputs` (no intermediates) -> admitted.
    assert_eq!(
        compose(&indirect, &BTreeMap::new(), library, false, &[]).head_write,
        None
    );
}

/// Card W45-FB-LIST-EXTERNAL-CALLEE-FRAMES: cross-unit composition resolves
/// unique external summaries bottom-up, terminates on cycles, propagates link
/// / head / opaque / indirect-call effects, and refuses unread, ambiguous, or
/// interposable external callees fail-closed.
#[test]
fn compose_with_external_frames_handles_chains_cycles_and_refusals() {
    let library = ReadOnlyLibrary::declared();
    let local = FrameSummary {
        callees: BTreeSet::from(["ext_b".to_owned()]),
        ..FrameSummary::default()
    };

    // Without external summaries -> refused undefined.
    let missing = compose_with_external_frames(
        &local,
        &BTreeMap::new(),
        library,
        false,
        &[],
        &ExternalFrameSummaries::new(),
    );
    assert!(missing.undefined.is_some());

    // Transitive chain A -> ext_b -> ext_c (clean) -> admitted.
    let mut unit_b = ExternalFrameSummaries::new();
    unit_b.insert_unique(
        "ext_b".to_owned(),
        FrameSummary {
            callees: BTreeSet::from(["ext_c".to_owned()]),
            ..FrameSummary::default()
        },
    );
    let mut unit_c = ExternalFrameSummaries::new();
    unit_c.insert_unique("ext_c".to_owned(), FrameSummary::default());
    let mut merged = unit_b.clone();
    merged.merge(&unit_c);
    let clean =
        compose_with_external_frames(&local, &BTreeMap::new(), library, false, &[], &merged);
    assert_eq!(clean.undefined, None);
    assert_eq!(clean.link_write, None);
    assert_eq!(clean.functions, ["ext_b", "ext_c"]);

    // Duplicate definition across units -> merged as Ambiguous -> refused.
    let mut unit_b2 = ExternalFrameSummaries::new();
    unit_b2.insert_unique("ext_b".to_owned(), FrameSummary::default());
    let mut dup = unit_b.clone();
    dup.merge(&unit_b2);
    assert!(matches!(
        dup.get("ext_b"),
        Some(ExternalFrameEntry::Ambiguous(_))
    ));
    let refused_dup =
        compose_with_external_frames(&local, &BTreeMap::new(), library, false, &[], &dup);
    assert!(refused_dup.undefined.is_some());

    // Interposable external definition -> refused.
    let mut weak = ExternalFrameSummaries::new();
    weak.insert_interposable("ext_b".to_owned(), "`ext_b` is weak".to_owned());
    let refused_weak =
        compose_with_external_frames(&local, &BTreeMap::new(), library, false, &[], &weak);
    assert!(
        refused_weak
            .undefined
            .as_deref()
            .is_some_and(|d| d.contains("weak"))
    );

    // Clean cross-unit cycle ext_b <-> ext_c terminates and admits.
    let mut clean_cycle = ExternalFrameSummaries::new();
    clean_cycle.insert_unique(
        "ext_b".to_owned(),
        FrameSummary {
            callees: BTreeSet::from(["ext_c".to_owned()]),
            ..FrameSummary::default()
        },
    );
    clean_cycle.insert_unique(
        "ext_c".to_owned(),
        FrameSummary {
            callees: BTreeSet::from(["ext_b".to_owned()]),
            ..FrameSummary::default()
        },
    );
    let cyc =
        compose_with_external_frames(&local, &BTreeMap::new(), library, false, &[], &clean_cycle);
    assert_eq!(cyc.undefined, None);
    assert_eq!(cyc.link_write, None);
    assert_eq!(cyc.functions, ["ext_b", "ext_c"]);

    // Dirty cross-unit cycle where ext_c writes links -> terminates and refuses.
    let mut dirty_cycle = ExternalFrameSummaries::new();
    dirty_cycle.insert_unique(
        "ext_b".to_owned(),
        FrameSummary {
            callees: BTreeSet::from(["ext_c".to_owned()]),
            ..FrameSummary::default()
        },
    );
    dirty_cycle.insert_unique(
        "ext_c".to_owned(),
        FrameSummary {
            link_write: Some("a write to a list pointer `next` (`struct mk_list *`)".to_owned()),
            callees: BTreeSet::from(["ext_b".to_owned()]),
            ..FrameSummary::default()
        },
    );
    let dirty =
        compose_with_external_frames(&local, &BTreeMap::new(), library, false, &[], &dirty_cycle);
    assert!(
        dirty
            .link_write
            .as_deref()
            .is_some_and(|w| w.contains("`ext_c`"))
    );
}
