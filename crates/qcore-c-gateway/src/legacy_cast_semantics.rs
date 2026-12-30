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

//! Card **CAST-FORMALIZATION** (gateway rule 12h): the route-G adapter of
//! [`crate::cast_semantics`]. The hooks in `legacy_c.rs` naming the card are
//! thin; each consults the one conversion table and records its decision as
//! a `QCORE_TYPED_PATH_PARITY` row (`position: "cast-semantics-…"`).
//!
//! * **Census** (parity runs only, no verdict effect): every explicit cast of
//!   a function body, with its Clang kind, conversion class, position and the
//!   line of its enclosing statement (`position: "cast-semantics-census"`),
//!   which the card's census joins to the route's leaves.
//! * **H-U, value positions** (asked last in the statement lowering, only for
//!   a refusal every older route left standing). A cast whose value is used
//!   as a value (a call actual, a variadic tail actual, a pointer-step
//!   operand, an initializer or an assignment value) and whose class keeps
//!   its operand's identity (`byte-view`, `typed-view`, `punned-view`,
//!   `qualifier`, [`ConversionClass::preserves_identity`]) changes nothing a
//!   custody route reads: the uncast statement denotes the same objects. Such
//!   casts of a plain object name are removed and the uncast statement is
//!   lowered by the older routes, exactly as rule 11b(3) lowers a top-level
//!   pointer-destination cast, and kept only where they admit it. A `scalar`
//!   conversion of a declared scalar that carries no identity (not one of
//!   the function's descriptor names) is removed too, but only as a variadic
//!   tail actual: a tail actual is data the callee reads and no route derives
//!   a value fact from (rule 11w), whereas elsewhere a narrowing conversion's
//!   value would differ from its operand's (CG20). A cast at an access
//!   position (`((T *)p)->f`, `*(T *)p`, `((T *)p)[i]`) is never removed: its
//!   type is the access's (H-V, the typed access-path reader's view). The
//!   uncast statement matches no Clang node, so a declared variadic tail's
//!   widening (rule 11w's T7/T8 statement fallback) is applied here with the
//!   original statement's Clang node for the promoted-type check.

use serde_json::{Value, json};

use super::{LegacyInstruction, Parser, Statement, Token};
use crate::cast_semantics::{CastSite, ConversionClass, Position, explicit_casts};
use crate::typed_access_path::{qual, record_row};
use crate::typed_c_ast::{children, kind};

/// The tail refusal's spelling (rule 11w, `legacy_variadics.rs`).
const TAIL_PREFIX: &str = "arguments beyond the declared parameters of `";
const TAIL_SUFFIX: &str = "` are outside the resource projection";

fn texts(tokens: &[Token]) -> Vec<&str> {
    tokens.iter().map(|token| token.text.as_str()).collect()
}

pub(super) fn refuses(statement: &Statement) -> bool {
    match statement {
        Statement::Instruction(LegacyInstruction::Unknown { .. }, _) => true,
        Statement::Block(statements) => statements.iter().any(refuses),
        Statement::Return {
            returned_evaluation: Some(evaluation),
            ..
        } => matches!(**evaluation, LegacyInstruction::Unknown { .. }),
        _ => false,
    }
}

/// Whether `node` is a plain object name (`DeclRefExpr` of a variable or
/// formal).
fn is_plain_name(node: &Value) -> bool {
    kind(node) == "DeclRefExpr"
        && matches!(
            node["referencedDecl"]["kind"].as_str(),
            Some("VarDecl" | "ParmVarDecl")
        )
}

/// The place a cast converts, for the soundness repair: a plain object name
/// or a member chain (`a->b.c`) over one, through parentheses and the
/// implicit read.
fn place_operand(cast: &Value) -> Option<&Value> {
    let operand = crate::typed_access_path::strip(children(cast).first()?)?;
    let mut cursor = operand;
    loop {
        match kind(cursor) {
            "MemberExpr" => cursor = crate::typed_access_path::strip(children(cursor).first()?)?,
            "DeclRefExpr" => {
                return matches!(
                    cursor["referencedDecl"]["kind"].as_str(),
                    Some("VarDecl" | "ParmVarDecl")
                )
                .then_some(operand);
            }
            _ => return None,
        }
    }
}

/// Whether the soundness repair removes `site`: an identity-preserving
/// pointer conversion of a place at a call actual or a variadic tail actual.
fn hides_an_identity(site: &CastSite<'_>) -> bool {
    matches!(
        site.class,
        ConversionClass::ByteView
            | ConversionClass::TypedView
            | ConversionClass::PunnedView
            | ConversionClass::Qualifier
    ) && matches!(site.position, Position::CallActual | Position::VariadicTail)
        && place_operand(site.node).is_some()
        && !crate::typed_access_path::qual(site.node).is_some_and(|text| {
            let (_, qualifiers) = crate::cast_semantics::type_class(text);
            qualifiers.volatile || qualifiers.atomic
        })
}

/// Card FQ-70 (rule 12h, amended): whether a cast of `class`, its result
/// `volatile`/`_Atomic` qualified or not, is an object view the table reads
/// as its operand's identity: `byte-view`, `typed-view`, `punned-view` or
/// `qualifier` (hook H-U0's classes; `QCore.UncastLaterLowerings.objectView`).
pub(crate) fn object_view(class: ConversionClass, qualified: bool) -> bool {
    matches!(
        class,
        ConversionClass::ByteView
            | ConversionClass::TypedView
            | ConversionClass::PunnedView
            | ConversionClass::Qualifier
    ) && !qualified
}

/// Card FQ-70: the decision [`hides_a_place`] takes, on the table's terms
/// (`QCore.UncastLaterLowerings.hidesAPlace`, bound by
/// `tests/vectors/uncast_later_lowerings.vectors.json`): the cast stands at a
/// call actual or a variadic tail actual, is an object view, every inner
/// link of its operand's chain of casts is one too (`chain_views`, true for
/// no chain), and the chain ends at a place.
pub(crate) fn hides_a_place_decision(
    position: Position,
    class: ConversionClass,
    qualified: bool,
    chain_views: bool,
    place: bool,
) -> bool {
    matches!(position, Position::CallActual | Position::VariadicTail)
        && object_view(class, qualified)
        && chain_views
        && place
}

fn qualified_result(cast: &Value) -> bool {
    qual(cast).is_some_and(|text| {
        let (_, qualifiers) = crate::cast_semantics::type_class(text);
        qualifiers.volatile || qualifiers.atomic
    })
}

/// Whether `cast` is an object view ([`object_view`]) read from its node.
fn identity_view(cast: &Value) -> bool {
    crate::cast_semantics::classify_node(cast)
        .is_some_and(|class| object_view(class, qualified_result(cast)))
}

/// Card FQ-70: the operand a cast converts through its chain of inner casts
/// (through parentheses and the implicit read), whether every inner link is
/// an object view (`(char *)(void *) t` is `t`, each link keeping the
/// identity: `QCore.UncastLaterLowerings.chain_preserves_identity`), and
/// whether there is an inner link at all.
fn chain_operand(cast: &Value) -> Option<(&Value, bool, bool)> {
    let mut operand = crate::typed_access_path::strip(children(cast).first()?)?;
    let mut views = true;
    let mut chained = false;
    while kind(operand) == "CStyleCastExpr" {
        views &= identity_view(operand);
        chained = true;
        operand = crate::typed_access_path::strip(children(operand).first()?)?;
    }
    Some((operand, views, chained))
}

