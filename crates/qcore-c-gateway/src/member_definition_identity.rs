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

//! Card **MEMBER-CLOSURE-DEFINITION-IDENTITY** (gateway rule 12n, amended in
//! place; `QCore.MemberDefinitionIdentity`): a member closure's candidate
//! names the definition its designator denotes, not only the name.
//!
//! Card MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL opened a member whose
//! designator's name another unit of the view also gives a static function
//! ([`crate::member_erased_formal::ambiguous_designator`]): a candidate's
//! contract or in-unit summary is found by name, so one unit's `log_cb`
//! summary was read for five other units' `log_cb`. A designator in a unit
//! denotes that unit's own definition when the unit defines the name with
//! internal linkage, and the external function otherwise (C11 6.2.2), so the
//! closure can name the definition instead of opening:
//!
//! * a designator whose name no other unit gives a static function stays the
//!   plain name, exactly as before;
//! * otherwise, a designator stored or handed in a unit that defines the name
//!   with internal linkage is that unit's static ([`qualified`] with the
//!   unit's identity, the SHA-256 of the preprocessed text the pre-pass read,
//!   [`unit_identity`]); one in a unit that does not is the external function
//!   ([`EXTERNAL`]). A unit without an identity (the declarations' unit,
//!   facts recorded before this card) keeps the set open: an unresolved
//!   definition never closes it;
//! * a deciding unit reads a qualified candidate by name only where the name
//!   denotes that definition there ([`resolve`]): its own static (its own
//!   identity, and it defines the name with internal linkage), or the
//!   external function where it defines no static of that name. Any other
//!   qualified candidate (another unit's static) keeps its qualified
//!   spelling, which names no contract, so it has no contract in force and
//!   the invocation is refused (`callback-uncontracted`). A contract is keyed
//!   by name and pinned over every site of that name, so nothing yet keys
//!   one to a definition.

use std::collections::{BTreeMap, BTreeSet};

use crate::callback_member_closure::MemberFacts;

/// The separator between a candidate's name and its definition.
pub const AT: char = '@';

/// The definition of a designator in a unit that does not define the name
/// with internal linkage: the external function.
pub const EXTERNAL: &str = "external";

/// A unit's identity: the SHA-256 of the preprocessed text its facts were
/// read from. Two units with equal identities have byte-identical text, so a
/// static function of one is the same definition as the other's.
#[must_use]
pub fn unit_identity(source: &str) -> String {
    qcore_schemas::sha256_hex(source.as_bytes())
}

/// The candidate spelling of `name` defined by `definition` (a unit's
/// identity or [`EXTERNAL`]).
#[must_use]
pub fn qualified(name: &str, definition: &str) -> String {
    format!("{name}{AT}{definition}")
}

/// A candidate's name and, when it is qualified, its definition.
#[must_use]
pub fn split(candidate: &str) -> (&str, Option<&str>) {
    match candidate.split_once(AT) {
        Some((name, definition)) => (name, Some(definition)),
        None => (candidate, None),
    }
}

/// The candidate a designator `name` stored or handed in `units[unit]`
/// contributes, over `internal` (each name with the units defining a static
/// function of it, [`crate::member_erased_formal::internal_units`]). `Err`
/// with why it opens the member: its definition is not resolved.
///
/// # Errors
/// The designator may denote a static function of another unit and the
/// storing unit has no identity.
pub fn candidate(
    internal: &BTreeMap<String, BTreeSet<usize>>,
    units: &[&MemberFacts],
    unit: usize,
    name: &str,
) -> Result<String, String> {
    if crate::member_erased_formal::ambiguous_designator(internal, unit, name).is_none() {
        return Ok(name.to_owned());
    }
    let facts = units[unit];
    match &facts.unit {
        Some(identity) if facts.internal.contains(name) => Ok(qualified(name, identity)),
        Some(_) => Ok(qualified(name, EXTERNAL)),
        None => Err(format!(
            "`{name}` names a static function of another unit, and the unit storing it has no \
             identity, so its definition is not resolved"
        )),
    }
}

/// The candidates as a deciding unit reads them: a qualified candidate
/// becomes its plain name only where that name denotes its definition in the
/// deciding unit (`own` its identity, `internal` the names it defines with
/// internal linkage); any other keeps its qualified spelling, which names no
/// contract.
#[must_use]
pub fn resolve(
    candidates: BTreeSet<String>,
    own: Option<&str>,
    internal: &BTreeSet<String>,
) -> BTreeSet<String> {
    candidates
        .into_iter()
        .map(|candidate| {
            let (name, definition) = split(&candidate);
            let denoted = match definition {
                None => return candidate,
                Some(EXTERNAL) => !internal.contains(name),
                Some(identity) => own == Some(identity) && internal.contains(name),
            };
            if denoted { name.to_owned() } else { candidate }
        })
        .collect()
}

/// [`resolve`] in the unit being analysed: its identity is the SHA-256 of
/// its analysed preprocessed text, and its statics are those its facts
/// record. Without an analysed unit no qualified candidate resolves.
#[must_use]
pub fn resolve_here(candidates: BTreeSet<String>) -> BTreeSet<String> {
    if candidates
        .iter()
        .all(|candidate| split(candidate).1.is_none())
    {
        return candidates;
    }
    let own = crate::typed_access_path::with_indirect_call_unit(|unit| {
        (unit.source_sha256(), unit.member_facts().internal.clone())
    });
    match own {
        Some((identity, internal)) => resolve(candidates, Some(&identity), &internal),
        None => candidates,
    }
}

