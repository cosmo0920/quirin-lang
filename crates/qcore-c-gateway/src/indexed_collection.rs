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

//! Card **W43-INDEXED-RESOURCE-COLLECTIONS**: indexed resource collections.
//!
//! A heap array this function acquired, whose elements hold owned resources,
//! is a *collection*. Its elements are not tracked one by one: the collection
//! carries a partition of the index line `[0, ∞)` into half-open segments over
//! **symbolic** bounds (`0`, `i`, `i + 1`, `n`, a literal), each segment with
//! one element state:
//!
//! * [`Slot::Unfilled`] — never written by a modeled store; its content is
//!   unknown (a `malloc`'d array holds indeterminate values);
//! * [`Slot::Null`] — holds a null pointer, which owes nothing;
//! * [`Slot::Live`] — each element holds an owned resource (or, when
//!   `may_be_null`, a null pointer instead); the collection owes each one;
//! * [`Slot::Released`] — each element was released through the collection.
//!
//! Everything beyond the last bound is `Unfilled`. The segments are the
//! loop invariants the brief asks for: a fill loop keeps "`[0, i)` live", a
//! release loop keeps "`[0, j)` released, `[j, n)` live", and the partial
//! cleanup releases exactly the filled prefix `[0, i)`.
//!
//! # Semantics of a bound
//!
//! A bound `Var(x, k)` denotes `max(0, x + k)` for the current value of the
//! scalar `x`, and a literal denotes itself: indices are clamped at zero,
//! which is exactly the set of indices a pointer returned by an allocator can
//! be subscripted with without undefined behaviour (C11 6.5.6p8). A segment
//! `[lo, hi)` with `hi <= lo` is empty.
//!
//! # What is proved, and how
//!
//! Every operation needs a *provable* fact about bounds, decided by
//! [`Scalars`]: a name the projection binds to the null constant is zero (the
//! existing `Clear` binding of `i = 0`), and a counted loop's body edge
//! carries `i < n`. Anything that cannot be proved refuses; nothing is
//! assumed. A write to a scalar a bound mentions makes the collection
//! [`Collection::Unknown`], except the modeled step `i++` of an index, which
//! renames `i + k` to `i + (k - 1)`.
//!
//! No bounds claim is made: the collection says which indices owe a release,
//! never that an index is inside the allocation.
//!
//! The Lean model is `QCore.IndexedCollection`.

use std::collections::BTreeSet;

use qcore_schemas::contract::ResourceKind;

/// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: what owns a
/// tracked collection.
///
/// * [`Self::HeapSite`] — a heap-allocated array (`T **` or `int *`) this
///   body acquired, identified by its acquisition site.
/// * [`Self::AutomaticArray`] — a fixed-size automatic array (`T *a[N]` or
///   `int fds[N]`) with frame lifetime: it is never heap-released, cannot
///   escape, and every live element must be released before function exit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CollectionOwner {
    HeapSite(usize),
    AutomaticArray(String),
}

/// A symbolic index bound.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Term {
    /// A literal index.
    Const(u64),
    /// `max(0, name + offset)` for the current value of the scalar `name`.
    Var { name: String, offset: i64 },
}

impl Term {
    pub fn var(name: &str) -> Self {
        Self::Var {
            name: name.to_owned(),
            offset: 0,
        }
    }

    /// This bound plus one.
    #[must_use]
    pub fn succ(&self) -> Self {
        match self {
            Self::Const(value) => Self::Const(value.saturating_add(1)),
            Self::Var { name, offset } => Self::Var {
                name: name.clone(),
                offset: offset.saturating_add(1),
            },
        }
    }

    /// The scalar this bound reads, if any.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Const(_) => None,
            Self::Var { name, .. } => Some(name),
        }
    }

    /// The element-place spelling of this index: `i`, `3`, `i+1`.
    pub fn spelling(&self) -> String {
        match self {
            Self::Const(value) => value.to_string(),
            Self::Var { name, offset: 0 } => name.clone(),
            Self::Var { name, offset } if *offset > 0 => format!("{name}+{offset}"),
            Self::Var { name, offset } => format!("{name}{offset}"),
        }
    }
}

/// What the projection knows about scalars at one program point.
pub trait Scalars {
    /// `name` is provably zero here.
    fn is_zero(&self, name: &str) -> bool;
    /// `max(0, name)` is provably zero here (`name` may be negative).
    fn clamped_zero(&self, _name: &str) -> bool {
        false
    }
    /// Every bound `t` with `name < t` provably holding here (a counted loop's
    /// body edge).
    fn upper_bounds(&self, name: &str) -> Vec<Term>;
    /// Card **W43-COLLECTION-LOOP-SHAPES**: a bound `t` provably equal to
    /// `name` here (e.g. `i == max(0, bound)` after a counted loop, or
    /// `i == #dec_...` at entry to a decrementing release sweep).
    fn equal_to(&self, _name: &str) -> Option<Term> {
        None
    }
}

/// A context that proves nothing: every comparison is syntactic.
pub struct NoFacts;

impl Scalars for NoFacts {
    fn is_zero(&self, _: &str) -> bool {
        false
    }
    fn upper_bounds(&self, _: &str) -> Vec<Term> {
        Vec::new()
    }
}

fn evaluate(term: &Term, facts: &dyn Scalars) -> Term {
    match term {
        Term::Var { name, offset } if facts.is_zero(name) => {
            Term::Const(u64::try_from((*offset).max(0)).unwrap_or(0))
        }
        // `max(0, n + k) <= max(0, n) = 0` for `k <= 0`.
        Term::Var { name, offset } if *offset <= 0 && facts.clamped_zero(name) => Term::Const(0),
        Term::Var { name, offset } => {
            if let Some(target) = facts.equal_to(name) {
                if *offset == 0 {
                    return target;
                }
                if let Term::Var {
                    name: target_name,
                    offset: target_offset,
                } = target
                    && target_name.starts_with("#dec_")
                {
                    return Term::Var {
                        name: target_name,
                        offset: target_offset.saturating_add(*offset),
                    };
                }
            }
            term.clone()
        }
        other => other.clone(),
    }
}

/// `a <= b` holds provably under `facts`, in the clamped semantics.
pub fn le(a: &Term, b: &Term, facts: &dyn Scalars) -> bool {
    // A fact names the scalar itself, so it is also consulted before the
    // scalar's known value replaces it.
    le_fact(a, b, facts) || le_fact(a, &evaluate(b, facts), facts) || le_evaluated(a, b, facts)
}

fn le_evaluated(a: &Term, b: &Term, facts: &dyn Scalars) -> bool {
    let (a, b) = (evaluate(a, facts), evaluate(b, facts));
    match (&a, &b) {
        // Every bound denotes a value >= 0.
        (Term::Const(0), _) => true,
        (Term::Const(x), Term::Const(y)) => x <= y,
        (
            Term::Var {
                name: x,
                offset: kx,
            },
            Term::Var {
                name: y,
                offset: ky,
            },
        ) if x == y => kx <= ky,
        _ => le_fact(&a, &b, facts),
    }
}

/// `x + k <= b` from a fact `x < t`, that is `x + 1 <= t`: then
/// `x + k <= t + (k - 1)`, so `t + k - 1 <= b` suffices. Facts come only from a
/// counted loop's body edge, whose index is never negative, so the clamp
/// preserves the order.
fn le_fact(a: &Term, b: &Term, facts: &dyn Scalars) -> bool {
    let Term::Var {
        name: x,
        offset: ka,
    } = a
    else {
        return false;
    };
    facts.upper_bounds(x).iter().any(|bound| match (bound, b) {
        (Term::Const(c), Term::Const(d)) => i128::from(*c) + i128::from(*ka) - 1 <= i128::from(*d),
        (
            Term::Var {
                name: y,
                offset: kt,
            },
            Term::Var {
                name: z,
                offset: kb,
            },
        ) if y == z => i128::from(*kt) + i128::from(*ka) - 1 <= i128::from(*kb),
        _ => false,
    })
}

/// `a < b` holds provably.
pub fn lt(a: &Term, b: &Term, facts: &dyn Scalars) -> bool {
    le(&a.succ(), b, facts)
}

/// `a` and `b` provably denote the same index.
pub fn eq(a: &Term, b: &Term, facts: &dyn Scalars) -> bool {
    le(a, b, facts) && le(b, a, facts)
}

/// The state every element of one segment is in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Unfilled,
    /// Null pointer (pointer-carried kinds) or `-1` sentinel (integer-carried
    /// descriptor kinds): owes nothing.
    Null,
    Live {
        /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: the
        /// resource kind carried by elements in this segment.
        kind: ResourceKind,
        may_be_null: bool,
        /// Acquisition sites the elements may come from; for diagnostics only.
        sites: BTreeSet<usize>,
    },
    Released {
        kind: ResourceKind,
        sites: BTreeSet<usize>,
    },
}

