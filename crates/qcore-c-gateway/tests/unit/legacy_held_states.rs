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

//! Card OP-STATE-FOLD-PER-ROW-READS (gateway rule 14e): every read of a held
//! result state is recorded, and the list of ways to read one is closed.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::constructed_state::Rewrite;
use qcore_schemas::contract_consultation::{self as log, StateRead};

use super::*;
use crate::contract_dependencies::{Recording, UnitRecord, unrecorded, within};

const SOURCE: &str = include_str!("../../src/legacy_held_states.rs");

/// What a method of [`HeldStates`] tells its caller of a held state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// What a state is, or that one with a certain value is there: records.
    Reads,
    /// Nothing about any state's value.
    Silent,
}

const METHODS: &[(&str, Class)] = &[
    ("construct", Class::Silent),
    ("is_empty", Class::Silent),
    ("join", Class::Silent),
    ("mentions", Class::Silent),
    ("read_discriminant", Class::Reads),
    ("read_member", Class::Reads),
    ("spend_owned_members", Class::Silent),
    ("take_owned_member", Class::Reads),
];

fn code(source: &str) -> String {
    source
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The methods of `impl HeldStates`, with their bodies.
fn methods() -> BTreeMap<String, String> {
    let source = code(SOURCE);
    let start = source.find("impl HeldStates {").expect("the impl");
    let end = source[start..].find("\n}\n").expect("its end") + start;
    let mut out = BTreeMap::new();
    for piece in source[start..end].split("\n    pub(super) fn ").skip(1) {
        let name = piece.split('(').next().unwrap().to_owned();
        assert!(
            !piece.contains("\n    fn "),
            "{name}: a private method hides a read"
        );
        out.insert(name, piece.to_owned());
    }
    out
}

/// A method added to the map's module is refused until it is classified, a
/// reading one records, and nothing else gives the map away.
#[test]
fn every_method_is_classified() {
    let methods = methods();
    assert_eq!(
        methods.keys().map(String::as_str).collect::<Vec<_>>(),
        METHODS.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        "a method of HeldStates is not classified in METHODS"
    );
    for (name, class) in METHODS {
        assert_eq!(
            methods[*name].contains("state_read("),
            *class == Class::Reads,
            "{name}: {class:?}"
        );
        let returned = methods[*name].split('{').next().unwrap();
        assert!(
            *class == Class::Reads || !returned.contains("ObjectState"),
            "{name} returns a state it does not record"
        );
    }
    let source = code(SOURCE);
    // The map and its entries are private, and no other impl reads them.
    assert_eq!(source.matches("pub(super) struct HeldStates").count(), 1);
    assert_eq!(source.matches("\nstruct Held {").count(), 1);
    assert!(source.contains("\n    held: BTreeMap<(usize, String), Held>,"));
    assert_eq!(source.matches("\nimpl").count(), 1);
    assert_eq!(source.matches("derive(").count(), 2);
    assert!(!source.contains("Serialize"));
}

/// No other file of the gateway records a read, holds a state in a place of
/// its own, or matches one: a state's value is matched only where it was read.
#[test]
fn a_state_is_named_only_where_it_is_stated_or_read() {
    let mut naming = BTreeSet::new();
    let mut recording = BTreeSet::new();
    for path in
        crate::test_tracked_files::tracked_files(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
    {
        if path.extension().is_none_or(|extension| extension != "rs")
            || !path.components().any(|part| part.as_os_str() == "src")
        {
            continue;
        }
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let source = code(&std::fs::read_to_string(&path).unwrap());
        if source.contains("ObjectState") {
            naming.insert(name.clone());
        }
        if source.contains("state_read(") {
            recording.insert(name);
        }
    }
    assert_eq!(
        naming,
        BTreeSet::from([
            "legacy_constructed_route.rs".to_owned(),
            "legacy_held_states.rs".to_owned()
        ])
    );
    assert_eq!(
        recording,
        BTreeSet::from([
            // `note_state_read`, the log's own.
            "contract_dependencies.rs".to_owned(),
            "legacy_held_states.rs".to_owned()
        ])
    );
}

fn operands() -> ConstructedOperands {
    ConstructedOperands {
        keys: BTreeSet::from(["op.type".to_owned(), "op.payload".to_owned()]),
        states: vec![
            ("op.type".to_owned(), ObjectState::Discriminant(1)),
            ("op.payload".to_owned(), ObjectState::OwnedMember),
        ],
    }
}

fn held() -> HeldStates {
    let mut held = HeldStates::default();
    held.construct(7, "op_new", &operands());
    held
}

fn recorded(work: impl FnOnce()) -> UnitRecord {
    let recording = Recording::start();
    work();
    recording.finish()
}

fn read_of(member: Option<&str>, values: Option<&[i64]>) -> BTreeSet<StateRead> {
    BTreeSet::from([StateRead {
        declaration: "op_new".to_owned(),
        member: member.map(str::to_owned),
        decided: values.map(|values| DecidedValues {
            values: values.iter().copied().collect(),
            mask: 256,
        }),
    }])
}

fn discriminant(held: &HeldStates, function: &str, site: usize) -> Option<BTreeSet<i64>> {
    held.read_discriminant(function, site, "op.type", &Stable::default(), 256)
}

#[test]
fn a_read_is_recorded_and_a_miss_or_a_silent_method_is_not() {
    let record = recorded(|| {
        let mut states = held();
        assert!(states.read_member("f", 7, "op.other").is_none());
        assert!(discriminant(&states, "f", 8).is_none());
        assert!(!states.take_owned_member("f", &BTreeSet::from([8]), "payload"));
        assert!(!states.take_owned_member("f", &BTreeSet::from([7]), "type"));
        assert!(states.mentions(7) && !states.mentions(8) && !states.is_empty());
        let other = states.clone();
        states.join(&other);
        states.spend_owned_members(&BTreeSet::from([7]));
        assert!(!states.take_owned_member("f", &BTreeSet::from([7]), "payload"));
    });
    assert!(record.functions.is_empty() && record.unit_state_reads.is_empty());

    let record = recorded(|| {
        assert_eq!(discriminant(&held(), "f", 7), Some(BTreeSet::from([1])));
    });
    assert_eq!(
        record.functions["f"].state_reads,
        read_of(Some("op.type"), Some(&[1]))
    );
    // The values recorded are those the unit's own stores make of it.
    let stable = Stable {
        rewrites: vec![Rewrite {
            mask: None,
            from: BTreeSet::from([1]),
            to: 4,
        }],
        flags: BTreeSet::new(),
    };
    let record = recorded(|| {
        held().read_discriminant("f", 7, "op.type", &stable, 256);
    });
    assert_eq!(
        record.functions["f"].state_reads,
        read_of(Some("op.type"), Some(&[1, 4]))
    );
    // A read by the other kind's method is a read too.
    let record = recorded(|| {
        assert!(held().read_member("f", 7, "op.type").is_none());
    });
    assert_eq!(
        record.functions["f"].state_reads,
        read_of(Some("op.type"), None)
    );
    let record = recorded(|| {
        let stable = Stable::default();
        assert!(
            held()
                .read_discriminant("f", 7, "op.payload", &stable, 256)
                .is_none()
        );
    });
    assert_eq!(
        record.functions["f"].state_reads,
        read_of(Some("op.payload"), None)
    );
    // An owned member is a read of every member its declaration states.
    let record = recorded(|| {
        assert!(held().take_owned_member("f", &BTreeSet::from([7]), "payload"));
    });
    assert_eq!(record.functions["f"].state_reads, read_of(None, None));
}

/// A state read by work nested in a function's is the function's too, and no
/// rollback, hypothetical analysis, unrecorded check or build layer drops it.
#[test]
fn no_scope_drops_a_read() {
    let read = |function: &str| {
        discriminant(&held(), function, 7);
    };
    let expected = read_of(Some("op.type"), Some(&[1]));
    let record = recorded(|| {
        within("outer", || {
            let saved = log::snapshot();
            within("inner", || read("inner"));
            log::restore(&saved);
        });
    });
    assert_eq!(record.functions["outer"].state_reads, expected);
    assert_eq!(record.functions["inner"].state_reads, expected);

    let record = recorded(|| {
        within("f", || {
            crate::contract_dependencies::hypothetical(|| read("f"));
        });
    });
    assert_eq!(record.functions["f"].state_reads, expected);

    let record = recorded(|| within("f", || unrecorded(|| read("other"))));
    assert_eq!(record.functions["f"].state_reads, expected);
    // Outside every function's work it is the unit's.
    let record = recorded(|| unrecorded(|| read("other")));
    assert_eq!(record.unit_state_reads, expected);

    let record = recorded(|| {
        within("f", || {
            let enclosing = crate::contract_dependencies::open_layer();
            read("f");
            let written = crate::contract_dependencies::close_layer(enclosing);
            // A hit of the kept build records what the build did.
            crate::contract_dependencies::absorb_layer(&written);
        });
    });
    assert_eq!(record.functions["f"].state_reads, expected);

    let (_, replay) = crate::contract_dependencies::captured(|| within("home", || read("home")));
    let record = recorded(|| crate::contract_dependencies::absorb_record(&replay));
    assert_eq!(record.unit_state_reads, expected);
}
