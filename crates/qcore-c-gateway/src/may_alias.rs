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

//! C02-P-ALIAS — the bounded may-alias refinement over declared names.
//!
//! ## The boundary this closes
//!
//! Card C02-P recorded, and deliberately did not repair, a property of the
//! whole resource projection rather than of its own admission
//! (`docs/reports/remaining-c02-p/README.md` §6): **two distinct declared names
//! may denote the same object, and a name-based projection relates them not at
//! all.** The measured shape was
//!
//! ```c
//! void w(struct b_handle *a, struct b_handle *b) { b_release(a); b_probe(b); }
//! ```
//!
//! which answered `Safe`. Nothing in the body establishes `a != b`, so the
//! borrow of `b` may read an object `b_release` has already destroyed. The
//! projection said nothing about `b` because it had bound nothing to `b`, and
//! *silence about a name is what made the answer `Safe`*.
//!
//! ## The rule, v1
//!
//! A **use** of a name `Y` at a position the projection models as reading its
//! actual is *unresolved* — never `Safe` — when this body released some other
//! name `X` on the same path and every one of the following holds:
//!
//! 1. `X` and `Y` are **distinct declared names** of the same function;
//! 2. the declared types of both may be **one pointer to one record**, read
//!    from the same preprocessed token stream every other typed rule reads
//!    ([`crate::record_pointer_class`], `FunctionTypes::pointed_records`).
//!    A typedef is a synonym (C11 6.7.8p3), so `struct TAG *`, `S *` and a
//!    typedef of either are one type, qualified or not, struct or union. A
//!    type whose record is not read is related to every record pointer. Card
//!    MAY-ALIAS-TYPEDEF-RECORD; until it, exactly `struct TAG *` was read;
//! 3. the release of `X` **took effect on this path** and `X` has not been
//!    rebound since;
//! 4. neither **discharge** applies (below).
//!
//! Card ALIAS-LOCALS lifted v1's third premise, "at least one of the two is a
//! formal parameter". Two same-tagged **locals** are now related exactly like
//! any other pair. That bound was a blast-radius choice, never a soundness
//! argument, and it was launderable: `one = p; two = q; b_release(one);
//! b_probe(two);` is the card's own measured shape written through locals, and
//! v1 answered `Safe` for it.
//!
//! The rule only ever *adds* an `UnknownAlias` diagnostic. It never removes
//! one, never suppresses a leak and never converts an `Unsafe` into anything
//! else, so the movement it can cause is exactly `Safe` → `Unknown`.
//!
//! ## The three relation kinds
//!
//! **Peer** (above) is a *may*-alias relation read from declared types alone.
//! Two further kinds are decided against the projection's own bindings at the
//! use, in [`crate::legacy_c`]:
//!
//! * **provenance-distinct** — `Y` is bound to exactly one live identity *this
//!   body acquired*, so no peer's release can have reached it. A discharge;
//! * **definite alias** — [`definitely_aliased`]: the projection has bound `X`
//!   and `Y` to the *same* single non-null identity, so they are not merely
//!   *able* to denote one object, they *do*. Not a discharge: a strengthening.
//!
//! ## The three discharges
//!
//! * **Provenance.** `Y` is bound, at the use, to exactly one live identity
//!   *this body acquired* — not a caller-held entry site. A body-made
//!   acquisition returns an object distinct from every object live when it ran,
//!   and the projection's own identity for `Y` is then what answers the
//!   question. Decided in [`crate::legacy_c`] against the abstract state, not
//!   here. This is also the discharge that covers ALIAS-LOCALS' first
//!   local-specific case, a local bound from a body acquisition.
//! * **Released-here provenance** (card **MAY-ALIAS-RELEASED-HERE**). Every
//!   release of `X` on every path reaching the use was of a freshly acquired
//!   heap identity created by *this* body after `Y` was last bound, and `X`
//!   did not escape before the release. Because `Y` already held its value
//!   before `X` was acquired and was never rebound or copied from `X`, `X`'s
//!   release cannot have destroyed `Y`'s object. Computed flow-sensitively in
//!   [`crate::legacy_c`] alongside `released` and `distinct`. **A definite
//!   alias defeats it**, just like pointer inequality.
//! * **Pointer inequality.** A branch on `X != Y` (or `X == Y`) reaching the
//!   use on the distinct edge. Decided flow-sensitively in [`crate::legacy_c`]
//!   through `LegacyInstruction::BranchOnDistinct`; a rebinding of either name
//!   drops the fact. **A definite alias defeats it**: a source-level branch may
//!   not overrule the projection's own identity model, and refusing there is
//!   strictly the more refusing answer.
//!
//! Which releases have run and which guards hold are computed by
//! `legacy_c::alias_facts`, a **separate** forward fixed point over the CFG that
//! never touches the custody state. That separation is measured rather than
//! stylistic — see `C02-P-ALIAS-LEAK-ORDER` in the card report.
//!
//! ## The verdict for a definite alias, decided rather than assumed
//!
//! When `X` and `Y` are a definite alias and `X`'s release reached the identity
//! `Y` denotes, the read is not "may read a destroyed object" but "does read
//! one". The published claim is nevertheless the same existing `UnknownAlias`,
//! and that is a deliberate decision recorded in
//! `docs/reports/remaining-alias-locals/README.md` §3: every stronger kind this
//! checker owns (`DoubleRelease`, `ReleaseAfterEscape`, `CustodyConflict`,
//! `Leak`) names a different event *and* belongs to the class
//! `classify_diagnostics` publishes as `Unsafe`, i.e. as a validated reachable
//! violation. This rule establishes neither that the callee dereferences its
//! `Borrowed` actual nor that the path is feasible, so naming it a violation
//! would manufacture an upstream defect allegation. Giving `Borrowed` positions
//! an implemented liveness precondition is a separate, larger change and is
//! recorded as the named follow-on `ALIAS-LOCALS-BORROW-LIVENESS`.
//!
//! ## What is deliberately outside this rule
//!
//! * a function whose declarations the reader **refused**: no type sharing is
//!   established there, so the precondition of the rule never holds and the
//!   pre-existing answer stands (`C02-P-ALIAS-UNTYPED`);
//! * names whose declared type is read and is not one pointer to a record —
//!   `void *`, multi-star (`C02-P-ALIAS-UNTYPED`). A definite
//!   alias between two such names is *not* related either: the definite-alias
//!   kind refines the peer relation, it never widens it;
//! * **consuming** an argument, as opposed to releasing it
//!   (`C02-P-ALIAS-CONSUME`);
//! * uses that are not modeled reads of the pointer — a scalar-field no-op, a
//!   branch condition, an `Out` slot address (`C02-P-ALIAS-USES`).
//!
//! Card **MAY-ALIAS-SCALAR-POINTEE** closed the scalar-pointer limit: single-level
//! scalar pointers now carry their canonical C11 6.5p7 pointee class (with signed
//! and unsigned corresponding integer types sharing a class, and character types
//! `char` / `signed char` / `unsigned char` relating to every object class), while
//! distinct non-character scalar and record classes stay disjoint. Only the reader
//! of Clang's tree relates a pair with a scalar class on either side, because only
//! it asks the discharges of `legacy_scalar_pair` (card SCALAR-POINTEE-COMBINED).
//!
//! Each is a *retained* pre-existing answer, never a new admission.
//!
//! ## Reads that start from no name of the body
//!
//! A file-scope name has no class here, and a pointer loaded in the same
//! expression (`h->m->n`) has no name. `legacy_source_record_reads` finds those
//! reads in Clang's tree and relates them by [`source_read_obliges`].
//!
//! * a file-scope name (card MAY-ALIAS-FILE-SCOPE-NAME): `g->n` after a release
//!   of `q`, and `p->n` after a release of `g`;
//! * a loaded pointer (card MAY-ALIAS-LOADED-POINTER): `h->m->n`, the read of `h`
//!   that loads it, and a view of a name as another record.
//! * a released place (card MAY-ALIAS-RELEASED-PLACE): `q->n` after a release
//!   of `h->m` ([`source_release_obliges`]).

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{ResourceFunctionContract, ResourceParameterMode};

