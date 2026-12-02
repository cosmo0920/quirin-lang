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

//! Card **CROSS-UNIT-RELATIONAL-IMPORT** (rule 4c, amended): a home whose
//! summary is a validated relational disposition (rule 11r's exit-specific
//! route or rule 12s's forwarding route) rather than a W4 record.
//!
//! Before this card such a home had no import channel: `export_homes` read
//! only W4 records, so acceptance case 3's `ctr_span_set_attribute_array`
//! (CFL -> CTraces -> span setter) stopped at the import and its caller in
//! another unit stayed uncontracted. Now, for one hop:
//!
//! * **Read** ([`inferred`]): after a unit's derivation, the dispositions the
//!   derivation itself inferred and validated (never a declared one, never a
//!   withdrawn one), each with the premises the unit's frame attributed to
//!   its name (rule 11r(7)'s `effective-type:` premise).
//! * **Export** ([`exported`]): a requested home whose row is `Safe`, clean
//!   and free of open obligations crosses with its whole disposition (every
//!   class with its entry requirements), the standing in the home's
//!   environment of every declaration its row calls (for a forwarding home,
//!   the base declaration it forwards), and its premises, the row's and the
//!   name's, in CROSS-UNIT-OBLIGATION-CARRY's obligation slot.
//! * **Check** ([`decide`]): certificate issue and the certificate check
//!   replay the home and compare the whole record with the replay; the
//!   caller's environment must hold every base exactly as the home saw it,
//!   refute neither the home nor a base, hold the home's refutation table and
//!   declare nothing under the home's name. Anything else refuses the import.
//! * **In force** ([`in_force`]): the caller's analysis installs each held
//!   import in the disposition table under its own name, unless a
//!   declaration of the name is in force (it still wins), so every reader of
//!   a disposition (rule 11r's tested reading, rule 12s's forwarding) reads
//!   it as in the home's unit. Its classes are carried verbatim, so the
//!   wrapper's `nonnull` input is never widened.
//!
//! `QCore.CrossUnitRelationalImport` models the law; [`EXPORT_VECTORS`] and
//! [`CHECK_VECTORS`] are its `exportVectors` and `checkVectors`. The census
//! ([`census`], behind the off-by-default `relational-home-census` feature)
//! records the inferred dispositions; it moves no verdict.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{
    CrossUnitBaseStanding, CrossUnitObligation, CrossUnitRelationalImport, ResourceContracts,
};
use qcore_schemas::relational_post::{RelationalContract, RelationalOrigin};

use crate::arm_obligations::Carried;

/// The dispositions a unit's derivation inferred, keyed by name, each with
/// the premises its frame attributed to the name.
pub(crate) type Inferred = BTreeMap<String, (RelationalContract, Carried)>;

/// The validated, in-force dispositions `derived` holds that `input` did
/// not: inferred by this derivation, not withdrawn, and with no declaration
/// of the name in the input environment.
pub(crate) fn inferred(
    input: &ResourceContracts,
    derived: &ResourceContracts,
    declarations: &BTreeMap<String, Carried>,
) -> Inferred {
    derived
        .relational()
        .iter()
        .filter(|(name, contract)| {
            contract.origin == RelationalOrigin::InferredValidated
                && contract.withdrawn.is_none()
                && !input.holds_name(name)
        })
        .map(|(name, contract)| {
            (
                name.clone(),
                (
                    contract.clone(),
                    declarations.get(name).cloned().unwrap_or_default(),
                ),
            )
        })
        .collect()
}

/// The census stream's environment variable.
#[cfg(feature = "relational-home-census")]
pub const RELATIONAL_HOME_CENSUS_PATH: &str = "QCORE_RELATIONAL_HOME_CENSUS";