/// Whether `operand` is a place: a plain object name or a member chain over
/// one ([`place_operand`]'s places).
fn is_place(operand: &Value) -> bool {
    let mut cursor = operand;
    loop {
        match kind(cursor) {
            "MemberExpr" => {
                let Some(next) = children(cursor)
                    .first()
                    .and_then(crate::typed_access_path::strip)
                else {
                    return false;
                };
                cursor = next;
            }
            "DeclRefExpr" => {
                return matches!(
                    cursor["referencedDecl"]["kind"].as_str(),
                    Some("VarDecl" | "ParmVarDecl")
                );
            }
            _ => return false,
        }
    }
}

/// Card FQ-70: whether `site` hides a place from a later lowering: an object
/// view of a place, directly or through a chain of object views, at a call
/// actual or a variadic tail actual ([`hides_a_place_decision`]). A superset
/// of [`hides_an_identity`] (one cast, no chain), so every site hook H-U0
/// removed before the card is one this names
/// (`QCore.UncastLaterLowerings.one_cast_is_a_hidden_place`).
pub(crate) fn hides_a_place(site: &CastSite<'_>) -> bool {
    let (place, chain_views) = chain_operand(site.node)
        .map_or((false, false), |(operand, views, _)| {
            (is_place(operand), views)
        });
    hides_a_place_decision(
        site.position,
        site.class,
        qualified_result(site.node),
        chain_views,
        place,
    )
}

/// Card FQ-70: whether the routes that re-classify a statement after its
/// first classification read a hidden place's cast as that place anyway
/// (`QCore.UncastLaterLowerings.readLater`), so their admission hides
/// nothing: a member-chain place at a call actual, through any chain of
/// views (only W44's readers admit a member access actual, and they read the
/// view as its place under rule 10k's FL-05 table, which peels nested
/// identity views); or, one cast deep, a variadic tail actual (rule 12g's
/// tail reader reads through an identity view, `tail_transparent`) or a
/// plain name at a call actual whose spelling rule 12y's `cast_place` reads
/// (`( T * ) name`: the lexical classifier reads it as the name at a
/// `Borrowed` position and as no identity, refused, at every custody
/// position). A chain of views over a plain name, or a type group
/// `cast_place` does not read (`(char * volatile) t`), is read by none.
pub(crate) fn read_by_later_routes_decision(
    position: Position,
    chained: bool,
    member_chain: bool,
    cast_place_reads: bool,
) -> bool {
    (position == Position::CallActual && member_chain)
        || (!chained
            && match position {
                Position::VariadicTail => true,
                Position::CallActual => cast_place_reads,
                _ => false,
            })
}

/// Whether `class` is one of the four object-pointer view classes (rule 12h's
/// identity-preserving pointer conversions).
fn is_pointer_view_class(class: ConversionClass) -> bool {
    matches!(
        class,
        ConversionClass::ByteView
            | ConversionClass::TypedView
            | ConversionClass::PunnedView
            | ConversionClass::Qualifier
    )
}

/// Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL (rule 12h amended): whether `site`
/// (an explicit cast or chain of casts at a call actual) over a plain object
/// name is admitted by rule 10k's FL-05 table
/// (`typed_actual_cast_sizeof::peel_pointer_actual`, read at `Borrowed`:
/// `byte-view`, `typed-view`, or `qualifier` at every link and in
/// composition; never `punned-view`; no `volatile`/`_Atomic` on either side;
/// and a positively classified pointee). Card R12H-TYPEDEF-POINTEE: a typedef
/// name is read as the type it names (C11 6.7.8p3) before the table is asked,
/// on both sides of every link
/// ([`crate::typedef_view_pointee::ViewPointees::read`]).
fn plain_name_view_at_actual_admitted(
    index: &crate::typed_access_path::StatementIndex,
    site: &CastSite<'_>,
) -> bool {
    crate::typed_actual_cast_sizeof::peel_pointer_actual_reading(
        site.node,
        crate::typed_actual_cast_sizeof::ActualPosition::Borrowed,
        &|text| index.enums.view_pointees.read(text),
    )
    .is_some_and(|(peeled, peeled_cast)| peeled_cast && is_plain_name(peeled))
}

/// Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL (rule 12h amended):
/// `QCore.UncastLaterLowerings.plainNameActualViewKeeps`. When a cast at a
/// call actual is an explicit pointer-view cast (or cast chain) of a plain
/// object name (`call_actual && plain_name_view`), hook H-U0, the later-route
/// guard and rule 71a keep an admission only when rule 10k's FL-05 table
/// admits the cast (`actual_admitted`).
pub(crate) fn plain_name_actual_view_keeps(
    call_actual: bool,
    plain_name_view: bool,
    actual_admitted: bool,
) -> bool {
    !(call_actual && plain_name_view) || actual_admitted
}

/// Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL: whether `site` is an explicit
/// pointer-view cast (or cast chain) of a plain object name at a call actual
/// that rule 10k's FL-05 table refuses.
fn refused_plain_name_view_at_actual(
    index: &crate::typed_access_path::StatementIndex,
    site: &CastSite<'_>,
) -> bool {
    let call_actual = site.position == Position::CallActual;
    let plain_name_view = is_pointer_view_class(site.class)
        && chain_operand(site.node).is_some_and(|(operand, _, _)| is_plain_name(operand));
    !plain_name_actual_view_keeps(
        call_actual,
        plain_name_view,
        call_actual && plain_name_view && plain_name_view_at_actual_admitted(index, site),
    )
}

/// Card FQ-70: whether `site` hides a place ([`hides_a_place`]) that the
/// later routes do not read ([`read_by_later_routes_decision`]), or is a
/// plain-name pointer view at a call actual refused by rule 12h/10k
/// ([`refused_plain_name_view_at_actual`]).
fn unread_hidden_place(
    index: &crate::typed_access_path::StatementIndex,
    site: &CastSite<'_>,
) -> bool {
    if refused_plain_name_view_at_actual(index, site) {
        return true;
    }
    if !hides_a_place(site) {
        return false;
    }
    let Some((operand, _, chained)) = chain_operand(site.node) else {
        return true;
    };
    let member_chain = kind(operand) == "MemberExpr";
    let cast_place_reads = !member_chain
        && operand["referencedDecl"]["name"]
            .as_str()
            .is_some_and(|name| {
                index.node_tokens(site.node).is_some_and(|run| {
                    let run = run.iter().map(String::as_str).collect::<Vec<_>>();
                    super::token_shapes::cast_place(&run).as_deref() == Some(name)
                })
            });
    !read_by_later_routes_decision(site.position, chained, member_chain, cast_place_reads)
}

/// Card FQ-70: the decision a later route's answer meets
/// (`QCore.UncastLaterLowerings.laterKeeps`): kept when the route is hook
/// H-U's own (it removes the casts), when the answer is no admission, or
/// when the statement hides no place.
pub(crate) fn later_route_keeps(uncast_route: bool, admitted: bool, hides: bool) -> bool {
    uncast_route || !admitted || !hides
}

/// Card FQ70-RETURN-FALLBACK-HIDDEN-PLACES: the decision a return fallback's
/// answer meets (`QCore.UncastLaterLowerings.returnFallbackKeeps`, bound by
/// `tests/vectors/uncast_later_lowerings.vectors.json`): kept when the answer
/// is no admission or when the returned expression hides no unread place.
/// Unlike the statement fallback table, the return fallback table has no hook
/// H-U uncast row, so every row (10s, 10u, 10y, 10z, 11g, 11i, 11u, 12f) is
/// guarded with `uncast_route = false`.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn return_fallback_keeps(admitted: bool, hides: bool) -> bool {
    later_route_keeps(false, admitted, hides)
}