impl Slot {
    /// Two slots describe the same element state (sites aside).
    fn same_state(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Unfilled, Self::Unfilled) | (Self::Null, Self::Null) => true,
            (
                Self::Live {
                    kind: left_kind,
                    may_be_null: left,
                    ..
                },
                Self::Live {
                    kind: right_kind,
                    may_be_null: right,
                    ..
                },
            ) => left_kind == right_kind && left == right,
            (
                Self::Released {
                    kind: left_kind, ..
                },
                Self::Released {
                    kind: right_kind, ..
                },
            ) => left_kind == right_kind,
            _ => false,
        }
    }

    /// Join two non-live, non-unfilled compatible slots (`Released` with `Null`
    /// joins to `Released`, since neither owes an element and `Released` stays
    /// strictly conservative against later reads or releases).
    fn join_compatible(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (Self::Unfilled, Self::Unfilled) => Some(Self::Unfilled),
            (Self::Null, Self::Null) => Some(Self::Null),
            (
                Self::Live {
                    kind: left_kind,
                    may_be_null: left_null,
                    sites: left_sites,
                },
                Self::Live {
                    kind: right_kind,
                    may_be_null: right_null,
                    sites: right_sites,
                },
            ) if left_kind == right_kind && left_null == right_null => {
                let mut sites = left_sites.clone();
                sites.extend(right_sites.iter().copied());
                Some(Self::Live {
                    kind: *left_kind,
                    may_be_null: *left_null,
                    sites,
                })
            }
            (
                Self::Released {
                    kind: left_kind,
                    sites: left_sites,
                },
                Self::Released {
                    kind: right_kind,
                    sites: right_sites,
                },
            ) if left_kind == right_kind => {
                let mut sites = left_sites.clone();
                sites.extend(right_sites.iter().copied());
                Some(Self::Released {
                    kind: *left_kind,
                    sites,
                })
            }
            (Self::Released { kind, sites }, Self::Null)
            | (Self::Null, Self::Released { kind, sites }) => Some(Self::Released {
                kind: *kind,
                sites: sites.clone(),
            }),
            _ => None,
        }
    }

    fn absorb_sites(&mut self, other: &Self) {
        match (self, other) {
            (Self::Live { sites, .. }, Self::Live { sites: more, .. })
            | (Self::Released { sites, .. }, Self::Released { sites: more, .. }) => {
                sites.extend(more.iter().copied());
            }
            _ => {}
        }
    }

    pub fn sites(&self) -> BTreeSet<usize> {
        match self {
            Self::Live { sites, .. } | Self::Released { sites, .. } => sites.clone(),
            _ => BTreeSet::new(),
        }
    }
}

/// The partition: `points[0] = 0`, segment `k` is `[points[k], points[k+1])`
/// in state `slots[k]`, and everything from the last point on is unfilled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranges {
    points: Vec<Term>,
    slots: Vec<Slot>,
}

impl Default for Ranges {
    fn default() -> Self {
        Self {
            points: vec![Term::Const(0)],
            slots: Vec::new(),
        }
    }
}

/// Where an index provably falls.
enum Position {
    /// Inside segment `k`.
    In(usize),
    /// At or after the last point: the unfilled tail.
    Tail,
}

/// The outcome of storing into one element.
#[derive(Debug, PartialEq, Eq)]
pub enum StoreOutcome {
    Stored,
    /// The element provably held a live, non-null resource that nothing else
    /// holds: a leak candidate. The new value replaces it.
    Overwrote(BTreeSet<usize>),
    Refused,
}

/// The outcome of releasing one element through the collection.
#[derive(Debug, PartialEq, Eq)]
pub enum ReleaseOutcome {
    /// A live element was released with a matching kind. `may_be_null` says
    /// whether it may have been a null pointer (or `-1` sentinel), which a
    /// non-null / valid contract must not receive.
    Released {
        may_be_null: bool,
    },
    /// The element provably holds a null pointer (or `-1` sentinel).
    Null,
    /// The element was provably released already: a `double_release`
    /// candidate.
    Again(BTreeSet<usize>),
    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: the element
    /// provably holds a live resource of kind `acquired`, which does not match
    /// the release callee's `released` kind. Discharges nothing.
    KindMismatch {
        acquired: ResourceKind,
        released: ResourceKind,
        sites: BTreeSet<usize>,
    },
    Refused,
}

/// The outcome of a null test on one element.
#[derive(Debug, PartialEq, Eq)]
pub enum TestOutcome {
    Refined,
    Infeasible,
    /// The element was provably released: reading it is a `use_after_release`
    /// candidate (its value is indeterminate, C11 6.2.4p2).
    Released(BTreeSet<usize>),
    Refused,
}

