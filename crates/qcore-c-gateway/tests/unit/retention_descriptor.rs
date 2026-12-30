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

//! Unit tests of card FQ-34 (`OPENSSL-DESCRIPTOR-RETENTION`, rule 12t): the
//! descriptor actual's reading and rule 12t's table over its classes, bound
//! to `QCore.RetentionDescriptor` by `retention_descriptor.vectors.json`.

use super::*;
use crate::decision_vectors;

const ACTUALS: [DescriptorActual; 5] = [
    DescriptorActual::CallerFormal,
    DescriptorActual::Tracked,
    DescriptorActual::Untracked,
    DescriptorActual::Constant,
    DescriptorActual::Other,
];

const HOLDERS: [HolderClass; 5] = [
    HolderClass::Frame,
    HolderClass::Tracked,
    HolderClass::Global,
    HolderClass::Foreign,
    HolderClass::Path,
];

fn actual_name(actual: DescriptorActual) -> &'static str {
    match actual {
        DescriptorActual::CallerFormal => "callerFormal",
        DescriptorActual::Tracked => "tracked",
        DescriptorActual::Untracked => "untracked",
        DescriptorActual::Constant => "constant",
        DescriptorActual::Other => "other",
    }
}

fn holder_name(holder: HolderClass) -> &'static str {
    match holder {
        HolderClass::Frame => "frame",
        HolderClass::Tracked => "tracked",
        HolderClass::Global => "global",
        HolderClass::Foreign => "foreign",
        HolderClass::Path => "path",
    }
}

fn outcome_name(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Outlives => "outlives",
        Outcome::Record => "record",
        Outcome::Undecided => "undecided",
    }
}

fn parse_actual(name: &str) -> DescriptorActual {
    ACTUALS
        .into_iter()
        .find(|actual| actual_name(*actual) == name)
        .unwrap_or_else(|| panic!("unknown AClass `{name}`"))
}

fn parse_holder(name: &str) -> HolderClass {
    HOLDERS
        .into_iter()
        .find(|holder| holder_name(*holder) == name)
        .unwrap_or_else(|| panic!("unknown Holding `{name}`"))
}

/// Single-source decision vectors (`retention_descriptor.vectors.json`),
/// the same rows `QCore.Vectors.RetentionDescriptorVectors` decides.
#[test]
fn decision_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/retention_descriptor.vectors.json"
    ));
    let mut harness = vf.harness();
    let actuals = harness.assert_table(
        "decision",
        |row| {
            let actual = parse_actual(row.str("actual"));
            let holder = parse_holder(row.str("holder"));
            (
                actual_name(actual),
                holder_name(holder),
                outcome_name(decide_class(actual, holder)),
            )
        },
        |row| (row.str("actual"), row.str("holder"), row.expected_str()),
    );
    let expected_pairs: Vec<(&str, &str)> = ACTUALS
        .into_iter()
        .flat_map(|a| {
            HOLDERS
                .into_iter()
                .map(move |h| (actual_name(a), holder_name(h)))
        })
        .collect();
    let observed_pairs: Vec<(&str, &str)> = actuals.iter().map(|&(a, h, _)| (a, h)).collect();
    assert_eq!(observed_pairs, expected_pairs);
    harness.finish();
}

/// A descriptor constant, `0` included, is never read as "no object" or as
/// static storage: it is undecided in every holder.
#[test]
fn a_descriptor_constant_is_undecided_in_every_holder() {
    for holder in HOLDERS {
        assert_eq!(
            decide_class(DescriptorActual::Constant, holder),
            Outcome::Undecided
        );
    }
    for words in [&["0"][..], &["-", "1"], &["3"], &["0x10"]] {
        assert_eq!(classify(words, false, false), DescriptorActual::Constant);
        assert_eq!(descriptor_name(words), None);
    }
}