/// Card CROSS-UNIT-RELATIONAL-IMPORT census (measurement only): one JSON
/// line per inferred disposition of a selected definition, with its route
/// (`forwarded` when the body returns a call, rule 12s; `exit_specific`
/// otherwise, rule 11r), its class count, the row's status and premises,
/// and whether the name has internal linkage (no export is possible).
#[cfg(feature = "relational-home-census")]
pub(crate) fn census(
    source: &str,
    tokens: &[crate::legacy_c::Token],
    inferred: &Inferred,
    functions: &BTreeMap<String, crate::legacy_c::LegacyFunctionSummary>,
) {
    use std::io::Write;
    static STREAM: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
    let Some(path) = std::env::var_os(RELATIONAL_HOME_CENSUS_PATH) else {
        return;
    };
    let unit = qcore_schemas::sha256_hex(source.as_bytes());
    let mut stream = STREAM.lock().unwrap_or_else(|error| error.into_inner());
    if stream.is_none() {
        *stream = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok();
    }
    let Some(file) = stream.as_mut() else {
        return;
    };
    for (name, (contract, carried)) in inferred {
        let Some(row) = functions.get(name) else {
            continue;
        };
        let forwarded = crate::legacy_c::find_function_body(tokens, name)
            .and_then(|(open, _)| {
                crate::legacy_c::matching(tokens, open, "{", "}").map(|close| &tokens[open..close])
            })
            .is_some_and(returns_a_call);
        let record = serde_json::json!({
            "unit": unit,
            "function": name,
            "route": if forwarded { "forwarded" } else { "exit_specific" },
            "classes": contract.classes.len(),
            "status": format!("{:?}", row.status),
            "diagnostics": row.diagnostics.len(),
            "row_premises": row.rule_obligations.premises.iter()
                .map(|carriage| format!("{}:{}", carriage.rule, carriage.name))
                .collect::<Vec<_>>(),
            "declaration_premises": carried.premises.iter()
                .map(|carriage| format!("{}:{}", carriage.rule, carriage.name))
                .collect::<Vec<_>>(),
            "declaration_open": carried.open.len(),
            "internal_linkage": crate::legacy_c::callee_scope::has_internal_linkage(tokens, name),
        });
        let _ = writeln!(file, "{record}");
    }
}

/// Whether a body returns a call (`return NAME (`).
#[cfg(feature = "relational-home-census")]
fn returns_a_call(body: &[crate::legacy_c::Token]) -> bool {
    body.windows(3).any(|window| {
        window[0].text == "return"
            && window[1]
                .text
                .bytes()
                .next()
                .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic())
            && window[2].text == "("
    })
}

/// A home's relational export: the record and the premises it carries
/// (`None`: withheld). The row must be `Safe`, clean and free of open
/// obligations (`cross_unit_carry::residual`), and its name must carry no
/// open obligation; the premises are the row's and the name's.
pub(crate) fn exported(
    environment: &ResourceContracts,
    row: &crate::legacy_c::LegacyFunctionSummary,
    inferred: &(RelationalContract, Carried),
) -> Option<(CrossUnitRelationalImport, BTreeSet<CrossUnitObligation>)> {
    let (contract, declaration) = inferred;
    let premises = export_of(
        crate::cross_unit_carry::residual(row),
        &declaration.premises,
        declaration.open.is_empty(),
    )?;
    Some((
        CrossUnitRelationalImport {
            contract: contract.clone(),
            bases: bases(environment, row),
        },
        premises,
    ))
}

/// [`exported`]'s premise decision (`QCore.CrossUnitRelationalImport.exportOf`):
/// the row's residual premises (`None`: the row cannot cross) joined with the
/// name's, withheld when the name carries an open obligation.
pub(crate) fn export_of(
    row: Option<BTreeSet<CrossUnitObligation>>,
    declaration: &BTreeSet<crate::arm_obligations::Carriage>,
    declaration_closed: bool,
) -> Option<BTreeSet<CrossUnitObligation>> {
    let mut premises = row.filter(|_| declaration_closed)?;
    premises.extend(declaration.iter().map(|carriage| CrossUnitObligation {
        rule: carriage.rule.clone(),
        name: carriage.name.clone(),
    }));
    Some(premises)
}