impl Ranges {
    pub fn points(&self) -> &[Term] {
        &self.points
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// Whether any bound reads `name`.
    pub fn mentions(&self, name: &str) -> bool {
        self.points.iter().any(|point| point.name() == Some(name))
    }

    /// Drop provably empty segments (keeping the lower bound), merge adjacent
    /// segments in one state, and trim the unfilled tail. Never changes the
    /// denoted element states under `facts`.
    pub fn normalize(&mut self, facts: &dyn Scalars) {
        loop {
            let mut changed = false;
            let mut index = 0;
            while index < self.slots.len() {
                if eq(&self.points[index], &self.points[index + 1], facts) {
                    self.slots.remove(index);
                    self.points.remove(index + 1);
                    changed = true;
                } else {
                    index += 1;
                }
            }
            let mut index = 0;
            while index + 1 < self.slots.len() {
                if self.slots[index].same_state(&self.slots[index + 1]) {
                    let next = self.slots.remove(index + 1);
                    self.slots[index].absorb_sites(&next);
                    self.points.remove(index + 1);
                    changed = true;
                } else {
                    index += 1;
                }
            }
            while self.slots.last() == Some(&Slot::Unfilled) {
                self.slots.pop();
                self.points.pop();
                changed = true;
            }
            if !changed {
                break;
            }
        }
    }

    /// Card SCALAR-POINTEE-COMBINED (rule 5f): the sites element `index` may
    /// come from, where it provably holds a live resource or the null pointer
    /// its acquisition may have returned; `None` otherwise.
    pub fn live_element_sites(
        &self,
        index: &Term,
        facts: &dyn Scalars,
    ) -> Option<impl Iterator<Item = &usize>> {
        let Some(Position::In(k)) = self.position(index, facts) else {
            return None;
        };
        match &self.slots[k] {
            Slot::Live { sites, .. } => Some(Some(sites)),
            Slot::Null => Some(None),
            Slot::Unfilled | Slot::Released { .. } => None,
        }
        .map(|sites| sites.into_iter().flatten())
    }

    fn position(&self, index: &Term, facts: &dyn Scalars) -> Option<Position> {
        let last = self.points.last()?;
        if le(last, index, facts) {
            return Some(Position::Tail);
        }
        (0..self.slots.len())
            .find(|&k| le(&self.points[k], index, facts) && lt(index, &self.points[k + 1], facts))
            .map(Position::In)
    }

    /// Split segment `k` around `index`, returning the position of the
    /// one-element segment `[index, index + 1)`.
    fn isolate(&mut self, k: usize, index: &Term) -> usize {
        let slot = self.slots[k].clone();
        self.points.insert(k + 1, index.clone());
        self.points.insert(k + 2, index.succ());
        self.slots.insert(k + 1, slot.clone());
        self.slots.insert(k + 2, slot);
        k + 1
    }

    fn append(&mut self, index: &Term, slot: Slot, facts: &dyn Scalars) {
        let last = self.points.last().cloned().unwrap_or(Term::Const(0));
        if !eq(&last, index, facts) {
            self.slots.push(Slot::Unfilled);
            self.points.push(index.clone());
        }
        self.slots.push(slot);
        self.points.push(index.succ());
    }

    /// Store `slot` into element `index`.
    pub fn store(&mut self, index: &Term, slot: Slot, facts: &dyn Scalars) -> StoreOutcome {
        let outcome = match self.position(index, facts) {
            None => return StoreOutcome::Refused,
            Some(Position::Tail) => {
                self.append(index, slot, facts);
                StoreOutcome::Stored
            }
            Some(Position::In(k)) => match &self.slots[k] {
                Slot::Live {
                    may_be_null: true, ..
                } => return StoreOutcome::Refused,
                Slot::Live {
                    may_be_null: false,
                    sites,
                    ..
                } => {
                    let sites = sites.clone();
                    let at = self.isolate(k, index);
                    self.slots[at] = slot;
                    StoreOutcome::Overwrote(sites)
                }
                _ => {
                    let at = self.isolate(k, index);
                    self.slots[at] = slot;
                    StoreOutcome::Stored
                }
            },
        };
        self.normalize(facts);
        outcome
    }

    /// Release element `index` through the collection with `expected_kind`.
    pub fn release(
        &mut self,
        index: &Term,
        expected_kind: ResourceKind,
        facts: &dyn Scalars,
    ) -> ReleaseOutcome {
        let Some(Position::In(k)) = self.position(index, facts) else {
            return ReleaseOutcome::Refused;
        };
        let outcome = match &self.slots[k] {
            Slot::Live {
                kind,
                may_be_null,
                sites,
            } => {
                if *kind != expected_kind {
                    return ReleaseOutcome::KindMismatch {
                        acquired: *kind,
                        released: expected_kind,
                        sites: sites.clone(),
                    };
                }
                let (kind, may_be_null, sites) = (*kind, *may_be_null, sites.clone());
                let at = self.isolate(k, index);
                self.slots[at] = Slot::Released { kind, sites };
                ReleaseOutcome::Released { may_be_null }
            }
            Slot::Null => ReleaseOutcome::Null,
            Slot::Released { sites, .. } => return ReleaseOutcome::Again(sites.clone()),
            Slot::Unfilled => return ReleaseOutcome::Refused,
        };
        self.normalize(facts);
        outcome
    }

    /// Refine element `index` on one edge of a null or validity test.
    pub fn test_null(
        &mut self,
        index: &Term,
        assume_null: bool,
        facts: &dyn Scalars,
    ) -> TestOutcome {
        let Some(Position::In(k)) = self.position(index, facts) else {
            return TestOutcome::Refused;
        };
        let outcome = match &self.slots[k] {
            Slot::Live {
                kind,
                may_be_null: true,
                sites,
            } => {
                let (kind, sites) = (*kind, sites.clone());
                let at = self.isolate(k, index);
                self.slots[at] = if assume_null {
                    Slot::Null
                } else {
                    Slot::Live {
                        kind,
                        may_be_null: false,
                        sites,
                    }
                };
                TestOutcome::Refined
            }
            Slot::Live {
                may_be_null: false, ..
            } => {
                return if assume_null {
                    TestOutcome::Infeasible
                } else {
                    TestOutcome::Refined
                };
            }
            Slot::Null => {
                return if assume_null {
                    TestOutcome::Refined
                } else {
                    TestOutcome::Infeasible
                };
            }
            Slot::Released { sites, .. } => return TestOutcome::Released(sites.clone()),
            Slot::Unfilled => return TestOutcome::Refused,
        };
        self.normalize(facts);
        outcome
    }

    /// The modeled step `name++`: every bound `name + k` becomes
    /// `name + (k - 1)`, because the new value is one more than the old.
    pub fn step(&mut self, name: &str, facts: &dyn Scalars) {
        for point in &mut self.points {
            if let Term::Var {
                name: variable,
                offset,
            } = point
                && variable == name
            {
                *offset = offset.saturating_sub(1);
            }
        }
        self.normalize(facts);
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: the modeled decrement step `name--`
    /// on the body edge of `while (name-- > 0)`: every bound `name + k` becomes
    /// `name + (k + 1)`, because the new value is one less than the old.
    pub fn step_dec(&mut self, name: &str, facts: &dyn Scalars) {
        for point in &mut self.points {
            if let Term::Var {
                name: variable,
                offset,
            } = point
                && variable == name
            {
                *offset = offset.saturating_add(1);
            }
        }
        self.normalize(facts);
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: at entry to a decrementing sweep
    /// `while (i-- > 0)` where `i == upper`, insert the empty released segment
    /// `[i, upper)` at `i` (if not already present) so the entry state matches
    /// the back-edge fixpoint `[0, i) Live, [i, upper) Released`.
    pub fn insert_empty_released_at_var(&mut self, name: &str, upper: &Term) {
        let target = Term::var(name);
        let Some(pos) = self.points.iter().position(|point| point == &target) else {
            return;
        };
        if self.points.get(pos + 1) == Some(upper) {
            return;
        }
        let kind = pos
            .checked_sub(1)
            .and_then(|k| self.slots.get(k))
            .and_then(|slot| match slot {
                Slot::Live { kind, .. } | Slot::Released { kind, .. } => Some(*kind),
                _ => None,
            })
            .unwrap_or(ResourceKind::Heap);
        if pos + 1 == self.points.len() {
            self.slots.push(Slot::Released {
                kind,
                sites: BTreeSet::new(),
            });
            self.points.push(upper.clone());
        } else {
            self.slots.insert(
                pos,
                Slot::Released {
                    kind,
                    sites: BTreeSet::new(),
                },
            );
            self.points.insert(pos + 1, upper.clone());
        }
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: on the first iteration of a
    /// decrementing sweep `while (i-- > 0)` where `i_old == upper` held at
    /// entry (so `i_new + 1 == upper` now), insert the empty released segment
    /// `[i + 1, upper)` at `i + 1` so releasing `v[i]` merges into `[i, upper)`.
    pub fn insert_empty_released_at(&mut self, name: &str, upper: &Term) {
        let target = Term::Var {
            name: name.to_owned(),
            offset: 1,
        };
        let Some(pos) = self.points.iter().position(|point| point == &target) else {
            return;
        };
        if self.points.get(pos + 1) == Some(upper) {
            return;
        }
        let kind = pos
            .checked_sub(1)
            .and_then(|k| self.slots.get(k))
            .and_then(|slot| match slot {
                Slot::Live { kind, .. } | Slot::Released { kind, .. } => Some(*kind),
                _ => None,
            })
            .unwrap_or(ResourceKind::Heap);
        if pos + 1 == self.points.len() {
            self.slots.push(Slot::Released {
                kind,
                sites: BTreeSet::new(),
            });
            self.points.push(upper.clone());
        } else {
            self.slots.insert(
                pos,
                Slot::Released {
                    kind,
                    sites: BTreeSet::new(),
                },
            );
            self.points.insert(pos + 1, upper.clone());
            for point in &mut self.points[pos + 2..] {
                if let Term::Var {
                    name: variable,
                    offset,
                } = point
                    && variable == name
                    && *offset >= 1
                {
                    let delta = *offset - 1;
                    *point = match upper {
                        Term::Const(c) => Term::Const(c.saturating_add(delta as u64)),
                        Term::Var {
                            name: upper_name,
                            offset: upper_offset,
                        } => Term::Var {
                            name: upper_name.clone(),
                            offset: upper_offset.saturating_add(delta),
                        },
                    };
                }
            }
        }
    }

    /// A counted loop's exit edge: `name` now equals `max(0, bound)`, so every
    /// bound `name + 0` becomes `bound`. A bound `name + k` with `k != 0` is
    /// not rewritten exactly by that equation, so the collection refuses.
    pub fn substitute(&mut self, name: &str, bound: &Term, facts: &dyn Scalars) -> bool {
        for point in &mut self.points {
            match point {
                Term::Var {
                    name: variable,
                    offset: 0,
                } if variable == name => *point = bound.clone(),
                Term::Var { name: variable, .. } if variable == name => return false,
                _ => {}
            }
        }
        self.normalize(facts);
        true
    }

    /// The sites of every live segment that is not provably empty: the
    /// obligations the collection still carries.
    pub fn live_sites(&self, facts: &dyn Scalars) -> Option<BTreeSet<usize>> {
        let mut sites = BTreeSet::new();
        let mut any = false;
        for (k, slot) in self.slots.iter().enumerate() {
            if let Slot::Live { sites: more, .. } = slot
                && !eq(&self.points[k], &self.points[k + 1], facts)
            {
                any = true;
                sites.extend(more.iter().copied());
            }
        }
        any.then_some(sites)
    }

    /// `self` and `other` describe the same element states segment by
    /// segment under `facts` (sites aside).
    fn agrees(&self, other: &Self, facts: &dyn Scalars) -> bool {
        self.slots.len() == other.slots.len()
            && self
                .slots
                .iter()
                .zip(&other.slots)
                .all(|(left, right)| left.same_state(right))
            && self
                .points
                .iter()
                .zip(&other.points)
                .all(|(left, right)| eq(left, right, facts))
    }

    fn absorb_all_sites(&mut self, other: &Self) {
        let live = other
            .slots
            .iter()
            .filter(|slot| matches!(slot, Slot::Live { .. }))
            .flat_map(Slot::sites)
            .collect::<BTreeSet<_>>();
        let released = other
            .slots
            .iter()
            .filter(|slot| matches!(slot, Slot::Released { .. }))
            .flat_map(Slot::sites)
            .collect::<BTreeSet<_>>();
        for slot in &mut self.slots {
            match slot {
                Slot::Live { sites, .. } => sites.extend(live.iter().copied()),
                Slot::Released { sites, .. } => sites.extend(released.iter().copied()),
                _ => {}
            }
        }
    }

    /// Refine `self` by splitting any segment `[lo, hi)` at points from `other`
    /// that provably lie strictly inside `[lo, hi)` under `facts`. Used by
    /// [`Self::join_aligned`] so a merged `Released` (or `Null`) segment can
    /// align with a branch that has `Released` beside `Null`.
    fn refine_at_points(&self, other_points: &[Term], facts: &dyn Scalars) -> Self {
        let mut points = Vec::with_capacity(self.points.len() + other_points.len());
        let mut slots = Vec::with_capacity(self.slots.len() + other_points.len());
        points.push(self.points[0].clone());
        for (k, slot) in self.slots.iter().enumerate() {
            let lo = &self.points[k];
            let hi = &self.points[k + 1];
            let mut cur_lo = lo.clone();
            for p in other_points {
                if !eq(p, &cur_lo, facts)
                    && !eq(p, hi, facts)
                    && le(&cur_lo, p, facts)
                    && le(p, hi, facts)
                {
                    slots.push(slot.clone());
                    points.push(p.clone());
                    cur_lo = p.clone();
                }
            }
            slots.push(slot.clone());
            points.push(hi.clone());
        }
        Self { points, slots }
    }

    /// Join two paths with compatible symbolic boundaries segment-by-segment
    /// (allowing `Released ⊔ Null = Released`).
    fn join_aligned(&self, other: &Self, facts: &dyn Scalars) -> Option<Self> {
        let a = self.refine_at_points(&other.points, facts);
        let b = other.refine_at_points(&self.points, facts);
        if a.slots.len() != b.slots.len()
            || !a
                .points
                .iter()
                .zip(&b.points)
                .all(|(left, right)| eq(left, right, facts))
        {
            return None;
        }
        let mut slots = Vec::with_capacity(a.slots.len());
        for (left, right) in a.slots.iter().zip(&b.slots) {
            slots.push(left.join_compatible(right)?);
        }
        let mut joined = Self {
            points: a.points,
            slots,
        };
        joined.normalize(facts);
        Some(joined)
    }

    /// Join two paths. `left` holds under `left_facts` and `right` under
    /// `right_facts`. The result is the more symbolic of the two when the
    /// other collapses to it under its own facts; otherwise `None`.
    pub fn join(
        left: &Self,
        left_facts: &dyn Scalars,
        right: &Self,
        right_facts: &dyn Scalars,
    ) -> Option<Self> {
        let mut left = left.clone();
        left.normalize(left_facts);
        let mut right = right.clone();
        right.normalize(right_facts);
        let mut right_at_left = right.clone();
        right_at_left.normalize(left_facts);
        if right_at_left.agrees(&left, left_facts) {
            let mut joined = right;
            joined.absorb_all_sites(&left);
            return Some(joined);
        }
        let mut left_at_right = left.clone();
        left_at_right.normalize(right_facts);
        if left_at_right.agrees(&right, right_facts) {
            let mut joined = left;
            joined.absorb_all_sites(&right);
            return Some(joined);
        }
        if let Some(joined) = right_at_left.join_aligned(&left, left_facts) {
            return Some(joined);
        }
        if let Some(joined) = left_at_right.join_aligned(&right, right_facts) {
            return Some(joined);
        }
        None
    }
}

/// One collection's facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Collection {
    Known(Ranges),
    /// The ranges could not be established: every later operation refuses,
    /// and no exit custody claim is made.
    Unknown,
}

impl Default for Collection {
    fn default() -> Self {
        Self::Known(Ranges::default())
    }
}

impl Collection {
    pub fn mentions(&self, name: &str) -> bool {
        matches!(self, Self::Known(ranges) if ranges.mentions(name))
    }

    /// Whether the collection may still owe a release.
    pub fn may_owe(&self, facts: &dyn Scalars) -> bool {
        match self {
            Self::Known(ranges) => ranges.live_sites(facts).is_some(),
            Self::Unknown => true,
        }
    }
}

/// How an element place spells its index.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IndexSpelling {
    Name(String),
    Literal(u64),
    /// `name++`: the element at `name`, after which `name` is incremented.
    PostIncrement(String),
}

impl IndexSpelling {
    pub fn term(&self) -> Term {
        match self {
            Self::Name(name) | Self::PostIncrement(name) => Term::var(name),
            Self::Literal(value) => Term::Const(*value),
        }
    }

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Name(name) | Self::PostIncrement(name) => Some(name),
            Self::Literal(_) => None,
        }
    }
}

