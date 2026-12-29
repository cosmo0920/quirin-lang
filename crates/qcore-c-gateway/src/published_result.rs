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

//! Card **O00-CHUNK-BACKEND-CONSTRUCTORS** (gateway rule 126, contract
//! specification §C04.34): a call whose non-null result a parameter's member
//! also holds, and whose null result leaves that member invalid.
//!
//! `resource_result_published(P, TAG.FIELD, CLOSER, ...)` states that the
//! callee stores its new object into `P->FIELD` before it can fail. The call
//! `r = F(..., p, ...)` is admitted only where every path of the caller's own
//! body does one of two things:
//!
//! * the result is tested, and on the null edge `p` is released by a flat
//!   release before the path ends, with nothing before it that could read
//!   `p->FIELD`: only unlinks of other members of `p` and flat releases;
//! * the result is tested, and on the live edge the caller stores it into
//!   `p->FIELD` itself. From then on the member's custody is the caller's own
//!   store, which every other rule reads, and neither the result's name, the
//!   member nor a closer is used again.
//!
//! [`step`] is that decision over one path's events; [`undecided`] reads the
//! events from the caller's typed body. Every event the reader cannot place is
//! refused, and a refused call is `Unknown` ([`UNDECIDED`]): the rule accuses
//! nothing. The Lean model is `QCore.PublishedResult`; the tables are shared
//! through `tests/vectors/published_result.vectors.json`.
//!
//! Premises, stated and not proved: the declaration says what the callee does;
//! a function that borrows `p` and is not a named closer does not release the
//! object `p->FIELD` designates; no other thread reaches `p` during the body;
//! Clang's typed body is the body (trust boundary 28).

use std::collections::BTreeSet;

use qcore_schemas::contract::{ContainerEffect, ResourceFunctionContract, ResourceParameterMode};
use qcore_schemas::retained_by::PublishedResult;
use serde_json::Value;

use crate::elaboration::direct_callee;
use crate::typed_c_ast::{children, kind};

/// The stable reason key of a call this rule does not admit.
pub const UNDECIDED: &str = "published-result-undecided";

/// The releases that read nothing of the object they free.
const FLAT_RELEASES: [&str; 6] = [
    "free",
    "flb_free",
    "cfl_free",
    "mk_mem_free",
    "rd_free",
    "cio_mem_free",
];

/// Where one path stands with respect to the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
    /// The call has not run on this path.
    Before,
    /// The call has returned and its result is not yet tested.
    Untested,
    /// The result is null: the member is invalid.
    Failed,
    /// The result is live, and the member holds it too.
    Held,
    /// The caller stored the live result into the member itself.
    Settled,
    /// The parameter's object was released on the null edge.
    Gone,
}

/// What one step of a path does with the parameter `p`, the member and the
/// result `r`. A step that does none of these is no event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Event {
    /// `r = F(..., p, ...)`.
    Call,
    /// The edge on which `r` is null.
    TestNull,
    /// The edge on which `r` is not null.
    TestLive,
    /// `p->FIELD = r`.
    StoreBack,
    /// `p->FIELD = NULL`.
    ClearMember,
    /// Any other use of `p->FIELD`.
    ReadMember,
    /// Any other use of `r`.
    UseResult,
    /// A new value for the name `p`.
    RebindParent,
    /// `p`, or a pointer to another member, given to a declared function, or
    /// `p` returned.
    PassParent,
    /// The same, given to a function no declaration in force states.
    PassUnknown,
    /// Another member of `p` unlinked from its list.
    UnlinkOther,
    /// A flat release of anything but `p`, the member and the result.
    ReleaseOther,
    /// A flat release of `p`.
    ReleaseParent,
    /// `p` given to a named closer.
    Close,
    /// Any other call.
    OtherCall,
    /// The path leaves the function.
    Exit,
    /// `p` copied, its address or a member's address taken, or a use the
    /// reader does not place.
    Escape,
}