use crate::record_pointer_class::{PointedNames, PointedRecord, related, scalar_pair};
use crate::typed_field_access::FunctionTypes;

/// Card **UNREAD-MEMBER-SPELLINGS**, `QCore.MayAlias.carries`: whether an
/// access whose first step from a name is `step` reads the record the name
/// points to, so that it carries the obligation on the name's peers. `->`
/// selects a member of it by itself; `*` and `[]` do when the name is a
/// pointer to a record; `.` reads the named object, not through a pointer.
pub(crate) fn carries_obligation(step: &str, record_pointer: bool) -> bool {
    match step {
        "->" => true,
        "*" | "[]" => record_pointer,
        _ => false,
    }
}

/// Card **MAY-ALIAS-ELEMENT-INEQUALITY**, `QCore.MayAlias.offsetComparable`:
/// whether a read through an own name at `exact_zero_offset` may be discharged
/// by a pointer-inequality guard (`p != q`). Only exact offset 0 (`p->n`,
/// `(*p).n`, `p[0].n`, `0[p].n`) is separated by `p != q`; non-zero or
/// variable offsets (`p[1].n`, `p[i].n`, `(p + 1)->n`, `(p + i)->n`) are not.
pub(crate) fn offset_comparable(exact_zero_offset: bool) -> bool {
    exact_zero_offset
}

/// Where a name is declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NameScope {
    /// A parameter or local of the body.
    Own,
    File,
}

/// What a record is read through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadThrough {
    Name(NameScope),
    /// A name of the body, read only to load the pointer of another read
    /// (`h` in `h->m->n`) or viewed as another record. The typed rules relate
    /// no such read.
    NameToLoad,
    /// A pointer read from memory, returned by a call or computed.
    Loaded,
}

/// Cards **MAY-ALIAS-FILE-SCOPE-NAME** and **MAY-ALIAS-LOADED-POINTER**,
/// `QCore.MayAlias.sourceReadObliges`: whether the reader of Clang's tree
/// (`legacy_source_record_reads`) relates a record read to a release through a
/// name of `peer`, when the two may be one record. Card
/// **MAY-ALIAS-POINTER-MEMBER-TEST** relates two names of the body here too.
pub(crate) fn source_read_obliges(read: ReadThrough, peer: NameScope) -> bool {
    use NameScope::{File, Own};
    use ReadThrough::{Loaded, Name, NameToLoad};
    match (read, peer) {
        // MAY-ALIAS-FILE-SCOPE-NAME: either name is declared at file scope.
        (Name(File), _) | (Name(Own) | NameToLoad, File) => true,

        // MAY-ALIAS-POINTER-MEMBER-TEST: the typed rules relate two names of
        // the body too, but ask nothing about a branch on a pointer member.
        (Name(Own), Own) => true,

        // MAY-ALIAS-LOADED-POINTER: the pointer has no name, or the typed
        // rules do not ask about the name.
        (NameToLoad, Own) | (Loaded, _) => true,
    }
}

/// What a release goes through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReleasedThrough {
    Name(NameScope),
    /// A pointer read from memory, returned by a call or computed.
    Place,
}

/// Card **MAY-ALIAS-RELEASED-PLACE**, `QCore.MayAlias.sourceReadObliges`: a
/// release of `h->m` is related to every read of its record.
pub(crate) fn source_release_obliges(read: ReadThrough, released: ReleasedThrough) -> bool {
    match released {
        ReleasedThrough::Name(scope) => source_read_obliges(read, scope),
        ReleasedThrough::Place => true,
    }
}

/// The declared record-pointer classes of one function body.
#[derive(Clone, Debug, Default)]
pub(crate) struct MayAliasClasses {
    /// Name -> the records its declared type points to, read through typedefs
    /// ([`crate::record_pointer_class`]). A name declared in two scopes has
    /// both.
    records: PointedNames,
}

impl MayAliasClasses {
    /// Read the classes from the same declaration facts every other typed rule
    /// reads. A function whose declarations were refused yields no class at
    /// all, so it relates no pair of names.
    ///
    /// Whether a name is a formal parameter is deliberately **not** read here.
    /// v1 required at least one formal in every related pair; card ALIAS-LOCALS
    /// lifted that bound, and the caller-held half of the question is answered
    /// where it belongs — by the provenance discharge, against the entry sites
    /// the projection itself records.
    pub(crate) fn read(types: &FunctionTypes) -> Self {
        Self {
            records: types.pointed_records().clone(),
        }
    }

    /// The names whose release leaves a use of `used` unresolved, in a stable
    /// order. Empty whenever the rule's precondition does not hold, which is
    /// the pre-existing answer. Two names whose classes are a scalar pair
    /// ([`scalar_pair`]) are not among them: `legacy_source_record_reads`
    /// alone relates those, because it alone asks what discharges them.
    pub(crate) fn peers(&self, used: &str) -> Vec<String> {
        self.records
            .keys()
            .filter(|name| {
                self.any_pair(used, name, |one, other| {
                    related(one, other) && !scalar_pair(one, other)
                })
            })
            .cloned()
            .collect()
    }