/// `BASE [ INDEX ]` with a plain-name base and an admitted index spelling.
pub fn element_place(texts: &[&str]) -> Option<(String, IndexSpelling)> {
    let texts = strip_parentheses(texts);
    let [base, "[", index @ .., "]"] = texts else {
        return None;
    };
    if !is_plain_name(base) {
        return None;
    }
    let index = match index {
        [name] if is_plain_name(name) => IndexSpelling::Name((*name).to_owned()),
        [literal] if !literal.is_empty() && literal.bytes().all(|byte| byte.is_ascii_digit()) => {
            IndexSpelling::Literal(literal.parse().ok()?)
        }
        [name, "+", "+"] if is_plain_name(name) => IndexSpelling::PostIncrement((*name).to_owned()),
        _ => return None,
    };
    Some(((*base).to_owned(), index))
}

/// The place string an element operation names in diagnostics: `v[i]`.
pub fn place_spelling(base: &str, index: &Term) -> String {
    format!("{base}[{}]", index.spelling())
}

fn is_plain_name(text: &str) -> bool {
    text.as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && !matches!(
            text,
            "NULL" | "nullptr" | "sizeof" | "return" | "if" | "for" | "while" | "do" | "else"
        )
}

fn strip_parentheses<'a>(tokens: &'a [&'a str]) -> &'a [&'a str] {
    crate::composable_syntax::strip_outer_parens_in(
        tokens,
        |tok| *tok,
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .unwrap_or(tokens)
}

fn is_null_constant(tokens: &[&str]) -> bool {
    let tokens = strip_parentheses(tokens);
    matches!(tokens, ["NULL" | "nullptr" | "0"])
        || tokens
            .strip_prefix(&["(", "void", "*", ")"])
            .is_some_and(|rest| strip_parentheses(rest) == ["0"])
}

/// An element store `BASE [ INDEX ] = VALUE`: the place and the value tokens.
pub fn store_statement<'a>(
    texts: &'a [&'a str],
) -> Option<((String, IndexSpelling), &'a [&'a str])> {
    let close = texts.iter().position(|text| *text == "]")?;
    if texts.get(close + 1) != Some(&"=") || texts.get(close + 2) == Some(&"=") {
        return None;
    }
    let place = element_place(&texts[..=close])?;
    let value = &texts[close + 2..];
    (!value.is_empty()).then_some((place, value))
}

/// Whether a store's value is the null constant.
pub fn is_null_value(value: &[&str]) -> bool {
    is_null_constant(value)
}

/// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: whether a store's
/// value is the invalid file-descriptor sentinel `-1` (optionally
/// parenthesised). `0` is a valid descriptor and is NOT a sentinel.
pub fn is_sentinel_value(value: &[&str]) -> bool {
    let tokens = strip_parentheses(value);
    matches!(tokens, ["-", "1"])
}

/// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: a descriptor
/// validity test of one element `BASE[INDEX]` against `0` or `-1`.
///
/// Returns `(place, true_is_invalid)`:
/// * `E < 0`, `0 > E`, `E <= -1`, `-1 >= E`, `E == -1`, `-1 == E` → `true`
/// * `E >= 0`, `0 <= E`, `E > -1`, `-1 < E`, `E != -1`, `-1 != E` → `false`
/// * `!( ... )` negates `true_is_invalid`.
///
/// Null-shaped tests (`E`, `!E`, `E == 0`, `E != 0`) return `None` because
/// `0` is a valid file descriptor.
pub fn descriptor_validity_condition(texts: &[&str]) -> Option<((String, IndexSpelling), bool)> {
    let texts = strip_parentheses(texts);
    if let Some(rest) = texts.strip_prefix(&["!"]) {
        let (place, true_is_invalid) = descriptor_validity_condition(rest)?;
        return Some((place, !true_is_invalid));
    }
    let mut depth = 0usize;
    for index in 0..texts.len() {
        match texts[index] {
            "(" | "[" => {
                depth += 1;
                continue;
            }
            ")" | "]" => {
                depth = depth.checked_sub(1)?;
                continue;
            }
            _ if depth > 0 => continue,
            _ => {}
        }
        let (op_len, op) = match (texts[index], texts.get(index + 1).copied()) {
            ("<", Some("=")) => (2, "<="),
            (">", Some("=")) => (2, ">="),
            ("=", Some("=")) => (2, "=="),
            ("!", Some("=")) => (2, "!="),
            ("<", next) if !matches!(next, Some("<" | "=")) => (1, "<"),
            (">", next) if !matches!(next, Some(">" | "=")) => (1, ">"),
            _ => continue,
        };
        let left = &texts[..index];
        let right = &texts[index + op_len..];
        let literal = |toks: &[&str]| -> Option<i8> {
            match strip_parentheses(toks) {
                ["0"] => Some(0),
                ["-", "1"] => Some(-1),
                _ => None,
            }
        };
        let (place, normalized_op, lit) = if let Some(lit) = literal(right) {
            (element_place(left)?, op, lit)
        } else {
            let lit = literal(left)?;
            let mirrored = match op {
                "<" => ">",
                "<=" => ">=",
                ">" => "<",
                ">=" => "<=",
                other => other,
            };
            (element_place(right)?, mirrored, lit)
        };
        if matches!(place.1, IndexSpelling::PostIncrement(_)) {
            return None;
        }
        let true_is_invalid = match (normalized_op, lit) {
            ("<", 0) | ("<=", -1) | ("==", -1) => true,
            (">=", 0) | (">", -1) | ("!=", -1) => false,
            _ => return None,
        };
        return Some((place, true_is_invalid));
    }
    None
}

/// Card **W43-COLLECTION-NAME-STORE**: whether a store's value is a plain
/// pointer name `p` (optionally parenthesized), distinct from null constants
/// and keywords.
pub fn named_store_value(value: &[&str]) -> Option<String> {
    let tokens = strip_parentheses(value);
    match tokens {
        [name] if is_plain_name(name) => Some((*name).to_owned()),
        _ => None,
    }
}

/// A release statement `CALLEE ( BASE [ INDEX ] )`: exactly one argument, and
/// the index is not incremented.
pub fn release_statement(texts: &[&str]) -> Option<(String, (String, IndexSpelling))> {
    let [callee, "(", argument @ .., ")"] = texts else {
        return None;
    };
    if !is_plain_name(callee) || argument.contains(&",") {
        return None;
    }
    let place = element_place(argument)?;
    if matches!(place.1, IndexSpelling::PostIncrement(_)) {
        return None;
    }
    Some(((*callee).to_owned(), place))
}