/// The standing, in `environment`, of every name the row calls that the
/// environment declares (an ordinary contract or a disposition).
fn bases(
    environment: &ResourceContracts,
    row: &crate::legacy_c::LegacyFunctionSummary,
) -> BTreeMap<String, CrossUnitBaseStanding> {
    crate::contract_dependencies::cfg_callees(&row.cfg)
        .into_iter()
        .filter_map(|name| {
            let standing = environment.base_standing(&name);
            (standing.contract.is_some() || standing.relational.is_some())
                .then_some((name, standing))
        })
        .collect()
}

/// Why the check refuses a relational import, in decision order
/// (`QCore.CrossUnitRelationalImport.Refusal`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The caller's link premise is not the home's.
    LinkDiffers,
    /// The home's sources or environment are not the replayed ones.
    StaleHome,
    /// The home's own environment holds an import (one hop).
    ImportedHome,
    /// The caller declares the home's name (a declaration in force wins).
    Declared,
    /// The replayed home no longer infers this disposition, or its record
    /// (classes, entry requirements, bases) differs.
    RelationDiffers,
    /// The caller's refutation table is not the home's.
    TableDiffers,
    /// The caller's table refutes the home's body (rule 10g).
    HomeRefuted,
    /// The caller's table refutes a base declaration.
    BaseRefuted,
    /// The caller holds a base declaration differently from the home.
    BaseDiffers,
    /// The slot's premises are not the replayed home's: one is neither
    /// replayed nor carried.
    PremisesDiffer,
}

impl Refusal {
    pub(crate) fn phrase(self) -> &'static str {
        match self {
            Self::LinkDiffers => "link premise differs from the caller's environment",
            Self::StaleHome => "home identity differs from the replayed home",
            Self::ImportedHome => "home depends on another imported summary",
            Self::Declared => "conflicts with a declared contract or disposition",
            Self::RelationDiffers => "imported relational disposition differs from replayed home",
            Self::TableDiffers => "caller's refutation table differs from the home's",
            Self::HomeRefuted => "home body is refuted (rule 10g)",
            Self::BaseRefuted => "a base declaration is refuted (rule 10g)",
            Self::BaseDiffers => "a base declaration differs from the home's",
            Self::PremisesDiffer => "imported obligations differ from replayed homes",
        }
    }
}

/// What the check reads of one relational import
/// (`QCore.CrossUnitRelationalImport.Facts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    pub(crate) link_matches: bool,
    pub(crate) home_fresh: bool,
    pub(crate) home_unimported: bool,
    pub(crate) undeclared: bool,
    pub(crate) relation_matches: bool,
    pub(crate) table_matches: bool,
    pub(crate) home_refuted: bool,
    pub(crate) base_refuted: bool,
    pub(crate) bases_match: bool,
    pub(crate) premises_match: bool,
}

impl Facts {
    /// Every fact that admits the import.
    pub(crate) const ADMITTED: Self = Self {
        link_matches: true,
        home_fresh: true,
        home_unimported: true,
        undeclared: true,
        relation_matches: true,
        table_matches: true,
        home_refuted: false,
        base_refuted: false,
        bases_match: true,
        premises_match: true,
    };
}

/// The check's decision (`QCore.CrossUnitRelationalImport.decide`): the
/// first refusal, or `None` when the import is admitted.
pub(crate) fn decide(facts: Facts) -> Option<Refusal> {
    [
        (!facts.link_matches, Refusal::LinkDiffers),
        (!facts.home_fresh, Refusal::StaleHome),
        (!facts.home_unimported, Refusal::ImportedHome),
        (!facts.undeclared, Refusal::Declared),
        (!facts.relation_matches, Refusal::RelationDiffers),
        (!facts.table_matches, Refusal::TableDiffers),
        (facts.home_refuted, Refusal::HomeRefuted),
        (facts.base_refuted, Refusal::BaseRefuted),
        (!facts.bases_match, Refusal::BaseDiffers),
        (!facts.premises_match, Refusal::PremisesDiffer),
    ]
    .into_iter()
    .find_map(|(refused, refusal)| refused.then_some(refusal))
}