/// Card FQ70-FIRST-CLASSIFICATION-NO-NODE: the decision hook H-U0 takes when
/// no unique Clang node is available for a statement's or returned call's
/// first classification (`QCore.UncastLaterLowerings.firstClassificationNoNodeKeeps`,
/// bound by `tests/vectors/uncast_later_lowerings.vectors.json`). An admitted
/// first classification (`admitted == true`) with no unique Clang node
/// (`has_unique_node == false`) is refused fail-closed when an actual spells a
/// pointer cast (`actual_pointer_cast == true`) that rule 12y's `cast_place`
/// does not read as a plain object name (`cast_place_reads == false`).
pub(crate) fn first_classification_no_node_keeps(
    admitted: bool,
    has_unique_node: bool,
    actual_pointer_cast: bool,
    cast_place_reads: bool,
) -> bool {
    !admitted || has_unique_node || !actual_pointer_cast || cast_place_reads
}

/// Card FQ70-FIRST-CLASSIFICATION-NO-NODE: inspects the call actuals in
/// `tokens` when `elaboration_node` found no unique Clang node. Returns
/// `(actual_pointer_cast, cast_place_reads)`:
/// - `(false, false)` when no actual spells a pointer cast;
/// - `(true, true)` when every actual spelling a pointer cast is read by rule
///   12y's `cast_place` as a plain object name (no `.`, `[`, `*`, `->`);
/// - `(true, false)` when any actual spells a pointer cast that `cast_place`
///   does not read as a plain object name, or when `tokens` may hold a pointer
///   cast and the call's argument spans cannot be extracted (fail-closed).
fn actual_pointer_cast_reading(tokens: &[Token], texts: &[&str]) -> (bool, bool) {
    if !may_hold_a_pointer_cast(tokens) {
        return (false, false);
    }
    let Some((call_index, _)) = super::find_call(texts) else {
        return (true, false);
    };
    let Some(spans) = super::call_argument_spans(texts, call_index) else {
        return (true, false);
    };
    let mut saw_pointer_cast = false;
    let mut all_read_by_cast_place = true;
    for (start, end) in spans {
        let arg_tokens = &tokens[start..end];
        if !may_hold_a_pointer_cast(arg_tokens) {
            continue;
        }
        saw_pointer_cast = true;
        let reads_plain_place = super::token_shapes::cast_place(&texts[start..end])
            .is_some_and(|place| !place.contains(['.', '[', '*']) && !place.contains("->"));
        if !reads_plain_place {
            all_read_by_cast_place = false;
            break;
        }
    }
    (saw_pointer_cast, saw_pointer_cast && all_read_by_cast_place)
}

/// Round 3's amendment of H-U (rule 12h), narrowed by card R12H-NARROW to
/// rule 10k's FL-05 table: a view of a member-chain place over a plain name,
/// at a call actual only, is removed exactly when the typed call-actual
/// reader would peel it
/// ([`crate::typed_actual_cast_sizeof::admit_pointer_cast_actual`], one
/// classifier for both readers): a `byte-view`, `typed-view` or `qualifier`,
/// never a `punned-view`, with no `volatile`/`_Atomic` pointee on either
/// side and a positively classified pointee (`void` or a character type, a
/// builtin scalar, a tagged `struct`; never a `union`, an opaque record
/// typedef, a pointer or a function). Before the card the table removed
/// every identity-preserving class whatever the pointee, so
/// `d_len((mtx_t *)t->data)` (a union) and `d_len((int *)t->next)` (a punned
/// view) were `Safe` through `struct t *t` and `Unknown` through `t_t *t`.
/// Every other cast of a non-name operand keeps the older answer (not
/// removed).
fn place_view_at_actual(site: &CastSite<'_>) -> bool {
    let Some(input) = crate::typed_actual_cast_sizeof::actual_cast_input(
        site.node,
        crate::typed_actual_cast_sizeof::ActualPosition::Borrowed,
    ) else {
        return false;
    };
    place_view_removed(
        input,
        site.position == Position::CallActual,
        place_operand(site.node).is_some_and(|operand| kind(operand) == "MemberExpr"),
    )
}

/// The amendment's decision on the table's terms (`PLACE_VIEW_VECTORS`,
/// `QCore.CastActualPlace.placeViewRemoved`): FL-05's decision for the cast
/// (read at a `Borrowed` reading, as the typed actual reader reads it; the
/// callee's declared position is applied by the lowering of the uncast
/// statement), at a call actual, the operand a member-chain place.
pub(crate) fn place_view_removed(
    cast: crate::typed_actual_cast_sizeof::PointerCastActualInput,
    call_actual: bool,
    member_place: bool,
) -> bool {
    crate::typed_actual_cast_sizeof::admit_pointer_cast_actual(cast) && call_actual && member_place
}

/// (class, pointee, `volatile`/`_Atomic` on either side, at a call actual,
/// a member-chain place, removed), every cast read at `Borrowed`; the rows
/// of `QCore.CastActualPlace.placeViewVectors`.
#[cfg(test)]
pub(crate) const PLACE_VIEW_VECTORS: &[(&str, &str, bool, bool, bool, bool)] = &[
    ("byteView", "byte", false, true, true, true),
    ("typedView", "taggedStruct", false, true, true, true),
    ("typedView", "scalar", false, true, true, true),
    ("qualifier", "byte", false, true, true, true),
    ("punnedView", "scalar", false, true, true, false),
    ("punnedView", "taggedStruct", false, true, true, false),
    ("typedView", "other", false, true, true, false),
    ("byteView", "byte", true, true, true, false),
    ("scalar", "scalar", false, true, true, false),
    ("byteView", "byte", false, false, true, false),
    ("byteView", "byte", false, true, false, false),
];

pub(crate) fn removable_name_view_decision(
    value_position: bool,
    class: ConversionClass,
    qualified: bool,
    chain_views: bool,
    plain_name: bool,
) -> bool {
    value_position && object_view(class, qualified) && chain_views && plain_name
}

/// Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL (rule 12h amended) and card
/// FQ70-VIEW-CHAIN-PRECISION: whether hook H-U removes an object view (or
/// chain of object views) over a plain object name at a value position
/// (`QCore.UncastLaterLowerings.removableNameViewAtPos`).
/// At `Position::CallActual` (`call_actual == true`), it is removed only when
/// rule 10k's FL-05 table admits the cast/chain (`actual_admitted`), refusing
/// `punned-view`, unclassified pointees (`union`, anonymous/opaque typedef,
/// pointer, function), `volatile`/`_Atomic` on either side, and chains
/// composing to one. At every other value position (`call_actual == false`),
/// [`removable_name_view_decision`] applies unchanged.
pub(crate) fn removable_name_view_at_pos(
    call_actual: bool,
    actual_admitted: bool,
    value_position: bool,
    class: ConversionClass,
    qualified: bool,
    chain_views: bool,
    plain_name: bool,
) -> bool {
    removable_name_view_decision(value_position, class, qualified, chain_views, plain_name)
        && (!call_actual || actual_admitted)
}

