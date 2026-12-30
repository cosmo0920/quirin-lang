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

//! Card **SCALAR-POINTEE-COMBINED** (gateway rule 5f amended): the premise
//! that a record owns what its members point to.
//!
//! `free(o->a); free(o->b); free(o);` is an ordinary destructor. Nothing in it
//! shows that `o->a`, `o->b` and `*o` are three objects, and a `char *` may
//! denote any of them (C11 6.5p7). The reading that relates them refuses every
//! destructor of a record with two owned buffers, so the rule takes the
//! ownership as a premise instead, [`PREMISE`], and every row that rests on it
//! lists it (`QCore.MayAlias.OwnedMembers`).
//!
//! The premise is about one record and the members reached from it. It is asked
//! only of a pair with a scalar class, and only where
//!
//! * the released place and the read are both plain member paths (`o->a`,
//!   `o->in.a`, `o->child->a`) from one automatic name declared once, whose
//!   address is never taken when it is a pointer;
//! * the released path has a member, and the read is not at or under it: one
//!   member released twice stays related;
//! * no member on either path belongs to a union, whose members are one place;
//! * nothing the body does breaks the premise on the way ([`Write`]): a pointer
//!   that is neither null nor a new object stored to a member on the path, a
//!   whole record written, a pointer stored through a pointer, or the address of
//!   a pointer member taken, here or in a callee this unit defines, before the
//!   path is followed; and the name not bound again between the two.
//!
//! So two formals, a formal and a member of another record, a name that copied
//! a member, and an array's elements stay related.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{ResourceContracts, ResourceParameterMode};
use serde_json::Value;

use super::scalar_pair_route::{Objects, Written, written};
use super::source_record_reads::{is_arithmetic, reached, type_of};
use super::{LegacyCfg, LegacyNodeId};
use crate::aggregate_value::AggregateFacts;
use crate::typed_access_path::{StatementIndex, offset};
use crate::typed_c_ast::{children, kind};

/// The premise a row resting on this reading lists among its assumptions.
pub(crate) const PREMISE: &str = "P-OWNED-MEMBERS: a record owns what its members point to: \
    each member, however deep, points to an object of its own, and none of them is the record";

/// The rule the premise is carried under.
pub(crate) const RULE: &str = "5f";

/// One member selection.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    member: String,
    /// `->`: a pointer is followed.
    arrow: bool,
    /// Clang's id of the field.
    field: String,
}

/// `ROOT(->MEMBER|.MEMBER)*`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MemberPath {
    pub(super) root: String,
    steps: Vec<Step>,
}

/// `node` without parentheses and the conversions that change no pointer.
fn plain(mut node: &Value) -> &Value {
    while matches!(
        kind(node),
        "ParenExpr" | "ConstantExpr" | "ImplicitCastExpr"
    ) {
        let Some(inner) = children(node).first() else {
            break;
        };
        node = inner;
    }
    node
}

fn past_casts(mut node: &Value) -> &Value {
    while matches!(
        kind(node),
        "ParenExpr" | "ConstantExpr" | "ImplicitCastExpr" | "CStyleCastExpr"
    ) {
        let Some(inner) = children(node).last() else {
            break;
        };
        node = inner;
    }
    node
}

impl MemberPath {
    /// The path whose value `node` is, past its outer casts.
    pub(super) fn of(node: &Value) -> Option<Self> {
        let mut node = past_casts(node);
        let mut steps = Vec::new();
        loop {
            match kind(node) {
                "DeclRefExpr" => {
                    let decl = &node["referencedDecl"];
                    if !matches!(decl["kind"].as_str(), Some("VarDecl" | "ParmVarDecl")) {
                        return None;
                    }
                    steps.reverse();
                    return Some(Self {
                        root: decl["name"].as_str()?.to_owned(),
                        steps,
                    });
                }
                "MemberExpr" => {
                    steps.push(Step {
                        member: node["name"].as_str().unwrap_or_default().to_owned(),
                        arrow: node["isArrow"].as_bool() == Some(true),
                        field: node["referencedMemberDecl"].as_str()?.to_owned(),
                    });
                    node = plain(children(node).first()?);
                }
                _ => return None,
            }
        }
    }

