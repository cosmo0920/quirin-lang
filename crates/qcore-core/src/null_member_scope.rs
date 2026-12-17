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

//! Scoped member invariants of the null property (card
//! **NULL-MEMBER-INVARIANT-SCOPE**, contract specification C09.3, grammar
//! G05f, gateway rules 14x–14z).
//!
//! A global member declaration (rule 14t) is withdrawn by one store of NULL
//! anywhere. Two scoped readings are checkable instead:
//!
//! * **A stable member** (`nonnull_member(TAG, FIELD) where quant #scope [[stable]]`, an object-state
//!   scope): every store the analysed units make to `FIELD` of an *existing*
//!   object is proved non-null; an initializer list writes a fresh object
//!   and may leave it NULL. The state "set" (non-null) is entered at a
//!   non-null store or observation and never left, so a non-null fact about
//!   one object survives every call and every store, on any thread, until
//!   the pointer naming the object is reassigned ([`persist`]). The standing
//!   ([`stable_standing`]) is `withdrawn` when one examined store is not
//!   proved and never `validated`: a whole-object write the walk cannot
//!   attribute (a copy or fill through an untyped pointer) is a premise.
//! * **A function scope** (`nonnull_member(TAG, FIELD, P) where quant #scope [[scope]]`): on entry to
//!   the declared function, `P->FIELD` is non-null; each caller's actual is a
//!   checked obligation. With the member stable the entry fact lasts the
//!   whole body.
//!
//! A member set back to NULL on an existing object (an exit store: a reset,
//! an unlink) has no reading here: whether the exit reaches an object a use
//! is reading is a question of object identity, which these checks do not
//! decide (`QCore.NullMemberScope.an_exit_store_breaks_persistence`).
//!
//! The Lean model is `QCore.NullMemberScope`, bound by shared vectors
//! (`crates/qcore-core/tests/null_member_scope.rs`).

use crate::null_deref::{Nullness, Proof};

/// The dependency and proof name of a stable member `TAG.FIELD`.
#[must_use]
pub fn stable_name(member: &str) -> String {
    format!("stable:{member}")
}

/// The standing of one stable declaration over a run, from the stores the
/// analysed units made to existing objects (`examined`, of which `failed`
/// were not proved non-null). Initializer lists (fresh objects) are counted
/// apart and never examined. `withdrawn` when one failed; `declared-assumption`
/// when none was examined; otherwise `partly-validated` (the `stores` clause
/// covered, the `whole-object` premise never).
#[must_use]
pub fn stable_standing(examined: usize, failed: usize) -> &'static str {
    if failed > 0 {
        "withdrawn"
    } else if examined == 0 {
        "declared-assumption"
    } else {
        "partly-validated"
    }
}

/// What a fact on `V->FIELD` becomes across a call or a store to memory:
/// kept, with the stable member's proof added, only when the member is
/// stable (in force) and the fact is non-null; otherwise forgotten. A null
/// or possibly-null fact is never kept (a call may set the member).
#[must_use]
pub fn persist(fact: &Nullness, member: &str, stable_in_force: bool) -> Option<Nullness> {
    match fact {
        Nullness::NonNull(proofs) if stable_in_force => {
            let mut proofs = proofs.clone();
            proofs.insert(Proof::NonNullResult(stable_name(member)));
            Some(Nullness::NonNull(proofs))
        }
        _ => None,
    }
}

/// Card FQ-79 (NULL-MEMBER-COPY-TEST-PATH): how a tracked local `C`
/// assigned from a tracked memory path `V->FIELD` stands to that path.
///
/// * `Exact`: `C == V->FIELD`. Set by the assignment `C = V->FIELD` (or
///   `T *C = V->FIELD;`); kept until `C`, `V` or the path is assigned, or a
///   call or a store to memory may write the path.
/// * `Kept(TAG.FIELD)`: the equality may be broken by a call or a store, but
///   the member is stable (rule 14x): `V->FIELD` was equal to `C` and every
///   later store to it is checked non-null, so `C` non-null still gives
///   `V->FIELD` non-null, resting on the stable declaration.
///
/// Only a non-null fact of the copy is ever carried to the path
/// ([`copy_fact_for_path`]): a test of the copy decides the path non-null,
/// never NULL. The Lean model is `QCore.NullMemberCopy`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CopyLink {
    Exact,
    Kept(String),
}

/// Card FQ-79: an event the walk sees while a copy link stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyEvent {
    /// The copy `C` is assigned (or declared again).
    CopyAssigned,
    /// The path `V->FIELD` (or a path through it) is assigned.
    PathAssigned,
    /// The root `V` is assigned.
    RootAssigned,
    /// A call, an asm, or a store to memory the walk cannot place.
    MemoryWritten,
    /// A store of a non-character scalar (the path facts are kept under
    /// C11 6.5p7; the link is not).
    ScalarStored,
}

/// Card FQ-79: the link after `event`; `stable` is the stable member in
/// force (`TAG.FIELD`) the path names, if any. Every assignment of the copy,
/// the root or the path ends the link. A memory write keeps it only as
/// `Kept` and only for a stable member in force; nothing else survives.
#[must_use]
pub fn copy_link_after(
    link: &CopyLink,
    event: CopyEvent,
    stable: Option<&str>,
) -> Option<CopyLink> {
    match (event, link, stable) {
        (CopyEvent::MemoryWritten, CopyLink::Exact, Some(member)) => {
            Some(CopyLink::Kept(member.to_owned()))
        }
        (CopyEvent::MemoryWritten, CopyLink::Kept(kept), Some(member)) if kept == member => {
            Some(link.clone())
        }
        _ => None,
    }
}

/// Card FQ-79: the link on joined paths (the same copy linked to the same
/// path on both): `Exact` only when both are; `Kept` when either is (the
/// weaker invariant holds on both). Two different stable members cannot name
/// one path; such a pair is dropped.
#[must_use]
pub fn join_copy_links(a: &CopyLink, b: &CopyLink) -> Option<CopyLink> {
    match (a, b) {
        (CopyLink::Exact, CopyLink::Exact) => Some(CopyLink::Exact),
        (CopyLink::Kept(m), CopyLink::Exact) | (CopyLink::Exact, CopyLink::Kept(m)) => {
            Some(CopyLink::Kept(m.clone()))
        }
        (CopyLink::Kept(m), CopyLink::Kept(n)) if m == n => Some(CopyLink::Kept(m.clone())),
        _ => None,
    }
}

/// Card FQ-79: the fact a refinement of the copy gives its linked path:
/// only a non-null fact is carried; through `Kept` it carries the stable
/// member's proof ([`persist`]), so the row depends on that declaration.
#[must_use]
pub fn copy_fact_for_path(link: &CopyLink, fact: &Nullness) -> Option<Nullness> {
    match (link, fact) {
        (CopyLink::Exact, Nullness::NonNull(_)) => Some(fact.clone()),
        (CopyLink::Kept(member), _) => persist(fact, member, true),
        _ => None,
    }
}