/// `IDENTITY_VECTORS` (`QCore.MemberDefinitionIdentity.vectors`): the units
/// defining a static `f`, the storing unit, its identity (`None` none), and
/// the candidate its designator `f` contributes (`None` open).
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub(crate) const IDENTITY_VECTORS: &[(&[usize], usize, Option<&str>, Option<&str>)] = &[
    // No other unit's static: the plain name.
    (&[], 0, Some("u0"), Some("f")),
    (&[0], 0, Some("u0"), Some("f")),
    // Another unit's static: the storing unit's own, or the external one.
    (&[0, 1], 0, Some("u0"), Some("f@u0")),
    (&[1], 0, Some("u0"), Some("f@external")),
    // No identity: open.
    (&[0, 1], 0, None, None),
    (&[1], 0, None, None),
];

/// `RESOLVE_VECTORS` (`QCore.MemberDefinitionIdentity.resolveVectors`): a
/// candidate, the deciding unit's identity, whether it defines `f` static,
/// and what it reads (the plain name, or the candidate kept qualified).
#[cfg(test)]
pub(crate) const RESOLVE_VECTORS: &[(&str, Option<&str>, bool, &str)] = &[
    ("f", Some("u0"), true, "f"),
    ("f", None, false, "f"),
    ("f@u0", Some("u0"), true, "f"),
    ("f@u1", Some("u0"), true, "f@u1"),
    ("f@u0", Some("u0"), false, "f@u0"),
    ("f@u0", None, true, "f@u0"),
    ("f@external", Some("u0"), false, "f"),
    ("f@external", Some("u0"), true, "f@external"),
    ("f@external", None, false, "f"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::callback_member_closure::{closure, vector_units};

    #[test]
    fn identity_vectors_hold() {
        for (defining, unit, identity, expected) in IDENTITY_VECTORS {
            let mut units = [MemberFacts::default(), MemberFacts::default()];
            for at in *defining {
                units[*at].internal.insert("f".to_owned());
            }
            units[*unit].unit = identity.map(str::to_owned);
            let views = units.iter().collect::<Vec<_>>();
            let internal = crate::member_erased_formal::internal_units(&views);
            assert_eq!(
                candidate(&internal, &views, *unit, "f").ok().as_deref(),
                *expected,
                "{defining:?} {unit} {identity:?}"
            );
        }
    }

    #[test]
    fn resolve_vectors_hold() {
        for (candidate, own, defines, expected) in RESOLVE_VECTORS {
            let internal = if *defines {
                BTreeSet::from(["f".to_owned()])
            } else {
                BTreeSet::new()
            };
            let got = resolve(BTreeSet::from([(*candidate).to_owned()]), *own, &internal);
            assert_eq!(
                got,
                BTreeSet::from([(*expected).to_owned()]),
                "{candidate} {own:?} {defines}"
            );
        }
    }

    /// Fluent Bit's shape: two units each store their own static `log_cb`.
    /// The run closes over both definitions; each unit reads its own by
    /// name and keeps the other's qualified.
    #[test]
    fn two_units_own_statics_close_by_definition() {
        let mut units = vector_units(&[
            (0, "T.f", "fn:log_cb"),
            (0, "static:log_cb", ""),
            (1, "T.f", "fn:log_cb"),
            (1, "static:log_cb", ""),
        ]);
        units[0].unit = Some("u0".to_owned());
        units[1].unit = Some("u1".to_owned());
        let views = units.iter().collect::<Vec<_>>();
        let set = closure(&views, "T.f").expect("closed by definition");
        assert_eq!(
            set,
            BTreeSet::from(["log_cb@u0".to_owned(), "log_cb@u1".to_owned()])
        );
        let internal = BTreeSet::from(["log_cb".to_owned()]);
        assert_eq!(
            resolve(set.clone(), Some("u0"), &internal),
            BTreeSet::from(["log_cb".to_owned(), "log_cb@u1".to_owned()])
        );
        // A unit with byte-identical text (two build variants) is the same
        // definition.
        units[1].unit = Some("u0".to_owned());
        let views = units.iter().collect::<Vec<_>>();
        let set = closure(&views, "T.f").expect("closed");
        assert_eq!(set, BTreeSet::from(["log_cb@u0".to_owned()]));
        assert_eq!(
            resolve(set, Some("u0"), &internal),
            BTreeSet::from(["log_cb".to_owned()])
        );
    }

    /// A designator in a unit that does not define the name is the
    /// external function, read by name only where no static shadows it.
    #[test]
    fn an_external_designator_beside_another_static() {
        let mut units = vector_units(&[(0, "T.f", "fn:g"), (1, "static:g", "")]);
        units[0].unit = Some("u0".to_owned());
        units[1].unit = Some("u1".to_owned());
        let views = units.iter().collect::<Vec<_>>();
        let set = closure(&views, "T.f").expect("closed");
        assert_eq!(set, BTreeSet::from(["g@external".to_owned()]));
        assert_eq!(
            resolve(set.clone(), Some("u0"), &BTreeSet::new()),
            BTreeSet::from(["g".to_owned()])
        );
        assert_eq!(
            resolve(set, Some("u1"), &BTreeSet::from(["g".to_owned()])),
            BTreeSet::from(["g@external".to_owned()])
        );
    }

    /// Facts without an identity (the declarations' unit, older facts) keep
    /// an ambiguous designator open, as before this card.
    #[test]
    fn a_unit_without_identity_keeps_it_open() {
        let units = vector_units(&[
            (0, "T.f", "fn:log_cb"),
            (0, "static:log_cb", ""),
            (1, "static:log_cb", ""),
        ]);
        let views = units.iter().collect::<Vec<_>>();
        assert!(closure(&views, "T.f").is_err());
    }
}