    /// Whether `self` is `other` or goes through what `other` points to.
    fn at_or_under(&self, other: &Self) -> bool {
        self.root == other.root
            && self.steps.len() >= other.steps.len()
            && self
                .steps
                .iter()
                .zip(&other.steps)
                .all(|(one, step)| one.member == step.member)
    }

    /// Whether the premise tells the object at `self` from the one a release of
    /// the member at `released` releases. A release of the root itself is of
    /// everything at or under it.
    fn another_member_than(&self, released: &Self) -> bool {
        released.root == self.root && !self.at_or_under(released)
    }

    fn in_a_union(&self, aggregates: &AggregateFacts) -> bool {
        self.steps
            .iter()
            .any(|step| step.member.is_empty() || aggregates.in_a_union(&step.field))
    }

    /// The root is itself the record: `v.a`.
    fn of_a_variable(&self) -> bool {
        self.steps.first().is_some_and(|step| !step.arrow)
    }
}

/// The argument of a call: a path, or the address of the place at one.
#[derive(Clone, Debug)]
pub(super) struct Operand {
    path: MemberPath,
    address: bool,
}

impl Operand {
    pub(super) fn of(argument: &Value) -> Option<Self> {
        let node = past_casts(argument);
        let address = kind(node) == "UnaryOperator" && node["opcode"].as_str() == Some("&");
        let place = if address {
            plain(children(node).first()?)
        } else {
            node
        };
        Some(Self {
            path: MemberPath::of(place)?,
            address,
        })
    }

    /// What the callee reaches from it by `steps`: `(&o->in)->a` is `o->in.a`.
    fn followed(&self, steps: &[Step]) -> Option<MemberPath> {
        let mut path = self.path.clone();
        let mut steps = steps.to_vec();
        if self.address {
            steps.first_mut().filter(|step| step.arrow)?.arrow = false;
        }
        path.steps.extend(steps);
        Some(path)
    }
}

/// What one write may change.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Target {
    /// Any member of this name, of whatever record.
    Member(String),
    /// The variable.
    Name(String),
    /// Any member of any record.
    Any,
}

impl Target {
    /// Whether the write may change a pointer that `path` follows after its
    /// root.
    fn changes(&self, path: &MemberPath) -> bool {
        match self {
            Self::Any => !path.steps.is_empty(),
            Self::Member(name) => path.steps.iter().any(|step| step.member == *name),
            Self::Name(name) => path.of_a_variable() && path.root == *name,
        }
    }
}

/// A write of the body that may leave a record not owning what its members
/// point to, or bind a name.
#[derive(Clone, Debug)]
struct Write {
    target: Target,
    lines: (usize, usize),
    span: (usize, usize),
    /// The call that makes it, by its place.
    call: Option<usize>,
}

fn is_pointer(node: &Value) -> bool {
    type_of(node).contains('*')
}

/// Whether `node` is of a type that holds no pointer. A `volatile` scalar is
/// of no class the unit's types give.
fn holds_no_pointer(aggregates: &AggregateFacts, node: &Value) -> bool {
    is_arithmetic(type_of(node)) || !aggregates.class_of(node).may_hold_identity()
}

fn owned(value: &Value, contracts: &ResourceContracts) -> bool {
    matches!(written(value, contracts), Written::Null | Written::Acquired)
}

/// Whether an initializer gives every pointer member null or a new object.
fn owned_initializer(
    aggregates: &AggregateFacts,
    value: &Value,
    contracts: &ResourceContracts,
) -> bool {
    match kind(value) {
        "ImplicitValueInitExpr" => true,
        "InitListExpr" => children(value)
            .iter()
            .all(|one| owned_initializer(aggregates, one, contracts)),
        _ => holds_no_pointer(aggregates, value) || (is_pointer(value) && owned(value, contracts)),
    }
}

