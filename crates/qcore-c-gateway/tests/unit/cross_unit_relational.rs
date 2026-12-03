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

//! Card CROSS-UNIT-RELATIONAL-IMPORT: the export and check decisions are the
//! Lean model's vectors, row for row, and the Rust decisions compute them.

use std::collections::BTreeSet;

use qcore_schemas::contract::CrossUnitObligation;

use super::{CHECK_VECTORS, EXPORT_VECTORS, Facts, Refusal, decide, export_of};
use crate::arm_obligations::Carriage;

const LEAN: &str = include_str!("../../../../proof/QCore/CrossUnitRelationalImport.lean");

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

fn lean_option<T>(value: Option<T>, show: impl Fn(T) -> String) -> String {
    value.map_or_else(|| "none".to_owned(), |value| format!("some{}", show(value)))
}

fn lean_refusal(refusal: Refusal) -> String {
    let name = match refusal {
        Refusal::LinkDiffers => "linkDiffers",
        Refusal::StaleHome => "staleHome",
        Refusal::ImportedHome => "importedHome",
        Refusal::Declared => "declared",
        Refusal::RelationDiffers => "relationDiffers",
        Refusal::TableDiffers => "tableDiffers",
        Refusal::HomeRefuted => "homeRefuted",
        Refusal::BaseRefuted => "baseRefuted",
        Refusal::BaseDiffers => "baseDiffers",
        Refusal::PremisesDiffer => "premisesDiffer",
    };
    format!(".{name}")
}

fn obligations(names: &[&str]) -> BTreeSet<CrossUnitObligation> {
    names
        .iter()
        .map(|name| CrossUnitObligation {
            rule: "11r".into(),
            name: (*name).to_owned(),
        })
        .collect()
}

#[test]
fn the_export_vectors_are_the_lean_model_s() {
    let rust = EXPORT_VECTORS
        .iter()
        .map(|&(row, declaration, closed, export)| {
            format!(
                "({},{},{closed},{})",
                lean_option(row, lean_list),
                lean_list(declaration),
                lean_option(export, lean_list)
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(lean_rows("exportVectors"), rust);
}

#[test]
fn the_check_vectors_are_the_lean_model_s() {
    let rust = CHECK_VECTORS
        .iter()
        .map(|&(flipped, refusal)| {
            format!(
                "({},{})",
                lean_option(flipped, |index| index.to_string()),
                lean_option(refusal, lean_refusal)
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(lean_rows("checkVectors"), rust);
}

#[test]
fn the_rust_export_is_the_export_vectors() {
    for &(row, declaration, closed, export) in EXPORT_VECTORS {
        let carried = declaration
            .iter()
            .map(|name| Carriage {
                rule: "11r".into(),
                name: (*name).to_owned(),
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(
            export_of(row.map(obligations), &carried, closed),
            export.map(obligations),
            "{row:?} {declaration:?} {closed}"
        );
    }
}

/// `Facts::ADMITTED` with fact `index` (in `Facts` order) flipped.
fn flip(index: usize) -> Facts {
    let mut facts = Facts::ADMITTED;
    let field = match index {
        0 => &mut facts.link_matches,
        1 => &mut facts.home_fresh,
        2 => &mut facts.home_unimported,
        3 => &mut facts.undeclared,
        4 => &mut facts.relation_matches,
        5 => &mut facts.table_matches,
        6 => &mut facts.home_refuted,
        7 => &mut facts.base_refuted,
        8 => &mut facts.bases_match,
        9 => &mut facts.premises_match,
        _ => panic!("no fact {index}"),
    };
    *field = !*field;
    facts
}

#[test]
fn the_rust_check_is_the_check_vectors() {
    for &(flipped, refusal) in CHECK_VECTORS {
        let facts = flipped.map_or(Facts::ADMITTED, flip);
        assert_eq!(decide(facts), refusal, "{flipped:?}");
    }
    assert_eq!(CHECK_VECTORS.len(), 11);
}
