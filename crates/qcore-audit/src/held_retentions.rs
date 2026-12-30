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

//! The `held_retentions` report section and its console tally (card
//! **RETENTION-HOLD-RUN-SECTION**, follow-up of FQ-41; contract spec §C04.14).
//!
//! Since card FQ-41 a named pointer retention (`retained_by`, C04.14) whose
//! holder's lifetime the body does not decide against the retained object is
//! held under the reason code `retention-undecided` (`Pending`, never `Safe`)
//! and listed per function row in `review_holds` (`scope: "retention"`). This
//! module makes those held retentions visible and countable across the whole
//! run: one entry per distinct `(declaration, retained, holder)`, with the
//! review a person makes to resolve it, its reason code, and how many analysed
//! functions and call sites it holds.
//!
//! Inventory only: it reads a finished report (or composes per-group
//! checkpoints via [`HeldRetentions::absorb`]) and never changes a verdict. A
//! held retention is recognised only by the exact refusal the gateway writes
//! (`qcore_c_gateway::retained_by::named_undecided_retention`), never by a
//! looser match, so an unnamed retention, an exit refusal, a descriptor
//! retention or a declaration hold is never counted here. Every run publishes
//! the section, with explicit zeros when nothing is held, so a zero is a
//! statement rather than an absence.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::retained_by::named_undecided_retention;
use serde_json::{Value, json};

use crate::report::AuditReport;
use crate::review_hold_reasons::{RETENTION_UNDECIDED, retention_review};

/// The sidecar section key this module publishes.
pub const SECTION_KEY: &str = "held_retentions";

/// What the section means, carried in the section itself.
pub const MEANING: &str = "named pointer retentions (`retained_by`, contract spec C04.14) whose \
    holder's lifetime the body does not decide against the retained object: each call site is \
    held with reason code `retention-undecided`, and a function whose only unresolved diagnostics \
    are held calls or held retentions is Pending, never Safe; `held_retentions` counts distinct \
    `(declaration, retained, holder)` triples recorded in the run, `held_functions` counts \
    analysed functions with at least one recorded held retention, and `held_call_sites` counts \
    the held-retention refusals the analysis recorded; the analysis of a path stops at its first \
    refused statement, so a later call site on the same path records no refusal of its own and \
    the count is a lower bound on textual call sites; every function row holding such a retention \
    also lists it in its `review_holds` member with scope `retention`";

/// One distinct named retention held for a lifetime review:
/// `(callee, retained, holder)` in lexicographic order.
pub type RetentionKey = (String, String, String);

/// The `held_retentions` section for one finished report.
#[must_use]
pub fn section(report: &AuditReport) -> Value {
    render(&HeldRetentions::from_rows(report.unit_rows()))
}

/// The held-retention refusals recorded in a set of unit rows: per distinct
/// `(callee, retained, holder)`, the call sites held and the distinct
/// `(library, file, function)` rows holding at least one of them.
///
/// Like [`crate::pending_review::HeldCalls`], the tally is a per-row fold, so
/// the tally of a whole report is the [`HeldRetentions::absorb`] of its
/// groups' tallies (sums of call sites, unions of function rows). A per-group
/// checkpoint records its group's tally, and composition merges them into
/// exactly the whole run's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeldRetentions {
    pub call_sites: BTreeMap<RetentionKey, usize>,
    pub functions: BTreeMap<RetentionKey, BTreeSet<(String, String, String)>>,
}

impl HeldRetentions {
    /// The tally of `rows`.
    #[must_use]
    pub fn from_rows(rows: &[Value]) -> Self {
        let mut held = Self::default();
        for unit in rows {
            let library = unit["library"].as_str().unwrap_or_default();
            let file = unit["file"].as_str().unwrap_or_default();
            for function in unit["functions"].as_array().into_iter().flatten() {
                let name = function["function"].as_str().unwrap_or_default();
                for diagnostic in function["diagnostics"].as_array().into_iter().flatten() {
                    let Some((callee, retained, holder)) = diagnostic["description"]
                        .as_str()
                        .and_then(named_undecided_retention)
                    else {
                        continue;
                    };
                    let key = (callee.to_owned(), retained.to_owned(), holder.to_owned());
                    *held.call_sites.entry(key.clone()).or_default() += 1;
                    held.functions.entry(key).or_default().insert((
                        library.to_owned(),
                        file.to_owned(),
                        name.to_owned(),
                    ));
                }
            }
        }
        held
    }

    /// Add `other`'s call sites and unite its function rows.
    pub fn absorb(&mut self, other: Self) {
        for (key, count) in other.call_sites {
            *self.call_sites.entry(key).or_default() += count;
        }
        for (key, rows) in other.functions {
            self.functions.entry(key).or_default().extend(rows);
        }
    }
}

/// The section for the held retentions `held`.
#[must_use]
pub fn render(held: &HeldRetentions) -> Value {
    let keys: BTreeSet<&RetentionKey> = held
        .call_sites
        .keys()
        .chain(held.functions.keys())
        .collect();
    let entries = keys
        .into_iter()
        .map(|key| {
            let (callee, retained, holder) = key;
            json!({
                "declaration": callee,
                "scope": "retention",
                "retained": retained,
                "holder": holder,
                "reason": retention_review(retained, holder),
                "reason_code": RETENTION_UNDECIDED,
                "held_functions": held.functions.get(key).map_or(0, BTreeSet::len),
                "held_call_sites": held.call_sites.get(key).copied().unwrap_or(0),
            })
        })
        .collect::<Vec<_>>();
    let held_functions = held
        .functions
        .values()
        .flatten()
        .collect::<BTreeSet<_>>()
        .len();
    json!({
        "meaning": MEANING,
        "reason_code": RETENTION_UNDECIDED,
        "held_retentions": entries.len(),
        "held_functions": held_functions,
        "held_call_sites": held.call_sites.values().sum::<usize>(),
        "entries": entries,
    })
}