/// A call: the callee's name, its lines and its extent.
type Call = (String, (usize, usize), (usize, usize));

struct Scan<'a> {
    index: &'a StatementIndex,
    contracts: &'a ResourceContracts,
    writes: Vec<Write>,
    /// The callees by name, with the call's extent.
    calls: Vec<Call>,
    /// The members a new object is stored to.
    filled: BTreeSet<String>,
    /// The body has a loop or a label, so a later place can run first.
    again: bool,
}

impl Scan<'_> {
    fn span(node: &Value) -> (usize, usize) {
        let start = offset(&node["range"]["begin"]).unwrap_or(0);
        let end = offset(&node["range"]["end"])
            .and_then(|end| end.checked_add(node["range"]["end"]["tokLen"].as_u64()? as usize))
            .unwrap_or(usize::MAX);
        (start, end)
    }

    fn lines(&self, node: &Value) -> (usize, usize) {
        let first = self.index.node_line(node).unwrap_or(0);
        let last = self.index.node_end_line(node).unwrap_or(first).max(first);
        (first, last)
    }

    fn add(&mut self, node: &Value, target: Target) {
        self.writes.push(Write {
            target,
            lines: self.lines(node),
            span: Self::span(node),
            call: None,
        });
    }

    /// `place` receives a value; `kept`: null or a new object.
    fn store(&mut self, node: &Value, place: &Value, kept: bool) {
        let place = plain(place);
        if kind(place) == "DeclRefExpr" {
            if let Some(name) = place["referencedDecl"]["name"].as_str() {
                self.add(node, Target::Name(name.to_owned()));
            }
            return;
        }
        if holds_no_pointer(&self.index.aggregates, place) || (is_pointer(place) && kept) {
            return;
        }
        let target = match place["name"].as_str() {
            Some(name) if kind(place) == "MemberExpr" && is_pointer(place) => {
                Target::Member(name.to_owned())
            }
            _ => Target::Any,
        };
        self.add(node, target);
    }

    fn node(&mut self, node: &Value) {
        let inner = children(node);
        match kind(node) {
            "WhileStmt" | "DoStmt" | "ForStmt" | "LabelStmt" => self.again = true,
            "VarDecl" if !node["init"].is_null() => {
                let kept = inner.last().is_some_and(|value| {
                    kind(value) == "InitListExpr"
                        && owned_initializer(&self.index.aggregates, value, self.contracts)
                });
                if !kept && let Some(name) = node["name"].as_str() {
                    self.add(node, Target::Name(name.to_owned()));
                }
            }
            "BinaryOperator" if node["opcode"].as_str() == Some("=") => {
                if let [place, value] = inner {
                    let kept = owned(value, self.contracts);
                    let target = plain(place);
                    if written(value, self.contracts) == Written::Acquired
                        && kind(target) == "MemberExpr"
                        && let Some(name) = target["name"].as_str()
                    {
                        self.filled.insert(name.to_owned());
                    }
                    self.store(node, place, kept);
                }
            }
            "CompoundAssignOperator" => {
                if let Some(place) = inner.first() {
                    self.store(node, place, false);
                }
            }
            "UnaryOperator" => {
                if let Some(place) = inner.first() {
                    match node["opcode"].as_str() {
                        Some("++" | "--") => self.store(node, place, false),
                        // Whoever holds the address may store through it.
                        Some("&")
                            if is_pointer(plain(place)) && kind(plain(place)) != "DeclRefExpr" =>
                        {
                            self.store(node, place, false);
                        }
                        _ => {}
                    }
                }
            }
            "GCCAsmStmt" | "MSAsmStmt" => self.add(node, Target::Any),
            "CallExpr" => return self.call(node),
            _ => {}
        }
        for child in inner {
            self.node(child);
        }
    }

    fn call(&mut self, node: &Value) {
        let Some((callee, arguments)) = children(node).split_first() else {
            return;
        };
        self.node(callee);
        let name = past_casts(callee)["referencedDecl"]["name"]
            .as_str()
            .unwrap_or_default();
        self.calls
            .push((name.to_owned(), self.lines(node), Self::span(node)));
        let contract = self.contracts.contract(name).cloned();
        for (at, argument) in arguments.iter().enumerate() {
            let value = past_casts(argument);
            let address = (kind(value) == "UnaryOperator" && value["opcode"].as_str() == Some("&"))
                .then(|| children(value).first())
                .flatten();
            if let Some(contract) = &contract {
                // `x_create(&o->m)` stores a new object there.
                if matches!(
                    contract.parameters.get(at),
                    Some(ResourceParameterMode::Out { .. })
                ) && let Some(place) = address
                {
                    for child in children(plain(place)) {
                        self.node(child);
                    }
                    continue;
                }
                // `memcpy(o, …)` writes a whole record.
                if contract.confined_writes.contains(&at) || contract.written.contains(&at) {
                    self.filled(node, value, address);
                }
            }
            self.node(argument);
        }
    }

    /// `call` writes the object that `value` points to.
    fn filled(&mut self, call: &Value, value: &Value, address: Option<&Value>) {
        if let Some(place) = address.map(plain) {
            if kind(place) == "DeclRefExpr" {
                if let Some(name) = place["referencedDecl"]["name"].as_str() {
                    self.add(call, Target::Name(name.to_owned()));
                }
            } else if !holds_no_pointer(&self.index.aggregates, place) {
                self.add(call, Target::Any);
            }
            return;
        }
        let ty = type_of(value);
        let pointee = ty
            .rsplit_once(['*', '['])
            .map_or(ty, |(pointee, _)| pointee);
        if !is_arithmetic(pointee) {
            self.add(call, Target::Any);
        }
    }
}