/// The phase after `event`; `None` refuses the call.
#[must_use]
pub const fn step(phase: Phase, event: Event) -> Option<Phase> {
    match (phase, event) {
        (_, Event::Escape | Event::Close | Event::ReadMember) => None,
        (Phase::Before, Event::Call) => Some(Phase::Untested),
        (Phase::Before, _) => Some(Phase::Before),
        (Phase::Untested, Event::TestNull) => Some(Phase::Failed),
        (Phase::Untested, Event::TestLive) => Some(Phase::Held),
        (Phase::Failed, Event::UnlinkOther | Event::ReleaseOther) => Some(Phase::Failed),
        (Phase::Failed, Event::ReleaseParent) => Some(Phase::Gone),
        (Phase::Held, Event::StoreBack) => Some(Phase::Settled),
        (
            Phase::Settled,
            Event::PassParent
            | Event::UnlinkOther
            | Event::ReleaseOther
            | Event::OtherCall
            | Event::Exit,
        ) => Some(Phase::Settled),
        (Phase::Gone, Event::OtherCall | Event::Exit) => Some(Phase::Gone),
        _ => None,
    }
}

/// Whether a whole path is admitted.
#[must_use]
pub fn admitted(path: &[Event]) -> bool {
    path.iter()
        .try_fold(Phase::Before, |phase, &event| step(phase, event))
        .is_some()
}

/// The refusal text of one call.
#[must_use]
pub fn undecided_description(callee: &str, published: &PublishedResult, reason: &str) -> String {
    format!(
        "call to `{callee}`: its result is also held by `{}.{}`, which a null result leaves \
         invalid: {reason} ({UNDECIDED})",
        published.tag, published.field
    )
}

/// What the reader needs of the environment.
pub trait Callees {
    /// The contract in force of a function a retained text declares.
    fn declared(&self, name: &str) -> Option<&ResourceFunctionContract>;
    /// Whether the function's declaration carries a published result.
    fn publishes(&self, name: &str) -> bool;
}

/// Why the calls of `callee` in `function`'s body are not admitted, or `None`
/// where every one of them is.
#[must_use]
pub fn undecided(
    function: &Value,
    callee: &str,
    published: &PublishedResult,
    callees: &dyn Callees,
) -> Option<String> {
    let Some(body) = children(function)
        .iter()
        .find(|child| kind(child) == "CompoundStmt")
    else {
        return Some("the function's typed body is not read".into());
    };
    if any(body, &|node| {
        matches!(
            kind(node),
            "GotoStmt" | "IndirectGotoStmt" | "LabelStmt" | "GCCAsmStmt" | "MSAsmStmt"
        )
    }) {
        return Some("the function has a jump or an assembly statement".into());
    }
    let mut locals = Vec::new();
    collect(body, &|node| kind(node) == "VarDecl", &mut locals);
    let mut calls = Vec::new();
    collect(
        body,
        &|node| kind(node) == "CallExpr" && callee_name(node) == Some(callee),
        &mut calls,
    );
    let mut bound = Vec::new();
    collect_bindings(body, callee, published.parameter, &mut bound);
    if calls.is_empty() || bound.len() != calls.len() {
        return Some(
            "a call does not assign its result to a local name in a statement of its own, or \
             does not name the parameter's object plainly"
                .into(),
        );
    }
    bound.sort_unstable();
    bound.dedup();
    for (parent, result) in bound {
        let own = |id: &str| {
            locals.iter().copied().find(|declaration| {
                declaration["id"].as_str() == Some(id)
                    && declaration["storageClass"].as_str().is_none()
                    && declaration["tls"].as_str().is_none()
                    && !type_of(declaration).contains("volatile")
            })
        };
        let Some(object) = own(parent) else {
            return Some("the parameter's object is not named by a local of this function".into());
        };
        if !names_record(object, &published.tag) {
            return Some(format!(
                "the parameter's object is not named by a `struct {} *`",
                published.tag
            ));
        }
        if own(result).is_none_or(|declaration| !type_of(declaration).ends_with('*')) {
            return Some("the result is not kept in a local pointer".into());
        }
        let reader = Reader {
            callee,
            published,
            callees,
            parent,
            result,
        };
        let start = BTreeSet::from([Phase::Before]);
        let outcome = reader
            .statement(body, start)
            .and_then(|phases| advance(&phases, Event::Exit));
        if let Err(reason) = outcome {
            return Some(reason);
        }
    }
    None
}