/// Whether H-U removes `site`: the table's class at a value position, over a
/// plain object name — directly or through a chain of object views (card
/// FQ70-VIEW-CHAIN-PRECISION, sound by
/// `QCore.UncastLaterLowerings.chain_preserves_identity`) — or a member-chain
/// place view at a call actual admitted by rule 10k's FL-05 table
/// (`descriptor` names the function's integer-carried identities, whose
/// scalar conversion would hide one).
pub(crate) fn removable(
    index: &crate::typed_access_path::StatementIndex,
    site: &CastSite<'_>,
    descriptor: &dyn Fn(&str) -> bool,
) -> bool {
    let Some((operand, chain_views, chained)) =
        chain_operand(site.node).filter(|(operand, _, _)| is_plain_name(operand))
    else {
        // Card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 3 (rule 12h,
        // amended): an identity-preserving view of a member-chain place
        // (`(const char *)a->name`) at a call actual is that place, exactly
        // as hook H-U0 already reads it; the uncast statement is lowered by
        // the older routes (W44 reads the place at its position).
        return place_view_at_actual(site);
    };
    let value_position = matches!(
        site.position,
        Position::CallActual
            | Position::VariadicTail
            | Position::PointerStep
            | Position::Initializer
            | Position::AssignmentValue
    );
    let call_actual = site.position == Position::CallActual;
    if removable_name_view_at_pos(
        call_actual,
        call_actual && plain_name_view_at_actual_admitted(index, site),
        value_position,
        site.class,
        qualified_result(site.node),
        chain_views,
        true,
    ) {
        debug_assert!(site.class.preserves_identity());
        return true;
    }
    !chained
        && site.class == ConversionClass::Scalar
        && site.position == Position::VariadicTail
        && qual(operand).is_some_and(|text| {
            crate::cast_semantics::type_class(text).0 == crate::cast_semantics::TypeClass::Scalar
        })
        && operand["referencedDecl"]["name"]
            .as_str()
            .is_some_and(|name| !descriptor(name))
}

/// The statement's tokens with every removable cast replaced by its operand's
/// tokens, matched to Clang's casts in source order (every cast, removable or
/// not, advances the match, so two casts with one spelling are told apart by
/// position). `None` when no cast is removable or a cast's tokens are not
/// found in order.
///
/// Card FQ-70: a removed cast whose operand is itself an identity view (a
/// chain, `(char *)(void *) t`) is replaced by the chain's innermost operand,
/// and the chain's inner casts are not matched again (they were removed with
/// it). Before the card the inner cast was looked for after the replacement,
/// never found, and the whole removal was abandoned.
fn uncast_tokens(
    index: &crate::typed_access_path::StatementIndex,
    statement: &Value,
    tokens: &[Token],
    removable: &dyn Fn(&CastSite<'_>) -> bool,
) -> Option<(Vec<Token>, Vec<&'static str>)> {
    let mut out = tokens.to_vec();
    let mut cursor = 0usize;
    let mut removed = Vec::new();
    let mut inner: Vec<&Value> = Vec::new();
    for site in explicit_casts(statement) {
        if inner.iter().any(|node| std::ptr::eq(*node, site.node)) {
            continue;
        }
        let run = index.node_tokens(site.node)?;
        let start = (cursor..out.len()).find(|&at| {
            out.len() >= at + run.len()
                && out[at..at + run.len()]
                    .iter()
                    .zip(&run)
                    .all(|(token, text)| &token.text == text)
        })?;
        if !removable(&site) {
            cursor = start + 1;
            continue;
        }
        let mut operand_node = children(site.node).first()?;
        while let Some(cast) = crate::typed_access_path::strip(operand_node)
            .filter(|node| kind(node) == "CStyleCastExpr" && identity_view(node))
        {
            inner.push(cast);
            operand_node = children(cast).first()?;
        }
        let operand = index.node_tokens(operand_node)?;
        // The operand's tokens end the cast's run, but for the closing
        // parentheses a parenthesised inner link adds (`(char *)((void *) t)`).
        let at = (0..=run.len().checked_sub(operand.len())?)
            .rev()
            .find(|&at| run[at..at + operand.len()].iter().eq(operand.iter()))?;
        if !run[at + operand.len()..].iter().all(|text| text == ")") {
            return None;
        }
        let replacement = out[start + at..start + at + operand.len()].to_vec();
        out.splice(start..start + run.len(), replacement.iter().cloned());
        cursor = start + replacement.len();
        removed.push(site.class.name());
    }
    (!removed.is_empty()).then_some((out, removed))
}

/// Card FQ-70: whether `tokens` may hold an explicit pointer cast: a
/// parenthesised group of names and `*`s holding a `*` (`( T * const )`),
/// followed by an operand (a name or an opening parenthesis). Before the
/// card the hooks asked for `* )`, which a pointer type with a trailing
/// qualifier (`(char * const) t`) does not spell.
fn may_hold_a_pointer_cast(tokens: &[Token]) -> bool {
    tokens.iter().enumerate().any(|(close, token)| {
        if token.text != ")"
            || !tokens.get(close + 1).is_some_and(|next| {
                next.text == "(" || super::token_shapes::is_identifier(&next.text)
            })
        {
            return false;
        }
        let Some(open) = tokens[..close].iter().rposition(|token| token.text == "(") else {
            return false;
        };
        let group = &tokens[open + 1..close];
        group.iter().any(|token| token.text == "*")
            && group
                .iter()
                .all(|token| token.text == "*" || super::token_shapes::is_identifier(&token.text))
    })
}

/// The call to `callee` a statement node is, or holds as its initializer or
/// assigned value (rule 11w's `statement_call`).
fn statement_call<'n>(node: &'n Value, callee: &str) -> Option<&'n Value> {
    let strip = |mut node: &'n Value| {
        while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
            match children(node).first() {
                Some(inner) => node = inner,
                None => break,
            }
        }
        node
    };
    let bare = strip(node);
    let call = match kind(bare) {
        "CallExpr" => bare,
        "DeclStmt" => {
            let [declaration] = children(bare) else {
                return None;
            };
            strip(children(declaration).first()?)
        }
        "BinaryOperator" if bare["opcode"].as_str() == Some("=") => strip(children(bare).get(1)?),
        _ => return None,
    };
    let function = children(call).first().map(strip)?;
    (kind(call) == "CallExpr" && function["referencedDecl"]["name"].as_str() == Some(callee))
        .then_some(call)
}