/// The body of `index`, read once.
struct Body {
    writes: Vec<Write>,
    filled: BTreeSet<String>,
    calls: Vec<Call>,
    again: bool,
}

fn body(index: &StatementIndex, contracts: &ResourceContracts) -> Body {
    let mut scan = Scan {
        index,
        contracts,
        writes: Vec::new(),
        calls: Vec::new(),
        filled: BTreeSet::new(),
        again: false,
    };
    for child in children(&index.function) {
        if kind(child) == "CompoundStmt" {
            scan.node(child);
        }
    }
    Body {
        writes: scan.writes,
        filled: scan.filled,
        calls: scan.calls,
        again: scan.again,
    }
}

/// What a run of `callee` may write of the records it does not own, whichever
/// functions of the unit it calls. A callee without a body here keeps the
/// premise: it is stated of every record, whoever filled it.
fn written_by(
    callee: &str,
    contracts: &ResourceContracts,
    bodies: &mut BTreeMap<String, (BTreeSet<Target>, Vec<String>)>,
) -> BTreeSet<Target> {
    let mut seen = BTreeSet::new();
    let mut work = vec![callee.to_owned()];
    let mut targets = BTreeSet::new();
    while let Some(name) = work.pop() {
        if name.is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        let (own, calls) = bodies.entry(name.clone()).or_insert_with(|| {
            let Some(index) = StatementIndex::read(&name) else {
                let hidden = contracts.member_effect(&name).is_some();
                return (
                    hidden.then_some(Target::Any).into_iter().collect(),
                    Vec::new(),
                );
            };
            let read = body(&index, contracts);
            let own = read
                .writes
                .into_iter()
                .map(|write| write.target)
                .filter(|target| !matches!(target, Target::Name(_)))
                .collect();
            (own, read.calls.into_iter().map(|(name, ..)| name).collect())
        });
        targets.extend(own.iter().cloned());
        work.extend(calls.iter().cloned());
    }
    targets
}

/// Every write of `index`'s body, those of its callees at their calls.
fn all_writes(index: &StatementIndex, contracts: &ResourceContracts) -> Body {
    let mut read = body(index, contracts);
    let mut bodies = BTreeMap::new();
    for (name, lines, span) in &read.calls {
        for target in written_by(name, contracts, &mut bodies) {
            read.writes.push(Write {
                target,
                lines: *lines,
                span: *span,
                call: Some(span.0),
            });
        }
    }
    read
}