fn type_of(node: &Value) -> &str {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or("")
        .trim_end_matches("const")
        .trim_end()
}

fn names_record(declaration: &Value, tag: &str) -> bool {
    type_of(declaration) == format!("struct {tag} *")
}

fn any(node: &Value, wanted: &dyn Fn(&Value) -> bool) -> bool {
    wanted(node) || children(node).iter().any(|child| any(child, wanted))
}

fn collect<'a>(node: &'a Value, wanted: &dyn Fn(&Value) -> bool, found: &mut Vec<&'a Value>) {
    if wanted(node) {
        found.push(node);
    }
    for child in children(node) {
        collect(child, wanted, found);
    }
}

/// Through parentheses and every conversion.
fn strip(mut node: &Value) -> &Value {
    while matches!(
        kind(node),
        "ParenExpr" | "ImplicitCastExpr" | "CStyleCastExpr"
    ) {
        match children(node).first() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

fn callee_name(call: &Value) -> Option<&str> {
    children(call).first().and_then(direct_callee)
}

/// The object a plain name designates.
fn named(node: &Value) -> Option<&str> {
    let node = strip(node);
    (kind(node) == "DeclRefExpr")
        .then(|| node["referencedDecl"]["id"].as_str())
        .flatten()
}

/// `(p, r)` of `r = F(..., p, ...)` and of `T *r = F(..., p, ...)`.
fn binding<'a>(node: &'a Value, callee: &str, parameter: usize) -> Option<(&'a str, &'a str)> {
    let (result, value) = match (kind(node), children(node)) {
        ("BinaryOperator", [left, right]) if node["opcode"].as_str() == Some("=") => {
            (named(left)?, right)
        }
        ("VarDecl", [initializer]) => (node["id"].as_str()?, initializer),
        _ => return None,
    };
    let call = strip(value);
    if kind(call) != "CallExpr" || callee_name(call) != Some(callee) {
        return None;
    }
    Some((named(children(call).get(parameter + 1)?)?, result))
}

fn collect_bindings<'a>(
    node: &'a Value,
    callee: &str,
    parameter: usize,
    found: &mut Vec<(&'a str, &'a str)>,
) {
    found.extend(binding(node, callee, parameter));
    for child in children(node) {
        collect_bindings(child, callee, parameter, found);
    }
}

type Phases = BTreeSet<Phase>;

fn refusal(phase: Phase, event: Event) -> String {
    let at = match phase {
        Phase::Before => "before the call",
        Phase::Untested => "before the result is tested",
        Phase::Failed => "after a null result",
        Phase::Held => "before the live result is stored into the member",
        Phase::Settled => "after the live result is stored into the member",
        Phase::Gone => "after the object is released on the null edge",
    };
    let what = match event {
        Event::Call => "the function is called again",
        Event::TestNull | Event::TestLive => "the result is tested again",
        Event::StoreBack | Event::ClearMember => "the member is written",
        Event::ReadMember => "the member is used",
        Event::UseResult => "the result is used",
        Event::RebindParent => "the object's name is assigned",
        Event::PassParent => "the object leaves this function's hands",
        Event::PassUnknown => "the object is given to a function no declaration in force states",
        Event::UnlinkOther => "a member is unlinked",
        Event::ReleaseOther => "another object is released",
        Event::ReleaseParent => "the object is released",
        Event::Close => "the object is given to a function that releases the member's object",
        Event::OtherCall => "a function is called that could reach the object",
        Event::Exit => "the function is left",
        Event::Escape => "the object, its member or the result is copied or its address is taken",
    };
    format!("{at}, {what}")
}

fn advance(phases: &Phases, event: Event) -> Result<Phases, String> {
    phases
        .iter()
        .map(|&phase| step(phase, event).ok_or_else(|| refusal(phase, event)))
        .collect()
}

