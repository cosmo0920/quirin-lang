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

//! Card **FQ-65** (follow-up `RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED`):
//! direct [`release_site`] tests on a hand-built [`AbstractState`], one per
//! site premise, and the single-source decision-vector binding for
//! `QCore.ReleaseSitePremises`.
//!
//! No corpus path has ever reached `contained`, `field_links` or
//! `conditional_replacements` as the blocker, so before this card those three
//! arms of the conjunction were exercised by nothing. Every test here drives
//! the real [`release_site`] with one plain shallow release, `release(p)`,
//! of a pointer `p` bound to exactly one site: from a gate where every premise
//! passes (the positive control, which settles), one refusing condition at a
//! time is switched on (each negative control, which must refuse, and whose
//! census blocker list must name that premise and only it).

use super::*;
use crate::decision_vectors;

/// The released site and the plain name released through.
const SITE: usize = 7;
const SOURCE: &str = "p";

/// `release(p);`: one `Released` parameter, no result, nothing nested.
fn release_node() -> LegacyCfgNode {
    LegacyCfgNode::fixture(
        LegacyInstruction::ContractCall {
            function: "release".to_owned(),
            destination: None,
            arguments: vec![Some(SOURCE.to_owned())],
            contract: ResourceFunctionContract {
                parameters: vec![ResourceParameterMode::Released { nullable: false }],
                result: ResourceReturnMode::None,
                ..ResourceFunctionContract::default()
            },
            produced_sites: Vec::new(),
            aggregate_reads: Vec::new(),
            aggregate_consumed: Vec::new(),
            aggregate_addresses: Vec::new(),
            alias_reads: Vec::new(),
            nested: Vec::new(),
            container: None,
            retention: None,
            scalar_actuals: Vec::new(),
            reallocation_reads: Vec::new(),
            member_release_actuals: Vec::new(),
            characterised_touched: None,
            borrowed_actual_bases: Vec::new(),
            refused_writes: Default::default(),
        },
        vec![1],
        1,
        false,
    )
}

/// Which refusing conditions hold at the hand-built gate, in
/// [`SitePremise::ALL`]'s order.
#[derive(Clone, Copy, Default)]
struct Conditions {
    unnamed: bool,
    not_live: bool,
    nullable: bool,
    unresolved: bool,
    contained: bool,
    field_linked: bool,
    replaced: bool,
}

impl Conditions {
    fn only(premise: SitePremise) -> Self {
        let mut conditions = Self::default();
        match premise {
            SitePremise::NotNamedByFacts => conditions.unnamed = true,
            SitePremise::NotLive => conditions.not_live = true,
            SitePremise::NullableSite => conditions.nullable = true,
            SitePremise::UnresolvedEffect => conditions.unresolved = true,
            SitePremise::Contained => conditions.contained = true,
            SitePremise::FieldLinks => conditions.field_linked = true,
            SitePremise::ConditionalReplacements => conditions.replaced = true,
        }
        conditions
    }

    /// The state and facts `release_site` reads. `p` is an unknown, non-null
    /// pointer with the single target [`SITE`], so every gate before the site
    /// premises passes and the premises alone decide.
    fn build(self) -> (AbstractState, Bindings) {
        let mut state = AbstractState::default();
        state.pointers.insert(
            SOURCE.to_owned(),
            AbstractPointer {
                targets: BTreeSet::from([SITE]),
                unknown: true,
                may_be_null: false,
                ..AbstractPointer::default()
            },
        );
        state
            .resources
            .insert(SITE, if self.not_live { RELEASED } else { LIVE });
        if self.nullable {
            state.nullable_sites.insert(SITE);
        }
        if self.unresolved {
            state.unresolved_effect_sites.insert(SITE);
        }
        if self.contained {
            state.contained.insert(SITE, BTreeSet::from([SITE + 1]));
        }
        if self.field_linked {
            state.field_links.insert(
                SITE,
                BTreeMap::from([("next".to_owned(), BTreeSet::from([SITE + 1]))]),
            );
        }
        if self.replaced {
            state
                .conditional_replacements
                .insert(SITE, BTreeSet::from([SITE + 1]));
        }
        // An unnamed site still has an entry, naming some other pointer, so
        // the refusal is the naming premise and not a missing site.
        let names = if self.unnamed { "q" } else { SOURCE };
        let facts = Bindings::from([(SITE, BTreeSet::from([names.to_owned()]))]);
        (state, facts)
    }

