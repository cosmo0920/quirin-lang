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

//! Card **W44-INDIRECT-CHAIN-ACCESS**: typed record-pointer member chains in
//! statements and controlling expressions.
//!
//! Card W43-INDIRECT-ACCESS-GENERAL's typed scalar access admits one selection
//! per access (`*B`, `B[I]`, `B->F`, `S.F`); W43-INDEX-TRAVERSAL's typed
//! condition read uses the same reader. This module supplies the reader for
//! a **chain** of selections through record pointers,
//!
//! ```text
//! R -> L1 -> … -> Ln -> F        ( * R ) . L1 -> … -> F        S . L1 -> … -> F
//! ```
//!
//! with between two and [`CHAIN_SELECTION_LIMIT`] selections, and the flow
//! obligation each dereferenced link carries. It is consulted only through
//! [`crate::typed_field_access::typed_scalar_statement_with`] and
//! [`crate::typed_field_access::typed_scalar_condition_with`], and only where
//! the existing classifier and the single-selection typed route have both
//! refused, so a statement or condition any older route admits keeps its
//! exact lowering.
//!
//! ## Premises of the reader (syntactic, from the unit's own declarations)
//!
//! 1. **Typed root.** `R` is declared exactly `struct T *` (for `->` and for
//!    `( * R ) .`), or `S` is declared `struct T` (a record object, for a
//!    leading `.`), by this function's declaration reader.
//! 2. **Every link is exactly `struct POINTEE *`.** Each member selected and
//!    then dereferenced is [`TypedAccessModel::record_pointer_field`] of a
//!    `struct` defined exactly once in the unit with every member read, and
//!    the walk re-enters the model at `POINTEE`, where an incomplete,
//!    ambiguous or `union` record refuses. A `.` after the first selection
//!    (a nested aggregate sub-object), a subscript, a call through a member,
//!    `void *` and every typedef'd or multi-star pointer member refuse.
//! 3. **Scalar final member.** The last member is a
//!    [`TypedAccessModel::scalar_field`] of the last record and the access
//!    does not continue. A pointer-valued final member is a member-link or
//!    escape question this card does not decide: its store is refused, and
//!    its read keeps whatever older route (card O04-ARMS's opaque field read,
//!    card REACH-GATE's F4 chain) already admits it.
//! 4. **Bounded.** At most [`CHAIN_SELECTION_LIMIT`] selections, the bound
//!    card O04-ARMS set; a longer chain is refused, never truncated.
//!
//! The statement or condition as a whole must be one the typed scalar walker
//! admits with chains as additional operands: no call, no unary `&`, no
//! comma, no nested assignment, no increment except the statement's own, and
//! a scalar destination and value.
//!
//! ## The obligation of each link (flow-sensitive, [`chain_resolves`])
//!
//! A chain reads through `k` pointers: the root `R` (unless the root is a
//! record object `S`) and the value of each selected link. Each is decided
//! on an **owner** reading, *untracked* or *tracked* (one known live
//! identity):
//!
//! * **the root** must be either a name this body can never bind to a tracked
//!   identity ([`UntrackedBases::never_bound`], card C02-P premise 4) whose
//!   binding here is absent or non-null with no tracked target — the owner is
//!   then untracked — or exactly one known, non-null, live identity with an
//!   identity derivation and no nullable or unresolved-effect marker — the
//!   owner is then that identity. Anything else refuses. The root is also a
//!   base of the enclosing typed access, so it keeps W43's dereference
//!   obligation, its C02-P-ALIAS obligation and its `use_after_release`
//!   accusation unchanged;
//! * **a link of an untracked owner** is untracked. This is card C02-P's
//!   premise 3 (O04-ARMS): a member of an object no reaching path bound is a
//!   place this function never names, and the projection binds `->` places
//!   only under card O04-B08's aggregate store, whose base is body-acquired
//!   and therefore never a never-bound name. An intermediate object can only
//!   have been released here through a local bound by an opaque field read,
//!   and releasing an opaque-bound name reports `UnknownAlias`, so no such
//!   body reaches `Safe`. Nullness of such a link is outside the property,
//!   exactly as an unbound base's is (spec L18);
//! * **a link of a tracked owner** is a member the projection *can* bind, so
//!   it needs the projection's own evidence: the place `R->L1` must be bound,
//!   non-null, identity-derived and not unknown, and either carry exactly one
//!   live identity equal to the field link the admitted store recorded under
//!   the owner (card O04-READ-BOUND's conjuncts; the owner becomes that
//!   identity) or carry no target and no field link at all (the owner becomes
//!   untracked). A missing place binding, a possibly-null or unknown binding,
//!   a drifted field link and a released, escaped or unresolved child refuse;
//! * **a tracked owner beyond the first link** refuses: no place deeper than
//!   `BASE->FIELD` is ever bound, so the evidence cannot exist.
//!
//! A refused link records `UnknownAlias` naming the spelled prefix it failed
//! at. Admitted or refused, the chain changes no binding, status, marker,
//! custody, containment or field link: it only adds diagnostics. The
//! statement's scalar destination and its `*B`/`B[I]` frame are the enclosing
//! typed access's, unchanged.
//!
//! What is **not** decided: bounds, alignment, constness and the liveness or
//! nullness of any object the projection does not track (the scope string
//! and spec L18). The Lean model is `QCore.IndirectChainAccess`.

use std::collections::BTreeSet;

use crate::borrowed_actual::UntrackedBases;
use crate::typed_field_access::{
    DeclaredType, FunctionTypes, RecordArrayKind, TypedAccessModel, TypedScalarPlan, is_name,
    is_scalar_value_expression, matching_close,
};

/// Maximum number of member selections in one admitted chain: card O04-ARMS's
/// `borrowed_actual::ACCESS_CHAIN_LIMIT`, repeated by card REACH-GATE. A longer
/// chain is refused.
pub(crate) const CHAIN_SELECTION_LIMIT: usize = 4;

/// One admitted chain's obligation, carried by
/// `LegacyInstruction::IndirectScalarAccess::chains`.
///
/// `pub` only because `LegacyInstruction` is; the module is crate-private.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct AccessChain {
    /// The root name: a record pointer `R` or a record object `S`.
    pub root: String,
    /// Whether the root itself is dereferenced (`R ->`, `( * R ) .`), as
    /// opposed to a record object whose member is selected (`S .`).
    pub dereferenced_root: bool,
    /// `UntrackedBases::never_bound` for the root, read by the classifier.
    pub root_never_bound: bool,
    /// Card **CG10-BOUND-UNTRACKED-ROOTS** (rule 11d): the root is eligible
    /// for the per-path bound-untracked premise
    /// ([`crate::bound_untracked::eligible_root`]); the flow decides it
    /// ([`ChainView::bound_untracked`]). False on every route but the typed
    /// place reader's, and never read where `root_never_bound` holds.
    pub root_bound_untracked: bool,
    /// Card **CG10-BOUND-UNTRACKED-ROOTS** (rule 11d): the root must read as
    /// untracked (never bound, or the per-path premise); a tracked root
    /// refuses. Set only for a pointer read handed to a `Borrowed` actual on
    /// a root rule 10k(3)'s never-bound premise does not cover, whose
    /// tracked reading that rule does not relax.
    pub root_untracked_only: bool,
    /// The members selected and then dereferenced, in order: every selection
    /// but the last.
    pub links: Vec<String>,
    /// The scalar member read or written.
    pub member: String,
}

impl AccessChain {
    /// The spelling of the root followed by its first `selections` members,
    /// `R->L1->L2` or `S.L1->L2`, used to name a refused link.
    pub(crate) fn prefix(&self, selections: usize) -> String {
        let mut spelled = self.root.clone();
        for (index, field) in self.links.iter().take(selections).enumerate() {
            spelled.push_str(if index == 0 && !self.dereferenced_root {
                "."
            } else {
                "->"
            });
            spelled.push_str(field);
        }
        spelled
    }
}

/// Why the reader refused a chain-shaped access. Read by the census only; the
/// rule treats every refusal alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChainRefusal {
    /// Not a chain of two or more selections at this position.
    NotAChain,
    /// The root is not a name this function declares.
    RootUndeclared,
    /// The root is declared, but not as the record pointer or record object
    /// its selector requires.
    RootUntyped,
    /// A record on the chain is incomplete, ambiguous or a `union`.
    IncompleteRecord,
    /// A link member is `void *`.
    VoidLink,
    /// A link member is another single-level pointer (a typedef'd or scalar
    /// pointee) rather than exactly `struct POINTEE *`.
    UntypedPointerLink,
    /// A `->` follows a member that is not a pointer at all.
    NonPointerLink,
    /// A `.` after the first selection on a member that is not a record-valued
    /// `struct` sub-object (e.g. a `union`, `volatile`, pointer, array, or
    /// unresolved typedef member).
    DotLink,
    /// A subscript on the chain.
    Subscript,
    /// A call through a member.
    Call,
    /// More than [`CHAIN_SELECTION_LIMIT`] selections.
    DepthLimit,
    /// A malformed selection (no member name).
    Malformed,
}