/// A write, the nodes it stands at and those it reaches.
type PlacedWrite = (Write, BTreeSet<LegacyNodeId>, BTreeSet<LegacyNodeId>);

/// The premise in one body.
pub(super) struct OwnedMembers<'a> {
    index: &'a StatementIndex,
    contracts: &'a ResourceContracts,
    objects: &'a Objects,
    writes: OnceCell<Vec<PlacedWrite>>,
}

/// One place as a callee or this body releases it.
pub(super) struct Release<'a> {
    pub(super) path: Option<&'a MemberPath>,
    pub(super) nodes: &'a BTreeSet<LegacyNodeId>,
    pub(super) call: usize,
}

impl<'a> OwnedMembers<'a> {
    pub(super) fn read(
        index: &'a StatementIndex,
        contracts: &'a ResourceContracts,
        objects: &'a Objects,
    ) -> Self {
        Self {
            index,
            contracts,
            objects,
            writes: OnceCell::new(),
        }
    }

    fn writes(&self, cfg: &LegacyCfg) -> &[PlacedWrite] {
        self.writes.get_or_init(|| {
            all_writes(self.index, self.contracts)
                .writes
                .into_iter()
                .map(|write| {
                    let nodes = nodes_on(cfg, write.lines);
                    let onward = reached(cfg, nodes.iter().copied(), &|_, _| false);
                    (write, nodes, onward)
                })
                .collect()
        })
    }

    /// `QCore.MayAlias.ownedMembersDischarge`: whether the premise tells the
    /// object of the read at `path` from what `releases` release.
    pub(super) fn tells_apart(
        &self,
        cfg: &LegacyCfg,
        path: &MemberPath,
        nodes: &BTreeSet<LegacyNodeId>,
        releases: &[Release<'_>],
    ) -> bool {
        let aggregates = &self.index.aggregates;
        !path.in_a_union(aggregates)
            && releases.iter().all(|release| {
                release.path.is_some_and(|released| {
                    let root = if released.of_a_variable() {
                        &self.objects.single
                    } else {
                        &self.objects.steady
                    };
                    path.another_member_than(released)
                        && root.contains(&path.root)
                        && !released.in_a_union(aggregates)
                        && self.undisturbed(cfg, path, nodes, released, release)
                })
            })
    }

    fn undisturbed(
        &self,
        cfg: &LegacyCfg,
        path: &MemberPath,
        nodes: &BTreeSet<LegacyNodeId>,
        released: &MemberPath,
        release: &Release<'_>,
    ) -> bool {
        let next = || {
            release
                .nodes
                .iter()
                .flat_map(|&id| cfg.nodes[id].successors.iter().copied())
        };
        let after = reached(cfg, next(), &|_, _| false);
        let again = !after.is_disjoint(release.nodes);
        self.writes(cfg).iter().all(|(write, at, onward)| {
            // What the releasing callee writes itself is judged in its body.
            let own = write.call == Some(release.call) && !again;
            let before_release =
                write.target.changes(released) && !own && !onward.is_disjoint(release.nodes);
            let before_read = write.target.changes(path) && !onward.is_disjoint(nodes);
            let rebound = write.target == Target::Name(path.root.clone())
                && (!at.is_disjoint(&after) || !at.is_disjoint(release.nodes))
                && !onward.is_disjoint(nodes);
            !(before_release || before_read || rebound)
        })
    }
}

/// The nodes on `lines`; all of them when none is.
pub(super) fn nodes_on(cfg: &LegacyCfg, lines: (usize, usize)) -> BTreeSet<LegacyNodeId> {
    let found = cfg
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.line != 0 && lines.0 <= node.line && node.line <= lines.1)
        .map(|(id, _)| id)
        .collect::<BTreeSet<_>>();
    if found.is_empty() {
        (0..cfg.nodes.len()).collect()
    } else {
        found
    }
}