impl Parser<'_> {
    /// Parity runs only: the function's explicit-cast census.
    pub(super) fn record_cast_census(&self) {
        if !crate::typed_access_path::parity_enabled() {
            return;
        }
        let Some(index) = self.typed_positions_index().cloned() else {
            return;
        };
        for site in explicit_casts(&index.function) {
            let operand = children(site.node).first();
            record_row(json!({
                "function": self.typed_path_function,
                "line": index.node_line(site.node),
                "statement_line": index.node_line(site.statement),
                "position": "cast-semantics-census",
                "cast_kind": site.node["castKind"],
                "class": site.class.name(),
                "cast_position": site.position.name(),
                "from": operand.and_then(qual),
                "to": qual(site.node),
                "texts": index.node_tokens(site.node).map(|mut tokens| {
                    tokens.truncate(24);
                    tokens
                }),
            }));
        }
    }

    fn record_uncast(&self, line: usize, tokens: &[Token], answer: &str, removed: &[&str]) {
        record_row(json!({
            "function": self.typed_path_function,
            "line": line,
            "texts": texts(tokens),
            "position": "cast-semantics-value",
            "answer": answer,
            "removed": removed,
        }));
    }

    /// Hook H-U0 (rule 12h), a soundness repair asked first: the lexical
    /// classifier reads a call actual that is not a place as no place, so a
    /// `Borrowed` actual `(void *) p` was never checked against `p`'s state
    /// (`q_free((void *) t); q_observe((void *) t);` was `Safe`). An
    /// identity-preserving conversion of a place at a call actual is that
    /// place (`QCore.CastSemantics.view_preserves_identity`): a call the
    /// classifier admitted with such an actual is classified as its uncast
    /// statement instead, whose answer (an admission or a refusal) replaces
    /// the original's. `None` keeps the original classification.
    ///
    /// Card GAPO-RETURN-CORRECTNESS (rule 15x): the uncast statement is
    /// classified from `before`, the probe state the original classification
    /// started from, since its answer replaces the original's (before the
    /// card the original's sites stayed minted, leaving a gap).
    pub(super) fn uncast_call_actuals(
        &mut self,
        tokens: &[Token],
        instruction: &LegacyInstruction,
        before: &super::probe_state::ParserProbeState,
    ) -> Option<LegacyInstruction> {
        if !matches!(instruction, LegacyInstruction::ContractCall { .. })
            || !may_hold_a_pointer_cast(tokens)
        {
            return None;
        }
        let index = self.typed_positions_index().cloned();
        let wanted = texts(tokens);
        let statement = index.as_ref().and_then(|index| {
            Self::elaboration_node(index, tokens.first()?.line, &wanted, &|node| {
                matches!(kind(node), "DeclStmt" | "BinaryOperator" | "CallExpr")
            })
        });
        let Some((index, statement)) = index.as_ref().zip(statement) else {
            // Inside hook H-U's own uncast lowering, the original statement's
            // unique Clang node was already checked and every unread hidden
            // place removed.
            if self.uncast_lowering {
                return None;
            }
            // Card FQ70-FIRST-CLASSIFICATION-NO-NODE: without a unique Clang
            // node, refuse an admitted first classification whose actual spells
            // a pointer cast that `cast_place` does not read as a plain place.
            let (actual_pointer_cast, cast_place_reads) =
                actual_pointer_cast_reading(tokens, &wanted);
            if !first_classification_no_node_keeps(
                true,
                false,
                actual_pointer_cast,
                cast_place_reads,
            ) {
                self.restore_probe_state(before);
                let line = tokens.first().map_or(0, |token| token.line);
                self.record_uncast(line, tokens, "uncast-actuals-no-node-refused", &[]);
                return Some(LegacyInstruction::Unknown {
                    description:
                        "call actual pointer cast without unique Clang node refused fail-closed"
                            .to_owned(),
                    writes: super::RefusedWrites::Unbounded,
                });
            }
            return None;
        };
        // Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL: a punned, unclassified-pointee,
        // or volatile/_Atomic view of a plain name at a call actual is refused
        // fail-closed, agreeing with rule 10k's FL-05 table.
        if explicit_casts(statement)
            .iter()
            .any(|site| refused_plain_name_view_at_actual(index, site))
        {
            self.restore_probe_state(before);
            let line = tokens.first().map_or(0, |token| token.line);
            self.record_uncast(line, tokens, "uncast-actuals-view-refused", &[]);
            return Some(LegacyInstruction::Unknown {
                description: "pointer view of plain name at call actual refused by rule 12h/10k"
                    .to_owned(),
                writes: super::RefusedWrites::Unbounded,
            });
        }
        let (synthetic, removed) =
            uncast_tokens(index, statement, tokens, &|site| hides_a_place(site))?;
        self.restore_probe_state(before);
        let repaired = self.classify_simple(&synthetic);
        let answer = if matches!(repaired, LegacyInstruction::ContractCall { .. }) {
            "uncast-actuals-admitted"
        } else {
            "uncast-actuals-refused"
        };
        self.record_uncast(tokens.first()?.line, tokens, answer, &removed);
        Some(repaired)
    }

    /// Card GAPO-RETURN-CORRECTNESS (rule 15z): hook H-U0 at the return
    /// position. `call` is the returned call as spelled (the whole
    /// expression, the call of a scalar operand, or the operand of a
    /// conversion) and `prefix` the synthetic destination its position
    /// classifies it under (W4's and W45-K's reserved place, or nothing for
    /// B01's scalar call). An admitted call with an identity-preserving cast
    /// of a place at an actual is classified again as its uncast spelling,
    /// from `before` (the probe state the original classification started
    /// from, rule 15x), and that answer replaces the original's, exactly as
    /// at a statement. `None` keeps the original (no such cast, or no unique
    /// Clang call node).
    pub(super) fn uncast_returned_call(
        &mut self,
        prefix: &[Token],
        call: &[Token],
        instruction: &LegacyInstruction,
        before: &super::probe_state::ParserProbeState,
    ) -> Option<LegacyInstruction> {
        if !matches!(instruction, LegacyInstruction::ContractCall { .. })
            || !may_hold_a_pointer_cast(call)
        {
            return None;
        }
        let index = self.typed_positions_index().cloned();
        let wanted = texts(call);
        let node = index.as_ref().and_then(|index| {
            Self::elaboration_node(index, call.first()?.line, &wanted, &|node| {
                kind(node) == "CallExpr"
            })
        });
        let Some((index, node)) = index.as_ref().zip(node) else {
            // Card FQ70-FIRST-CLASSIFICATION-NO-NODE: without a unique Clang
            // node, refuse an admitted returned call whose actual spells a
            // pointer cast that `cast_place` does not read as a plain place.
            let (actual_pointer_cast, cast_place_reads) =
                actual_pointer_cast_reading(call, &wanted);
            if !first_classification_no_node_keeps(
                true,
                false,
                actual_pointer_cast,
                cast_place_reads,
            ) {
                self.restore_probe_state(before);
                let line = call.first().map_or(0, |token| token.line);
                self.record_uncast(line, call, "uncast-return-actuals-no-node-refused", &[]);
                return Some(LegacyInstruction::Unknown {
                    description: "returned call actual pointer cast without unique Clang node refused fail-closed"
                        .to_owned(),
                    writes: super::RefusedWrites::Unbounded,
                });
            }
            return None;
        };
        // Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL: refuse a punned,
        // unclassified-pointee, or volatile/_Atomic view of a plain name
        // at a returned call actual fail-closed, agreeing with rule 10k.
        if explicit_casts(node)
            .iter()
            .any(|site| refused_plain_name_view_at_actual(index, site))
        {
            self.restore_probe_state(before);
            let line = call.first().map_or(0, |token| token.line);
            self.record_uncast(line, call, "uncast-return-actuals-view-refused", &[]);
            return Some(LegacyInstruction::Unknown {
                description:
                    "pointer view of plain name at returned call actual refused by rule 12h/10k"
                        .to_owned(),
                writes: super::RefusedWrites::Unbounded,
            });
        }
        let (uncast, removed) = uncast_tokens(index, node, call, &|site| hides_a_place(site))?;
        let mut synthetic = prefix.to_vec();
        synthetic.extend(uncast);
        self.restore_probe_state(before);
        let repaired = self.classify_simple(&synthetic);
        let answer = if matches!(repaired, LegacyInstruction::ContractCall { .. }) {
            "uncast-return-actuals-admitted"
        } else {
            "uncast-return-actuals-refused"
        };
        self.record_uncast(call.first()?.line, call, answer, &removed);
        Some(repaired)
    }

    /// Card GAPO-RETURN-CORRECTNESS (rule 15z): whether the returned call
    /// `call` holds an identity-preserving cast of a place at an actual (the
    /// casts hook H-U0 removes), read from its Clang call node. Rule 12i's
    /// lowering, whose W44 re-classification hook H-U0 is not asked inside,
    /// declines such a call. Without a unique Clang node the answer is
    /// `true` when the spelling may close a cast ([`may_hold_a_pointer_cast`]; before
    /// card FQ-70, `* )`, which `(char * const) t` does not spell), so an
    /// unread cast declines too.
    pub(super) fn returned_call_hides_a_place(&self, call: &[Token]) -> bool {
        if !may_hold_a_pointer_cast(call) {
            return false;
        }
        let Some(index) = self.typed_positions_index() else {
            return true;
        };
        let wanted = texts(call);
        let Some(line) = call.first().map(|token| token.line) else {
            return true;
        };
        let Some(node) =
            Self::elaboration_node(index, line, &wanted, &|node| kind(node) == "CallExpr")
        else {
            return true;
        };
        // Card FQ-70: a chain of views hides its place too.
        // Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL: a refused plain-name view at a
        // call actual also declines rule 12i's lowering.
        explicit_casts(node)
            .iter()
            .any(|site| hides_a_place(site) || refused_plain_name_view_at_actual(index, site))
    }

    /// Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL: whether `tokens` holds an explicit
    /// pointer-view cast (or cast chain) of a plain object name at a call
    /// actual that rule 10k's FL-05 table refuses
    /// (`refused_plain_name_view_at_actual`).
    pub(super) fn expression_has_refused_plain_name_actual_view(&self, tokens: &[Token]) -> bool {
        if !may_hold_a_pointer_cast(tokens) {
            return false;
        }
        let Some(index) = self.typed_positions_index() else {
            return false;
        };
        let Some(line) = tokens.first().map(|token| token.line) else {
            return false;
        };
        let wanted = texts(tokens);
        let Some(node) = Self::elaboration_node(index, line, &wanted, &|_| true) else {
            return false;
        };
        explicit_casts(node)
            .iter()
            .any(|site| refused_plain_name_view_at_actual(index, site))
    }

    /// Card CG10-READER-GAPS (rule 71a): the returned whole call `call` with
    /// every one-cast view of rule 15z's guard ([`hides_an_identity`]; a
    /// chain of views, which the guard also names since card FQ-70, is not
    /// removed here, so its call keeps the refusal) removed, when each removed view's pointee is one rule 71a reads
    /// ([`crate::return_cast_view::read_uncast`]); `None` otherwise (no
    /// unique Clang call node, or a view kept).
    pub(super) fn uncast_returned_views(&self, call: &[Token]) -> Option<Vec<Token>> {
        let index = self.typed_positions_index().cloned()?;
        let wanted = texts(call);
        let node = Self::elaboration_node(&index, call.first()?.line, &wanted, &|node| {
            kind(node) == "CallExpr"
        })?;
        // Card R12H-PLAIN-NAME-VIEW-AT-ACTUAL: never re-admit a plain-name
        // call-actual view that rule 12h/10k refuses.
        if explicit_casts(node)
            .iter()
            .any(|site| refused_plain_name_view_at_actual(&index, site))
        {
            return None;
        }
        let aggregates = std::sync::Arc::clone(&index.aggregates);
        let views = explicit_casts(node)
            .iter()
            .filter(|site| hides_an_identity(site))
            .map(|site| {
                crate::return_cast_view::view_pointee(qual(site.node).unwrap_or(""), &|name| {
                    aggregates.scalar_typedef(name)
                })
            })
            .collect::<Vec<_>>();
        if !crate::return_cast_view::read_uncast(true, &views) {
            return None;
        }
        let (uncast, _) = uncast_tokens(&index, node, call, &|site| hides_an_identity(site))?;
        Some(uncast)
    }

    /// Card FQ-70 (rule 12h, amended; `GAPO-UNCAST-ACTUALS-AFTER-LATER-LOWERINGS`):
    /// whether the statement `tokens` holds a cast that hides a place
    /// ([`hides_a_place`]) the routes that re-classify it after the first
    /// classification do not read ([`read_by_later_routes_decision`]). Hook H-U0 is asked only of that first classification,
    /// so a later route (W44's call actuals, 10s's elaborated pieces, 10u's
    /// substitution, 10y's nested calls, 11w's widening, and the statement
    /// hooks after the fallback table) reads such an actual as the lexical
    /// classifier does, which may be no place (`(char *)(void *) t` after
    /// `t`'s release was `Safe` through rule 10u). Read from the statement's
    /// Clang node; with no unique node, any spelling of a pointer cast
    /// ([`may_hold_a_pointer_cast`]) answers `true`, so an unread cast
    /// declines. Inside hook H-U's own lowering (`uncast_lowering`) the
    /// answer is `false`: that lowering removed every such cast or was not
    /// made ([`Self::uncast_value_statement`]).
    pub(super) fn statement_hides_a_place(&self, tokens: &[Token]) -> bool {
        if self.uncast_lowering {
            return false;
        }
        if !may_hold_a_pointer_cast(tokens) {
            return false;
        }
        let Some(index) = self.typed_positions_index() else {
            return true;
        };
        let Some(line) = tokens.first().map(|token| token.line) else {
            return true;
        };
        let wanted = texts(tokens);
        let Some(node) = Self::elaboration_node(index, line, &wanted, &|_| true) else {
            return true;
        };
        explicit_casts(node)
            .iter()
            .any(|site| unread_hidden_place(index, site))
    }

    /// Card FQ-70: a later route's answer `lowered` for the statement
    /// `tokens`, declined (the probe state handed back to `before`, `None`)
    /// when it admits the statement and the statement hides a place
    /// ([`Self::statement_hides_a_place`]); rule 12h's hook H-U, asked last,
    /// then lowers the uncast statement. A refusal is kept as answered. Each
    /// decline is a parity row (`cast-semantics-value`,
    /// `later-route-declined`, the route named).
    pub(super) fn unless_a_hidden_place(
        &mut self,
        route: &str,
        tokens: &[Token],
        line: usize,
        before: &super::probe_state::ParserProbeState,
        lowered: Option<Statement>,
    ) -> Option<Statement> {
        let Some(statement) = lowered else {
            self.restore_probe_state(before);
            return None;
        };
        let admitted = !refuses(&statement);
        if later_route_keeps(
            false,
            admitted,
            admitted && self.statement_hides_a_place(tokens),
        ) {
            return Some(statement);
        }
        self.restore_probe_state(before);
        record_row(json!({
            "function": self.typed_path_function,
            "line": line,
            "texts": texts(tokens),
            "position": "cast-semantics-value",
            "answer": "later-route-declined",
            "route": route,
        }));
        None
    }

    /// Hook H-U (rule 12h): a statement every older route refused, lowered
    /// as its uncast statement where the table removes a cast at a value
    /// position. `None` keeps the refusal byte for byte.
    pub(super) fn uncast_value_statement(
        &mut self,
        tokens: &[Token],
        line: usize,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        if !matches!(instruction, LegacyInstruction::Unknown { .. })
            || !tokens.iter().any(|token| token.text == "(")
        {
            return None;
        }
        let index = self.typed_positions_index().cloned()?;
        let wanted = texts(tokens);
        let statement = Self::elaboration_node(&index, tokens.first()?.line, &wanted, &|node| {
            matches!(
                kind(node),
                "DeclStmt"
                    | "BinaryOperator"
                    | "CompoundAssignOperator"
                    | "CallExpr"
                    | "UnaryOperator"
                    | "CStyleCastExpr"
            )
        })?;
        let descriptors = &self.descriptor_names;
        let (synthetic, removed) = uncast_tokens(&index, statement, tokens, &|site| {
            removable(&index, site, &|name| descriptors.contains(name))
        })?;
        // Card FQ-70 / FQ70-VIEW-CHAIN-PRECISION: a cast that hides a place
        // and is not removed (e.g. a refused punned/unclassified/volatile
        // plain-name view at a call actual, or a member-chain view outside
        // rule 10k's FL-05 table) would be read by the older routes as no
        // place; the refusal is kept.
        if explicit_casts(statement).iter().any(|site| {
            unread_hidden_place(&index, site)
                && !removable(&index, site, &|name| descriptors.contains(name))
        }) {
            self.record_uncast(line, tokens, "uncast-hidden-kept", &removed);
            return None;
        }
        // Card FQ-12 integration fix (rule 61a, FL-05 cast boundary): the
        // uncast statement is lowered with no alias-spelled base. Rule 61a
        // reads `B->F` as spelled; were it consulted here, a cast the typed
        // actual reader refuses for the same base (rule 10k's FL-05
        // amendment: a `punned-view`, a `union` pointee) would be removed
        // and the uncast `B->F` admitted through the alias, so
        // `d_len((mtx_t *)t->data)` over `t_t *t` was `Safe`.
        // Integration fix FQ6 (rule 61b): the member-address alias table is
        // withheld by the same argument, so a removed cast is never read
        // back into `&B->F` through the alias either.
        let aliases = std::mem::take(&mut self.alias_bases);
        let record_aliases = std::mem::take(&mut self.alias_record_bases);
        // Card FQ-70: every cast hiding a place is removed, so the later
        // routes' guard reads the uncast statement as hiding none.
        let outer = std::mem::replace(&mut self.uncast_lowering, true);
        let answer = self.lower_uncast_value(statement, tokens, &synthetic, line, &removed);
        self.uncast_lowering = outer;
        self.alias_bases = aliases;
        self.alias_record_bases = record_aliases;
        answer
    }

    /// Hook H-U's lowering of `synthetic`, the uncast spelling of `tokens`.
    fn lower_uncast_value(
        &mut self,
        statement: &Value,
        tokens: &[Token],
        synthetic: &[Token],
        line: usize,
        removed: &[&str],
    ) -> Option<Statement> {
        let saved = self.probe_state();
        let lowered = self.expression_statement(synthetic, line, None);
        if !refuses(&lowered) {
            self.record_uncast(line, tokens, "uncast-admitted", removed);
            return Some(lowered);
        }
        self.restore_probe_state(&saved);
        if let Some(widened) = self.uncast_tail(statement, synthetic, line) {
            self.record_uncast(line, tokens, "uncast-tail-admitted", removed);
            return Some(widened);
        }
        self.restore_probe_state(&saved);
        self.record_uncast(line, tokens, "uncast-refused", removed);
        None
    }

    /// Rule 11w's statement fallback (T7, T8) over the uncast statement:
    /// the callee's declared tail, the promoted type of every trailing actual
    /// read from the original statement's Clang node, and the classifier's
    /// widening over the uncast tokens.
    fn uncast_tail(
        &mut self,
        statement: &Value,
        synthetic: &[Token],
        line: usize,
    ) -> Option<Statement> {
        let LegacyInstruction::Unknown { description, .. } = self.classify_simple(synthetic) else {
            return None;
        };
        let callee = description
            .strip_prefix(TAIL_PREFIX)?
            .strip_suffix(TAIL_SUFFIX)?
            .to_owned();
        if !self.variadic_tails.contains(&callee) {
            return None;
        }
        let named = self.contracts.contract(&callee)?.parameters.len();
        let call = statement_call(statement, &callee)?;
        let promoted = children(call).get(1 + named..).is_some_and(|tail| {
            tail.iter()
                .all(crate::variadic_tail::promoted_scalar_or_pointer)
        });
        if !promoted {
            return None;
        }
        // Rule 12g's Clang readings of the original trailing arguments, for
        // the positions this hook did not uncast (a cast position's reading
        // refuses, and the uncast name is read by T8 instead).
        let borrowed = self.variadic_borrowed_tails.contains(&callee);
        let readings = self.tail_readings(call, named, borrowed);
        self.variadic_tail_widening.set(true);
        *self.variadic_tail_readings.borrow_mut() = Some(readings);
        let widened = self.classify_simple(synthetic);
        *self.variadic_tail_readings.borrow_mut() = None;
        self.variadic_tail_widening.set(false);
        if !matches!(widened, LegacyInstruction::ContractCall { .. }) {
            return None;
        }
        let synthetic_texts = texts(synthetic);
        let (call_index, _) = super::find_call(&synthetic_texts)?;
        let spans = super::call_argument_spans(&synthetic_texts, call_index)?;
        let borrowed_tail = self.variadic_borrowed_tails.contains(&callee);
        let addresses = spans
            .iter()
            .skip(named)
            .filter_map(|&(start, end)| {
                match crate::variadic_tail::widened_actual(
                    &synthetic_texts[start..end],
                    &self.typed_types,
                    &|name| self.descriptor_names.contains(name),
                    &self.protected_formals,
                    borrowed_tail,
                ) {
                    Some(crate::variadic_tail::WidenedTail::ScalarAddress(name)) => Some(name),
                    _ => None,
                }
            })
            .collect::<Vec<_>>();
        let mut block = vec![Statement::Instruction(widened, line)];
        block.extend(addresses.into_iter().map(|destination| {
            Statement::Instruction(LegacyInstruction::ForgetScalar { destination }, line)
        }));
        Some(Statement::Block(block))
    }
}