/// Events in no known order, or on paths not told apart: each must leave
/// every phase where it is.
fn unmoved(phases: Phases, events: &[Event]) -> Result<Phases, String> {
    for &phase in &phases {
        for &event in events {
            if step(phase, event) != Some(phase) {
                return Err(refusal(phase, event));
            }
        }
    }
    Ok(phases)
}

struct Reader<'a> {
    callee: &'a str,
    published: &'a PublishedResult,
    callees: &'a dyn Callees,
    parent: &'a str,
    result: &'a str,
}

/// `p->NAME`, by whether `NAME` is the member.
enum Place {
    Member,
    Other,
}

impl Reader<'_> {
    fn is_parent(&self, node: &Value) -> bool {
        named(node) == Some(self.parent)
    }

    fn is_result(&self, node: &Value) -> bool {
        named(node) == Some(self.result)
    }

    fn mentions(&self, node: &Value) -> bool {
        any(node, &|inner| {
            kind(inner) == "DeclRefExpr" && (self.is_parent(inner) || self.is_result(inner))
        })
    }

    /// A direct named member of `p`'s object.
    fn place(&self, node: &Value) -> Option<Place> {
        let node = strip(node);
        if kind(node) != "MemberExpr"
            || node["isArrow"].as_bool() != Some(true)
            || !self.is_parent(children(node).first()?)
        {
            return None;
        }
        match node["name"].as_str()? {
            "" => None,
            name if name == self.published.field => Some(Place::Member),
            _ => Some(Place::Other),
        }
    }

    /// `&p->NAME`.
    fn place_address(&self, node: &Value) -> Option<Place> {
        let node = strip(node);
        if kind(node) != "UnaryOperator" || node["opcode"].as_str() != Some("&") {
            return None;
        }
        self.place(children(node).first()?)
    }

    fn statement(&self, node: &Value, phases: Phases) -> Result<Phases, String> {
        if phases.is_empty() {
            return Ok(phases);
        }
        match kind(node) {
            "CompoundStmt" => children(node)
                .iter()
                .try_fold(phases, |phases, child| self.statement(child, phases)),
            "NullStmt" => Ok(phases),
            "DeclStmt" => children(node)
                .iter()
                .try_fold(phases, |phases, child| self.simple(child, phases)),
            "ReturnStmt" => {
                let mut events = Vec::new();
                self.returned(node, &mut events);
                let phases = unmoved(phases, &events)?;
                advance(&phases, Event::Exit)?;
                Ok(Phases::new())
            }
            "IfStmt"
                if node["hasInit"].as_bool() != Some(true)
                    && node["hasVar"].as_bool() != Some(true) =>
            {
                let parts = children(node);
                let [condition, then, rest @ ..] = parts else {
                    return Err("an unread `if` statement".into());
                };
                let (when_true, when_false) = match self.null_test(condition) {
                    Some(true) => (
                        advance(&phases, Event::TestNull)?,
                        advance(&phases, Event::TestLive)?,
                    ),
                    Some(false) => (
                        advance(&phases, Event::TestLive)?,
                        advance(&phases, Event::TestNull)?,
                    ),
                    None => {
                        let phases = self.simple(condition, phases)?;
                        (phases.clone(), phases)
                    }
                };
                let mut joined = self.statement(then, when_true)?;
                joined.extend(match rest {
                    [] => when_false,
                    [otherwise] => self.statement(otherwise, when_false)?,
                    _ => return Err("an unread `if` statement".into()),
                });
                Ok(joined)
            }
            text if text.ends_with("Stmt") => {
                let mut events = Vec::new();
                self.events(node, &mut events);
                unmoved(phases, &events)
            }
            _ => self.simple(node, phases),
        }
    }

    /// One expression statement, condition or declarator.
    fn simple(&self, node: &Value, phases: Phases) -> Result<Phases, String> {
        let node = crate::elaboration::strip_parens(node);
        if binding(node, self.callee, self.published.parameter) == Some((self.parent, self.result))
        {
            let call = strip(children(node).last().unwrap_or(node));
            let mut events = Vec::new();
            for (index, argument) in children(call).iter().skip(1).enumerate() {
                if index != self.published.parameter {
                    self.events(argument, &mut events);
                }
            }
            if !events.is_empty() {
                return Err(
                    "another argument of the call is itself a call or names the \
                            object or the result"
                        .into(),
                );
            }
            return advance(&phases, Event::Call);
        }
        if kind(node) == "BinaryOperator"
            && node["opcode"].as_str() == Some("=")
            && let [left, right] = children(node)
            && matches!(self.place(left), Some(Place::Member))
            && self.is_result(right)
        {
            return advance(&phases, Event::StoreBack);
        }
        let mut events = Vec::new();
        self.events(node, &mut events);
        if kind(node) == "CallExpr"
            && let [event] = events.as_slice()
        {
            return advance(&phases, *event);
        }
        unmoved(phases, &events)
    }

    /// Whether a condition is true exactly where the result is null
    /// (`Some(true)`) or exactly where it is not (`Some(false)`).
    fn null_test(&self, node: &Value) -> Option<bool> {
        let node = crate::elaboration::strip_parens(node);
        match (kind(node), node["opcode"].as_str(), children(node)) {
            ("UnaryOperator", Some("!"), [inner]) => self.null_test(inner).map(|null| !null),
            ("BinaryOperator", Some(operator @ ("==" | "!=")), [left, right]) => {
                let against_null = (self.is_pointer_result(left)
                    && crate::callback_member_closure::null_constant(right))
                    || (self.is_pointer_result(right)
                        && crate::callback_member_closure::null_constant(left));
                against_null.then_some(operator == "==")
            }
            _ => self.is_pointer_result(node).then_some(false),
        }
    }

    /// The result's own value: never one cast to a narrower integer.
    fn is_pointer_result(&self, node: &Value) -> bool {
        !any(node, &|inner| kind(inner) == "CStyleCastExpr") && self.is_result(node)
    }

    fn returned(&self, node: &Value, events: &mut Vec<Event>) {
        for value in children(node) {
            if self.is_parent(value) {
                events.push(Event::PassParent);
            } else {
                self.events(value, events);
            }
        }
    }

    /// Every event of a tree, in no order.
    fn events(&self, node: &Value, events: &mut Vec<Event>) {
        let parts = children(node);
        match (kind(node), node["opcode"].as_str(), parts) {
            // Not evaluated.
            ("UnaryExprOrTypeTraitExpr", ..) => return,
            ("DeclRefExpr", ..) => {
                if self.is_parent(node) {
                    events.push(Event::Escape);
                } else if self.is_result(node) {
                    events.push(Event::UseResult);
                }
                return;
            }
            ("MemberExpr", ..) => {
                // An array member decays to a pointer into the object.
                if node["type"]["qualType"]
                    .as_str()
                    .is_none_or(|ty| ty.contains('['))
                    && self.mentions(node)
                {
                    events.push(Event::Escape);
                    return;
                }
                match self.place(node) {
                    Some(Place::Member) => {
                        events.push(Event::ReadMember);
                        return;
                    }
                    Some(Place::Other) => return,
                    None => {}
                }
            }
            ("UnaryOperator", Some("&"), [inner]) if self.mentions(inner) => {
                events.push(Event::Escape);
                return;
            }
            ("UnaryOperator", Some("!"), [inner]) if self.is_parent(inner) => return,
            ("BinaryOperator", Some("==" | "!="), [left, right])
                if (self.is_parent(left)
                    && crate::callback_member_closure::null_constant(right))
                    || (self.is_parent(right)
                        && crate::callback_member_closure::null_constant(left)) =>
            {
                return;
            }
            ("BinaryOperator", Some("="), [left, right]) => {
                if self.is_parent(left) {
                    events.push(Event::RebindParent);
                    self.events(right, events);
                    return;
                }
                if matches!(self.place(left), Some(Place::Member))
                    && crate::callback_member_closure::null_constant(right)
                {
                    events.push(Event::ClearMember);
                    return;
                }
            }
            ("VarDecl", ..) => {
                if node["id"].as_str() == Some(self.parent) {
                    events.push(Event::RebindParent);
                }
                if node["id"].as_str() == Some(self.result) {
                    events.push(Event::UseResult);
                }
            }
            ("ReturnStmt", ..) => {
                self.returned(node, events);
                events.push(Event::Exit);
                return;
            }
            ("CallExpr", ..) => {
                self.call_events(node, events);
                return;
            }
            _ => {}
        }
        for part in parts {
            self.events(part, events);
        }
    }

    fn call_events(&self, call: &Value, events: &mut Vec<Event>) {
        let [designator, arguments @ ..] = children(call) else {
            events.push(Event::Escape);
            return;
        };
        let name = direct_callee(designator);
        let contract = name.and_then(|name| self.callees.declared(name));
        if let (Some(name), Some(contract), [argument]) = (name, contract, arguments) {
            if FLAT_RELEASES.contains(&name)
                && matches!(
                    contract.parameters.as_slice(),
                    [ResourceParameterMode::Released { .. }]
                )
            {
                if self.is_parent(argument) {
                    events.push(Event::ReleaseParent);
                } else {
                    self.events(argument, events);
                    events.push(Event::ReleaseOther);
                }
                return;
            }
            if contract.container_effects.get(&0) == Some(&ContainerEffect::Unpublished)
                && contract.parameters.as_slice() == [ResourceParameterMode::Borrowed]
                && matches!(self.place_address(argument), Some(Place::Other))
            {
                events.push(Event::UnlinkOther);
                return;
            }
        }
        if name.is_none() {
            self.events(designator, events);
        }
        for argument in arguments {
            let whole = self.is_parent(argument);
            let event = if whole && name.is_some_and(|name| self.callees.publishes(name)) {
                Some(Event::Escape)
            } else if whole
                && name
                    .is_some_and(|name| self.published.closers.iter().any(|closer| closer == name))
            {
                Some(Event::Close)
            } else if whole || matches!(self.place_address(argument), Some(Place::Other)) {
                Some(if contract.is_some() {
                    Event::PassParent
                } else {
                    Event::PassUnknown
                })
            } else {
                None
            };
            match event {
                Some(event) => events.push(event),
                None => self.events(argument, events),
            }
        }
        events.push(Event::OtherCall);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phase_of(text: &str) -> Phase {
        match text {
            "before" => Phase::Before,
            "untested" => Phase::Untested,
            "failed" => Phase::Failed,
            "held" => Phase::Held,
            "settled" => Phase::Settled,
            "gone" => Phase::Gone,
            other => panic!("unknown phase `{other}`"),
        }
    }

    fn event_of(text: &str) -> Event {
        match text {
            "call" => Event::Call,
            "testNull" => Event::TestNull,
            "testLive" => Event::TestLive,
            "storeBack" => Event::StoreBack,
            "clearMember" => Event::ClearMember,
            "readMember" => Event::ReadMember,
            "useResult" => Event::UseResult,
            "rebindParent" => Event::RebindParent,
            "passParent" => Event::PassParent,
            "passUnknown" => Event::PassUnknown,
            "unlinkOther" => Event::UnlinkOther,
            "releaseOther" => Event::ReleaseOther,
            "releaseParent" => Event::ReleaseParent,
            "close" => Event::Close,
            "otherCall" => Event::OtherCall,
            "exit" => Event::Exit,
            "escape" => Event::Escape,
            other => panic!("unknown event `{other}`"),
        }
    }

    /// Shared with `QCore.Vectors.PublishedResultVectors`: every phase
    /// against every event, and whole paths.
    #[test]
    fn decision_vectors_hold() {
        let file = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/published_result.vectors.json"
        ));
        let mut harness = file.harness();
        let steps = harness.assert_table(
            "step",
            |row| step(phase_of(row.str("phase")), event_of(row.str("event"))),
            |row| match row.expected_str() {
                "refused" => None,
                phase => Some(phase_of(phase)),
            },
        );
        assert_eq!(steps.len(), 6 * 17);
        let paths = harness.assert_table(
            "path",
            |row| {
                let path = row
                    .str_list("path")
                    .into_iter()
                    .map(event_of)
                    .collect::<Vec<_>>();
                admitted(&path)
            },
            |row| row.expected_bool(),
        );
        assert!(paths.len() >= 12);
        harness.finish();
    }
}
