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

//! Card **FORGET-MARK-BORROWED-USE** (gateway rule 43 (4), amended): a use of
//! an object rule 43's forget withdrew refuses.
//!
//! At a call applying an `ElementsReleased` clause, rule 43's
//! [`super::container_publication::element_release::forget_published`]
//! withdraws every object some path into the call published: the call may
//! have released it. The withdrawal marks the object unresolved, and that
//! mark was all a later use met. A release, a consumption, a member access,
//! a publication or an unlink of the object refuses (each requires a live,
//! unmarked identity), but a `Borrowed` actual has no such requirement: rule
//! 34's borrow-liveness pass declines an identity under an unresolved
//! effect. So `drain(q); q_use(x);` with `x` published before the drain was
//! `Safe`, although `q_use` may read an object `drain` freed.
//!
//! **The forget marks** ([`AbstractState::forget_marked`]): every identity
//! the forget withdrew, with its contained and field-linked descendants (the
//! closure `mark_unresolved_effect` marks), maps to the clauses that withdrew
//! it (`(line, callee)`). Joined by union, so it is a may-fact: some path
//! reaching here passed a clause that may have released the object. A loop
//! generation shift moves an identity's marks with it ([`rename`]), so a
//! fresh acquisition at the same site is unmarked; a name rebound to another
//! acquisition denotes another identity. Nothing else clears a mark: a
//! re-publication of a marked object already refuses, and keeps it marked.
//!
//! **The refusal** ([`refuse_uses`]): read from the settled states (rule 6),
//! a contract-call actual at any position but an `Out` slot whose binding
//! may denote a forget-marked identity refuses with an `Unknown` reason
//! naming the clause and the use. It never accuses: the clause says the call
//! *may* release the elements it reaches, so a use is a possible use after
//! release, not a validated one. The pass is read-only, so the fixed point,
//! every leak decision and rule 84's witness are unchanged.
//!
//! With rule 43 in `QCORE_GATEWAY_RULES_OFF` no forget runs, so nothing is
//! marked. The Lean model is `QCore.ForgetMarkedUse`.

use std::collections::{BTreeMap, BTreeSet};

use super::AbstractState;

/// The clauses that withdrew one identity: `(call line, callee)`.
pub(super) type Clauses = BTreeSet<(usize, String)>;

/// The sites the forget at a clause is about to withdraw (read before it).
pub(super) fn withdrawn(state: &AbstractState) -> BTreeSet<usize> {
    super::forget_published_route::forgettable(state)
}

/// Record the clause at `line` (`called`) on every withdrawn identity and on
/// each object contained in or field-linked from one, as the unresolved mark
/// reaches them.
pub(super) fn mark(
    state: &mut AbstractState,
    withdrawn: &BTreeSet<usize>,
    line: usize,
    called: &str,
) {
    let mut pending = withdrawn.clone();
    let mut visited = BTreeSet::new();
    while let Some(site) = pending.pop_first() {
        if !visited.insert(site) {
            continue;
        }
        state
            .forget_marked
            .entry(site)
            .or_default()
            .insert((line, called.to_owned()));
        if let Some(children) = state.contained.get(&site) {
            pending.extend(children.iter().copied());
        }
        if let Some(fields) = state.field_links.get(&site) {
            pending.extend(fields.values().flatten().copied());
        }
    }
}

/// The join of the forget marks: a clause some arriving path passed.
pub(super) fn join(current: &mut BTreeMap<usize, Clauses>, incoming: &BTreeMap<usize, Clauses>) {
    for (site, clauses) in incoming {
        current
            .entry(*site)
            .or_default()
            .extend(clauses.iter().cloned());
    }
}

/// A loop generation shift: the marks follow the identity they describe.
pub(super) fn rename(state: &mut AbstractState, from: usize, into: usize) {
    if let Some(clauses) = state.forget_marked.remove(&from) {
        state.forget_marked.entry(into).or_default().extend(clauses);
    }
}

/// Probe commit only: the census runs, the refusal does not.
const REFUSAL: bool = false;

/// The reason's stable token.
pub(crate) const FORGET_MARKED_USE: &str = "forget-marked-use";

/// The `Unknown` reason recorded at a use: the called function, the actual,
/// and the clauses that may have released what it denotes.
pub(crate) fn description(called: &str, place: &str, clauses: &Clauses) -> String {
    let clauses = clauses
        .iter()
        .map(|(line, callee)| format!("`{callee}` at line {line}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "borrowed actual `{place}` of `{called}` may denote an object the ElementsReleased \
         clause of {clauses} released ({FORGET_MARKED_USE})"
    )
}

/// One borrowed use of a forget-marked identity in a settled state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Use {
    pub(super) node: usize,
    pub(super) line: usize,
    pub(super) called: String,
    pub(super) place: String,
    pub(super) sites: BTreeSet<usize>,
    pub(super) clauses: Clauses,
}