/// What a callee's body says of the places it releases: whether each is a path
/// from a formal, or a member it filled of a record it made.
pub(super) struct CalleeBody {
    index: StatementIndex,
    contracts: ResourceContracts,
    facts: OnceCell<CalleeFacts>,
}

struct CalleeFacts {
    /// The automatic formals no statement writes, by position.
    formals: BTreeMap<String, usize>,
    read: Body,
    objects: Objects,
}

/// A path from the formal at this position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FromFormal {
    formal: usize,
    steps: Vec<Step>,
}

impl FromFormal {
    /// The path in the caller of `arguments`.
    pub(super) fn at(&self, operand: impl Fn(usize) -> Option<Operand>) -> Option<MemberPath> {
        operand(self.formal)?.followed(&self.steps)
    }
}

impl CalleeBody {
    pub(super) fn new(index: &StatementIndex, contracts: &ResourceContracts) -> Self {
        Self {
            index: index.clone(),
            contracts: contracts.clone(),
            facts: OnceCell::new(),
        }
    }

    pub(super) fn span(node: &Value) -> (usize, usize) {
        Scan::span(node)
    }

    fn facts(&self) -> &CalleeFacts {
        self.facts.get_or_init(|| {
            let function = &self.index.function;
            let read = all_writes(&self.index, &self.contracts);
            let objects = Objects::read(function, &self.contracts, BTreeSet::new());
            let formals = children(function)
                .iter()
                .filter(|child| kind(child) == "ParmVarDecl")
                .enumerate()
                .filter_map(|(at, formal)| Some((formal["name"].as_str()?.to_owned(), at)))
                .filter(|(name, _)| {
                    let written = |write: &Write| write.target == Target::Name(name.clone());
                    objects.steady.contains(name) && !read.writes.iter().any(written)
                })
                .collect();
            CalleeFacts {
                formals,
                read,
                objects,
            }
        })
    }

    /// `path`, followed at the call at `span`, from a formal, when the body has
    /// not broken the premise on it by then.
    pub(super) fn path_of_a_formal(
        &self,
        path: Option<MemberPath>,
        (start, end): (usize, usize),
    ) -> Option<FromFormal> {
        let path = path?;
        let CalleeFacts { formals, read, .. } = self.facts();
        let formal = *formals.get(&path.root)?;
        read.writes
            .iter()
            .filter(|write| write.target.changes(&path))
            .all(|write| !read.again && (write.span.0 >= end || write.call == Some(start)))
            .then_some(FromFormal {
                formal,
                steps: path.steps,
            })
    }

    /// Whether `path`, released by the statement before the release of its
    /// record, is a member of a record this body made, holding only what the
    /// body acquired for it and never copied: no object the caller knows.
    pub(super) fn is_own_member(&self, path: Option<&MemberPath>, releases_record: bool) -> bool {
        let Some(MemberPath { root, steps }) = path else {
            return false;
        };
        let [step] = steps.as_slice() else {
            return false;
        };
        if !releases_record || !step.arrow {
            return false;
        }
        let CalleeFacts { read, objects, .. } = self.facts();
        objects.is_acquired(root)
            && !objects.members_out.contains(root)
            && read.filled.contains(&step.member)
            && !read.writes.iter().any(|write| match &write.target {
                Target::Any => true,
                Target::Member(name) => *name == step.member,
                Target::Name(_) => false,
            })
    }
}

#[cfg(test)]
pub(crate) fn vector_owned(released: &str, read: &str) -> bool {
    let path = |text: &str| MemberPath {
        root: "o".to_owned(),
        steps: match text {
            "root" => vec![],
            "a" => vec!["a"],
            "b" => vec!["b"],
            "underA" => vec!["a", "b"],
            other => panic!("unknown path `{other}`"),
        }
        .into_iter()
        .map(|member| Step {
            member: member.to_owned(),
            arrow: true,
            field: member.to_owned(),
        })
        .collect(),
    };
    path(read).another_member_than(&path(released))
}