/// Only a plain identifier is read as a name; the literal placeholder, a
/// predefined identifier, a member, arithmetic and a cast are not.
#[test]
fn only_a_plain_identifier_is_a_descriptor_name() {
    assert_eq!(descriptor_name(&["fd"]), Some("fd"));
    assert_eq!(descriptor_name(&["_fd2"]), Some("_fd2"));
    for words in [
        &["__qcore_literal__"][..],
        &["__func__"],
        &["c", "->", "fd"],
        &["fd", "+", "1"],
        &["(", "int", ")", "fd"],
        &["&", "fd"],
        &["get_fd", "(", ")"],
    ] {
        assert_eq!(descriptor_name(words), None, "{words:?}");
        assert_eq!(classify(words, true, true), DescriptorActual::Other);
    }
    assert_eq!(
        classify(&["fd"], true, false),
        DescriptorActual::CallerFormal
    );
    assert_eq!(classify(&["fd"], false, true), DescriptorActual::Tracked);
    assert_eq!(classify(&["fd"], false, false), DescriptorActual::Untracked);
}

/// No descriptor actual is ever `Static` or `Nothing`, so the program
/// lifetime holder never holds one.
#[test]
fn the_global_holder_never_holds_a_descriptor() {
    for actual in ACTUALS {
        assert!(!matches!(
            actual.retained(),
            Retained::Static | Retained::Nothing
        ));
        assert_eq!(
            decide_class(actual, HolderClass::Global),
            Outcome::Undecided
        );
    }
}

/// Card RETAINING-CALL-DESCRIPTOR-BORROW: every tracked descriptor passed as an
/// argument of a retaining call must sit at a declared `Borrowed` position.
#[test]
fn descriptor_arguments_borrowed_enforces_borrowed_mode() {
    use qcore_schemas::contract::ResourceParameterMode as Mode;
    use std::collections::BTreeSet;

    let descriptors = BTreeSet::from(["fd".to_owned(), "fd2".to_owned()]);
    let is_desc = |name: &str| descriptors.contains(name);
    let args = vec![Some("loop".to_owned()), Some("fd".to_owned()), None];

    assert!(descriptor_arguments_borrowed(
        &args,
        &[Mode::Borrowed, Mode::Borrowed, Mode::Borrowed],
        is_desc,
    ));

    for non_borrowed in [
        Mode::Owned { nullable: false },
        Mode::Consumed { nullable: false },
        Mode::Released { nullable: false },
        Mode::ReleasedIfHeap { nullable: false },
        Mode::Out { nullable: false },
        Mode::Stored {
            owner_parameter: 0,
            nullable: false,
        },
        Mode::Removed {
            owner_parameter: 0,
            nullable: false,
        },
    ] {
        assert!(
            !descriptor_arguments_borrowed(
                &args,
                &[Mode::Borrowed, non_borrowed, Mode::Borrowed],
                is_desc,
            ),
            "non-borrowed mode {non_borrowed:?} must be refused"
        );
    }

    // Variadic tail (beyond declared parameters) is refused fail-closed.
    assert!(!descriptor_arguments_borrowed(
        &[Some("loop".to_owned()), Some("fd".to_owned())],
        &[Mode::Borrowed],
        is_desc,
    ));

    // A second tracked descriptor at a non-borrowed position refuses even when
    // the first tracked descriptor is borrowed.
    assert!(!descriptor_arguments_borrowed(
        &[Some("fd".to_owned()), Some("fd2".to_owned())],
        &[Mode::Borrowed, Mode::Consumed { nullable: false }],
        is_desc,
    ));
}

/// Card RETAINING-CALL-DESCRIPTOR-BORROW: `guard_callee_name` resolves a minted
/// retaining name only when the callee is declared, has a retaining contract,
/// and all tracked descriptor arguments are borrowed.
#[test]
fn guard_callee_name_resolves_only_declared_retaining_borrowed() {
    assert_eq!(
        guard_callee_name("write", |_| false, |_| true, false),
        "write"
    );
    assert_eq!(
        guard_callee_name("qcore_retained__mk_event_add", |_| true, |_| true, true),
        "mk_event_add"
    );
    // Undeclared / derived retaining summary keeps minted name.
    assert_eq!(
        guard_callee_name("qcore_retained__derived_fn", |_| true, |_| false, true),
        "qcore_retained__derived_fn"
    );
    // Missing retaining contract keeps minted name.
    assert_eq!(
        guard_callee_name("qcore_retained__not_retaining", |_| false, |_| true, true),
        "qcore_retained__not_retaining"
    );
    // Non-borrowed descriptor argument keeps minted name.
    assert_eq!(
        guard_callee_name("qcore_retained__ret_consume", |_| true, |_| true, false),
        "qcore_retained__ret_consume"
    );
}