#[cfg(test)]
mod place_view_tests {
    #[test]
    fn the_decision_vectors_are_the_rust_decisions() {
        use crate::typed_actual_cast_sizeof::{
            ActualPosition, CastClass, CastPointee, PointerCastActualInput,
        };
        for (class, pointee, qualified, actual, member, removed) in super::PLACE_VIEW_VECTORS {
            let cast_class = match *class {
                "byteView" => CastClass::ByteView,
                "typedView" => CastClass::TypedView,
                "punnedView" => CastClass::PunnedView,
                "qualifier" => CastClass::Qualifier,
                "scalar" => CastClass::Scalar,
                other => panic!("unknown class `{other}`"),
            };
            let pointee = match *pointee {
                "byte" => CastPointee::Byte,
                "scalar" => CastPointee::Scalar,
                "taggedStruct" => CastPointee::TaggedStruct,
                "other" => CastPointee::Other,
                other => panic!("unknown pointee `{other}`"),
            };
            let cast = PointerCastActualInput {
                position: ActualPosition::Borrowed,
                cast_class,
                volatile_or_atomic_result: *qualified,
                pointee,
            };
            assert_eq!(
                super::place_view_removed(cast, *actual, *member),
                *removed,
                "{class} {pointee:?} {qualified} {actual} {member}"
            );
        }
        assert_eq!(super::PLACE_VIEW_VECTORS.len(), 11);
    }
}