/// A null test of one element: `!E`, `E`, `E == NULL`, `NULL == E`,
/// `E != NULL`. Returns the place and whether the true edge is the null one.
pub fn null_condition(texts: &[&str]) -> Option<((String, IndexSpelling), bool)> {
    let texts = strip_parentheses(texts);
    if let Some(rest) = texts.strip_prefix(&["!"]) {
        let (place, true_is_null) = null_condition(rest)?;
        return Some((place, !true_is_null));
    }
    if let Some(place) = element_place(texts) {
        return (!matches!(place.1, IndexSpelling::PostIncrement(_))).then_some((place, false));
    }
    let mut depth = 0usize;
    for index in 0..texts.len().saturating_sub(1) {
        match texts[index] {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            "=" | "!" if depth == 0 && texts[index + 1] == "=" => {
                let (left, right) = (&texts[..index], &texts[index + 2..]);
                let place = if is_null_constant(left) {
                    element_place(right)?
                } else if is_null_constant(right) {
                    element_place(left)?
                } else {
                    return None;
                };
                if matches!(place.1, IndexSpelling::PostIncrement(_)) {
                    return None;
                }
                return Some((place, texts[index] == "="));
            }
            _ => {}
        }
    }
    None
}

/// Parse a counted-loop bound: a decimal literal, a plain scalar name distinct
/// from `index`, or a record-pointer member `base -> field` with `base != index`.
fn parse_bound_spelling(tokens: &[&str], index: &str) -> Option<BoundSpelling> {
    let tokens = strip_parentheses(tokens);
    match tokens {
        [bound] if bound.bytes().all(|byte| byte.is_ascii_digit()) && !bound.is_empty() => {
            Some(BoundSpelling::Literal(bound.parse().ok()?))
        }
        [bound] if is_plain_name(bound) && *bound != index => {
            Some(BoundSpelling::Name((*bound).to_owned()))
        }
        [base, "-", ">", field]
            if is_plain_name(base) && is_plain_name(field) && *base != index =>
        {
            Some(BoundSpelling::Member {
                base: (*base).to_owned(),
                field: (*field).to_owned(),
            })
        }
        _ => None,
    }
}

/// A canonical counted loop header `for (I = 0; I < B; I++)`: the index and
/// the bound spelling. `init` may declare the index (`size_t I = 0`). `B` may
/// be a literal, a plain scalar name, or a member `S -> F`.
pub fn counted_header(
    init: &[&str],
    condition: &[&str],
    increment: &[&str],
) -> Option<(String, BoundSpelling)> {
    let [.., index, "=", "0"] = init else {
        return None;
    };
    if !is_plain_name(index) {
        return None;
    }
    let (cond_index, bound) = counted_while_condition(condition)?;
    if cond_index != *index {
        return None;
    }
    let increment = strip_parentheses(increment);
    if !matches!(increment, [name, "+", "+"] | ["+", "+", name] if name == index) {
        return None;
    }
    Some(((*index).to_owned(), bound))
}

/// Card **W43-COLLECTION-LOOP-SHAPES**: a counted `while` condition `I < B`,
/// where `B` is a literal, a plain scalar name, or a member `S -> F`.
pub fn counted_while_condition(condition: &[&str]) -> Option<(String, BoundSpelling)> {
    let condition = strip_parentheses(condition);
    let [left, "<", rest @ ..] = condition else {
        return None;
    };
    if !is_plain_name(left) {
        return None;
    }
    let bound = parse_bound_spelling(rest, left)?;
    Some(((*left).to_owned(), bound))
}

/// Card **W43-COLLECTION-LOOP-SHAPES**: strip the outer `{ ... }` and trailing
/// `index++;` or `++index;` from a counted `while` loop's raw body tokens,
/// returning the body prefix before the increment.
pub fn strip_trailing_while_increment<'a>(
    body: &'a [&'a str],
    index: &str,
) -> Option<&'a [&'a str]> {
    let inner = match body {
        ["{", middle @ .., "}"] => middle,
        _ => return None,
    };
    match inner {
        [prefix @ .., name, "+", "+", ";"] | [prefix @ .., "+", "+", name, ";"]
            if *name == index =>
        {
            Some(prefix)
        }
        _ => None,
    }
}