/// The caller-side standing of one held relational import, after the replay
/// (link, identity and one-hop were checked before it, and the premises are
/// compared with every other import's after it): `Err` names the refusal.
pub(crate) fn standing(
    contracts: &ResourceContracts,
    home: &crate::legacy_c::CrossUnitHomeEvidence,
    held: Option<&CrossUnitRelationalImport>,
    replayed: &CrossUnitRelationalImport,
) -> Result<(), String> {
    let table = contracts.refuted_by_body();
    let declared = contracts.base_standing(&home.function);
    let facts = Facts {
        undeclared: declared.contract.is_none() && declared.relational.is_none(),
        relation_matches: held == Some(replayed),
        table_matches: table == home.environment.refuted_by_body(),
        home_refuted: table.contains_key(&home.function),
        base_refuted: replayed.bases.keys().any(|base| table.contains_key(base)),
        bases_match: replayed
            .bases
            .iter()
            .all(|(base, standing)| &contracts.base_standing(base) == standing),
        // Checked before the replay, or with every import after it.
        ..Facts::ADMITTED
    };
    match decide(facts) {
        None => Ok(()),
        Some(refusal) => Err(format!(
            "cross-unit `{}` {}",
            home.function,
            refusal.phrase()
        )),
    }
}

/// Card CROSS-UNIT-RELATIONAL-IMPORT: the caller's environment with every
/// held relational import in force in the disposition table under its own
/// name, unless the caller declares the name (a declaration in force wins).
/// `None` when no import is held, which is every environment before this
/// card.
pub(crate) fn in_force(contracts: &ResourceContracts) -> Option<ResourceContracts> {
    let imports = contracts.held_relational_imports();
    if imports.is_empty() {
        return None;
    }
    let mut environment = contracts.clone();
    for (name, import) in imports {
        let declared = contracts.base_standing(name);
        if declared.contract.is_none() && declared.relational.is_none() {
            environment.insert_relational(name.clone(), import.contract.clone());
        }
    }
    Some(environment)
}

/// One `EXPORT_VECTORS` row: the row's residual premises (`None`: it cannot
/// cross), the name's premises, whether the name's obligations are closed,
/// and the exported premises (`None`: withheld).
#[cfg(test)]
pub(crate) type ExportVector = (
    Option<&'static [&'static str]>,
    &'static [&'static str],
    bool,
    Option<&'static [&'static str]>,
);

/// `QCore.CrossUnitRelationalImport.exportVectors`.
#[cfg(test)]
pub(crate) const EXPORT_VECTORS: &[ExportVector] = &[
    (Some(&[]), &[], true, Some(&[])),
    (Some(&["p"]), &[], true, Some(&["p"])),
    (Some(&[]), &["e"], true, Some(&["e"])),
    (Some(&["p"]), &["e"], true, Some(&["e", "p"])),
    (Some(&["e"]), &["e"], true, Some(&["e"])),
    (Some(&[]), &["e"], false, None),
    (None, &[], true, None),
    (None, &["e"], true, None),
];

/// `QCore.CrossUnitRelationalImport.checkVectors`: the index of the one fact
/// flipped from [`Facts::ADMITTED`] (`None`: none), and the refusal.
#[cfg(test)]
pub(crate) const CHECK_VECTORS: &[(Option<usize>, Option<Refusal>)] = &[
    (None, None),
    (Some(0), Some(Refusal::LinkDiffers)),
    (Some(1), Some(Refusal::StaleHome)),
    (Some(2), Some(Refusal::ImportedHome)),
    (Some(3), Some(Refusal::Declared)),
    (Some(4), Some(Refusal::RelationDiffers)),
    (Some(5), Some(Refusal::TableDiffers)),
    (Some(6), Some(Refusal::HomeRefuted)),
    (Some(7), Some(Refusal::BaseRefuted)),
    (Some(8), Some(Refusal::BaseDiffers)),
    (Some(9), Some(Refusal::PremisesDiffer)),
];

#[cfg(test)]
#[path = "../tests/unit/cross_unit_relational.rs"]
mod tests;