#[cfg(test)]
mod uncast_later_lowerings_tests {
    use crate::cast_semantics::{ConversionClass, Position};
    use crate::decision_vectors;

    fn parse_position(name: &str) -> Vec<Position> {
        match name {
            "callActual" => vec![Position::CallActual],
            "variadicTail" => vec![Position::VariadicTail],
            // Every other position reads as Lean's `other`.
            "other" => vec![
                Position::MemberRoot,
                Position::Dereference,
                Position::SubscriptBase,
                Position::PointerStep,
                Position::Callee,
                Position::Return,
                Position::Condition,
                Position::Initializer,
                Position::AssignmentValue,
                Position::AssignmentDestination,
                Position::TypeQueryOperand,
                Position::Statement,
                Position::Operand,
            ],
            other => panic!("unknown CastPos `{other}`"),
        }
    }

    fn parse_class(name: &str) -> ConversionClass {
        match name {
            "byteView" => ConversionClass::ByteView,
            "typedView" => ConversionClass::TypedView,
            "punnedView" => ConversionClass::PunnedView,
            "qualifier" => ConversionClass::Qualifier,
            "functionPointer" => ConversionClass::FunctionPointer,
            "scalar" => ConversionClass::Scalar,
            "pointerToInteger" => ConversionClass::PointerToInteger,
            "integerToPointer" => ConversionClass::IntegerToPointer,
            "unlisted" => ConversionClass::Unlisted,
            other => panic!("unknown ConvClass `{other}`"),
        }
    }