/// The one-line console tally of a [`section`].
#[must_use]
pub fn tally(section: &Value) -> String {
    let count = |key: &str| section[key].as_u64().unwrap_or_default();
    format!(
        "held retentions: {} retention(s); {} function(s) and {} call site(s) held Pending \
         ({RETENTION_UNDECIDED})",
        count("held_retentions"),
        count("held_functions"),
        count("held_call_sites"),
    )
}

#[cfg(test)]
mod tests {
    use qcore_c_gateway::legacy_c::hold_description;
    use qcore_c_gateway::retained_by::{
        descriptor_undecided_description, exit_description, poisoned_exit_description,
        released_while_held_description, undecided_description,
    };
    use serde_json::json;

    use super::{HeldRetentions, render, section, tally};
    use crate::report::AuditReport;

    fn diag(description: String) -> serde_json::Value {
        json!({"category": "unsupported", "description": description, "line": 4})
    }

    #[test]
    fn an_empty_report_publishes_explicit_zeros() {
        let value = section(&AuditReport::new("r"));
        assert_eq!(value["reason_code"], "retention-undecided");
        assert_eq!(value["held_retentions"], 0);
        assert_eq!(value["held_functions"], 0);
        assert_eq!(value["held_call_sites"], 0);
        assert_eq!(value["entries"], json!([]));
        assert_eq!(
            tally(&value),
            "held retentions: 0 retention(s); 0 function(s) and 0 call site(s) held Pending \
             (retention-undecided)"
        );
    }

    #[test]
    fn distinct_retentions_are_tallied_in_deterministic_order_and_absorb_matches_whole_run() {
        let row_a = json!({
            "library": "liba",
            "file": "a.c",
            "functions": [
                {
                    "function": "f1",
                    "status": "Pending",
                    "diagnostics": [
                        diag(undecided_description("r_keep", "src", "state")),
                        diag(undecided_description("r_global", "val", "global")),
                    ]
                },
                {
                    "function": "f2",
                    "status": "Pending",
                    "diagnostics": [
                        diag(undecided_description("r_keep", "src", "state")),
                        diag(undecided_description("r_keep", "src", "state")),
                    ]
                }
            ]
        });
        let row_b = json!({
            "library": "libb",
            "file": "b.c",
            "functions": [
                {
                    "function": "g1",
                    "status": "Pending",
                    "diagnostics": [
                        diag(undecided_description("r_keep", "src", "state")),
                    ]
                }
            ]
        });

        let whole = HeldRetentions::from_rows(&[row_a.clone(), row_b.clone()]);
        let mut composed = HeldRetentions::from_rows(&[row_a]);
        composed.absorb(HeldRetentions::from_rows(&[row_b]));
        assert_eq!(composed, whole);

        let value = render(&whole);
        assert_eq!(value["held_retentions"], 2);
        // Three distinct functions across both units: (liba,a.c,f1), (liba,a.c,f2), (libb,b.c,g1).
        assert_eq!(value["held_functions"], 3);
        assert_eq!(value["held_call_sites"], 5);
        let entries = value["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["declaration"], "r_global");
        assert_eq!(entries[0]["scope"], "retention");
        assert_eq!(entries[0]["retained"], "val");
        assert_eq!(entries[0]["holder"], "global");
        assert_eq!(entries[0]["reason_code"], "retention-undecided");
        assert_eq!(entries[0]["held_functions"], 1);
        assert_eq!(entries[0]["held_call_sites"], 1);
        assert!(
            entries[0]["reason"]
                .as_str()
                .unwrap()
                .contains("`global` does not outlive")
        );

        assert_eq!(entries[1]["declaration"], "r_keep");
        assert_eq!(entries[1]["retained"], "src");
        assert_eq!(entries[1]["holder"], "state");
        assert_eq!(entries[1]["held_functions"], 3);
        assert_eq!(entries[1]["held_call_sites"], 4);
        assert_eq!(
            tally(&value),
            "held retentions: 2 retention(s); 3 function(s) and 5 call site(s) held Pending \
             (retention-undecided)"
        );
    }

    #[test]
    fn non_named_retentions_descriptor_retentions_and_declaration_holds_are_not_counted() {
        let row = json!({
            "library": "liba",
            "file": "neg.c",
            "functions": [{
                "function": "f",
                "status": "Unknown",
                "diagnostics": [
                    diag(undecided_description("r_keep", "?", "state")),
                    diag(undecided_description("r_keep", "src", "?")),
                    diag(exit_description("src")),
                    diag(poisoned_exit_description("src")),
                    diag(released_while_held_description("src")),
                    diag(descriptor_undecided_description("r_keep", "fd", "state")),
                    diag(hold_description("k_close")),
                    diag(format!("{} (and more)", undecided_description("r_keep", "src", "state"))),
                ]
            }]
        });
        let held = HeldRetentions::from_rows(&[row]);
        assert!(held.call_sites.is_empty(), "{held:?}");
        assert!(held.functions.is_empty(), "{held:?}");
        let value = render(&held);
        assert_eq!(value["held_retentions"], 0);
        assert_eq!(value["held_functions"], 0);
        assert_eq!(value["held_call_sites"], 0);
        assert_eq!(value["entries"], json!([]));
    }
}