    /// Whether a test of `one != other` can discharge a pair of this rule,
    /// whichever reader relates it.
    pub(crate) fn comparable(&self, one: &str, other: &str) -> bool {
        self.any_pair(one, other, related)
    }

    fn any_pair(
        &self,
        one: &str,
        other: &str,
        holds: impl Fn(&PointedRecord, &PointedRecord) -> bool,
    ) -> bool {
        let (Some(left), Some(right)) = (self.records.get(one), self.records.get(other)) else {
            return false;
        };
        one != other
            && left
                .iter()
                .any(|left| right.iter().any(|right| holds(left, right)))
    }
}

/// What the resource projection has bound to one name at one program point.
///
/// Exactly the three fields of `legacy_c::AbstractPointer`, borrowed so that
/// the decision below costs nothing per read. Kept here, away from the custody
/// state, so that the *decision* stays testable in isolation and so that
/// nothing in this module can write to a projection state.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Denotation<'a> {
    pub(crate) targets: &'a BTreeSet<usize>,
    pub(crate) unknown: bool,
    pub(crate) may_be_null: bool,
}

impl Denotation<'_> {
    /// The single non-null identity this name denotes, when the projection
    /// committed to exactly one. `None` for an unknown, ambiguous, unbound or
    /// possibly-null binding — every case in which two such names might still
    /// denote different objects.
    ///
    /// Card `ALIAS-LOCALS-BORROW-LIVENESS` reads the same commitment for a
    /// different question — whether *one* name's identity is definitely dead —
    /// in [`crate::borrow_liveness`]. Sharing this accessor is deliberate: the
    /// two rules must agree on what "the projection committed" means, and
    /// neither may relax it.
    pub(crate) fn settled(&self) -> Option<usize> {
        (!self.unknown && !self.may_be_null && self.targets.len() == 1)
            .then(|| self.targets.iter().copied().next())
            .flatten()
    }
}

/// ALIAS-LOCALS: whether the projection's own bindings show that two names
/// denote **one** object here — the third relation kind.
///
/// This is not a discharge and it never relates a pair the declared types do
/// not already relate. Its one effect is that a pointer-inequality guard cannot
/// discharge such a pair: the branch asserts the two names are distinct while
/// the projection's identity model says they are the same object, and refusing
/// on that contradiction is strictly the more refusing answer.
pub(crate) fn definitely_aliased(one: Denotation<'_>, other: Denotation<'_>) -> bool {
    match (one.settled(), other.settled()) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

/// The root name a canonical place dereferences: the identifier before the
/// first `->`, `.` or `[`.
///
/// `"storage->cio"` yields `"storage"`, `"b"` yields `"b"`. An indirect place
/// (`"*out"`) yields `None`: it names a slot, not a pointer this rule relates.
pub(crate) fn place_root(place: &str) -> Option<&str> {
    if place.starts_with('*') {
        return None;
    }
    let end = place
        .find(['.', '['])
        .into_iter()
        .chain(place.find("->"))
        .min()
        .unwrap_or(place.len());
    let root = &place[..end];
    (!root.is_empty()).then_some(root)
}

/// Propagate pointer-inequality facts across a plain-name copy
/// `destination = source` (`LegacyInstruction::Alias`).
///
/// Any inequality fact mentioning `destination` is dropped first because
/// `destination`'s previous value is overwritten. Then, for every `other`
/// proved distinct from `source`, the copied value in `destination` is also
/// distinct from `other` (`destination != other` holds because all pairs
/// mentioning `destination` were just removed). A self-copy
/// (`destination == source`) leaves existing facts intact. Non-plain places
/// (`p->f`, `*out`) are ignored here and handled by standard rebinding.
pub(crate) fn propagate_distinct_copy(
    distinct: &mut BTreeSet<(String, String)>,
    destination: &str,
    source: &str,
) {
    if place_root(destination) != Some(destination)
        || place_root(source) != Some(source)
        || destination == source
    {
        return;
    }
    distinct.retain(|(left, right)| left != destination && right != destination);
    let propagated = distinct
        .iter()
        .filter_map(|(left, right)| {
            let other = if left == source {
                right.as_str()
            } else if right == source {
                left.as_str()
            } else {
                return None;
            };
            let pair = if destination <= other {
                (destination.to_owned(), other.to_owned())
            } else {
                (other.to_owned(), destination.to_owned())
            };
            Some(pair)
        })
        .collect::<Vec<_>>();
    distinct.extend(propagated);
}

/// Card **MAY-ALIAS-RELEASED-HERE**: record that `name` has just received a
/// freshly acquired heap identity created by this body.
///
/// Any other currently-fresh name `other` adds `name` to its tainted set
/// (because `name` was rebound after `other` was acquired), and `name` itself
/// begins with an empty tainted set.
pub(crate) fn record_fresh_acquisition(
    fresh_tainted: &mut BTreeMap<String, BTreeSet<String>>,
    name: &str,
) {
    for (other, tainted) in fresh_tainted.iter_mut() {
        if other != name {
            tainted.insert(name.to_owned());
        }
    }
    fresh_tainted.insert(name.to_owned(), BTreeSet::new());
}

/// Card SCALAR-POINTEE-COMBINED: whether a call may keep or hand on what is
/// passed at a position of this mode, so that what it returns may be that
/// object (`QCore.MayAlias.takesOver`).
pub(crate) fn takes_over(mode: &ResourceParameterMode) -> bool {
    !matches!(
        mode,
        ResourceParameterMode::Borrowed
            | ResourceParameterMode::Owned { .. }
            | ResourceParameterMode::Out { .. }
    )
}

/// The positions a call of `contract` may take over on some return: those of
/// such a mode, and those a clause beside a `resource_borrowed` one says are
/// consumed or released by what the call returns.
pub(crate) fn taken_positions(contract: &ResourceFunctionContract) -> BTreeSet<usize> {
    contract
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, mode)| takes_over(mode))
        .map(|(at, _)| at)
        .chain(
            contract
                .ptr_nullness_handoffs
                .iter()
                .map(|one| one.param_index),
        )
        .chain(
            contract
                .conditional_releases
                .iter()
                .map(|one| one.param_index),
        )
        .collect()
}

/// Card SCALAR-POINTEE-COMBINED: what may denote the result of a call that took
/// over the objects of `taken`, which `name` receives: it is one of those or a
/// new one. `None` when it may be an object this body did not make.
///
/// When every object taken was fresh, the result is as fresh as the oldest of
/// them: the taken names, and what was bound since any of their acquisitions,
/// may denote it (`QCore.MayAlias.adopted`). An argument of `None` has no plain
/// name.
pub(crate) fn adopted_tainted(
    fresh_tainted: &BTreeMap<String, BTreeSet<String>>,
    name: &str,
    taken: &[Option<&str>],
) -> Option<BTreeSet<String>> {
    let mut tainted = BTreeSet::new();
    for one in taken {
        let one = (*one)?;
        tainted.extend(fresh_tainted.get(one)?.iter().cloned());
        tainted.insert(one.to_owned());
    }
    tainted.remove(name);
    Some(tainted)
}

