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

//! Card **OTEL-PROTO-NULL-CONDITIONAL-READING** (gateway rule 93): every
//! condition and refusal of the null walk's conditional reading of protobuf-c
//! messages (the readings a mark permits, the facts' invalidation and loop
//! widening, the refusal of an unmarked value and of an undischarged
//! `quant wellformed` site) is a formula of the C04.18.9 typed rendering over
//! the NCR block of registered terms (`RENDERED_TERMS`, block `NCR`; four
//! `ncr_` sorts in `RENDERED_VALUE_SORTS`), checked by `guarded_proposition`.
//! The formulas are the report's
//! `docs/reports/otel-proto-null-conditional-reading/formulas.json`. Prose is
//! refused. The Lean model `QCore.NullConditional` states one theorem per
//! formula, `formula_<id>`, bound here by name and text.

use qcore_frontend::premise_formula::{
    RENDERED_TERMS, RENDERED_VALUE_SORTS, RenderedSort, guarded_proposition, term,
};

const TABLE: &str =
    include_str!("../../../docs/reports/otel-proto-null-conditional-reading/formulas.json");

fn formulas() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in TABLE.lines() {
        let line = line.trim();
        if !line.starts_with("[\"") {
            continue;
        }
        let body = line
            .trim_start_matches("[\"")
            .trim_end_matches(',')
            .trim_end_matches("\"]");
        let (id, formula) = body.split_once("\", \"").expect("an [id, formula] row");
        assert!(!formula.contains('"'), "{id}");
        out.push((id.to_owned(), formula.to_owned()));
    }
    out
}

#[test]
fn every_formula_is_a_validated_typed_rendering() {
    let rows = formulas();
    assert_eq!(rows.len(), 13);
    for (id, formula) in &rows {
        assert!(id.starts_with("ncr_"), "{id}");
        guarded_proposition(id, formula).unwrap_or_else(|error| panic!("{id}: {error}"));
    }
    let mut ids = rows.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), rows.len());
}

#[test]
fn prose_is_refused_by_the_validator() {
    for prose in [
        "an element below the count is not NULL",
        "forall (#v: ncr_value) { #ncr_unregistered(#v) }",
        // A registered term in the wrong sort.
        "forall (#v: ncr_value) { #ncr_present(#v) }",
        // A free variable.
        "#ncr_marked(#v)",
        // Not the canonical printing.
        "forall (#f: ncr_fact) { #ncr_at_head(#f) => #ncr_on_entry(#f) }",
    ] {
        assert!(guarded_proposition("ncr_probe", prose).is_err(), "{prose}");
    }
}

#[test]
fn every_ncr_term_is_used_typed_and_bound_to_lean() {
    let rows = formulas();
    let ncr = RENDERED_TERMS
        .iter()
        .filter(|t| t.block == "NCR")
        .collect::<Vec<_>>();
    assert_eq!(ncr.len(), 29);
    let registered = |s: &str| s == "integer" || RENDERED_VALUE_SORTS.iter().any(|(v, _)| *v == s);
    for t in &ncr {
        assert!(t.name.starts_with("ncr_"), "#{}", t.name);
        assert!(term(t.name).is_none(), "#{} is a premise term", t.name);
        assert_eq!(
            RENDERED_TERMS.iter().filter(|u| u.name == t.name).count(),
            1,
            "#{}",
            t.name
        );
        let sorts: Vec<&str> = match t.sort {
            RenderedSort::Value(v) => vec![v],
            RenderedSort::Predicate(a) => a.to_vec(),
            RenderedSort::Function(a, r) => a.iter().copied().chain([r]).collect(),
        };
        assert!(sorts.iter().all(|s| registered(s)), "#{}", t.name);
        let spelled = format!("#{}", t.name);
        assert!(
            rows.iter().any(|(_, f)| f
                .split(|c: char| !(c == '#' || c == '_' || c.is_ascii_alphanumeric()))
                .any(|w| w == spelled)),
            "#{} is named by no formula",
            t.name
        );
    }
    let sorts = RENDERED_VALUE_SORTS
        .iter()
        .filter(|(s, _)| s.starts_with("ncr_"))
        .count();
    assert_eq!(sorts, 4);
    // The NCR block is the last block, contiguous, after the OTP block.
    let blocks: Vec<_> = RENDERED_TERMS.iter().map(|t| t.block).collect();
    let first = blocks.iter().position(|b| *b == "NCR").unwrap();
    assert!(blocks[first..].iter().all(|b| *b == "NCR"));
    assert_eq!(blocks[first - 1], "OTP");
    let lean = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../proof/QCore/NullConditional.lean"),
    )
    .expect("QCore.NullConditional");
    for (id, formula) in &rows {
        assert!(
            lean.contains(&format!("theorem formula_{id} ")),
            "no Lean theorem formula_{id}"
        );
        assert!(
            lean.contains(&format!("\"{formula}\"")),
            "the Lean formula table does not state {id} as written"
        );
    }
    for t in &ncr {
        assert!(
            lean.contains(&format!("(\"{}\"", t.name)),
            "no Lean ncrTerms entry for #{}",
            t.name
        );
    }
}
