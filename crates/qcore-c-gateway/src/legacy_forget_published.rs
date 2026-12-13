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

//! Card **FORGET-PUBLISHED-STALE-MARK** (gateway rule 43 (4), amended; rule
//! 84's replay cut, amended): the forget at an `ElementsReleased` clause is
//! monotone over the fixed point.
//!
//! Rule 43's [`super::container_publication::element_release::forget_published`]
//! withdraws every object the caller published, since the call may have
//! released it. It read [`AbstractState::published`], which joins by
//! intersection (a site is published only when every arriving path published
//! it), and the marks it adds join by union. The forget was therefore not
//! monotone: a larger incoming state (one more arriving path, which had not
//! published `x`) withdrew less. A node's first incoming state is its first
//! edge alone, so when the arm that publishes `x` reached the join first, an
//! iterate of the drain marked `x`; the later join dropped `x` from the
//! published set but never the mark, and the settled exit carried a mark no
//! settled step produces (the `JOINED` fixture: rule 11c's floor fired in
//! that order only, and the settled states and leaves read the schedule).
//!
//! **The may-published set.** [`AbstractState::published_may`] holds the
//! sites some arriving path published: every transfer that adds a site to or
//! removes it from `published` does the same here ([`publish`],
//! [`unpublish`]; a generation shift renames both), and the join is the union
//! ([`join`]). It is a superset of `published` on every state. The forget
//! withdraws [`forgettable`], the may-published sites: the call may have
//! released any object some path into it published, so each is marked. The
//! forget is then monotone in its incoming state (more paths, more marks), the
//! work list reaches the least fixed point in every schedule, and the settled
//! states and the leaves no longer depend on which arm arrives first. On a
//! single path the two sets are equal and nothing changes.
//!
//! **The replay cut.** The extra mark joins the paths that never published
//! `x` too, so rule 84's restricted replay for `x` would lose the genuine leak
//! of the arm that left `x` open. In a function that applies a clause
//! ([`applies_clause`]), the replay for `x` therefore also cuts an edge whose
//! state may-publishes `x` ([`cuts`]). Every path that published `x` and did
//! not unlink it is cut, and a path that never published it keeps it out of
//! the may-published set, so the forget marks `x` on none of the paths the
//! restricted replay keeps (premise P-LERI-CALLER-PUBLISHED: the call can
//! release only an object the caller published). A cut only removes paths,
//! so it never adds a witness; a leak whose only live path published and
//! unlinked `x` is withdrawn, as a mark would withdraw it.
//!
//! With rule 43 in `QCORE_GATEWAY_RULES_OFF` the forget reads `published`
//! alone and the replay cuts nothing extra, as at base. The Lean model is
//! `QCore.ForgetPublishedJoin`.

use std::collections::BTreeSet;

use super::container_publication::Operand;
use super::{AbstractState, LegacyCfg};

/// Whether the amendment is on: rule 43's switch.
fn enabled() -> bool {
    crate::gateway_rules::enabled(super::container_publication::element_release::RULE)
}

/// A publication of `site` on this path.
pub(super) fn publish(state: &mut AbstractState, site: usize) {
    state.published.insert(site);
    state.published_may.insert(site);
}

/// `site` is no longer published on this path (an unlink restored it, or an
/// element became this body's fresh custody).
pub(super) fn unpublish(state: &mut AbstractState, site: usize) {
    state.published.remove(&site);
    state.published_may.remove(&site);
    state.published_members.remove(&site);
}

/// The join of the may-published sets: a site some arriving path published.
pub(super) fn join(current: &mut BTreeSet<usize>, incoming: &BTreeSet<usize>) {
    current.extend(incoming.iter().copied());
}

/// The sites a call applying an `ElementsReleased` clause withdraws: every
/// site some path into it published (`published` alone with rule 43 off).
pub(super) fn forgettable(state: &AbstractState) -> BTreeSet<usize> {
    let mut sites = state.published.clone();
    if enabled() {
        sites.extend(state.published_may.iter().copied());
    }
    sites
}

/// After the forget, no site is published on any path into the call.
pub(super) fn forget(state: &mut AbstractState) {
    state.published.clear();
    state.published_may.clear();
    state.published_members.clear();
}

/// Whether some call of `cfg` applies an `ElementsReleased` clause.
pub(super) fn applies_clause(cfg: &LegacyCfg) -> bool {
    cfg.nodes.iter().any(|node| {
        matches!(
            &node.instruction,
            super::LegacyInstruction::ContractCall {
                container: Some(operands),
                ..
            } if operands
                .0
                .iter()
                .any(|operand| matches!(operand, Operand::ElementsReleased { .. }))
        )
    })
}

/// Rule 84's replay for `site` (`QCore.ForgetPublishedJoin.cut`): in a
/// function that applies a clause (`clause`), an edge whose state some path
/// published `site` on is not propagated.
pub(super) fn cuts(clause: bool, state: &AbstractState, site: usize) -> bool {
    clause && enabled() && state.published_may.contains(&site)
}

/// `QCore.ForgetPublishedJoin.vectors`: two arms reaching the drain, each
/// publishing `x` or not, and whether the settled drain output marks `x`,
/// at base in the first order, at base in the second, and now (both orders).
#[cfg(test)]
pub(super) const VECTORS: &[(bool, bool, bool, bool, bool)] = &[
    (false, false, false, false, false),
    (true, false, true, false, true),
    (false, true, false, true, true),
    (true, true, true, true, true),
];

#[cfg(test)]
#[path = "../tests/unit/legacy_forget_published.rs"]
mod tests;