/// Card **MAY-ALIAS-RELEASED-HERE**: record that plain name `name` was rebound
/// to a non-fresh value (including a copy `name = p`).
///
/// `name` is no longer known fresh, and every currently-fresh name adds `name`
/// to its tainted set because `name` was bound *after* that acquisition.
pub(crate) fn record_rebind_for_fresh(
    fresh_tainted: &mut BTreeMap<String, BTreeSet<String>>,
    name: &str,
) {
    fresh_tainted.remove(name);
    for tainted in fresh_tainted.values_mut() {
        tainted.insert(name.to_owned());
    }
}

/// Card **MAY-ALIAS-RELEASED-HERE**: record that `name` may have escaped
/// (stored into memory, consumed, retained, or passed to an unmodeled effect),
/// so its freshness can no longer discharge a subsequent release.
pub(crate) fn record_escape_for_fresh(
    fresh_tainted: &mut BTreeMap<String, BTreeSet<String>>,
    name: &str,
) {
    fresh_tainted.remove(name);
}

/// Card **MAY-ALIAS-RELEASED-HERE**: record a release of `name`, joining its
/// release provenance in the finite-height lattice
/// `NotReleased < FreshReleased(T) < UnrestrictedReleased`.
///
/// `name` is removed from `fresh_tainted` because the freshly acquired object
/// has now been released. If `name` was fresh with tainted set `T`, that
/// `FreshReleased(T)` is joined with any prior release provenance for `name`;
/// otherwise `name` moves to `UnrestrictedReleased` (absent from
/// `released_fresh_tainted`).
pub(crate) fn record_release_provenance(
    released: &mut BTreeSet<String>,
    fresh_tainted: &mut BTreeMap<String, BTreeSet<String>>,
    released_fresh_tainted: &mut BTreeMap<String, BTreeSet<String>>,
    name: &str,
) {
    let was_released = !released.insert(name.to_owned());
    let current_fresh = fresh_tainted.remove(name);
    match (was_released, current_fresh) {
        (false, Some(tainted)) => {
            released_fresh_tainted.insert(name.to_owned(), tainted);
        }
        (true, Some(tainted)) => {
            if let Some(existing) = released_fresh_tainted.get_mut(name) {
                existing.extend(tainted);
            }
        }
        (_, None) => {
            released_fresh_tainted.remove(name);
        }
    }
}

/// Card **MAY-ALIAS-RELEASED-HERE**: join `incoming`'s release provenance and
/// freshness facts into `self` in their respective finite-height
/// join-semilattices.
///
/// Must be called **before** extending `self_released` with
/// `incoming_released`, because the lattice distinguishes `NotReleased` from
/// `UnrestrictedReleased` by membership in `released`.
pub(crate) fn join_release_provenance(
    self_released: &BTreeSet<String>,
    self_fresh_tainted: &mut BTreeMap<String, BTreeSet<String>>,
    self_released_fresh_tainted: &mut BTreeMap<String, BTreeSet<String>>,
    incoming_released: &BTreeSet<String>,
    incoming_fresh_tainted: &BTreeMap<String, BTreeSet<String>>,
    incoming_released_fresh_tainted: &BTreeMap<String, BTreeSet<String>>,
) {
    for name in incoming_released {
        let self_was_released = self_released.contains(name);
        let inc_fresh = incoming_released_fresh_tainted.get(name);
        if !self_was_released {
            if let Some(tainted) = inc_fresh {
                self_released_fresh_tainted.insert(name.clone(), tainted.clone());
            }
        } else {
            match (self_released_fresh_tainted.get_mut(name), inc_fresh) {
                (Some(self_tainted), Some(inc_tainted)) => {
                    self_tainted.extend(inc_tainted.iter().cloned());
                }
                (Some(_), None) => {
                    self_released_fresh_tainted.remove(name);
                }
                (None, _) => {}
            }
        }
    }
    self_fresh_tainted.retain(|name, self_tainted| {
        if let Some(inc_tainted) = incoming_fresh_tainted.get(name) {
            self_tainted.extend(inc_tainted.iter().cloned());
            true
        } else {
            false
        }
    });
}

/// Card **MAY-ALIAS-RELEASED-HERE**: whether every release of `peer` on every
/// path reaching this point was of a freshly acquired, unescaped body identity
/// created after `place` was last bound.
pub(crate) fn released_here_discharges(
    released_fresh_tainted: &BTreeMap<String, BTreeSet<String>>,
    place: &str,
    peer: &str,
) -> bool {
    released_fresh_tainted
        .get(peer)
        .is_some_and(|tainted| !tainted.contains(place))
}

#[cfg(test)]
mod tests {
    use qcore_schemas::contract::{
        ConditionalReleaseEffect, PtrNullnessHandoffEffect, ResourceReturnMode,
    };
    use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

    use super::*;
    use crate::typed_field_access::TypedAccessModel;

    /// Card SCALAR-POINTEE-COMBINED: what a call took over may be its result, so
    /// the taken name stays tainted beside what may denote its object.
    #[test]
    fn a_taken_name_may_denote_the_result() {
        let fresh = BTreeMap::from([("u".to_owned(), BTreeSet::from(["x".to_owned()]))]);
        assert_eq!(
            adopted_tainted(&fresh, "m", &[Some("u")]),
            Some(BTreeSet::from(["u".to_owned(), "x".to_owned()]))
        );
        assert_eq!(adopted_tainted(&fresh, "m", &[Some("t")]), None);
        assert_eq!(adopted_tainted(&fresh, "m", &[None]), None);
    }

