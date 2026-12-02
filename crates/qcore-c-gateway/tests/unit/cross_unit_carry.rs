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

//! Card CROSS-UNIT-OBLIGATION-CARRY: the export and check decisions are the
//! Lean model's vectors, and the carriage attributes every held import's
//! premises to its name.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{CrossUnitObligation, ResourceContracts};

use super::{CHECK_VECTORS, EXPORT_VECTORS, agrees, carried, decide};
use crate::arm_obligations::{Carriage, Carried};

const LEAN: &str = include_str!("../../../../proof/QCore/CrossUnitObligationCarry.lean");

/// The body lines of the Lean list `name`, whitespace removed.
fn lean_rows(name: &str) -> Vec<String> {
    let start = LEAN
        .find(&format!("def {name} "))
        .unwrap_or_else(|| panic!("{name} in the Lean model"));
    let body = &LEAN[start..];
    let open = body.find(":= [").expect("list opens") + 4;
    let close = body[open..].find("\n]").expect("list closes") + open;
    body[open..close]
        .lines()
        .map(|line| {
            line.trim()
                .trim_end_matches(',')
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        })
        .filter(|line| !line.is_empty())
        .collect()
}

fn lean_list(names: &[&str]) -> String {
    format!(
        "[{}]",
        names
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn premises(names: &[&str]) -> BTreeSet<CrossUnitObligation> {
    names
        .iter()
        .map(|name| CrossUnitObligation {
            rule: "37".into(),
            name: (*name).to_owned(),
        })
        .collect()
}

#[test]
fn the_export_vectors_are_the_lean_model_s() {
    let rust = EXPORT_VECTORS
        .iter()
        .map(|(safe, clean, open, names, export)| {
            let export =
                export.map_or_else(|| "none".to_owned(), |e| format!("some{}", lean_list(e)));
            format!("({safe},{clean},{open},{},{export})", lean_list(names))
        })
        .collect::<Vec<_>>();
    assert_eq!(lean_rows("exportVectors"), rust);
}

#[test]
fn the_check_vectors_are_the_lean_model_s() {
    let rust = CHECK_VECTORS
        .iter()
        .map(|(slot, replayed, accepts)| {
            format!("({},{},{accepts})", lean_list(slot), lean_list(replayed))
        })
        .collect::<Vec<_>>();
    assert_eq!(lean_rows("checkVectors"), rust);
}

#[test]
fn the_rust_export_is_the_export_vectors() {
    for &(safe, clean, open, names, export) in EXPORT_VECTORS {
        let mut row = Carried::default();
        for name in names {
            row.premises.insert(Carriage {
                rule: "37".into(),
                name: (*name).to_owned(),
            });
        }
        if open {
            row.open.insert(Carriage {
                rule: "37".into(),
                name: "k".into(),
            });
        }
        assert_eq!(
            decide(safe, clean, &row),
            export.map(premises),
            "{safe} {clean} {open} {names:?}"
        );
    }
}

#[test]
fn the_rust_check_is_the_check_vectors() {
    for &(slot, replayed, accepts) in CHECK_VECTORS {
        let slot = BTreeMap::from([("home".to_owned(), premises(slot))]);
        let replayed = BTreeMap::from([("home".to_owned(), premises(replayed))]);
        assert_eq!(agrees(&slot, &replayed), accepts, "{slot:?} {replayed:?}");
    }
}

#[test]
fn a_held_import_s_premises_are_attributed_to_its_name() {
    let mut environment = ResourceContracts::default();
    assert!(carried(&environment).is_empty());
    environment.set_cross_unit_import_obligations(BTreeMap::from([
        ("home".to_owned(), premises(&["asserted_allocation"])),
        ("bare".to_owned(), BTreeSet::new()),
    ]));
    let carriage = carried(&environment);
    assert_eq!(carriage.len(), 1, "an empty set is not held");
    let home = &carriage["home"];
    assert!(home.open.is_empty());
    assert_eq!(
        home.premises,
        BTreeSet::from([Carriage {
            rule: "37".into(),
            name: "asserted_allocation".into(),
        }])
    );
}