    /// Card FQ-70: the single-source vectors
    /// `QCore.Vectors.UncastLaterLoweringsVectors` is generated from, run
    /// against the decisions the hooks call.
    #[test]
    fn fq70_uncast_later_lowerings_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/uncast_later_lowerings.vectors.json"
        ));
        let mut harness = vf.harness();
        let hides = harness.assert_table(
            "hides_a_place",
            |row| {
                let answers = parse_position(row.str("position"))
                    .into_iter()
                    .map(|position| {
                        super::hides_a_place_decision(
                            position,
                            parse_class(row.str("class")),
                            row.bool("qualified"),
                            row.bool("chain_views"),
                            row.bool("place"),
                        )
                    })
                    .collect::<Vec<_>>();
                assert!(answers.windows(2).all(|pair| pair[0] == pair[1]));
                answers[0]
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(hides.len(), 80);
        let keeps = harness.assert_table(
            "later_keeps",
            |row| {
                super::later_route_keeps(
                    row.bool("uncast_route"),
                    row.bool("admitted"),
                    row.bool("hides"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(keeps.len(), 8);
        let read = harness.assert_table(
            "read_later",
            |row| {
                let answers = parse_position(row.str("position"))
                    .into_iter()
                    .map(|position| {
                        super::read_by_later_routes_decision(
                            position,
                            row.bool("chained"),
                            row.bool("member_chain"),
                            row.bool("cast_place_reads"),
                        )
                    })
                    .collect::<Vec<_>>();
                assert!(answers.windows(2).all(|pair| pair[0] == pair[1]));
                answers[0]
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(read.len(), 24);
        let return_keeps = harness.assert_table(
            "return_fallback_keeps",
            |row| super::return_fallback_keeps(row.bool("admitted"), row.bool("hides")),
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(return_keeps.len(), 4);
        let removable_at_pos = harness.assert_table(
            "removable_name_view_at_pos",
            |row| {
                super::removable_name_view_at_pos(
                    row.bool("call_actual"),
                    row.bool("actual_admitted"),
                    row.bool("value_position"),
                    parse_class(row.str("class")),
                    row.bool("qualified"),
                    row.bool("chain_views"),
                    row.bool("plain_name"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(removable_at_pos.len(), 28);
        let plain_actual_keeps = harness.assert_table(
            "plain_name_actual_view_keeps",
            |row| {
                super::plain_name_actual_view_keeps(
                    row.bool("call_actual"),
                    row.bool("plain_name_view"),
                    row.bool("actual_admitted"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(plain_actual_keeps.len(), 8);
        let first_no_node_keeps = harness.assert_table(
            "first_classification_no_node_keeps",
            |row| {
                super::first_classification_no_node_keeps(
                    row.bool("admitted"),
                    row.bool("has_unique_node"),
                    row.bool("actual_pointer_cast"),
                    row.bool("cast_place_reads"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(first_no_node_keeps.len(), 16);
        let typedef_views = harness.assert_table(
            "typedef_view_admitted",
            |row| {
                crate::typedef_view_pointee::vector_admitted(
                    (row.str("first"), row.bool("first_hidden")),
                    (row.str("second"), row.bool("second_hidden")),
                    row.bool("tag_declared"),
                )
            },
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(typedef_views.len(), 80);
        harness.finish();
    }

    fn lex(texts: &[&str]) -> Vec<crate::legacy_c::Token> {
        texts
            .iter()
            .enumerate()
            .map(|(offset, text)| crate::legacy_c::Token {
                text: (*text).to_owned(),
                line: 1,
                offset: Some(offset),
                separated_sign: false,
            })
            .collect()
    }

    #[test]
    fn fq70_actual_pointer_cast_reading_unit_cases() {
        // Negative cases: pointer casts that `cast_place` does not read as a plain name.
        for texts in [
            &[
                "cg_pair", "(", "(", "char", "*", "volatile", ")", "t", ",", "1", ")",
            ][..],
            &[
                "cg_pair", "(", "(", "char", "*", "_Atomic", ")", "t", ",", "1", ")",
            ][..],
            &[
                "cg_pair", "(", "(", "char", "*", ")", "(", "void", "*", ")", "t", ",", "1", ")",
            ][..],
            &[
                "cg_pair", "(", "(", "char", "*", ")", "(", "(", "void", "*", ")", "t", ")", ",",
                "1", ")",
            ][..],
            &[
                "cg_pair", "(", "(", "void", "*", ")", "r", "-", ">", "t", ",", "1", ")",
            ][..],
            &[
                "cg_pair", "(", "(", "void", "*", ")", "t", ",", "(", "char", "*", "volatile", ")",
                "u", ")",
            ][..],
            // Unparseable call with a pointer cast fails closed.
            &["(", "char", "*", "const", ")", "t"][..],
        ] {
            let tokens = lex(texts);
            let (actual_cast, cast_reads) = super::actual_pointer_cast_reading(&tokens, texts);
            assert!(
                !super::first_classification_no_node_keeps(true, false, actual_cast, cast_reads),
                "expected refusal for {texts:?}, got ({actual_cast}, {cast_reads})"
            );
        }

        // Positive cases: readable single cast (including non-volatile/non-atomic
        // qualified pointer casts) or no cast in actuals.
        for texts in [
            &["cg_pair", "(", "(", "void", "*", ")", "t", ",", "1", ")"][..],
            &[
                "cg_pair", "(", "(", "char", "*", "const", ")", "t", ",", "1", ")",
            ][..],
            &[
                "cg_pair", "(", "(", "char", "*", "restrict", ")", "t", ",", "1", ")",
            ][..],
            &[
                "cg_pair", "(", "(", "void", "*", ")", "t", ",", "(", "char", "*", "const", ")",
                "u", ")",
            ][..],
            &["cg_pair", "(", "t", ",", "1", ")"][..],
            &[
                "void", "*", "p", "=", "(", "void", "*", ")", "q_alloc", "(", ")",
            ][..],
        ] {
            let tokens = lex(texts);
            let (actual_cast, cast_reads) = super::actual_pointer_cast_reading(&tokens, texts);
            assert!(
                super::first_classification_no_node_keeps(true, false, actual_cast, cast_reads),
                "expected keep for {texts:?}, got ({actual_cast}, {cast_reads})"
            );
        }
    }
}