    fn texts(source: &str) -> Vec<&str> {
        let bytes = source.as_bytes();
        let mut tokens = Vec::new();
        let mut cursor = 0;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if byte.is_ascii_whitespace() {
                cursor += 1;
            } else if byte.is_ascii_alphanumeric() || byte == b'_' {
                let start = cursor;
                while cursor < bytes.len()
                    && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'_')
                {
                    cursor += 1;
                }
                tokens.push(&source[start..cursor]);
            } else {
                tokens.push(&source[cursor..cursor + 1]);
                cursor += 1;
            }
        }
        tokens
    }

    const DECLARATIONS: &str = "struct rec { int state ; } ; struct other { int state ; } ; \
         typedef struct rec rec_t ; typedef rec_t * rec_p ;";

    /// Build the classes over one parameter list and one body.
    fn classes(parameters: &str, body: &str) -> MayAliasClasses {
        let unit: &'static str =
            Box::leak(format!("{DECLARATIONS} {parameters} {body}").into_boxed_str());
        let model = TypedAccessModel::read(&texts(unit));
        let parameter_texts: &'static [&'static str] =
            Box::leak(texts(Box::leak(parameters.to_owned().into_boxed_str())).into_boxed_slice());
        let body_texts: &'static [&'static str] =
            Box::leak(texts(Box::leak(body.to_owned().into_boxed_str())).into_boxed_slice());
        let protected = BTreeSet::new();
        let types = FunctionTypes::read(&model, parameter_texts, body_texts, &protected);
        MayAliasClasses::read(&types)
    }

    /// A binding of exactly one known, non-null identity.
    fn settled(site: usize) -> (BTreeSet<usize>, bool, bool) {
        (BTreeSet::from([site]), false, false)
    }

    fn denote(binding: &(BTreeSet<usize>, bool, bool)) -> Denotation<'_> {
        Denotation {
            targets: &binding.0,
            unknown: binding.1,
            may_be_null: binding.2,
        }
    }

    #[test]
    fn the_shared_access_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/record_access_obligation.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "access",
            |row| {
                let step = match row.str("step") {
                    "arrow" => "->",
                    "star" => "*",
                    "element" => "[]",
                    "dot" => ".",
                    other => panic!("unknown step `{other}`"),
                };
                carries_obligation(step, row.bool("record_pointer"))
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.assert_table(
            "pointed",
            |row| crate::record_pointer_class::vector_class(row.str("outer"), row.str("base")),
            |row| row.expected_str().to_owned(),
        );
        let class = |text: &str| match text {
            "unread" => PointedRecord::Unread,
            "character" => PointedRecord::Character,
            "scalarOne" => PointedRecord::Scalar("scalarOne".to_owned()),
            "scalarTwo" => PointedRecord::Scalar("scalarTwo".to_owned()),
            key => PointedRecord::Record(key.to_owned()),
        };
        harness.assert_table(
            "related",
            |row| related(&class(row.str("one")), &class(row.str("other"))),
            crate::decision_vectors::VectorRow::expected_bool,
        );
        let scope = |text: &str| match text {
            "own" => NameScope::Own,
            "file" => NameScope::File,
            other => panic!("unknown scope `{other}`"),
        };
        harness.assert_table(
            "source_read",
            |row| {
                let read = match row.str("through") {
                    "toLoad" => ReadThrough::NameToLoad,
                    "loaded" => ReadThrough::Loaded,
                    name => ReadThrough::Name(scope(name)),
                };
                let released = match row.str("peer") {
                    "place" => ReleasedThrough::Place,
                    name => ReleasedThrough::Name(scope(name)),
                };
                source_release_obliges(read, released)
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.assert_table(
            "pair",
            |row| {
                let (one, other) = (class(row.str("one")), class(row.str("other")));
                let pair = match (scalar_pair(&one, &other), related(&one, &other)) {
                    (true, true) => "scalar",
                    (false, true) => "records",
                    (false, false) => "none",
                    (true, false) => panic!("a scalar pair is related"),
                };
                pair.to_owned()
            },
            |row| row.expected_str().to_owned(),
        );
        harness.assert_table(
            "live",
            |row| {
                let targets = [row.str("one"), row.str("other")];
                crate::legacy_c::scalar_pair_route::vector_live(row.bool("known"), targets)
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.assert_table(
            "held",
            |row| {
                let writes = [row.str("one"), row.str("two")];
                crate::legacy_c::scalar_pair_route::vector_held(row.bool("parameter"), writes)
                    .to_owned()
            },
            |row| row.expected_str().to_owned(),
        );
        harness.assert_table(
            "owned",
            |row| {
                let (released, read) = (row.str("released"), row.str("read"));
                crate::legacy_c::owned_members::vector_owned(released, read)
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.assert_table(
            "takes_over",
            |row| {
                let nullable = false;
                let owner_parameter = 0;
                let mode = match row.str("mode") {
                    "borrowed" | "consumedOnNonnull" | "releasedOnReturn" => {
                        ResourceParameterMode::Borrowed
                    }
                    "owned" => ResourceParameterMode::Owned { nullable },
                    "out" => ResourceParameterMode::Out { nullable },
                    "consumed" => ResourceParameterMode::Consumed { nullable },
                    "released" => ResourceParameterMode::Released { nullable },
                    "releasedIfHeap" => ResourceParameterMode::ReleasedIfHeap { nullable },
                    "stored" => ResourceParameterMode::Stored {
                        owner_parameter,
                        nullable,
                    },
                    "removed" => ResourceParameterMode::Removed {
                        owner_parameter,
                        nullable,
                    },
                    other => panic!("unknown mode `{other}`"),
                };
                let result = ResourceReturnMode::Owned { nullable };
                let mut contract = ResourceFunctionContract::new(vec![mode], result);
                match row.str("mode") {
                    "consumedOnNonnull" => {
                        contract
                            .ptr_nullness_handoffs
                            .push(PtrNullnessHandoffEffect {
                                param_index: 0,
                                nullable,
                            });
                    }
                    "releasedOnReturn" => {
                        contract
                            .conditional_releases
                            .push(ConditionalReleaseEffect {
                                param_index: 0,
                                return_relation: ReturnRelation::new(RelationOp::Eq, 0),
                                nullable,
                            });
                    }
                    _ => {}
                }
                !taken_positions(&contract).is_empty()
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        harness.finish();
    }

    #[test]
    fn two_formals_of_the_same_record_pointer_type_are_peers() {
        let classes = classes("struct rec * a , struct rec * b", "");
        assert_eq!(classes.peers("a"), vec!["b".to_owned()]);
        assert_eq!(classes.peers("b"), vec!["a".to_owned()]);
    }

    #[test]
    fn different_record_tags_are_never_peers() {
        let classes = classes("struct rec * a , struct other * b", "");
        assert!(classes.peers("a").is_empty());
        assert!(classes.peers("b").is_empty());
    }

    #[test]
    fn a_formal_and_a_local_of_the_same_type_are_peers_in_both_directions() {
        let classes = classes("struct rec * a", "struct rec * held ;");
        assert_eq!(classes.peers("a"), vec!["held".to_owned()]);
        assert_eq!(classes.peers("held"), vec!["a".to_owned()]);
    }

    /// ALIAS-LOCALS moves v1's blast-radius bound: two locals of one declared
    /// class are peers, in both directions, with no formal in the function at
    /// all. This assertion is the exact inverse of v1's
    /// `two_locals_are_not_peers_in_v1`, which is why the pin moves rather than
    /// being deleted.
    #[test]
    fn two_locals_of_one_class_are_peers() {
        let classes = classes("int n", "struct rec * one ; struct rec * two ;");
        assert_eq!(classes.peers("one"), vec!["two".to_owned()]);
        assert_eq!(classes.peers("two"), vec!["one".to_owned()]);
    }

    /// The load-bearing negative half survives the lift unchanged: two locals
    /// of *different* declared classes stay unrelated, so the relation is still
    /// the declared type and not "any two pointers".
    #[test]
    fn two_locals_of_different_classes_are_still_unrelated() {
        let classes = classes("int n", "struct rec * one ; struct other * two ;");
        assert!(classes.peers("one").is_empty());
        assert!(classes.peers("two").is_empty());
    }

    /// A three-name class relates every ordered pair, formal or not.
    #[test]
    fn a_three_name_class_relates_every_pair() {
        let classes = classes("struct rec * a , struct rec * b", "struct rec * held ;");
        assert_eq!(classes.peers("a"), vec!["b".to_owned(), "held".to_owned()]);
        assert_eq!(classes.peers("held"), vec!["a".to_owned(), "b".to_owned()]);
    }

    /// A name is never its own peer, so a release through it is judged by the
    /// existing double-release model rather than by this rule.
    #[test]
    fn a_name_is_never_its_own_peer() {
        let classes = classes("struct rec * a , struct rec * b", "");
        assert!(!classes.peers("a").contains(&"a".to_owned()));
    }

    /// A refused declaration establishes no sharing, so the pre-existing answer
    /// stands (`C02-P-ALIAS-UNTYPED`).
    #[test]
    fn an_unreadable_function_relates_nothing() {
        let classes = classes(
            "struct rec * a",
            "void ( * hook ) ( int ) ; struct rec * held ;",
        );
        assert!(classes.peers("a").is_empty());
        assert!(classes.peers("held").is_empty());
    }

    /// A multi-star is not one pointer to a record.
    #[test]
    fn a_type_the_reader_will_not_commit_to_relates_nothing() {
        let classes = classes("struct rec * a , struct rec * * b", "");
        assert!(classes.peers("b").is_empty());
        assert!(classes.peers("a").is_empty());
    }

    /// Card MAY-ALIAS-TYPEDEF-RECORD: a typedef is a synonym, and a name no
    /// typedef of the unit declares may be any record pointer.
    #[test]
    fn a_typedef_has_the_class_of_its_record() {
        let of = |parameters: &str| classes(parameters, "").peers("a");
        assert_eq!(of("struct rec * a , rec_t * b"), vec!["b".to_owned()]);
        assert_eq!(of("rec_t * a , rec_p b"), vec!["b".to_owned()]);
        assert!(of("rec_t * a , struct other * b").is_empty());
        assert!(of("rec_t * a , rec_p * b").is_empty());
        assert_eq!(of("struct rec * a , missing_t * b"), vec!["b".to_owned()]);
        assert!(of("struct rec * a , int * b").is_empty());
    }

    /// Card MAY-ALIAS-SCALAR-POINTEE: same-typed scalar pointers (and signed/
    /// unsigned corresponding integer types) are peers, character pointers
    /// relate to every object class (C11 6.5p7), and distinct non-character
    /// scalar/record types stay disjoint.
    #[test]
    fn scalar_and_character_pointees_follow_c11_strict_aliasing() {
        // Card SCALAR-POINTEE-COMBINED: the rule over names leaves a scalar pair
        // to the reader of the tree; a test of the two names still tells them
        // apart.
        let of = |parameters: &str| {
            let classes = classes(parameters, "");
            assert!(classes.peers("a").is_empty(), "{parameters}");
            let related = classes.comparable("a", "b");
            assert_eq!(related, classes.comparable("b", "a"), "{parameters}");
            if related {
                vec!["b".to_owned()]
            } else {
                Vec::new()
            }
        };
        assert_eq!(of("int * a , int * b"), vec!["b".to_owned()]);
        assert_eq!(of("int * a , unsigned int * b"), vec!["b".to_owned()]);
        assert_eq!(of("const int * a , int * b"), vec!["b".to_owned()]);
        assert_eq!(of("int * a , char * b"), vec!["b".to_owned()]);
        assert_eq!(of("int * a , signed char * b"), vec!["b".to_owned()]);
        assert_eq!(of("int * a , unsigned char * b"), vec!["b".to_owned()]);
        assert_eq!(of("char * a , struct rec * b"), vec!["b".to_owned()]);
        assert_eq!(of("struct rec * a , char * b"), vec!["b".to_owned()]);
        assert_eq!(of("char * a , char * b"), vec!["b".to_owned()]);
        assert!(of("int * a , double * b").is_empty());
        assert!(of("int * a , short * b").is_empty());
        assert!(of("int * a , struct rec * b").is_empty());
        assert!(of("int * a , int * * b").is_empty());
        assert!(of("int * a , void * b").is_empty());
    }

    #[test]
    fn a_place_root_is_the_identifier_before_the_first_selection() {
        assert_eq!(place_root("storage->cio"), Some("storage"));
        assert_eq!(place_root("value.one"), Some("value"));
        assert_eq!(place_root("table[0]"), Some("table"));
        assert_eq!(place_root("b"), Some("b"));
        assert_eq!(place_root("*out"), None);
    }

    #[test]
    fn a_root_stops_at_whichever_selector_comes_first() {
        assert_eq!(place_root("a.b->c"), Some("a"));
        assert_eq!(place_root("a->b.c"), Some("a"));
    }

    // ----------------------------------------------------------------------
    // ALIAS-LOCALS: the definite-alias relation kind
    // ----------------------------------------------------------------------

    /// The positive direction: one identity, committed to on both sides.
    #[test]
    fn two_names_bound_to_one_identity_are_a_definite_alias() {
        let (one, two) = (settled(7), settled(7));
        assert!(definitely_aliased(denote(&one), denote(&two)));
    }

    /// Distinct identities are not, which is what keeps the kind from being
    /// vacuously true of every pair.
    #[test]
    fn two_names_bound_to_different_identities_are_not() {
        let (one, two) = (settled(7), settled(8));
        assert!(!definitely_aliased(denote(&one), denote(&two)));
    }

    /// The relation is symmetric and reflexive on a settled binding, matching
    /// the guard question it answers.
    #[test]
    fn the_definite_relation_is_symmetric_and_holds_of_a_name_and_itself() {
        let (one, two) = (settled(3), settled(3));
        assert_eq!(
            definitely_aliased(denote(&one), denote(&two)),
            definitely_aliased(denote(&two), denote(&one))
        );
        assert!(definitely_aliased(denote(&one), denote(&one)));
    }

    /// Every way the projection can decline to commit fails closed: an unknown
    /// pointer, an ambiguous target set, an unbound name and a possibly-null
    /// binding are each *not* a definite alias, so the guard keeps discharging
    /// exactly the pairs it discharged before.
    #[test]
    fn an_uncommitted_binding_is_never_a_definite_alias() {
        let settled_site = settled(7);
        let unknown = (BTreeSet::from([7]), true, false);
        let ambiguous = (BTreeSet::from([7, 8]), false, false);
        let unbound = (BTreeSet::new(), false, false);
        let nullable = (BTreeSet::from([7]), false, true);
        for other in [&unknown, &ambiguous, &unbound, &nullable] {
            assert!(
                !definitely_aliased(denote(&settled_site), denote(other)),
                "an uncommitted binding must never be definite: {other:?}"
            );
            assert!(!definitely_aliased(denote(other), denote(&settled_site)));
        }
    }

    // ----------------------------------------------------------------------
    // Pointer-inequality propagation across plain-name copies
    // ----------------------------------------------------------------------

    #[test]
    fn copy_propagates_distinct_inequalities_to_destination() {
        let mut distinct = BTreeSet::from([("a".to_owned(), "b".to_owned())]);
        propagate_distinct_copy(&mut distinct, "c", "b");
        assert!(distinct.contains(&("a".to_owned(), "b".to_owned())));
        assert!(distinct.contains(&("a".to_owned(), "c".to_owned())));
        assert!(!distinct.contains(&("b".to_owned(), "c".to_owned())));

        // Reassigning `b = a` drops `(a, b)`, preserves `(a, c)`, and adds `(b, c)`.
        propagate_distinct_copy(&mut distinct, "b", "a");
        assert!(!distinct.contains(&("a".to_owned(), "b".to_owned())));
        assert!(distinct.contains(&("a".to_owned(), "c".to_owned())));
        assert!(distinct.contains(&("b".to_owned(), "c".to_owned())));
    }

    #[test]
    fn copy_drops_stale_destination_facts_and_never_marks_source_distinct_from_copy() {
        let mut distinct = BTreeSet::from([
            ("a".to_owned(), "b".to_owned()),
            ("c".to_owned(), "d".to_owned()),
        ]);
        // Copying `a` into `c` drops `c`'s stale inequality with `d`, adds `(b, c)`,
        // and never claims `c != a`.
        propagate_distinct_copy(&mut distinct, "c", "a");
        assert!(!distinct.contains(&("c".to_owned(), "d".to_owned())));
        assert!(distinct.contains(&("b".to_owned(), "c".to_owned())));
        assert!(!distinct.contains(&("a".to_owned(), "c".to_owned())));
    }

    #[test]
    fn self_copy_preserves_facts_and_non_plain_places_are_ignored() {
        let mut distinct = BTreeSet::from([("a".to_owned(), "b".to_owned())]);
        propagate_distinct_copy(&mut distinct, "a", "a");
        assert_eq!(distinct, BTreeSet::from([("a".to_owned(), "b".to_owned())]));

        propagate_distinct_copy(&mut distinct, "p->f", "b");
        propagate_distinct_copy(&mut distinct, "c", "p->f");
        propagate_distinct_copy(&mut distinct, "*out", "b");
        assert_eq!(distinct, BTreeSet::from([("a".to_owned(), "b".to_owned())]));
    }

    // ----------------------------------------------------------------------
    // MAY-ALIAS-RELEASED-HERE: released-here provenance lattice
    // ----------------------------------------------------------------------

    #[test]
    fn fresh_release_discharges_untainted_peer_and_refuses_rebound_peer() {
        let mut released = BTreeSet::new();
        let mut fresh = BTreeMap::new();
        let mut released_fresh = BTreeMap::new();

        record_fresh_acquisition(&mut fresh, "p");
        record_rebind_for_fresh(&mut fresh, "r");
        record_release_provenance(&mut released, &mut fresh, &mut released_fresh, "p");

        assert!(released.contains("p"));
        assert!(!fresh.contains_key("p"));
        // `q` was not rebound after `p = k_new()` -> discharged.
        assert!(released_here_discharges(&released_fresh, "q", "p"));
        // `r` was rebound after `p = k_new()` -> tainted, NOT discharged.
        assert!(!released_here_discharges(&released_fresh, "r", "p"));
    }

    #[test]
    fn non_fresh_or_escaped_release_never_discharges() {
        let mut released = BTreeSet::new();
        let mut fresh = BTreeMap::new();
        let mut released_fresh = BTreeMap::new();

        // Releasing a non-fresh name moves directly to UnrestrictedReleased.
        record_release_provenance(&mut released, &mut fresh, &mut released_fresh, "a");
        assert!(released.contains("a"));
        assert!(!released_here_discharges(&released_fresh, "q", "a"));

        // Escaping a fresh name before release clears freshness.
        record_fresh_acquisition(&mut fresh, "p");
        record_escape_for_fresh(&mut fresh, "p");
        record_release_provenance(&mut released, &mut fresh, &mut released_fresh, "p");
        assert!(released.contains("p"));
        assert!(!released_here_discharges(&released_fresh, "q", "p"));
    }

    #[test]
    fn prior_tainted_or_unrestricted_release_survives_later_fresh_release() {
        // Loop soundness: iteration 1 taints `q` and releases `p`; iteration 2
        // freshly acquires and releases `p`. `q` must remain tainted.
        let mut released = BTreeSet::new();
        let mut fresh = BTreeMap::new();
        let mut released_fresh = BTreeMap::new();

        record_fresh_acquisition(&mut fresh, "p");
        record_rebind_for_fresh(&mut fresh, "q");
        record_release_provenance(&mut released, &mut fresh, &mut released_fresh, "p");
        assert!(!released_here_discharges(&released_fresh, "q", "p"));

        record_fresh_acquisition(&mut fresh, "p");
        record_release_provenance(&mut released, &mut fresh, &mut released_fresh, "p");
        assert!(!released_here_discharges(&released_fresh, "q", "p"));

        // Prior unrestricted release followed by a fresh release stays unrestricted.
        let mut r2 = BTreeSet::new();
        let mut f2 = BTreeMap::new();
        let mut rf2 = BTreeMap::new();
        record_release_provenance(&mut r2, &mut f2, &mut rf2, "p");
        record_fresh_acquisition(&mut f2, "p");
        record_release_provenance(&mut r2, &mut f2, &mut rf2, "p");
        assert!(!released_here_discharges(&rf2, "q", "p"));
    }

    #[test]
    fn join_release_provenance_respects_all_lattice_combinations() {
        // FreshReleased(T) ⊔ NotReleased = FreshReleased(T)
        let mut r1 = BTreeSet::from(["p".to_owned()]);
        let mut f1 = BTreeMap::new();
        let mut rf1 = BTreeMap::from([("p".to_owned(), BTreeSet::from(["r".to_owned()]))]);
        join_release_provenance(
            &r1,
            &mut f1,
            &mut rf1,
            &BTreeSet::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
        );
        assert!(released_here_discharges(&rf1, "q", "p"));
        assert!(!released_here_discharges(&rf1, "r", "p"));

        // NotReleased ⊔ FreshReleased(T) = FreshReleased(T)
        let r_empty = BTreeSet::new();
        let mut f_empty = BTreeMap::new();
        let mut rf_empty = BTreeMap::new();
        join_release_provenance(&r_empty, &mut f_empty, &mut rf_empty, &r1, &f1, &rf1);
        assert!(released_here_discharges(&rf_empty, "q", "p"));
        assert!(!released_here_discharges(&rf_empty, "r", "p"));

        // FreshReleased({r}) ⊔ FreshReleased({s}) = FreshReleased({r, s})
        let r2 = BTreeSet::from(["p".to_owned()]);
        let rf2 = BTreeMap::from([("p".to_owned(), BTreeSet::from(["s".to_owned()]))]);
        join_release_provenance(&r1, &mut f1, &mut rf1, &r2, &BTreeMap::new(), &rf2);
        r1.extend(r2.iter().cloned());
        assert!(released_here_discharges(&rf1, "q", "p"));
        assert!(!released_here_discharges(&rf1, "r", "p"));
        assert!(!released_here_discharges(&rf1, "s", "p"));

        // FreshReleased(T) ⊔ UnrestrictedReleased = UnrestrictedReleased
        let r_unr = BTreeSet::from(["p".to_owned()]);
        join_release_provenance(
            &r1,
            &mut f1,
            &mut rf1,
            &r_unr,
            &BTreeMap::new(),
            &BTreeMap::new(),
        );
        assert!(!released_here_discharges(&rf1, "q", "p"));
    }

    #[test]
    fn released_here_c11_end_to_end_safe_and_fail_closed() {
        if crate::clang_command().is_err() {
            return;
        }
        let contracts_src = "\
module contract;\n\
extern fn k_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };";
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &BTreeMap::from([("may_alias_rh_unit.qv".to_owned(), contracts_src.to_owned())]),
        )
        .expect("contracts load");
        let callees = "void k_free(void *p); void k_look(void *p); void *k_new(void);";
        let s_decl = "typedef struct s { int n; struct s *next; } S;";
        let check = |unit: &str| {
            let source = format!("{callees}\n{unit}");
            crate::legacy_c::analyze_unrestricted_c11(
                &crate::legacy_c::C11TranslationUnit {
                    source: &source,
                    ..Default::default()
                },
                "w",
                &contracts,
            )
            .expect("Clang accepts fixture")
        };

        for safe in [
            format!(
                "{s_decl} int w(struct s *q) {{ struct s *p = k_new(); int k = 0; \
                 if (!p) {{ return 0; }} k_free(p); k = q->n; return k; }}"
            ),
            format!(
                "{s_decl} int w(S *q) {{ S *p = k_new(); int k = 0; \
                 if (!p) {{ return 0; }} k_free(p); k = q->n; return k; }}"
            ),
            format!(
                "{s_decl} int w(struct s *arg) {{ struct s *q = arg; struct s *p = k_new(); \
                 if (!p) {{ return 0; }} k_free(p); return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q) {{ struct s *p = k_new(); \
                 if (!p) {{ return 0; }} k_look(p); k_free(p); return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q, int c) {{ \
                 if (c) {{ struct s *p = k_new(); if (!p) {{ return 0; }} k_free(p); }} \
                 return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q) {{ \
                 struct s *p = k_new(); if (!p) {{ return 0; }} k_free(p); \
                 p = k_new(); if (!p) {{ return 0; }} k_free(p); \
                 return q->n; }}"
            ),
            "int w(int *q) { int *p = k_new(); if (!p) { return 0; } k_free(p); return *q; }"
                .to_owned(),
        ] {
            let result = check(&safe);
            assert!(
                matches!(result, crate::legacy_c::UnrestrictedLegacyResult::Safe(_)),
                "expected Safe for `{safe}`, got {result:?}"
            );
        }

        for non_safe in [
            format!(
                "{s_decl} int w(struct s *q) {{ struct s *p = k_new(); \
                 if (!p) {{ return 0; }} q = p; k_free(p); return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q) {{ struct s *p = k_new(); struct s *r; \
                 if (!p) {{ return 0; }} r = p; q = r; k_free(p); return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q, int c) {{ struct s *p = k_new(); \
                 if (!p) {{ return 0; }} if (c) {{ q = p; }} k_free(p); return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q, int c) {{ struct s *p; \
                 if (c) {{ p = k_new(); if (!p) {{ return 0; }} }} else {{ p = q; }} \
                 k_free(p); return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q, struct s *p, int c) {{ \
                 if (c) {{ k_free(p); }} else {{ p = k_new(); if (!p) {{ return 0; }} k_free(p); }} \
                 return q->n; }}"
            ),
            format!(
                "{s_decl} int w(struct s *q, struct s *p) {{ \
                 k_free(p); p = k_new(); if (!p) {{ return 0; }} k_free(p); return q->n; }}"
            ),
            format!("{s_decl} int w(struct s *q, struct s *p) {{ k_free(p); return q->n; }}"),
            format!(
                "{s_decl} int w(struct s *q) {{ int i; int k = 0; \
                 for (i = 0; i < 2; i++) {{ \
                     struct s *p = k_new(); if (!p) {{ return 0; }} \
                     if (i == 0) {{ q = p; }} k_free(p); k = q->n; \
                 }} return k; }}"
            ),
            format!(
                "{s_decl} struct s *g; int w(void) {{ struct s *p = k_new(); \
                 if (!p) {{ return 0; }} g = p; k_free(p); return g->n; }}"
            ),
        ] {
            let result = check(&non_safe);
            assert!(
                !matches!(result, crate::legacy_c::UnrestrictedLegacyResult::Safe(_)),
                "expected non-Safe (fail-closed) for `{non_safe}`, got {result:?}"
            );
        }
    }
}