impl ChainRefusal {
    #[cfg_attr(not(feature = "indirect-census"), allow(dead_code))]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::NotAChain => "not-a-chain",
            Self::RootUndeclared => "root-undeclared",
            Self::RootUntyped => "root-untyped",
            Self::IncompleteRecord => "incomplete-record",
            Self::VoidLink => "void-link",
            Self::UntypedPointerLink => "untyped-pointer-link",
            Self::NonPointerLink => "non-pointer-link",
            Self::DotLink => "dot-link",
            Self::Subscript => "subscript",
            Self::Call => "call",
            Self::DepthLimit => "depth-limit",
            Self::Malformed => "malformed",
        }
    }
}

/// What the final member of a parsed chain is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberKind {
    Scalar,
    /// An unqualified pointer member.
    Pointer,
    /// Card **W44-CHAIN-NON-SCALAR-MEMBER**: a fixed-size, single-dimension,
    /// unqualified non-pointer-element array member (scalar array or array of
    /// complete non-union `struct`).
    Array,
    /// Card **W44-CHAIN-NON-SCALAR-MEMBER**: an unqualified embedded `struct`
    /// member whose definition is complete, unambiguous, and non-union.
    Aggregate,
    /// A union, incomplete, qualified, pointer-array, flexible/multi-dim array,
    /// function-pointer, or unread member (always refused).
    Other,
}

impl MemberKind {
    #[cfg_attr(not(feature = "indirect-census"), allow(dead_code))]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Pointer => "pointer",
            Self::Array => "array",
            Self::Aggregate => "aggregate",
            Self::Other => "other",
        }
    }
}

/// Card **W44-CHAIN-NON-SCALAR-MEMBER**: the syntactic use context of a
/// bounded member chain, mirroring `QCore.ChainNonScalarMember.UseKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum ChainUseKind {
    /// Read-only controlling expression (`if`/`while`/`for`/`switch`) or
    /// scalar-result `return` condition expression.
    ConditionRead,
    /// Read-only RHS of a statement whose destination is a declared scalar or
    /// scalar-member chain.
    ScalarStmtRhs,
    /// Whole actual `chain` at a `Borrowed` formal of a contracted,
    /// non-withheld callee.
    BorrowedCallValue,
    /// Whole actual `&chain` at a `Borrowed` formal of a contracted,
    /// non-withheld callee.
    BorrowedCallAddress,
    /// LHS destination of an assignment or increment/decrement.
    StoreDestination,
    /// RHS assigned to a pointer-typed destination (custody/alias extraction).
    PointerExtraction,
    /// Actual at a custody-taking (`Released`/`Transferred`) formal or a
    /// withheld callee.
    CustodyCallActual,
}

/// Card **W44-CHAIN-NON-SCALAR-MEMBER**: pure admission predicate mirroring
/// `QCore.ChainNonScalarMember.admits`.
///
/// Admits bounded read-only / non-custody chains ending in a `Scalar`,
/// `Pointer`, `Array`, or `Aggregate` member only where no tracked custody
/// identity can be stored into or extracted from the final member. Every
/// custody store, pointer extraction, custody transfer, pointer-slot address
/// (`&chain` on `Pointer`), `Other` member, or failed path check refuses.
pub(crate) fn admits_chain_non_scalar_member(
    use_kind: ChainUseKind,
    member_kind: MemberKind,
    path_valid: bool,
) -> bool {
    if !path_valid {
        return false;
    }
    matches!(
        (use_kind, member_kind),
        (
            ChainUseKind::ConditionRead | ChainUseKind::ScalarStmtRhs,
            MemberKind::Scalar | MemberKind::Pointer | MemberKind::Array
        ) | (
            ChainUseKind::BorrowedCallValue,
            MemberKind::Scalar | MemberKind::Pointer | MemberKind::Array | MemberKind::Aggregate
        ) | (
            ChainUseKind::BorrowedCallAddress,
            MemberKind::Scalar | MemberKind::Array | MemberKind::Aggregate
        ) | (ChainUseKind::StoreDestination, MemberKind::Scalar)
    )
}

/// One chain the reader parsed at a position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedChain {
    /// The index just past the chain.
    pub(crate) end: usize,
    pub(crate) root: String,
    pub(crate) dereferenced_root: bool,
    pub(crate) links: Vec<String>,
    pub(crate) member: String,
    pub(crate) member_kind: MemberKind,
    /// Card **W44-CHAIN-CALL**: whether the final member is a non-pointer,
    /// non-union, non-volatile, non-atomic sub-object whose address (`&chain`)
    /// cannot expose a tracked pointer slot.
    pub(crate) addressable_non_union: bool,
    /// Total member selections (both `->` pointer links and `.` embedded-struct
    /// steps, plus the final member).
    #[cfg_attr(not(feature = "indirect-census"), allow(dead_code))]
    pub(crate) selections: usize,
}

impl ParsedChain {
    /// The number of member selections.
    #[cfg_attr(not(feature = "indirect-census"), allow(dead_code))]
    pub(crate) fn selections(&self) -> usize {
        self.selections
    }
}

/// The parsed root of a chain-shaped access at `index`.
struct ParsedRoot {
    root: String,
    dereferenced: bool,
    tag: String,
    first_field: usize,
    initial_selections: usize,
    root_subscripted: bool,
}

/// Resolve the declared type of a chain root `name`, consulting the function's
/// own declarations first and falling back to an unambiguous, complete,
/// non-union file-scope record declaration when `name` is not shadowed by a
/// local or parameter and the function's declarations were read (card
/// **W44-CHAIN-UNDECLARED-ROOT**).
fn resolve_root_type<'a>(
    name: &str,
    model: &'a TypedAccessModel,
    types: &'a FunctionTypes,
) -> Result<&'a DeclaredType, ChainRefusal> {
    if let Some(local) = types.declared_type(name) {
        return Ok(local);
    }
    if !types.is_readable() {
        return Err(ChainRefusal::RootUndeclared);
    }
    match model.file_scope_declared_type(name) {
        Some(ty @ (DeclaredType::Record(tag) | DeclaredType::RecordPointer(tag))) => {
            if model.record_definition_is_chain_readable(tag) {
                Ok(ty)
            } else {
                Err(ChainRefusal::IncompleteRecord)
            }
        }
        Some(_) => Err(ChainRefusal::RootUntyped),
        None => Err(ChainRefusal::RootUndeclared),
    }
}

/// Resolve a record-array root (`struct T a[N]`) from the function's own
/// declarations first, falling back to an unambiguous, chain-readable,
/// non-union file-scope record array when `name` is not shadowed by any local
/// or parameter (card **W44-CHAIN-UNDECLARED-ROOT**).
fn resolve_root_record_array<'a>(
    name: &str,
    model: &'a TypedAccessModel,
    types: &'a FunctionTypes,
) -> Option<&'a RecordArrayKind> {
    if let Some(local) = types.record_array_element(name) {
        return Some(local);
    }
    if types.declared_type(name).is_some() || !types.is_readable() {
        return None;
    }
    let kind = model.file_scope_record_array_element(name)?;
    let tag = match kind {
        RecordArrayKind::Local(tag) | RecordArrayKind::Formal(tag) => tag,
    };
    model.record_definition_is_chain_readable(tag).then_some(kind)
}