    fn settles(self) -> bool {
        let (state, facts) = self.build();
        let decided = release_site(&release_node(), &state, &facts);
        assert!(
            decided.is_none() || decided == Some((SITE, SOURCE.to_owned())),
            "{decided:?}"
        );
        decided.is_some()
    }

    fn blockers(self) -> Vec<SitePremise> {
        let (state, facts) = self.build();
        site_premise_blockers(&state, &facts, SITE, SOURCE)
    }
}

#[test]
fn every_premise_passing_settles() {
    assert!(Conditions::default().settles());
    assert!(Conditions::default().blockers().is_empty());
}

/// `release_site`'s `contained` arm: a site that holds contained children.
#[test]
fn a_contained_site_is_refused() {
    let gate = Conditions::only(SitePremise::Contained);
    assert!(!gate.settles());
    assert_eq!(gate.blockers(), [SitePremise::Contained]);
}

/// `release_site`'s `field_links` arm: a site that owns admitted field links.
#[test]
fn a_field_linked_site_is_refused() {
    let gate = Conditions::only(SitePremise::FieldLinks);
    assert!(!gate.settles());
    assert_eq!(gate.blockers(), [SitePremise::FieldLinks]);
}

/// `release_site`'s `conditional_replacements` arm: a site with a pending
/// conditional replacement.
#[test]
fn a_conditionally_replaced_site_is_refused() {
    let gate = Conditions::only(SitePremise::ConditionalReplacements);
    assert!(!gate.settles());
    assert_eq!(gate.blockers(), [SitePremise::ConditionalReplacements]);
}

/// The other four arms, which the earlier census already observed in the
/// corpus, driven the same way so all seven have a direct control.
#[test]
fn each_counted_premise_is_refused_alone() {
    for premise in [
        SitePremise::NotNamedByFacts,
        SitePremise::NotLive,
        SitePremise::NullableSite,
        SitePremise::UnresolvedEffect,
    ] {
        let gate = Conditions::only(premise);
        assert!(!gate.settles(), "{premise:?}");
        assert_eq!(gate.blockers(), [premise], "{premise:?}");
    }
}

/// The naming premise's other spelling: no entry for the site at all, which is
/// what the conjunction's `facts.get(&site)?` refused before the census split
/// the disjunction out.
#[test]
fn a_site_absent_from_the_facts_is_unnamed() {
    let (state, _) = Conditions::default().build();
    let facts = Bindings::new();
    assert_eq!(release_site(&release_node(), &state, &facts), None);
    assert_eq!(
        site_premise_blockers(&state, &facts, SITE, SOURCE),
        [SitePremise::NotNamedByFacts]
    );
}

/// The census spellings are the seven the follow-up names, in order.
#[test]
fn the_census_names_every_premise_in_order() {
    let names = SitePremise::ALL.map(SitePremise::name);
    assert_eq!(
        names,
        [
            "not_named_by_facts",
            "not_live",
            "nullable_site",
            "unresolved_effect",
            "contained",
            "field_links",
            "conditional_replacements",
        ]
    );
}

fn premise_named(lean: &str) -> SitePremise {
    match lean {
        "notNamedByFacts" => SitePremise::NotNamedByFacts,
        "notLive" => SitePremise::NotLive,
        "nullableSite" => SitePremise::NullableSite,
        "unresolvedEffect" => SitePremise::UnresolvedEffect,
        "contained" => SitePremise::Contained,
        "fieldLinks" => SitePremise::FieldLinks,
        "conditionalReplacements" => SitePremise::ConditionalReplacements,
        other => panic!("unknown SitePremise `{other}`"),
    }
}