/// The binding a place reads: its own, or its root's for a member path or an
/// address (`x->payload`, `&x->_head`).
fn binding<'a>(state: &'a AbstractState, place: &str) -> Option<&'a super::AbstractPointer> {
    state.pointers.get(place).or_else(|| {
        let place = place.trim_start_matches('&');
        let root = crate::may_alias::place_root(place)?;
        state.pointers.get(root)
    })
}

/// Every `Borrowed` actual (an admitted nested call's included) of a
/// contract call whose binding may denote a forget-marked identity, read from
/// the settled incoming states.
pub(super) fn uses(
    cfg: &super::LegacyCfg,
    incoming: &[Option<AbstractState>],
    owners: &super::CollectionOwners<'_>,
) -> Vec<Use> {
    let mut found = Vec::new();
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let Some(state) = incoming.get(node_id).and_then(Option::as_ref) else {
            continue;
        };
        if state.forget_marked.is_empty() {
            continue;
        }
        let super::LegacyInstruction::ContractCall {
            function: called,
            arguments,
            contract,
            nested,
            ..
        } = super::element_call_view(node, state, owners)
        else {
            continue;
        };
        let calls = std::iter::once((called, arguments, contract)).chain(
            nested
                .iter()
                .map(|nested| (&nested.function, &nested.arguments, &nested.contract)),
        );
        for (called, arguments, contract) in calls {
            for (mode, argument) in contract.parameters.iter().zip(arguments) {
                if !matches!(mode, super::ResourceParameterMode::Borrowed) {
                    continue;
                }
                let Some(place) = argument.as_deref() else {
                    continue;
                };
                let Some(pointer) = binding(state, place) else {
                    continue;
                };
                let sites = pointer
                    .targets
                    .iter()
                    .copied()
                    .filter(|site| state.forget_marked.contains_key(site))
                    .collect::<BTreeSet<_>>();
                if sites.is_empty() {
                    continue;
                }
                let clauses = sites
                    .iter()
                    .flat_map(|site| state.forget_marked[site].iter().cloned())
                    .collect();
                found.push(Use {
                    node: node_id,
                    line: node.line,
                    called: called.clone(),
                    place: place.to_owned(),
                    sites,
                    clauses,
                });
            }
        }
    }
    found
}

/// Refuse every borrowed use of a forget-marked identity (`Unknown`, never
/// an accusation). Read-only.
pub(super) fn refuse_uses(
    cfg: &super::LegacyCfg,
    incoming: &[Option<AbstractState>],
    owners: &super::CollectionOwners<'_>,
    diagnostics: &mut BTreeSet<super::LegacyDiagnostic>,
) {
    let found = uses(cfg, incoming, owners);
    record_census(cfg, incoming, &found);
    if !REFUSAL
        || !crate::gateway_rules::enabled(super::container_publication::element_release::RULE)
    {
        return;
    }
    for found in found {
        diagnostics.insert(super::LegacyDiagnostic {
            function: cfg.function.clone(),
            line: found.line,
            kind: super::LegacyDiagnosticKind::Unsupported {
                description: description(&found.called, &found.place, &found.clauses),
            },
        });
    }
}

/// The census stream's environment variable.
#[cfg(feature = "indirect-census")]
pub const FORGET_USE_CENSUS_PATH_VARIABLE: &str = "QCORE_FORGET_USE_CENSUS";

#[cfg(feature = "indirect-census")]
static STREAM: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// With the `indirect-census` feature on and `QCORE_FORGET_USE_CENSUS`
/// naming a file, one JSON line per borrowed use of a forget-marked
/// identity: the test, function, use line, callee, actual, the identities'
/// acquisition lines and statuses, and the clauses.
#[allow(unused_variables)]
fn record_census(cfg: &super::LegacyCfg, incoming: &[Option<AbstractState>], found: &[Use]) {
    #[cfg(feature = "indirect-census")]
    {
        use std::io::Write;
        if found.is_empty() {
            return;
        }
        let Some(path) = std::env::var_os(FORGET_USE_CENSUS_PATH_VARIABLE) else {
            return;
        };
        let test = std::thread::current().name().unwrap_or("").to_owned();
        let lines = found
            .iter()
            .map(|found| {
                let state = incoming[found.node].as_ref().expect("a settled use");
                serde_json::json!({
                    "test": test,
                    "function": cfg.function,
                    "line": found.line,
                    "called": found.called,
                    "place": found.place,
                    "sites": found.sites.iter().map(|site| serde_json::json!({
                        "site": site,
                        "status": state.resources.get(site).copied(),
                        "unresolved": state.unresolved_effect_sites.contains(site),
                    })).collect::<Vec<_>>(),
                    "clauses": found.clauses.iter().collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();
        let _guard = STREAM.lock();
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            for line in lines {
                let _ = writeln!(file, "{line}");
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_forget_marked_use.rs"]
mod tests;