/// The root of a chain-shaped access at `index`: its name, whether it is
/// dereferenced, its record tag, the index of the first member, and whether
/// the root carried a `[scalar_index]` subscript (card W44-CHAIN-SUBSCRIPT).
fn parse_root(
    texts: &[&str],
    index: usize,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Result<ParsedRoot, ChainRefusal> {
    let at = |offset: usize| texts.get(index + offset).copied();
    if at(0) == Some("(")
        && at(1) == Some("*")
        && at(2).is_some_and(is_name)
        && at(3) == Some(")")
        && at(4) == Some(".")
    {
        let root = at(2).unwrap_or_default();
        let tag = match resolve_root_type(root, model, types) {
            Ok(DeclaredType::RecordPointer(tag)) => tag.clone(),
            Ok(_) => return Err(ChainRefusal::RootUntyped),
            Err(refusal) => return Err(refusal),
        };
        return Ok(ParsedRoot {
            root: root.to_owned(),
            dereferenced: true,
            tag,
            first_field: index + 5,
            initial_selections: 0,
            root_subscripted: false,
        });
    }
    let Some(name) = at(0).filter(|text| is_name(text)) else {
        return Err(ChainRefusal::NotAChain);
    };
    // Card W44-CHAIN-SUBSCRIPT: `a[index].f` where `a` is `struct T *a` or
    // `struct T a[N]` (local, formal, or unshadowed file-scope) and `index` is
    // a pure scalar-only expression.
    if at(1) == Some("[") {
        let Some(close) = matching_close(texts, index + 1, "[", "]") else {
            return Err(ChainRefusal::NotAChain);
        };
        if texts.get(close + 1) != Some(&".") {
            return Err(ChainRefusal::NotAChain);
        }
        let (tag, dereferenced) = match resolve_root_type(name, model, types) {
            Ok(DeclaredType::RecordPointer(tag)) => (tag.clone(), true),
            other => match resolve_root_record_array(name, model, types) {
                Some(RecordArrayKind::Formal(tag)) => (tag.clone(), true),
                Some(RecordArrayKind::Local(tag)) => (tag.clone(), false),
                None => {
                    return Err(match other {
                        Ok(_) => ChainRefusal::RootUntyped,
                        Err(refusal) => refusal,
                    });
                }
            },
        };
        let subscript = &texts[index + 2..close];
        if !is_scalar_value_expression(subscript, model, types) {
            return Err(ChainRefusal::Subscript);
        }
        return Ok(ParsedRoot {
            root: name.to_owned(),
            dereferenced,
            tag,
            first_field: close + 2,
            initial_selections: 1,
            root_subscripted: true,
        });
    }
    let (dereferenced, first_field) = match (at(1), at(2)) {
        (Some("-"), Some(">")) => (true, index + 3),
        (Some("."), _) => (false, index + 2),
        _ => return Err(ChainRefusal::NotAChain),
    };
    let tag = match (resolve_root_type(name, model, types), dereferenced) {
        (Ok(DeclaredType::RecordPointer(tag)), true) => tag.clone(),
        (Ok(DeclaredType::Record(tag)), false) => tag.clone(),
        (Ok(_), _) => return Err(ChainRefusal::RootUntyped),
        (Err(refusal), _) => return Err(refusal),
    };
    Ok(ParsedRoot {
        root: name.to_owned(),
        dereferenced,
        tag,
        first_field,
        initial_selections: 0,
        root_subscripted: false,
    })
}

/// Parse one member chain of two or more selections starting at `index`.
///
/// `Err(NotAChain)` for a position that does not start a chain-shaped access
/// at all, or starts a single selection (the single-selection reader's). A
/// root that is not typed as its selector requires refuses before the depth
/// is known, so a single selection over an untyped root also reads as a
/// refusal here; the rule treats every refusal alike.
pub(crate) fn parse_chain(
    texts: &[&str],
    index: usize,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Result<ParsedChain, ChainRefusal> {
    let ParsedRoot {
        root,
        dereferenced: dereferenced_root,
        mut tag,
        first_field: mut field_index,
        initial_selections,
        root_subscripted,
    } = parse_root(texts, index, model, types)?;
    let mut links: Vec<String> = Vec::new();
    let mut segment = if root_subscripted {
        "[]".to_owned()
    } else {
        String::new()
    };
    let mut selections = initial_selections;
    loop {
        let field = texts
            .get(field_index)
            .copied()
            .filter(|field| is_name(field))
            .ok_or(ChainRefusal::Malformed)?;
        selections += 1;
        if !segment.is_empty() {
            segment.push('.');
        }
        segment.push_str(field);
        let after = field_index + 1;
        let arrow = texts.get(after) == Some(&"-") && texts.get(after + 1) == Some(&">");
        if arrow {
            if !model.record_definition_is_chain_readable(&tag) {
                return Err(ChainRefusal::IncompleteRecord);
            }
            let Some(pointee) = model.chain_record_pointer_field(&tag, field) else {
                return Err(if model.chain_void_pointer_field(&tag, field) {
                    ChainRefusal::VoidLink
                } else if model.chain_single_pointer_field(&tag, field) {
                    ChainRefusal::UntypedPointerLink
                } else {
                    ChainRefusal::NonPointerLink
                });
            };
            links.push(std::mem::take(&mut segment));
            if selections >= CHAIN_SELECTION_LIMIT {
                return Err(ChainRefusal::DepthLimit);
            }
            tag = pointee.to_owned();
            field_index = after + 2;
            continue;
        }
        match texts.get(after).copied() {
            // Card W44-CHAIN-NESTED-AGGREGATE: a `.` step through a chain-readable,
            // unambiguous, non-union embedded `struct` member stays in the same
            // object (no pointer dereference, so no new entry in `links`),
            // advances `tag` to the embedded struct, and preserves every `->`
            // link obligation before and after it.
            Some(".") => {
                if !model.record_definition_is_chain_readable(&tag) {
                    return Err(ChainRefusal::IncompleteRecord);
                }
                let Some(embedded) = model.chain_record_field(&tag, field) else {
                    return Err(ChainRefusal::DotLink);
                };
                if selections >= CHAIN_SELECTION_LIMIT {
                    return Err(ChainRefusal::DepthLimit);
                }
                tag = embedded.to_owned();
                field_index = after + 1;
                continue;
            }
            // Card W44-CHAIN-SUBSCRIPT: `[index]` on a member, with `index` a
            // pure scalar-only expression (no calls, no writes, no derefs, no
            // nested subscripts; bounds unchecked).
            // - Embedded scalar array (`int b[N]`): terminal same-object step.
            // - Embedded struct array (`struct T b[N]`): same-object step (`.`).
            // - Record pointer (`struct T *b`): pointer dereference step (`.`),
            //   pushing `segment` into `links` just like `->`.
            // - Record pointer array (`struct T *b[N]`): selects pointer element
            //   then dereferences via `->`, pushing `segment[]` into `links`.
            Some("[") => {
                if !model.record_definition_is_chain_readable(&tag) {
                    return Err(ChainRefusal::IncompleteRecord);
                }
                let close =
                    matching_close(texts, after, "[", "]").ok_or(ChainRefusal::Malformed)?;
                let subscript = &texts[after + 1..close];
                if !is_scalar_value_expression(subscript, model, types) {
                    return Err(ChainRefusal::Subscript);
                }
                selections += 1;
                if selections > CHAIN_SELECTION_LIMIT {
                    return Err(ChainRefusal::DepthLimit);
                }
                let next_after = close + 1;
                let next_arrow =
                    texts.get(next_after) == Some(&"-") && texts.get(next_after + 1) == Some(&">");
                let next_dot = texts.get(next_after) == Some(&".");
                if model.chain_scalar_array_field(&tag, field) {
                    if texts.get(next_after) == Some(&"(") {
                        return Err(ChainRefusal::Call);
                    }
                    if next_arrow || next_dot || texts.get(next_after) == Some(&"[") {
                        return Err(ChainRefusal::Subscript);
                    }
                    segment.push_str("[]");
                    return Ok(ParsedChain {
                        end: next_after,
                        root,
                        dereferenced_root,
                        links,
                        member: segment,
                        member_kind: MemberKind::Scalar,
                        addressable_non_union: true,
                        selections,
                    });
                }
                if let Some(embedded) = model.chain_record_array_field(&tag, field) {
                    if next_dot {
                        if selections >= CHAIN_SELECTION_LIMIT {
                            return Err(ChainRefusal::DepthLimit);
                        }
                        segment.push_str("[]");
                        tag = embedded.to_owned();
                        field_index = next_after + 1;
                        continue;
                    }
                    if next_arrow {
                        return Err(ChainRefusal::NonPointerLink);
                    }
                    if texts.get(next_after) == Some(&"(") {
                        return Err(ChainRefusal::Call);
                    }
                    if texts.get(next_after) == Some(&"[") {
                        return Err(ChainRefusal::Subscript);
                    }
                    // Card W44-CHAIN-NON-SCALAR-MEMBER: `a->items[i]` ending in
                    // a complete, unambiguous, non-union embedded struct.
                    if !model.record_definition_is_complete(embedded) {
                        return Err(ChainRefusal::IncompleteRecord);
                    }
                    segment.push_str("[]");
                    return Ok(ParsedChain {
                        end: next_after,
                        root,
                        dereferenced_root,
                        links,
                        member: segment,
                        member_kind: MemberKind::Aggregate,
                        addressable_non_union: true,
                        selections,
                    });
                }
                if let Some(pointee) = model.chain_record_pointer_field(&tag, field) {
                    if next_dot {
                        if selections >= CHAIN_SELECTION_LIMIT {
                            return Err(ChainRefusal::DepthLimit);
                        }
                        links.push(std::mem::take(&mut segment));
                        tag = pointee.to_owned();
                        field_index = next_after + 1;
                        continue;
                    }
                    if next_arrow {
                        return Err(ChainRefusal::NonPointerLink);
                    }
                    if texts.get(next_after) == Some(&"(") {
                        return Err(ChainRefusal::Call);
                    }
                    if texts.get(next_after) == Some(&"[") {
                        return Err(ChainRefusal::Subscript);
                    }
                    // Card W44-CHAIN-NON-SCALAR-MEMBER: `a->ptr[i]` dereferences
                    // `a->ptr` and ends in a complete, unambiguous, non-union
                    // struct element.
                    if !model.record_definition_is_complete(pointee) {
                        return Err(ChainRefusal::IncompleteRecord);
                    }
                    links.push(std::mem::take(&mut segment));
                    return Ok(ParsedChain {
                        end: next_after,
                        root,
                        dereferenced_root,
                        links,
                        member: "[]".to_owned(),
                        member_kind: MemberKind::Aggregate,
                        addressable_non_union: true,
                        selections,
                    });
                }
                if let Some(pointee) = model.chain_record_pointer_array_field(&tag, field) {
                    if next_arrow {
                        if selections >= CHAIN_SELECTION_LIMIT {
                            return Err(ChainRefusal::DepthLimit);
                        }
                        segment.push_str("[]");
                        links.push(std::mem::take(&mut segment));
                        tag = pointee.to_owned();
                        field_index = next_after + 2;
                        continue;
                    }
                    if next_dot {
                        return Err(ChainRefusal::DotLink);
                    }
                    if texts.get(next_after) == Some(&"(") {
                        return Err(ChainRefusal::Call);
                    }
                    if texts.get(next_after) == Some(&"[") {
                        return Err(ChainRefusal::Subscript);
                    }
                    // Card W44-CHAIN-NON-SCALAR-MEMBER: `a->ptrs[i]` ending in
                    // a pointer element (read-only null-check or borrowed actual,
                    // never addressable and never a store destination).
                    segment.push_str("[]");
                    return Ok(ParsedChain {
                        end: next_after,
                        root,
                        dereferenced_root,
                        links,
                        member: segment,
                        member_kind: MemberKind::Pointer,
                        addressable_non_union: false,
                        selections,
                    });
                }
                return Err(ChainRefusal::Subscript);
            }
            Some("(") => return Err(ChainRefusal::Call),
            _ => {}
        }
        // A single selection is the single-selection reader's.
        if selections < 2 {
            return Err(ChainRefusal::NotAChain);
        }
        if !model.record_definition_is_chain_readable(&tag) {
            return Err(ChainRefusal::IncompleteRecord);
        }
        let member_kind = if model.chain_scalar_field(&tag, field) {
            MemberKind::Scalar
        } else if model.chain_borrowable_field(&tag, field) {
            MemberKind::Pointer
        } else if model.chain_scalar_array_field(&tag, field)
            || model
                .chain_record_array_field(&tag, field)
                .is_some_and(|embedded| model.record_definition_is_complete(embedded))
        {
            MemberKind::Array
        } else if model
            .chain_record_field(&tag, field)
            .is_some_and(|embedded| model.record_definition_is_complete(embedded))
        {
            MemberKind::Aggregate
        } else {
            MemberKind::Other
        };
        let addressable_non_union =
            admits_chain_non_scalar_member(ChainUseKind::BorrowedCallAddress, member_kind, true)
                || model.chain_addressable_field(&tag, field);
        return Ok(ParsedChain {
            end: after,
            root,
            dereferenced_root,
            links,
            member: segment,
            member_kind,
            addressable_non_union,
            selections,
        });
    }
}

/// The access extension handed to the typed walker for LHS / destination
/// positions: a chain ending in a scalar member only.
pub(crate) fn scalar_chain_end(
    texts: &[&str],
    index: usize,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<usize> {
    parse_chain(texts, index, model, types)
        .ok()
        .filter(|chain| {
            admits_chain_non_scalar_member(ChainUseKind::StoreDestination, chain.member_kind, true)
        })
        .map(|chain| chain.end)
}

/// Card **W44-CHAIN-NON-SCALAR-MEMBER**: the access extension handed to the
/// typed walker for read-only positions (controlling expressions and the RHS
/// of a scalar-destination statement): a chain ending in a `Scalar`,
/// `Pointer`, or non-custody `Array` member.
pub(crate) fn read_only_chain_end(
    texts: &[&str],
    index: usize,
    model: &TypedAccessModel,
    types: &FunctionTypes,
) -> Option<usize> {
    parse_chain(texts, index, model, types)
        .ok()
        .filter(|chain| {
            admits_chain_non_scalar_member(ChainUseKind::ConditionRead, chain.member_kind, true)
        })
        .map(|chain| chain.end)
}

/// Every admitted read-only (`Scalar | Pointer | Array`) chain in an admitted
/// run, left to right. The walker admitted the run with chains as operands (and
/// scalar-only chains as destinations), so every chain in it is one of these;
/// rereading the whole run can only find more obligations, never fewer.
pub(crate) fn scalar_chains(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    bases: &UntrackedBases,
) -> Vec<AccessChain> {
    let mut chains = Vec::new();
    let mut index = 0usize;
    while index < texts.len() {
        match parse_chain(texts, index, model, types) {
            Ok(chain)
                if admits_chain_non_scalar_member(
                    ChainUseKind::ConditionRead,
                    chain.member_kind,
                    true,
                ) =>
            {
                index = chain.end;
                chains.push(AccessChain {
                    root_never_bound: bases.never_bound(&chain.root),
                    root_bound_untracked: false,
                    root_untracked_only: false,
                    root: chain.root,
                    dereferenced_root: chain.dereferenced_root,
                    links: chain.links,
                    member: chain.member,
                });
            }
            _ => index += 1,
        }
    }
    chains
}

/// What an admitted chain statement or condition asks of the flow analysis:
/// the enclosing typed access's plan (with each dereferenced chain root among
/// its bases) and every chain's link obligation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChainPlan {
    pub(crate) plan: TypedScalarPlan,
    pub(crate) chains: Vec<AccessChain>,
}

fn with_chains(
    mut plan: TypedScalarPlan,
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    bases: &UntrackedBases,
) -> Option<ChainPlan> {
    let chains = scalar_chains(texts, model, types, bases);
    if chains.is_empty() {
        return None;
    }
    for chain in chains.iter().filter(|chain| chain.dereferenced_root) {
        if !plan.bases.contains(&chain.root) {
            plan.bases.push(chain.root.clone());
        }
        if !plan.record_bases.contains(&chain.root) {
            plan.record_bases.push(chain.root.clone());
        }
    }
    Some(ChainPlan { plan, chains })
}

/// Whether `texts` spells a cast to a scalar type, `( SCALAR )`.
fn has_scalar_cast(texts: &[&str], model: &TypedAccessModel) -> bool {
    texts.iter().enumerate().any(|(open, text)| {
        *text == "("
            && texts[open + 1..]
                .iter()
                .position(|text| matches!(*text, "(" | ")"))
                .is_some_and(|length| {
                    texts[open + 1 + length] == ")"
                        && model.scalar_type_name(&texts[open + 1..open + 1 + length])
                })
    })
}

/// A complete statement the typed scalar route admits once scalar member
/// chains (on LHS/RHS) and read-only non-scalar member chains (on RHS of a
/// scalar destination, card **W44-CHAIN-NON-SCALAR-MEMBER**) are operands too,
/// carrying at least one chain.
pub(crate) fn chain_statement(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    bases: &UntrackedBases,
) -> Option<ChainPlan> {
    let lhs_extension = |texts: &[&str], index: usize| scalar_chain_end(texts, index, model, types);
    // Rule 118 (user decision 2027-01-02): a cast to a scalar type may turn the
    // pointer a chain reads into an integer the destination keeps, so a
    // statement that spells one reads scalar members only.
    let pointer_reads = !has_scalar_cast(texts, model);
    let rhs_extension = |texts: &[&str], index: usize| {
        if pointer_reads {
            read_only_chain_end(texts, index, model, types)
        } else {
            scalar_chain_end(texts, index, model, types)
        }
    };
    let plan = crate::typed_field_access::typed_scalar_statement_with_rhs(
        texts,
        model,
        types,
        &lhs_extension,
        &rhs_extension,
        pointer_reads,
    )?;
    with_chains(plan, texts, model, types, bases)
}

/// A complete controlling expression the typed condition read admits once
/// bounded read-only member chains (scalar, pointer, or non-custody array,
/// card **W44-CHAIN-NON-SCALAR-MEMBER**) are operands too, carrying at least
/// one chain.
pub(crate) fn chain_condition(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    bases: &UntrackedBases,
) -> Option<ChainPlan> {
    let extension = |texts: &[&str], index: usize| read_only_chain_end(texts, index, model, types);
    let plan =
        crate::typed_field_access::typed_scalar_condition_with(texts, model, types, &extension)?;
    with_chains(plan, texts, model, types, bases)
}

/// One binding as the flow analysis holds it, read through [`ChainView`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct LinkBinding<'a> {
    pub(crate) targets: &'a BTreeSet<usize>,
    pub(crate) unknown: bool,
    pub(crate) may_be_null: bool,
    /// The derivation is exactly the identity (never derived, stepped or
    /// mixed).
    pub(crate) identity: bool,
}

/// The read-only view of one abstract state [`chain_resolves`] needs,
/// implemented by `legacy_c`'s state.
pub(crate) trait ChainView {
    /// The binding of a name or of a `BASE->FIELD` place, if any.
    fn binding(&self, place: &str) -> Option<LinkBinding<'_>>;
    /// Whether `site`'s status is exactly live, with neither a nullable nor
    /// an unresolved-effect marker.
    fn exactly_live(&self, site: usize) -> bool;
    /// The field link an admitted store recorded under `owner` for `field`.
    fn field_link(&self, owner: usize, field: &str) -> Option<&BTreeSet<usize>>;
    /// Card **CG10-BOUND-UNTRACKED-ROOTS** (rule 11d): whether the eligible
    /// root `root`, whose binding is absent or known target-free and non-null,
    /// is an untracked borrowed object on every path reaching this state
    /// ([`crate::bound_untracked::decide`]). The default reads nothing and
    /// answers no.
    fn bound_untracked(&self, _root: &str) -> bool {
        false
    }
    /// Card **RECORD-VALUE-NULL-MEMBER-DEREF**: whether `place` (e.g. `p->q`)
    /// was stored as NULL or possibly-null on some reaching path.
    fn member_may_be_null(&self, _place: &str) -> bool {
        false
    }
}

/// The reading of the object a pointer on the chain designates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    /// An object no reaching path bound: its members are untracked.
    Untracked,
    /// Exactly one known live identity.
    Tracked(usize),
}