fn conditions(row: &decision_vectors::VectorRow) -> Conditions {
    Conditions {
        unnamed: row.bool("unnamed"),
        not_live: row.bool("not_live"),
        nullable: row.bool("nullable"),
        unresolved: row.bool("unresolved"),
        contained: row.bool("contained"),
        field_linked: row.bool("field_linked"),
        replaced: row.bool("replaced"),
    }
}

/// Every row of `tests/vectors/release_site_premises.vectors.json`, run
/// through the real [`release_site`] (`settles`) and the real
/// [`site_premise_blockers`] (`blocks`).
#[test]
fn release_site_premises_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/release_site_premises.vectors.json"
    ));
    let mut harness = vf.harness();
    let rows = harness.assert_table(
        "settles",
        |row| conditions(row).settles(),
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 30);
    let rows = harness.assert_table(
        "blocks",
        |row| {
            conditions(row)
                .blockers()
                .contains(&premise_named(row.str("premise")))
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 63);
    harness.finish();
}

/// Exhaustively, beyond the vectors' 30 gates: over all 2^7 combinations of
/// the refusing conditions, [`release_site`] settles exactly when the census
/// lists no blocker, and the census lists exactly the conditions that hold
/// (`QCore.ReleaseSitePremises.settles_iff_no_blocker`, `mem_blockers_iff`).
#[test]
fn the_census_agrees_with_the_decision_at_every_gate() {
    for mask in 0u8..128 {
        let bit = |index: u8| mask & (1 << index) != 0;
        let gate = Conditions {
            unnamed: bit(0),
            not_live: bit(1),
            nullable: bit(2),
            unresolved: bit(3),
            contained: bit(4),
            field_linked: bit(5),
            replaced: bit(6),
        };
        let blockers = gate.blockers();
        assert_eq!(gate.settles(), blockers.is_empty(), "mask {mask:#09b}");
        let held = SitePremise::ALL
            .into_iter()
            .enumerate()
            .filter(|(index, _)| bit(u8::try_from(*index).unwrap()))
            .map(|(_, premise)| premise)
            .collect::<Vec<_>>();
        assert_eq!(blockers, held, "mask {mask:#09b}");
    }
}

/// The conjunction exactly as `release_site` spelled it before this card,
/// short-circuit and `?` included, kept here only as the parity oracle for the
/// split into [`site_premise_blockers`].
fn original_conjunction_refuses(state: &AbstractState, facts: &Bindings) -> bool {
    let site = SITE;
    let source = SOURCE;
    let refused = || -> Option<bool> {
        Some(
            !facts.get(&site)?.contains(source)
                || state.resources.get(&site) != Some(&LIVE)
                || state.nullable_sites.contains(&site)
                || state.unresolved_effect_sites.contains(&site)
                || state.contained.contains_key(&site)
                || state.field_links.contains_key(&site)
                || state.conditional_replacements.contains_key(&site),
        )
    };
    refused().unwrap_or(true)
}

/// **Parity before replacement**: at every one of the 2^7 gates, and with the
/// site absent from the facts, the split decision refuses exactly when the
/// original conjunction did.
#[test]
fn the_split_reproduces_the_original_conjunction() {
    for mask in 0u8..128 {
        let bit = |index: u8| mask & (1 << index) != 0;
        let gate = Conditions {
            unnamed: bit(0),
            not_live: bit(1),
            nullable: bit(2),
            unresolved: bit(3),
            contained: bit(4),
            field_linked: bit(5),
            replaced: bit(6),
        };
        let (state, facts) = gate.build();
        assert_eq!(
            !gate.settles(),
            original_conjunction_refuses(&state, &facts),
            "mask {mask:#09b}"
        );
        let absent = Bindings::new();
        assert!(original_conjunction_refuses(&state, &absent));
        assert_eq!(release_site(&release_node(), &state, &absent), None);
    }
}