/// Card **W43-COLLECTION-LOOP-SHAPES**: a decrementing release-sweep header
/// `while (I-- > 0)` or `while (0 < I--)`.
pub fn decrement_while_condition(condition: &[&str]) -> Option<String> {
    let condition = strip_parentheses(condition);
    let index = match condition {
        [left @ .., ">", "0"] => {
            let left = strip_parentheses(left);
            match left {
                [name, "-", "-"] if is_plain_name(name) => *name,
                _ => return None,
            }
        }
        ["0", "<", right @ ..] => {
            let right = strip_parentheses(right);
            match right {
                [name, "-", "-"] if is_plain_name(name) => *name,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(index.to_owned())
}

/// A counted loop's bound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundSpelling {
    Name(String),
    Literal(u64),
    /// Card **W43-COLLECTION-LOOP-SHAPES**: an immutable record-pointer member
    /// bound `base->field`.
    Member {
        base: String,
        field: String,
    },
}

impl BoundSpelling {
    pub fn term(&self) -> Term {
        match self {
            Self::Name(name) => Term::var(name),
            Self::Literal(value) => Term::Const(*value),
            Self::Member { base, field } => Term::var(&format!("{base}->{field}")),
        }
    }
}

/// Whether token `at` in `tokens` is immediately preceded by an address-of `&`
/// (rule 74e: odd run of `&`) or a prefix `++`/`--`. Single address-check call
/// site in this file (`AmpersandRunParity`).
fn preceded_by_address_or_step(tokens: &[&str], at: usize) -> bool {
    let previous = at.checked_sub(1).map(|p| tokens[p]);
    let before = at.checked_sub(2).map(|p| tokens[p]);
    // Rule 74e: an odd run of `&` (`p && i` takes no address).
    crate::ampersand_runs::ends_in_address(tokens, at)
        || matches!(
            (before, previous),
            (Some("+"), Some("+")) | (Some("-"), Some("-"))
        )
}

/// Whether token `at` in `tokens` is modified by an assignment, compound
/// assignment, increment/decrement, or has its address taken.
fn token_is_written_or_addressed(tokens: &[&str], at: usize) -> bool {
    let next = tokens.get(at + 1).copied();
    let after = tokens.get(at + 2).copied();
    (next == Some("=") && after != Some("="))
        || (matches!(next, Some("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"))
            && after == Some("="))
        || matches!(
            (next, after),
            (Some("+"), Some("+")) | (Some("-"), Some("-"))
        )
        || (matches!(
            (next, after),
            (Some("<"), Some("<")) | (Some(">"), Some(">"))
        ) && tokens.get(at + 3) == Some(&"="))
        || preceded_by_address_or_step(tokens, at)
}

/// Whether member `field` (accessed via `-> field` or `. field`) is written or
/// has its address taken anywhere in `tokens`.
fn member_field_written_or_addressed(tokens: &[&str], field: &str) -> bool {
    for (at, text) in tokens.iter().enumerate() {
        if *text != field {
            continue;
        }
        let member_start = if at >= 2 && tokens[at - 2] == "-" && tokens[at - 1] == ">" {
            at - 2
        } else if at >= 1 && tokens[at - 1] == "." {
            at - 1
        } else {
            continue;
        };
        let next = tokens.get(at + 1).copied();
        let after = tokens.get(at + 2).copied();
        let assigns_after = (next == Some("=") && after != Some("="))
            || (matches!(next, Some("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"))
                && after == Some("="))
            || matches!(
                (next, after),
                (Some("+"), Some("+")) | (Some("-"), Some("-"))
            )
            || (matches!(
                (next, after),
                (Some("<"), Some("<")) | (Some(">"), Some(">"))
            ) && tokens.get(at + 3) == Some(&"="));
        if assigns_after {
            return true;
        }
        // Walk back over the receiver (`base`, optionally parenthesized) to
        // catch `++base->field`, `--base->field`, `&base->field`, `&(base->field)`.
        let mut head = member_start;
        while head > 0 {
            match tokens[head - 1] {
                ")" => {
                    let mut depth = 1usize;
                    head -= 1;
                    while head > 0 && depth > 0 {
                        head -= 1;
                        match tokens[head] {
                            ")" => depth += 1,
                            "(" => depth -= 1,
                            _ => {}
                        }
                    }
                }
                "(" => {
                    head -= 1;
                }
                prev if is_plain_name(prev) => {
                    head -= 1;
                    if head >= 2 && tokens[head - 2] == "-" && tokens[head - 1] == ">" {
                        head -= 2;
                    } else if head >= 1 && tokens[head - 1] == "." {
                        head -= 1;
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
        while head > 0 && tokens[head - 1] == "(" {
            head -= 1;
        }
        if preceded_by_address_or_step(tokens, head) {
            return true;
        }
    }
    false
}

/// Whether a counted loop's body keeps the exit equation `I = max(0, B)`:
/// it never writes `index` or `bound` (neither by assignment, compound
/// assignment, increment nor address), and it has no `break`, `goto` or label
/// through which control could leave or enter the loop other than by its
/// header. A `continue` reaches the increment and is admitted; a `return`
/// leaves the function and never reaches the exit edge.
pub fn body_keeps_exit_equation(body: &[&str], index: &str, bound: Option<&str>) -> bool {
    body_keeps_exit_equation_with_options(body, index, bound, None, true)
}

/// Card **W43-COLLECTION-LOOP-SHAPES**: generalized body check for counted
/// `for`, counted `while` (`allow_continue = false`), decrementing `while`
/// (`allow_continue = false`), and member-bound loops (`member_bound =
/// Some((base, field))`).
pub fn body_keeps_exit_equation_with_options(
    body: &[&str],
    index: &str,
    bound: Option<&str>,
    member_bound: Option<(&str, &str)>,
    allow_continue: bool,
) -> bool {
    if let Some((_, field)) = member_bound
        && member_field_written_or_addressed(body, field)
    {
        return false;
    }
    for (at, text) in body.iter().enumerate() {
        if matches!(*text, "break" | "goto" | "switch" | "case" | "default") {
            return false;
        }
        if !allow_continue && *text == "continue" {
            return false;
        }
        if *text == ":" && at > 0 && is_plain_name(body[at - 1]) && body.get(at + 1) != Some(&":") {
            // `LABEL :` (a conditional expression's `:` follows a value too,
            // and refusing it is the harmless direction).
            return false;
        }
        if (*text == index || Some(*text) == bound) && token_is_written_or_addressed(body, at) {
            return false;
        }
        if let Some((base, _)) = member_bound {
            if *text == base {
                if token_is_written_or_addressed(body, at) {
                    return false;
                }
                // Passing `base` to a call (not dereferencing a field of it)
                // could mutate `base->field` through the callee.
                let dereferenced = matches!(
                    (body.get(at + 1), body.get(at + 2)),
                    (Some(&"-"), Some(&">"))
                );
                if !dereferenced {
                    let prev = at.checked_sub(1).map(|p| body[p]);
                    let next = body.get(at + 1).copied();
                    if matches!(prev, Some("(" | ",")) && matches!(next, Some(")" | ",")) {
                        return false;
                    }
                }
            }
            // Any indirect store `*p = ...` in the body could alias `base->field`.
            if *text == "*"
                && body.get(at + 1).is_some_and(|n| is_plain_name(n))
                && body.get(at + 2) == Some(&"=")
                && body.get(at + 3) != Some(&"=")
            {
                return false;
            }
        }
    }
    true
}

/// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: check that a
/// candidate local automatic array `name` is declared exactly once with a
/// positive integer constant bound (`name[N]` with `N > 0`), has no
/// initializer (`= ...` or `= { ... }`), never decays to a pointer
/// (every non-member mention is immediately subscripted `name[...]`), and
/// never has its own or an element's address taken (`&name`, `&name[i]`).
fn automatic_array_ok(body: &[&str], name: &str) -> bool {
    let mut seen_decl = 0usize;
    for (at, text) in body.iter().enumerate() {
        if *text != name {
            continue;
        }
        // Skip struct/union member accesses `s.name` or `s->name`.
        if (at >= 1 && body[at - 1] == ".")
            || (at >= 2 && body[at - 2] == "-" && body[at - 1] == ">")
        {
            continue;
        }
        // Every non-member occurrence of `name` MUST be immediately followed by
        // `[` (either its declaration `T *a[N]` / `int fds[N]` or a subscript
        // `a[i]`). Any bare mention (`x_free(a)`, `x_note(a)`, `return a;`,
        // `p = a;`, `a + 1`, `*a`, `&a`, `sizeof(a)`) decays and refuses.
        if body.get(at + 1) != Some(&"[") {
            return false;
        }
        // Refuse `&name[i]` and `&(name[i])` as well as `++name[i]`.
        let mut head = at;
        while head > 0 && body[head - 1] == "(" {
            head -= 1;
        }
        if preceded_by_address_or_step(body, head) {
            return false;
        }
        // Find the matching `]` of `name[...]`.
        let mut depth = 0usize;
        let mut close = None;
        for (idx, tok) in body.iter().enumerate().skip(at + 1) {
            match *tok {
                "[" => depth += 1,
                "]" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        close = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = close else {
            return false;
        };
        // Detect whether this occurrence is the declaration of `name`:
        // preceded by `*` (in a declaration, not an expression) or by a type
        // identifier (e.g. `int fds[N]`). Specifically, walk back to the start
        // of the enclosing statement; if this is a declaration statement, the
        // bound must be a single positive decimal literal and the token after
        // `]` must be `;` or `,` (never `=`).
        let is_decl = is_declaration_occurrence(body, at);
        if is_decl {
            let bound = &body[at + 2..close];
            let positive_const = matches!(
                bound,
                [lit] if !lit.is_empty()
                    && lit.bytes().all(|b| b.is_ascii_digit())
                    && lit.parse::<u64>().ok().is_some_and(|v| v > 0)
            );
            if !positive_const {
                return false;
            }
            if !matches!(body.get(close + 1), Some(&";" | &",")) {
                return false;
            }
            seen_decl += 1;
        }
    }
    seen_decl == 1
}

/// Whether token `at` (`body[at]`) sits in declarator position of a local
/// declaration statement (e.g. `char *a[4];`, `struct s *a[4];`, `int fds[4];`,
/// `int x, fds[4];`).
fn is_declaration_occurrence(body: &[&str], at: usize) -> bool {
    if at == 0 {
        return false;
    }
    let prev = body[at - 1];
    // `T *a[N]` has `*` immediately before `a`; `int fds[N]` has a type name
    // or `,` immediately before `fds`.
    if prev == "*" {
        // Walk back over consecutive `*` and qualifiers; what precedes them
        // must be a type specifier / identifier (or `,` in a multi-declarator
        // declaration), NOT an expression operator or `(`.
        let mut cur = at - 1;
        while cur > 0 && matches!(body[cur], "*" | "const" | "restrict") {
            cur -= 1;
        }
        let before_stars = body[cur];
        if before_stars == "," {
            return true;
        }
        if !is_plain_name(before_stars) {
            return false;
        }
        // Exclude keywords that can precede `*a[i]` in expressions.
        !matches!(
            before_stars,
            "return" | "case" | "else" | "do" | "goto" | "sizeof"
        )
    } else if prev == "," {
        // Walk back to statement start to check if it's a declaration.
        let mut cur = at - 1;
        while cur > 0 && !matches!(body[cur - 1], "{" | "}" | ";" | ":") {
            cur -= 1;
        }
        is_plain_name(body[cur])
            && !matches!(
                body[cur],
                "return" | "if" | "for" | "while" | "do" | "else" | "switch" | "case" | "goto"
            )
    } else {
        is_plain_name(prev)
            && !matches!(prev, "return" | "case" | "else" | "do" | "goto" | "sizeof")
    }
}

/// Whether `body` contains `base[...] = callee(` or `callee(base[...])` for
/// any `callee` in `callees`.
fn body_uses_array_with_callees(body: &[&str], base: &str, callees: &BTreeSet<String>) -> bool {
    if callees.is_empty() {
        return false;
    }
    for (at, text) in body.iter().enumerate() {
        if *text != base || body.get(at + 1) != Some(&"[") {
            continue;
        }
        // Check `callee(base[...])`.
        if at >= 2 && body[at - 1] == "(" && callees.contains(body[at - 2]) {
            return true;
        }
        // Find matching `]` and check `base[...] = callee(`.
        let mut depth = 0usize;
        let mut close = None;
        for (idx, tok) in body.iter().enumerate().skip(at + 1) {
            match *tok {
                "[" => depth += 1,
                "]" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        close = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(close) = close
            && body.get(close + 1) == Some(&"=")
            && body.get(close + 2) != Some(&"=")
            && let Some(rhs_callee) = body.get(close + 2)
            && callees.contains(*rhs_callee)
            && body.get(close + 3) == Some(&"(")
        {
            return true;
        }
    }
    false
}

/// The declaration facts the collection rules read, from the same
/// total-or-reject reader as every other typed rule: empty when that reader
/// refuses the function, so nothing is admitted there.
#[derive(Clone, Debug, Default)]
pub(crate) struct CollectionTypes {
    /// Names declared, at every declaration, exactly `T ** name`: a pointer to
    /// pointers, so one subscript designates one pointer object.
    pointer_elements: BTreeSet<String>,
    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: local
    /// fixed-size automatic pointer arrays (`T *a[N]`) with no initializer, no
    /// array decay, and no element address taken.
    automatic_pointer_arrays: BTreeSet<String>,
    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: `int *fds`
    /// heap descriptor arrays that are targeted by a descriptor callee in this
    /// function.
    descriptor_elements: BTreeSet<String>,
    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: local
    /// fixed-size automatic descriptor arrays (`int fds[N]`) with no
    /// initializer, no decay, and targeted by a descriptor callee in this
    /// function.
    automatic_descriptor_arrays: BTreeSet<String>,
    /// Names declared, at every declaration, with one integer class and no
    /// declarator.
    integers: std::collections::BTreeMap<String, crate::typed_field_access::IntegerClass>,
    /// Card **W43-COLLECTION-LOOP-SHAPES**: member field names written or
    /// addressed anywhere in the function body; such fields cannot serve as
    /// immutable member bounds.
    mutated_or_addressed_fields: BTreeSet<String>,
}

impl CollectionTypes {
    pub(crate) fn read(
        model: &crate::typed_field_access::TypedAccessModel,
        parameters: &[&str],
        body: &[&str],
        descriptor_callees: &BTreeSet<String>,
    ) -> Self {
        let Some(facts) = crate::typed_field_access::declarator_facts(parameters, body) else {
            return Self::default();
        };
        let formal_names: BTreeSet<String> =
            crate::typed_field_access::declarator_facts(parameters, &[])
                .unwrap_or_default()
                .into_iter()
                .map(|fact| fact.name)
                .collect();
        let mut pointer = std::collections::BTreeMap::<String, bool>::new();
        let mut auto_pointer = std::collections::BTreeMap::<String, bool>::new();
        let mut desc_heap = std::collections::BTreeMap::<String, bool>::new();
        let mut desc_auto = std::collections::BTreeMap::<String, bool>::new();
        let mut integer = std::collections::BTreeMap::<
            String,
            Option<crate::typed_field_access::IntegerClass>,
        >::new();
        for fact in facts {
            let specifiers = fact
                .specifiers
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            let rejecting = specifiers
                .iter()
                .any(|text| matches!(*text, "volatile" | "_Atomic"));
            let auto_rejecting = rejecting
                || specifiers
                    .iter()
                    .any(|text| matches!(*text, "static" | "extern" | "_Thread_local" | "typedef"));
            let is_formal = formal_names.contains(&fact.name);
            let is_pointer_element = fact.stars == 2 && fact.dimensions == 0 && !rejecting;
            pointer
                .entry(fact.name.clone())
                .and_modify(|all| *all &= is_pointer_element)
                .or_insert(is_pointer_element);
            let is_auto_pointer =
                !is_formal && fact.stars == 1 && fact.dimensions == 1 && !auto_rejecting;
            auto_pointer
                .entry(fact.name.clone())
                .and_modify(|all| *all &= is_auto_pointer)
                .or_insert(is_auto_pointer);
            let is_int = model
                .integer_class(&specifiers)
                .is_some_and(|c| c.signed && c.rank == 3);
            let is_desc_heap = is_int && fact.stars == 1 && fact.dimensions == 0 && !rejecting;
            desc_heap
                .entry(fact.name.clone())
                .and_modify(|all| *all &= is_desc_heap)
                .or_insert(is_desc_heap);
            let is_desc_auto =
                !is_formal && is_int && fact.stars == 0 && fact.dimensions == 1 && !auto_rejecting;
            desc_auto
                .entry(fact.name.clone())
                .and_modify(|all| *all &= is_desc_auto)
                .or_insert(is_desc_auto);
            let class = (fact.stars == 0 && fact.dimensions == 0)
                .then(|| model.integer_class(&specifiers))
                .flatten();
            integer
                .entry(fact.name)
                .and_modify(|existing| {
                    if *existing != class {
                        *existing = None;
                    }
                })
                .or_insert(class);
        }
        let mut mutated_or_addressed_fields = BTreeSet::new();
        for (at, text) in body.iter().enumerate() {
            if is_plain_name(text)
                && ((at >= 2 && body[at - 2] == "-" && body[at - 1] == ">")
                    || (at >= 1 && body[at - 1] == "."))
                && !mutated_or_addressed_fields.contains(*text)
                && member_field_written_or_addressed(body, text)
            {
                mutated_or_addressed_fields.insert((*text).to_owned());
            }
        }
        let automatic_pointer_arrays = auto_pointer
            .into_iter()
            .filter_map(|(name, all)| (all && automatic_array_ok(body, &name)).then_some(name))
            .collect();
        let descriptor_elements = desc_heap
            .into_iter()
            .filter_map(|(name, all)| {
                (all && body_uses_array_with_callees(body, &name, descriptor_callees))
                    .then_some(name)
            })
            .collect();
        let automatic_descriptor_arrays = desc_auto
            .into_iter()
            .filter_map(|(name, all)| {
                (all && automatic_array_ok(body, &name)
                    && body_uses_array_with_callees(body, &name, descriptor_callees))
                .then_some(name)
            })
            .collect();
        Self {
            pointer_elements: pointer
                .into_iter()
                .filter_map(|(name, all)| all.then_some(name))
                .collect(),
            automatic_pointer_arrays,
            descriptor_elements,
            automatic_descriptor_arrays,
            integers: integer
                .into_iter()
                .filter_map(|(name, class)| Some((name, class?)))
                .collect(),
            mutated_or_addressed_fields,
        }
    }

    pub(crate) fn member_field_immutable(&self, field: &str) -> bool {
        !self.mutated_or_addressed_fields.contains(field)
    }

    pub(crate) fn pointer_element(&self, name: &str) -> bool {
        self.pointer_elements.contains(name)
    }

    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: whether `name`
    /// is a pointer-element collection base (`T **v` or automatic `T *a[N]`).
    pub(crate) fn pointer_collection_base(&self, name: &str) -> bool {
        self.pointer_elements.contains(name) || self.automatic_pointer_arrays.contains(name)
    }

    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: whether `name`
    /// is a descriptor-element collection base (`int *fds` or automatic
    /// `int fds[N]`) targeted by a descriptor callee in this function.
    pub(crate) fn descriptor_collection_base(&self, name: &str) -> bool {
        self.descriptor_elements.contains(name) || self.automatic_descriptor_arrays.contains(name)
    }

    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: whether `name`
    /// is a fixed-size automatic collection array (`T *a[N]` or `int fds[N]`).
    pub(crate) fn is_automatic_collection(&self, name: &str) -> bool {
        self.automatic_pointer_arrays.contains(name)
            || self.automatic_descriptor_arrays.contains(name)
    }

    pub(crate) fn integer(&self, name: &str) -> Option<crate::typed_field_access::IntegerClass> {
        self.integers.get(name).copied()
    }

    /// Whether `name++` is exactly "one more" for as long as it can index an
    /// array: a signed counter of rank `int` or above (overflow is undefined,
    /// so under the no-undefined-behaviour reading it never wraps) or an
    /// unsigned one of rank `long` or above (whose wrap would need more
    /// elements than any allocation of this data model holds).
    pub(crate) fn counter(&self, name: &str) -> bool {
        self.integer(name)
            .is_some_and(|class| class.rank >= if class.signed { 3 } else { 4 })
    }

    /// Whether `for (index = 0; index < bound; index++)` leaves with
    /// `index = max(0, bound)`: the index is a counter, and an unsigned index
    /// cannot wrap before reaching the bound — the bound is unsigned of no
    /// greater rank, or a literal that fits an `int`.
    pub(crate) fn counted(&self, index: &str, bound: &BoundSpelling) -> bool {
        let Some(class) = self.integer(index) else {
            return false;
        };
        if class.rank < 3 {
            return false;
        }
        match bound {
            BoundSpelling::Literal(value) => *value <= i32::MAX as u64,
            BoundSpelling::Name(name) => self
                .integer(name)
                .is_some_and(|bound| class.signed || (!bound.signed && bound.rank <= class.rank)),
            BoundSpelling::Member { .. } => false,
        }
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: whether `index` can serve as the
    /// index of a counted loop against a member bound of integer class
    /// `bound_class` without unsigned wrap.
    pub(crate) fn counted_member(
        &self,
        index: &str,
        bound_class: crate::typed_field_access::IntegerClass,
    ) -> bool {
        let Some(class) = self.integer(index) else {
            return false;
        };
        class.rank >= 3 && (class.signed || (!bound_class.signed && bound_class.rank <= class.rank))
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: whether `index` is a declared
    /// integer of rank >= `int` for a decrementing release sweep
    /// `while (index-- > 0)`.
    pub(crate) fn decrement_index(&self, index: &str) -> bool {
        self.integer(index).is_some_and(|class| class.rank >= 3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Zero(&'static [&'static str], Vec<(&'static str, Term)>);

    impl Scalars for Zero {
        fn is_zero(&self, name: &str) -> bool {
            self.0.contains(&name)
        }
        fn upper_bounds(&self, name: &str) -> Vec<Term> {
            self.1
                .iter()
                .filter(|(x, _)| *x == name)
                .map(|(_, t)| t.clone())
                .collect()
        }
    }

    fn live(site: usize) -> Slot {
        Slot::Live {
            kind: ResourceKind::Heap,
            may_be_null: false,
            sites: BTreeSet::from([site]),
        }
    }

    #[test]
    fn a_fill_loop_settles_on_the_filled_prefix() {
        let entry = Zero(&["i"], Vec::new());
        let body = Zero(&[], Vec::new());
        let mut first = Ranges::default();
        assert_eq!(
            first.store(&Term::var("i"), live(7), &entry),
            StoreOutcome::Stored
        );
        first.step("i", &body);
        assert_eq!(first.points(), &[Term::Const(0), Term::var("i")]);
        let joined = Ranges::join(&Ranges::default(), &entry, &first, &body).expect("joins");
        assert_eq!(joined, first);
        let mut second = joined.clone();
        assert_eq!(
            second.store(&Term::var("i"), live(7), &body),
            StoreOutcome::Stored
        );
        second.step("i", &body);
        assert_eq!(second, joined, "the invariant `[0, i)` live is stable");
        let mut exit = joined;
        assert!(exit.substitute("i", &Term::var("n"), &body));
        assert_eq!(exit.points(), &[Term::Const(0), Term::var("n")]);
    }

    #[test]
    fn a_released_or_unfilled_element_holds_nothing_live() {
        let mut ranges = Ranges::default();
        let (first, second) = (Term::Const(0), Term::Const(1));
        let live_at = |ranges: &Ranges, index: &Term| {
            ranges
                .live_element_sites(index, &NoFacts)
                .map(|sites| sites.copied().collect::<Vec<_>>())
        };
        assert_eq!(live_at(&ranges, &first), None);
        ranges.store(&first, live(7), &NoFacts);
        ranges.store(&second, live(8), &NoFacts);
        // The sites of one run of live elements are not told apart.
        assert_eq!(live_at(&ranges, &first), Some(vec![7, 8]));
        ranges.release(&first, ResourceKind::Heap, &NoFacts);
        assert_eq!(live_at(&ranges, &first), None);
        assert_eq!(live_at(&ranges, &second), Some(vec![7, 8]));
        assert_eq!(live_at(&ranges, &Term::var("i")), None);
    }

    #[test]
    fn a_release_sweep_settles_and_discharges_everything_at_exit() {
        let mut filled = Ranges {
            points: vec![Term::Const(0), Term::var("n")],
            slots: vec![live(3)],
        };
        filled.normalize(&NoFacts);
        let entry = Zero(&["j"], vec![("j", Term::var("n"))]);
        let body = Zero(&[], vec![("j", Term::var("n"))]);
        let mut first = filled.clone();
        assert_eq!(
            first.release(&Term::var("j"), ResourceKind::Heap, &entry),
            ReleaseOutcome::Released { may_be_null: false }
        );
        first.step("j", &body);
        let joined = Ranges::join(&filled, &entry, &first, &body).expect("joins");
        let mut second = joined.clone();
        assert_eq!(
            second.release(&Term::var("j"), ResourceKind::Heap, &body),
            ReleaseOutcome::Released { may_be_null: false }
        );
        second.step("j", &body);
        assert_eq!(second, joined);
        let mut exit = joined;
        assert!(exit.substitute("j", &Term::var("n"), &NoFacts));
        assert_eq!(
            exit.live_sites(&NoFacts),
            None,
            "nothing is owed after the sweep"
        );
    }

    #[test]
    fn a_second_release_is_found() {
        let mut ranges = Ranges::default();
        ranges.store(&Term::Const(0), live(1), &NoFacts);
        assert_eq!(
            ranges.release(&Term::Const(0), ResourceKind::Heap, &NoFacts),
            ReleaseOutcome::Released { may_be_null: false }
        );
        assert_eq!(
            ranges.release(&Term::Const(0), ResourceKind::Heap, &NoFacts),
            ReleaseOutcome::Again(BTreeSet::from([1]))
        );
    }

    #[test]
    fn an_unprovable_index_refuses() {
        let mut ranges = Ranges {
            points: vec![Term::Const(0), Term::var("n")],
            slots: vec![live(1)],
        };
        assert_eq!(
            ranges.release(&Term::var("k"), ResourceKind::Heap, &NoFacts),
            ReleaseOutcome::Refused
        );
        assert_eq!(
            ranges.store(&Term::var("k"), live(2), &NoFacts),
            StoreOutcome::Refused
        );
    }

    #[test]
    fn element_places_are_read_structurally() {
        assert_eq!(
            element_place(&["v", "[", "i", "]"]),
            Some(("v".to_owned(), IndexSpelling::Name("i".to_owned())))
        );
        assert_eq!(
            element_place(&["v", "[", "n", "+", "+", "]"]),
            Some(("v".to_owned(), IndexSpelling::PostIncrement("n".to_owned())))
        );
        assert_eq!(element_place(&["v", "[", "i", "+", "1", "]"]), None);
        assert_eq!(element_place(&["p", "-", ">", "v", "[", "i", "]"]), None);
        assert_eq!(
            counted_header(&["i", "=", "0"], &["i", "<", "n"], &["i", "+", "+"]),
            Some(("i".to_owned(), BoundSpelling::Name("n".to_owned())))
        );
        assert_eq!(
            counted_header(&["i", "=", "1"], &["i", "<", "n"], &["i", "+", "+"]),
            None
        );
        assert!(!body_keeps_exit_equation(
            &["n", "-", "-", ";"],
            "i",
            Some("n")
        ));
        assert!(!body_keeps_exit_equation(&["break", ";"], "i", Some("n")));
        assert!(body_keeps_exit_equation(
            &["x_free", "(", "v", "[", "i", "]", ")", ";"],
            "i",
            Some("n")
        ));
    }

    #[test]
    fn named_store_value_recognizes_plain_names_only() {
        assert_eq!(named_store_value(&["p"]), Some("p".to_owned()));
        assert_eq!(named_store_value(&["(", "p", ")"]), Some("p".to_owned()));
        assert_eq!(named_store_value(&["NULL"]), None);
        assert_eq!(named_store_value(&["nullptr"]), None);
        assert_eq!(named_store_value(&["0"]), None);
        assert_eq!(named_store_value(&["(", "void", "*", ")", "0"]), None);
        assert_eq!(named_store_value(&["p", "+", "1"]), None);
        assert_eq!(named_store_value(&["f", "(", "p", ")"]), None);
        assert_eq!(named_store_value(&["a", ".", "p"]), None);
        assert_eq!(named_store_value(&["a", "-", ">", "p"]), None);
        assert_eq!(named_store_value(&[]), None);
    }

    #[test]
    fn decrementing_sweep_settles_and_discharges_at_zero() {
        struct EqFacts {
            eq: Option<(&'static str, Term)>,
        }
        impl Scalars for EqFacts {
            fn is_zero(&self, _: &str) -> bool {
                false
            }
            fn upper_bounds(&self, _: &str) -> Vec<Term> {
                Vec::new()
            }
            fn equal_to(&self, name: &str) -> Option<Term> {
                self.eq
                    .as_ref()
                    .and_then(|(x, t)| (*x == name).then(|| t.clone()))
            }
        }
        let snapshot = Term::var("#dec_0_i");
        let entry_facts = EqFacts {
            eq: Some(("i", snapshot.clone())),
        };
        let mut entry = Ranges {
            points: vec![Term::Const(0), Term::var("i")],
            slots: vec![live(3)],
        };
        entry.normalize(&NoFacts);

        // Iteration 1: step_dec, insert empty [i+1, S) released, release v[i].
        let mut iter1 = entry.clone();
        iter1.step_dec("i", &NoFacts);
        iter1.insert_empty_released_at("i", &snapshot);
        assert_eq!(
            iter1.release(&Term::var("i"), ResourceKind::Heap, &NoFacts),
            ReleaseOutcome::Released { may_be_null: false }
        );
        assert_eq!(
            iter1.points(),
            &[Term::Const(0), Term::var("i"), snapshot.clone()]
        );

        // Join at header: iter1 collapses to entry under i == snapshot.
        let joined = Ranges::join(&entry, &entry_facts, &iter1, &NoFacts).expect("joins");
        assert_eq!(joined, iter1);

        // Iteration 2: fixed point.
        let mut iter2 = joined.clone();
        iter2.step_dec("i", &NoFacts);
        assert_eq!(
            iter2.release(&Term::var("i"), ResourceKind::Heap, &NoFacts),
            ReleaseOutcome::Released { may_be_null: false }
        );
        assert_eq!(iter2, joined);

        // Exit: i := 0 leaves [0, snapshot) released and nothing live.
        let mut exit = joined;
        assert!(exit.substitute("i", &Term::Const(0), &NoFacts));
        assert_eq!(exit.live_sites(&NoFacts), None);
    }

    #[test]
    fn loop_shapes_headers_and_body_checks() {
        assert_eq!(
            counted_header(
                &["i", "=", "0"],
                &["i", "<", "args", "-", ">", "qcnt"],
                &["i", "+", "+"],
            ),
            Some((
                "i".to_owned(),
                BoundSpelling::Member {
                    base: "args".to_owned(),
                    field: "qcnt".to_owned(),
                }
            ))
        );
        assert_eq!(
            counted_while_condition(&["i", "<", "n"]),
            Some(("i".to_owned(), BoundSpelling::Name("n".to_owned())))
        );
        assert_eq!(
            counted_while_condition(&["i", "<", "args", "-", ">", "qcnt"]),
            Some((
                "i".to_owned(),
                BoundSpelling::Member {
                    base: "args".to_owned(),
                    field: "qcnt".to_owned(),
                }
            ))
        );
        assert_eq!(
            decrement_while_condition(&["i", "-", "-", ">", "0"]),
            Some("i".to_owned())
        );
        assert_eq!(
            decrement_while_condition(&["0", "<", "i", "-", "-"]),
            Some("i".to_owned())
        );
        assert_eq!(decrement_while_condition(&["i", ">", "0"]), None);
        assert_eq!(
            strip_trailing_while_increment(
                &[
                    "{", "x_free", "(", "v", "[", "i", "]", ")", ";", "i", "+", "+", ";", "}"
                ],
                "i"
            ),
            Some(&["x_free", "(", "v", "[", "i", "]", ")", ";"][..])
        );
        assert!(!body_keeps_exit_equation_with_options(
            &["continue", ";"],
            "i",
            Some("n"),
            None,
            false
        ));
        assert!(!body_keeps_exit_equation_with_options(
            &["args", "-", ">", "qcnt", "-", "-", ";"],
            "i",
            None,
            Some(("args", "qcnt")),
            true
        ));
        assert!(!body_keeps_exit_equation_with_options(
            &["other", "-", ">", "qcnt", "=", "0", ";"],
            "i",
            None,
            Some(("args", "qcnt")),
            true
        ));
        assert!(!body_keeps_exit_equation_with_options(
            &["mutate", "(", "args", ")", ";"],
            "i",
            None,
            Some(("args", "qcnt")),
            true
        ));
        assert!(body_keeps_exit_equation_with_options(
            &["x_free", "(", "v", "[", "i", "]", ")", ";"],
            "i",
            None,
            Some(("args", "qcnt")),
            true
        ));
    }
}