/// The single site of a non-null, known, identity binding with one target.
fn single_identity(binding: &LinkBinding<'_>) -> Option<usize> {
    (!binding.unknown && !binding.may_be_null && binding.identity && binding.targets.len() == 1)
        .then(|| binding.targets.first().copied())
        .flatten()
}

/// Card **W44-INDIRECT-CHAIN-ACCESS**: whether every pointer `chain` reads
/// through resolves in `view`; see the module header. `Err` names the spelled
/// prefix whose dereference refuses.
pub(crate) fn chain_resolves(view: &impl ChainView, chain: &AccessChain) -> Result<(), String> {
    chain_owner(view, chain).map(|_| ())
}

/// Card **CG11-POINTER-VALUED-STORES** (rule 10v): [`chain_resolves`]'s walk,
/// returning the owner of the chain's final member (the object it lives in).
/// `QCore.PointerStore.finalOwner`.
pub(crate) fn chain_owner(view: &impl ChainView, chain: &AccessChain) -> Result<Owner, String> {
    let root = || chain.root.clone();
    // Card CG10-BOUND-UNTRACKED-ROOTS (rule 11d): asked only where the
    // never-bound premise fails, for an eligible root with no tracked
    // identity; every other answer below is unchanged.
    let bound_untracked = || {
        !chain.root_never_bound && chain.root_bound_untracked && view.bound_untracked(&chain.root)
    };
    let mut owner = if chain.dereferenced_root {
        match view.binding(&chain.root) {
            None if chain.root_never_bound => Owner::Untracked,
            None if bound_untracked() => Owner::Untracked,
            None => return Err(root()),
            Some(binding) if binding.may_be_null => return Err(root()),
            Some(binding) if binding.targets.is_empty() => {
                if binding.unknown && (chain.root_never_bound || bound_untracked()) {
                    Owner::Untracked
                } else {
                    return Err(root());
                }
            }
            // Card CG10-BOUND-UNTRACKED-ROOTS (rule 11d): an actual rule
            // 10k(3) left to the flow reads only an untracked root.
            Some(_) if chain.root_untracked_only => return Err(root()),
            Some(binding) => match single_identity(&binding) {
                Some(site) if view.exactly_live(site) => Owner::Tracked(site),
                _ => return Err(root()),
            },
        }
    } else if chain.root_never_bound {
        // A record object of this frame that no statement binds, addresses
        // or hands to a custody position: its members are untracked.
        Owner::Untracked
    } else {
        return Err(root());
    };
    for (depth, field) in chain.links.iter().enumerate() {
        owner = match owner {
            Owner::Untracked if depth == 0 && !chain.dereferenced_root => {
                // Card RECORD-VALUE-NULL-MEMBER-DEREF: a dereferenced pointer
                // member of a record value (`r.q->n`) has no nullness proof in
                // the untracked record-object reading (`struct s r = {0}`
                // leaves `r` untracked while `r.q` is NULL). Refuse
                // fail-closed.
                return Err(chain.prefix(1));
            }
            Owner::Untracked => {
                // Card RECORD-VALUE-NULL-MEMBER-DEREF: an intermediate link
                // (`p->q->n`) whose place was stored as NULL or possibly-null
                // on some reaching path refuses fail-closed.
                let place = chain.prefix(depth + 1);
                if view.member_may_be_null(&place) {
                    return Err(place);
                }
                Owner::Untracked
            }
            Owner::Tracked(_) if depth > 0 || !chain.dereferenced_root => {
                return Err(chain.prefix(depth + 1));
            }
            Owner::Tracked(site) => {
                let place = chain.prefix(1);
                let Some(binding) = view.binding(&place) else {
                    return Err(place);
                };
                let link = view.field_link(site, field);
                if binding.may_be_null || !binding.identity || view.member_may_be_null(&place) {
                    return Err(place);
                }
                if binding.targets.is_empty() {
                    if binding.unknown && link.is_none() {
                        Owner::Untracked
                    } else {
                        return Err(place);
                    }
                } else {
                    match single_identity(&binding) {
                        Some(child)
                            if link == Some(binding.targets) && view.exactly_live(child) =>
                        {
                            Owner::Tracked(child)
                        }
                        _ => return Err(place),
                    }
                }
            }
        };
    }
    Ok(owner)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use qcore_schemas::contract::ResourceContracts;

    use super::*;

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

    const RECORDS: &str = "struct c { int n; char *s; void *v; struct c *self; }; \
         struct b { struct c *c; int k; struct c inner; void *v; char *text; }; \
         struct a { struct b *b; int m; }; union u { int x; }; \
         struct d { union u *u; }; struct loop { struct loop *next; int v; };";

    fn facts<'a>(
        parameters: &'a str,
        body: &'a str,
    ) -> (TypedAccessModel, FunctionTypes, UntrackedBases) {
        let model = TypedAccessModel::read(&texts(RECORDS));
        let parameters = texts(parameters);
        let body_texts = texts(body);
        let types = FunctionTypes::read(&model, &parameters, &body_texts, &BTreeSet::new());
        let bases = crate::borrowed_actual::untracked_bases(
            &body_texts,
            &BTreeSet::new(),
            &ResourceContracts::default(),
            &BTreeSet::new(),
            &model,
            &types,
        );
        (model, types, bases)
    }

    fn statement(parameters: &str, body: &str, statement: &str) -> Option<ChainPlan> {
        let (model, types, bases) = facts(parameters, body);
        chain_statement(&texts(statement), &model, &types, &bases)
    }

    const PARAMETERS: &str = "struct a * p , struct loop * l , int x";
    const BODY: &str = "int y ; struct b local ; y = 0 ;";

    #[test]
    fn chain_stores_reads_increments_and_compound_stores_are_admitted() {
        for source in [
            "p -> b -> k = x",
            "p -> b -> c -> n = 1",
            "p -> b -> c -> n += x",
            "p -> b -> c -> n ++",
            "-- p -> b -> k",
            "y = p -> b -> c -> n + p -> m",
            "( * p ) . b -> k = 2",
            "local . c -> n = y",
            "l -> next -> next -> next -> v = 0",
        ] {
            let plan = statement(PARAMETERS, BODY, source)
                .unwrap_or_else(|| panic!("`{source}` is admitted"));
            assert!(!plan.chains.is_empty(), "{source}");
        }
    }

    #[test]
    fn the_plan_names_the_root_as_a_base_and_the_links_in_order() {
        let plan = statement(PARAMETERS, BODY, "y = p -> b -> c -> n + p -> m").unwrap();
        assert_eq!(plan.plan.bases, vec!["p".to_owned()]);
        assert_eq!(plan.plan.record_bases, vec!["p".to_owned()]);
        assert_eq!(plan.plan.destination.as_deref(), Some("y"));
        assert!(!plan.plan.writes_through_pointer);
        assert_eq!(
            plan.chains,
            vec![AccessChain {
                root: "p".to_owned(),
                dereferenced_root: true,
                root_never_bound: true,
                root_bound_untracked: false,
                root_untracked_only: false,
                links: vec!["b".to_owned(), "c".to_owned()],
                member: "n".to_owned(),
            }]
        );
        let object = statement(PARAMETERS, BODY, "local . c -> n = y").unwrap();
        assert!(object.plan.bases.is_empty());
        assert_eq!(object.chains[0].prefix(1), "local.c");
    }

    #[test]
    fn refused_shapes_are_not_admitted() {
        for source in [
            // A pointer-valued final member: a member-link question.
            "p -> b -> c -> s = 0",
            "p -> b -> text = 0",
            // Mutating/call subscripts, a call.
            "p -> b [ x ++ ] . k = 1",
            "p -> b [ f ( ) ] . k = 1",
            // Pointer with `.` and embedded non-pointer with `->` refuse.
            "p -> b . k = 1",
            "p -> b -> inner -> n = 1",
            // `void *` and a pointer to a scalar are not record-pointer links.
            "p -> b -> v -> n = 1",
            "p -> b -> text -> n = 1",
            // More than four selections.
            "l -> next -> next -> next -> next -> v = 0",
            // A call, an address, a nested write, a comma.
            "y = f ( p -> b -> k )",
            "y = & p -> b -> k",
            "p -> b -> k = y = 1",
            // Increments of the root pointer.
            "p ++ -> b -> k = 1",
        ] {
            assert!(
                statement(PARAMETERS, BODY, source).is_none(),
                "`{source}` is refused"
            );
        }
        // A union pointee refuses at the link.
        let (model, types, bases) = facts("struct d * q", "");
        assert!(chain_statement(&texts("q -> u -> x = 1"), &model, &types, &bases).is_none());
    }

    #[test]
    fn a_single_selection_is_not_this_rule() {
        assert!(statement(PARAMETERS, BODY, "p -> m = 1").is_none());
        assert!(statement(PARAMETERS, BODY, "local . k = 1").is_none());
        assert_eq!(
            parse_chain(
                &texts("p -> m"),
                0,
                &facts(PARAMETERS, BODY).0,
                &facts(PARAMETERS, BODY).1
            ),
            Err(ChainRefusal::NotAChain)
        );
    }

    #[test]
    fn a_root_the_body_may_bind_is_marked() {
        let plan = statement(
            PARAMETERS,
            "int y ; struct a * q ; q = make ( ) ; y = 0 ;",
            "y = q -> b -> k",
        )
        .unwrap();
        assert!(!plan.chains[0].root_never_bound);
    }

    #[test]
    fn conditions_admit_chains_beside_pointer_operands() {
        let (model, types, bases) = facts(PARAMETERS, BODY);
        for source in [
            "p -> b -> k",
            "p -> b -> c -> n != 0 && p -> m",
            "p != ( void * ) 0 && p -> b -> k > y",
            // Card W44-CHAIN-NON-SCALAR-MEMBER: read-only pointer member
            // chains in controlling expressions (null/truth checks).
            "p -> b -> c -> s",
            "p -> b -> c -> s != ( void * ) 0 && p -> b -> k > 0",
        ] {
            assert!(
                chain_condition(&texts(source), &model, &types, &bases).is_some(),
                "{source}"
            );
        }
        for source in ["p -> b -> inner", "p -> b -> k ++", "p -> m"] {
            assert!(
                chain_condition(&texts(source), &model, &types, &bases).is_none(),
                "{source}"
            );
        }
    }

    /// A state for the obligation: bindings by place, live sites, field links.
    #[derive(Default)]
    struct View {
        bindings: BTreeMap<String, (BTreeSet<usize>, bool, bool, bool)>,
        live: BTreeSet<usize>,
        links: BTreeMap<(usize, String), BTreeSet<usize>>,
        bound_untracked_roots: BTreeSet<String>,
        null_members: BTreeSet<String>,
    }

    impl ChainView for View {
        fn binding(&self, place: &str) -> Option<LinkBinding<'_>> {
            self.bindings
                .get(place)
                .map(|(targets, unknown, may_be_null, identity)| LinkBinding {
                    targets,
                    unknown: *unknown,
                    may_be_null: *may_be_null,
                    identity: *identity,
                })
        }
        fn exactly_live(&self, site: usize) -> bool {
            self.live.contains(&site)
        }
        fn field_link(&self, owner: usize, field: &str) -> Option<&BTreeSet<usize>> {
            self.links.get(&(owner, field.to_owned()))
        }
        fn bound_untracked(&self, root: &str) -> bool {
            self.bound_untracked_roots.contains(root)
        }
        fn member_may_be_null(&self, place: &str) -> bool {
            self.null_members.contains(place)
        }
    }

    fn chain(never_bound: bool, links: &[&str]) -> AccessChain {
        AccessChain {
            root: "r".to_owned(),
            dereferenced_root: true,
            root_never_bound: never_bound,
            root_bound_untracked: false,
            root_untracked_only: false,
            links: links.iter().map(|link| (*link).to_owned()).collect(),
            member: "n".to_owned(),
        }
    }

    fn one(site: usize) -> BTreeSet<usize> {
        BTreeSet::from([site])
    }

    #[test]
    fn an_unbound_never_bound_root_resolves_at_every_depth() {
        let view = View::default();
        assert_eq!(chain_resolves(&view, &chain(true, &["b"])), Ok(()));
        assert_eq!(
            chain_resolves(&view, &chain(true, &["b", "c", "d"])),
            Ok(())
        );
    }

    #[test]
    fn a_root_the_body_may_bind_needs_one_live_identity() {
        let mut view = View::default();
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r".to_owned())
        );
        view.bindings
            .insert("r".to_owned(), (BTreeSet::new(), true, false, true));
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r".to_owned())
        );
        view.bindings
            .insert("r".to_owned(), (one(1), false, false, true));
        // Live owner, but the member place is not bound: no evidence.
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r".to_owned())
        );
        view.live.insert(1);
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r->b".to_owned())
        );
    }

    #[test]
    fn a_nullable_or_released_root_refuses() {
        let mut view = View::default();
        view.bindings
            .insert("r".to_owned(), (BTreeSet::new(), true, true, true));
        assert_eq!(
            chain_resolves(&view, &chain(true, &["b"])),
            Err("r".to_owned())
        );
        view.bindings
            .insert("r".to_owned(), (one(1), false, false, true));
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r".to_owned())
        );
    }

    #[test]
    fn a_tracked_owner_needs_the_stored_link_and_a_live_child() {
        let mut view = View::default();
        view.bindings
            .insert("r".to_owned(), (one(1), false, false, true));
        view.live.insert(1);
        view.bindings
            .insert("r->b".to_owned(), (one(2), false, false, true));
        // No field link recorded: the binding drifted.
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r->b".to_owned())
        );
        view.links.insert((1, "b".to_owned()), one(2));
        // The child is not live.
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r->b".to_owned())
        );
        view.live.insert(2);
        assert_eq!(chain_resolves(&view, &chain(false, &["b"])), Ok(()));
        // A tracked owner beyond the first link has no place to bind.
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b", "c"])),
            Err("r->b->c".to_owned())
        );
        // A possibly-null member place refuses.
        view.bindings
            .insert("r->b".to_owned(), (one(2), false, true, true));
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b"])),
            Err("r->b".to_owned())
        );
    }

    #[test]
    fn an_untracked_non_null_member_of_a_tracked_owner_is_untracked() {
        let mut view = View::default();
        view.bindings
            .insert("r".to_owned(), (one(1), false, false, true));
        view.live.insert(1);
        view.bindings
            .insert("r->b".to_owned(), (BTreeSet::new(), true, false, true));
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b", "c", "d"])),
            Ok(())
        );
        view.links.insert((1, "b".to_owned()), one(3));
        assert_eq!(
            chain_resolves(&view, &chain(false, &["b", "c"])),
            Err("r->b".to_owned())
        );
    }

    #[test]
    fn a_record_object_root_must_never_be_bound() {
        let view = View::default();
        // Direct member of a never-bound record value (no dereferenced link)
        // resolves; a bound record object refuses.
        let mut direct = chain(true, &[]);
        direct.dereferenced_root = false;
        assert_eq!(chain_resolves(&view, &direct), Ok(()));
        direct.root_never_bound = false;
        assert_eq!(chain_resolves(&view, &direct), Err("r".to_owned()));

        // Card RECORD-VALUE-NULL-MEMBER-DEREF: dereferencing a pointer member
        // of a record value (`r.c->n`) refuses fail-closed even when `r` is
        // never bound.
        let mut member_deref = chain(true, &["c"]);
        member_deref.dereferenced_root = false;
        assert_eq!(chain_resolves(&view, &member_deref), Err("r.c".to_owned()));
        member_deref.root_never_bound = false;
        assert_eq!(chain_resolves(&view, &member_deref), Err("r".to_owned()));
    }

    #[test]
    fn an_untracked_intermediate_link_stored_null_refuses() {
        let mut view = View::default();
        assert_eq!(chain_resolves(&view, &chain(true, &["b"])), Ok(()));
        view.null_members.insert("r->b".to_owned());
        assert_eq!(
            chain_resolves(&view, &chain(true, &["b"])),
            Err("r->b".to_owned())
        );
    }

    #[test]
    fn bound_untracked_root_and_tracked_null_member_controls() {
        let mut view = View::default();
        let mut bu_chain = chain(false, &["b", "c"]);
        bu_chain.root_bound_untracked = true;

        // Without bound_untracked premise, refuses at root.
        assert_eq!(chain_resolves(&view, &bu_chain), Err("r".to_owned()));

        // With bound_untracked premise and non-null links, resolves.
        view.bound_untracked_roots.insert("r".to_owned());
        assert_eq!(chain_resolves(&view, &bu_chain), Ok(()));

        // Null intermediate link refuses fail-closed even under bound_untracked.
        view.null_members.insert("r->b".to_owned());
        assert_eq!(chain_resolves(&view, &bu_chain), Err("r->b".to_owned()));
        view.null_members.clear();

        // Nullable root refuses fail-closed even under bound_untracked.
        view.bindings
            .insert("r".to_owned(), (BTreeSet::new(), true, true, true));
        assert_eq!(chain_resolves(&view, &bu_chain), Err("r".to_owned()));

        // Tracked live root with live child refuses when member_may_be_null is set.
        let mut tracked_view = View::default();
        tracked_view
            .bindings
            .insert("r".to_owned(), (one(1), false, false, true));
        tracked_view.live.insert(1);
        tracked_view
            .bindings
            .insert("r->b".to_owned(), (one(2), false, false, true));
        tracked_view.links.insert((1, "b".to_owned()), one(2));
        tracked_view.live.insert(2);
        assert_eq!(
            chain_resolves(&tracked_view, &chain(false, &["b"])),
            Ok(())
        );
        tracked_view.null_members.insert("r->b".to_owned());
        assert_eq!(
            chain_resolves(&tracked_view, &chain(false, &["b"])),
            Err("r->b".to_owned())
        );
    }

    #[test]
    fn nested_aggregate_dot_steps_are_admitted_as_same_object_steps() {
        const NESTED: &str = "\
            struct leaf { int n; }; \
            typedef struct leaf leaf_t; \
            typedef struct mid_s { leaf_t lf; struct leaf *ptr; int k; } mid_t; \
            struct outer { mid_t m; struct mid_s *mp; }; \
            union u_emb { int x; }; \
            struct fwd; \
            struct dup { int x; }; struct dup { int x; }; \
            struct bad_outer { \
                union u_emb u; \
                struct fwd f; \
                struct dup d; \
                volatile struct leaf v; \
                struct leaf arr[2]; \
            };";
        let model = TypedAccessModel::read(&texts(NESTED));
        let params = texts("struct outer * a , struct outer s , struct bad_outer * bad , int x");
        let body = texts("int y ; y = 0 ;");
        let types = FunctionTypes::read(&model, &params, &body, &BTreeSet::new());
        let bases = crate::borrowed_actual::untracked_bases(
            &body,
            &BTreeSet::new(),
            &ResourceContracts::default(),
            &BTreeSet::new(),
            &model,
            &types,
        );

        // `a->m.k = 1`: 1 pointer dereference (`a`), 0 intermediate links.
        let plan = chain_statement(&texts("a -> m . k = 1"), &model, &types, &bases)
            .expect("a->m.k = 1 is admitted");
        assert_eq!(plan.plan.bases, vec!["a".to_owned()]);
        assert_eq!(plan.chains.len(), 1);
        assert!(plan.chains[0].dereferenced_root);
        assert!(plan.chains[0].links.is_empty());
        assert_eq!(plan.chains[0].member, "m.k");

        // `a->m.lf.n = x`: two `.` steps through struct typedefs, still 0 intermediate links.
        let plan = chain_statement(&texts("a -> m . lf . n = x"), &model, &types, &bases)
            .expect("a->m.lf.n = x is admitted");
        assert_eq!(plan.plan.bases, vec!["a".to_owned()]);
        assert!(plan.chains[0].links.is_empty());
        assert_eq!(plan.chains[0].member, "m.lf.n");

        // `s.m.lf.n = 1`: record-object root, 0 dereferences, 0 intermediate links.
        let plan = chain_statement(&texts("s . m . lf . n = 1"), &model, &types, &bases)
            .expect("s.m.lf.n = 1 is admitted");
        assert!(plan.plan.bases.is_empty());
        assert!(!plan.chains[0].dereferenced_root);
        assert!(plan.chains[0].links.is_empty());
        assert_eq!(plan.chains[0].member, "m.lf.n");

        // `a->m.ptr->n = 1`: `.` step followed by `->` link preserves `m.ptr` link obligation.
        let plan = chain_statement(&texts("a -> m . ptr -> n = 1"), &model, &types, &bases)
            .expect("a->m.ptr->n = 1 is admitted");
        assert_eq!(plan.plan.bases, vec!["a".to_owned()]);
        assert_eq!(plan.chains[0].links, vec!["m.ptr".to_owned()]);
        assert_eq!(plan.chains[0].member, "n");
        assert_eq!(plan.chains[0].prefix(1), "a->m.ptr");

        // `a->mp->lf.n = 1`: `->` link followed by `.` step preserves `mp` link obligation.
        let plan = chain_statement(&texts("a -> mp -> lf . n = 1"), &model, &types, &bases)
            .expect("a->mp->lf.n = 1 is admitted");
        assert_eq!(plan.chains[0].links, vec!["mp".to_owned()]);
        assert_eq!(plan.chains[0].member, "lf.n");
        assert_eq!(plan.chains[0].prefix(1), "a->mp");

        // Condition `a->m.k > 0`.
        assert!(chain_condition(&texts("a -> m . k > 0"), &model, &types, &bases).is_some());

        // Fail-closed controls: union, incomplete, ambiguous, volatile, array,
        // pointer with `.`, embedded struct with `->`, and depth limit.
        assert_eq!(
            parse_chain(&texts("bad -> u . x"), 0, &model, &types),
            Err(ChainRefusal::DotLink)
        );
        assert_eq!(
            parse_chain(&texts("bad -> f . x"), 0, &model, &types),
            Err(ChainRefusal::IncompleteRecord)
        );
        assert_eq!(
            parse_chain(&texts("bad -> d . x"), 0, &model, &types),
            Err(ChainRefusal::IncompleteRecord)
        );
        assert_eq!(
            parse_chain(&texts("bad -> v . n"), 0, &model, &types),
            Err(ChainRefusal::DotLink)
        );
        assert_eq!(
            parse_chain(&texts("bad -> arr . n"), 0, &model, &types),
            Err(ChainRefusal::DotLink)
        );
        assert_eq!(
            parse_chain(&texts("a -> mp . k"), 0, &model, &types),
            Err(ChainRefusal::DotLink)
        );
        assert_eq!(
            parse_chain(&texts("a -> m -> k"), 0, &model, &types),
            Err(ChainRefusal::NonPointerLink)
        );
    }

    #[test]
    fn subscript_chain_steps_and_fail_closed_controls() {
        const SUB: &str = "\
            struct leaf { int n; }; \
            typedef struct leaf leaf_t; \
            struct outer { \
                leaf_t items[4]; \
                struct leaf *ptr; \
                struct leaf *ptrs[4]; \
                int nums[4]; \
            }; \
            union u_sub { int x; }; \
            struct fwd; \
            struct dup { int x; }; struct dup { int x; }; \
            struct bad_sub { \
                union u_sub u[2]; \
                struct fwd f[2]; \
                struct dup d[2]; \
                volatile struct leaf v[2]; \
                struct leaf flex[]; \
                struct leaf mat[2][2]; \
            };";
        let model = TypedAccessModel::read(&texts(SUB));
        let params = texts(
            "struct leaf * lp , struct leaf farr [ 4 ] , struct outer * a , \
             struct outer s , struct bad_sub * bad , union u_sub * up , int i , int * ip",
        );
        let body = texts("struct leaf larr [ 4 ] ; int y ; y = 0 ;");
        let types = FunctionTypes::read(&model, &params, &body, &BTreeSet::new());
        let bases = crate::borrowed_actual::untracked_bases(
            &body,
            &BTreeSet::new(),
            &ResourceContracts::default(),
            &BTreeSet::new(),
            &model,
            &types,
        );

        // `lp[i].n = 1`: pointer root -> dereferenced_root = true, 0 links.
        let plan = chain_statement(&texts("lp [ i ] . n = 1"), &model, &types, &bases)
            .expect("lp[i].n = 1 is admitted");
        assert_eq!(plan.plan.bases, vec!["lp".to_owned()]);
        assert!(plan.chains[0].dereferenced_root);
        assert!(plan.chains[0].links.is_empty());

        // `farr[0].n = 1`: formal array root decays to pointer -> dereferenced_root = true.
        let plan = chain_statement(&texts("farr [ 0 ] . n = 1"), &model, &types, &bases)
            .expect("farr[0].n = 1 is admitted");
        assert_eq!(plan.plan.bases, vec!["farr".to_owned()]);
        assert!(plan.chains[0].dereferenced_root);

        // `larr[0].n = 1`: local array root -> same-object (dereferenced_root = false).
        let plan = chain_statement(&texts("larr [ 0 ] . n = 1"), &model, &types, &bases)
            .expect("larr[0].n = 1 is admitted");
        assert!(plan.plan.bases.is_empty());
        assert!(!plan.chains[0].dereferenced_root);

        // `a->items[i].n = 1`: embedded struct array -> same-object step (0 links).
        let plan = chain_statement(&texts("a -> items [ i ] . n = 1"), &model, &types, &bases)
            .expect("a->items[i].n = 1 is admitted");
        assert_eq!(plan.plan.bases, vec!["a".to_owned()]);
        assert!(plan.chains[0].links.is_empty());
        assert_eq!(plan.chains[0].member, "items[].n");

        // `a->ptr[i].n = 1`: pointer member -> dereference step (`links = ["ptr"]`).
        let plan = chain_statement(&texts("a -> ptr [ i ] . n = 1"), &model, &types, &bases)
            .expect("a->ptr[i].n = 1 is admitted");
        assert_eq!(plan.chains[0].links, vec!["ptr".to_owned()]);
        assert_eq!(plan.chains[0].prefix(1), "a->ptr");

        // `a->ptrs[i]->n = 1`: pointer-array member -> dereference step (`links = ["ptrs[]"]`).
        let plan = chain_statement(&texts("a -> ptrs [ i ] -> n = 1"), &model, &types, &bases)
            .expect("a->ptrs[i]->n = 1 is admitted");
        assert_eq!(plan.chains[0].links, vec!["ptrs[]".to_owned()]);
        assert_eq!(plan.chains[0].prefix(1), "a->ptrs[]");

        // `a->nums[i] = 1`: scalar array member -> terminal same-object step (0 links).
        let plan = chain_statement(&texts("a -> nums [ i ] = 1"), &model, &types, &bases)
            .expect("a->nums[i] = 1 is admitted");
        assert_eq!(plan.plan.bases, vec!["a".to_owned()]);
        assert!(plan.chains[0].links.is_empty());
        assert_eq!(plan.chains[0].member, "nums[]");

        // `s.items[i].n = 1`: record value + embedded struct array -> 0 derefs.
        let plan = chain_statement(&texts("s . items [ i ] . n = 1"), &model, &types, &bases)
            .expect("s.items[i].n = 1 is admitted");
        assert!(plan.plan.bases.is_empty());
        assert!(!plan.chains[0].dereferenced_root);

        // Condition `a->items[i].n > 0` and `lp[i].n > 0`.
        assert!(
            chain_condition(&texts("a -> items [ i ] . n > 0"), &model, &types, &bases).is_some()
        );
        assert!(chain_condition(&texts("lp [ i ] . n > 0"), &model, &types, &bases).is_some());

        // Fail-closed controls: non-scalar/mutating/call/nested indices,
        // unions, incomplete/ambiguous structs, volatile, flexible/multi-dim arrays.
        for refused in [
            "lp [ i ++ ] . n = 1",
            "lp [ ++ i ] . n = 1",
            "lp [ i = 0 ] . n = 1",
            "lp [ f ( ) ] . n = 1",
            "lp [ ip ] . n = 1",
            "lp [ * ip ] . n = 1",
            "lp [ ip [ 0 ] ] . n = 1",
            "a -> items [ i ++ ] . n = 1",
            "a -> items [ f ( ) ] . n = 1",
            "up [ i ] . x = 1",
            "bad -> u [ i ] . x = 1",
            "bad -> f [ i ] . x = 1",
            "bad -> d [ i ] . x = 1",
            "bad -> v [ i ] . n = 1",
            "bad -> flex [ i ] . n = 1",
            "bad -> mat [ i ] . n = 1",
        ] {
            assert!(
                chain_statement(&texts(refused), &model, &types, &bases).is_none(),
                "`{refused}` must fail closed"
            );
        }
    }

    #[test]
    fn file_scope_root_resolution_and_fail_closed_controls() {
        let unit = format!(
            "{RECORDS} \
             struct fwd ; \
             struct dup {{ int x ; }} ; struct dup {{ int x ; }} ; \
             extern struct a * g_ptr ; \
             extern struct loop * g_loop ; \
             static struct b g_obj = {{ 0 }} ; \
             static struct b g_arr [ 4 ] ; \
             extern struct a * g_redecl ; struct a * g_redecl = 0 ; \
             extern struct a * g_conflict ; struct b * g_conflict ; \
             extern struct fwd * g_fwd ; \
             extern struct dup * g_dup ; \
             extern union u * g_union ; \
             extern volatile struct a * g_vol ; \
             extern int g_scalar ;"
        );
        let model = TypedAccessModel::read(&texts(&unit));
        let params = texts("int i , int x");
        let body = texts("int y ; y = 0 ;");
        let types = FunctionTypes::read(&model, &params, &body, &BTreeSet::new());
        let bases = crate::borrowed_actual::untracked_bases(
            &body,
            &BTreeSet::new(),
            &ResourceContracts::default(),
            &BTreeSet::new(),
            &model,
            &types,
        );

        // Positive file-scope admissions.
        for admitted in [
            "g_ptr -> b -> k = x",
            "g_ptr -> b -> c -> n = x",
            "( * g_ptr ) . b -> k = x",
            "g_redecl -> b -> k = x",
            "g_obj . inner . n = x",
            "g_arr [ i ] . k = x",
            "g_arr [ i ] . inner . n = x",
        ] {
            assert!(
                chain_statement(&texts(admitted), &model, &types, &bases).is_some(),
                "`{admitted}` must be admitted"
            );
        }

        // Fail-closed controls: incomplete, ambiguous, conflicting, union,
        // volatile, scalar, undeclared, selector mismatch.
        assert_eq!(
            parse_chain(&texts("g_fwd -> b -> k"), 0, &model, &types),
            Err(ChainRefusal::IncompleteRecord)
        );
        assert_eq!(
            parse_chain(&texts("g_dup -> b -> k"), 0, &model, &types),
            Err(ChainRefusal::IncompleteRecord)
        );
        assert_eq!(
            parse_chain(&texts("g_conflict -> b -> k"), 0, &model, &types),
            Err(ChainRefusal::RootUntyped)
        );
        assert_eq!(
            parse_chain(&texts("g_union -> x -> y"), 0, &model, &types),
            Err(ChainRefusal::RootUntyped)
        );
        assert_eq!(
            parse_chain(&texts("g_vol -> b -> k"), 0, &model, &types),
            Err(ChainRefusal::RootUntyped)
        );
        assert_eq!(
            parse_chain(&texts("g_scalar -> b -> k"), 0, &model, &types),
            Err(ChainRefusal::RootUntyped)
        );
        assert_eq!(
            parse_chain(&texts("g_obj -> b -> k"), 0, &model, &types),
            Err(ChainRefusal::RootUntyped)
        );
        assert_eq!(
            parse_chain(&texts("g_ptr . b . k"), 0, &model, &types),
            Err(ChainRefusal::RootUntyped)
        );
        assert_eq!(
            parse_chain(&texts("never_declared -> b -> k"), 0, &model, &types),
            Err(ChainRefusal::RootUndeclared)
        );
        assert_eq!(
            parse_chain(
                &texts("g_loop -> next -> next -> next -> next -> v"),
                0,
                &model,
                &types
            ),
            Err(ChainRefusal::DepthLimit)
        );

        // Shadowing by a local scalar refuses rather than falling back to file scope.
        let shadowed_body = texts("int g_ptr ; int g_arr ;");
        let shadowed_types = FunctionTypes::read(&model, &params, &shadowed_body, &BTreeSet::new());
        assert_eq!(
            parse_chain(&texts("g_ptr -> b -> k"), 0, &model, &shadowed_types),
            Err(ChainRefusal::RootUntyped)
        );
        assert_eq!(
            parse_chain(&texts("g_arr [ i ] . k"), 0, &model, &shadowed_types),
            Err(ChainRefusal::RootUntyped)
        );

        // Unreadable function declarations refuse file-scope fallback fail-closed.
        let unreadable_body = texts("int ( * fp ) ( int ) ;");
        let unreadable_types =
            FunctionTypes::read(&model, &params, &unreadable_body, &BTreeSet::new());
        assert!(!unreadable_types.is_readable());
        assert_eq!(
            parse_chain(&texts("g_ptr -> b -> k"), 0, &model, &unreadable_types),
            Err(ChainRefusal::RootUndeclared)
        );
    }

    #[test]
    fn incomplete_record_isolated_siblings_admit_clean_links_and_leaves_only() {
        const INC: &str = "\
            struct leaf_bf { \
                int x ; \
                unsigned int flag : 1 ; \
                volatile int vx ; \
                _Atomic int ax ; \
                union { int u_val ; void * u_ptr ; } ; \
                void ( * cb ) ( int ) ; \
            } ; \
            struct outer_bf { \
                struct leaf_bf * b ; \
                volatile struct leaf_bf * vb ; \
                _Atomic struct leaf_bf * ab ; \
                unsigned int dirty : 1 ; \
                union { int raw ; char * str ; } payload ; \
            } ; \
            union u_rec { struct leaf_bf * b ; int x ; } ; \
            struct dup_rec { struct leaf_bf * b ; int x ; } ; \
            struct dup_rec { struct leaf_bf * b ; int x ; } ; \
            struct bad_attr { struct leaf_bf * b ; int x __attribute__ ( ( aligned ( 8 ) ) ) ; } ;";
        let model = TypedAccessModel::read(&texts(INC));
        // Shared `record_definition_is_complete` stays `false` (no regression).
        assert!(!model.record_definition_is_complete("leaf_bf"));
        assert!(!model.record_definition_is_complete("outer_bf"));
        assert!(model.record_definition_is_chain_readable("leaf_bf"));
        assert!(model.record_definition_is_chain_readable("outer_bf"));
        assert!(!model.record_definition_is_chain_readable("u_rec"));
        assert!(!model.record_definition_is_chain_readable("dup_rec"));
        assert!(!model.record_definition_is_chain_readable("bad_attr"));

        let params = texts(
            "struct outer_bf * a , union u_rec * u , struct dup_rec * d , \
             struct bad_attr * ba , int v",
        );
        let body = texts("int y ; y = 0 ;");
        let types = FunctionTypes::read(&model, &params, &body, &BTreeSet::new());
        let bases = crate::borrowed_actual::untracked_bases(
            &body,
            &BTreeSet::new(),
            &ResourceContracts::default(),
            &BTreeSet::new(),
            &model,
            &types,
        );

        // Clean link + clean scalar leaf admitted in statements and conditions.
        let plan = chain_statement(&texts("a -> b -> x = v"), &model, &types, &bases)
            .expect("a->b->x = v is admitted");
        assert_eq!(plan.chains[0].links, vec!["b".to_owned()]);
        assert_eq!(plan.chains[0].member, "x");
        assert!(chain_condition(&texts("a -> b -> x"), &model, &types, &bases).is_some());

        // Accesses to bitfield, anonymous union, function pointer, volatile,
        // _Atomic, union root, ambiguous struct, or unparsed attribute record refuse.
        for refused in [
            "a -> b -> flag = 1",
            "a -> b -> u_val = 1",
            "a -> b -> u_ptr = 0",
            "a -> b -> cb = 0",
            "a -> b -> vx = 1",
            "a -> b -> ax = 1",
            "a -> vb -> x = 1",
            "a -> ab -> x = 1",
            "u -> b -> x = 1",
            "d -> b -> x = 1",
            "ba -> b -> x = 1",
        ] {
            assert!(
                chain_statement(&texts(refused), &model, &types, &bases).is_none(),
                "`{refused}` must fail closed"
            );
        }
        for refused_cond in [
            "a -> b -> flag",
            "a -> b -> u_val",
            "a -> b -> cb",
            "a -> b -> vx",
            "a -> b -> ax",
            "u -> b -> x",
            "d -> b -> x",
        ] {
            assert!(
                chain_condition(&texts(refused_cond), &model, &types, &bases).is_none(),
                "`{refused_cond}` condition must fail closed"
            );
        }
    }
}
