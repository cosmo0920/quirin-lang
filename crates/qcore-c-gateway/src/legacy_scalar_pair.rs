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

//! Card **SCALAR-POINTEE-COMBINED** (gateway rule 5f amended): what shows that
//! a released object is not the one a scalar pointer denotes.
//!
//! Card MAY-ALIAS-SCALAR-POINTEE relates a read through a scalar pointer to
//! every release of a pointer that may denote the same object (C11 6.5p7).
//! `legacy_source_record_reads` asks here for the facts of the body that
//! discharge such a pair (`QCore.MayAlias.refusesPair`), beside provenance, an
//! inequality of the two names and MAY-ALIAS-RELEASED-HERE:
//!
//! * **live**: what the read goes through denotes only objects this body
//!   acquired and that are live there, or null. A release ends the life of its
//!   object, so it was no release of one of these. A name is read of the
//!   projection's binding ([`is_live`]), and an element `v[i]` of its
//!   collection's ranges;
//! * **older**: the read goes through a name that only ever holds what the
//!   caller passed, null, a string literal or the address of a variable, and
//!   the release through one that only ever holds null or the result of an
//!   acquisition this body makes ([`Objects`]). The first denotes an object
//!   that existed on entry or is no acquired one, the second one acquired
//!   since;
//! * **uncaptured**: the released name only ever holds null or such a result,
//!   and the body never copies it: it is tested, followed, returned, or lent to
//!   a call whose plain contract keeps nothing. No other pointer denotes its
//!   object, so a read that does not go through the name reads another one. So
//!   it is with a variable released in place (`k_regfree(&re)`) whose address
//!   and contents the body never copies.
//!
//! They rest on the premise the provenance discharge of the rule has had since
//! card C02-P-ALIAS: an acquisition returns an object distinct from every
//! object live when it runs. A call that takes one of its arguments over is no
//! such acquisition: it may return that argument. None is asked for a pair of
//! records, which keeps the answer it had. What a record's own members point to
//! is [`super::owned_members`]'s question.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceKind, ResourceParameterMode,
    ResourceReturnMode,
};
use serde_json::Value;

use super::source_record_reads::{SourceRead, is_arithmetic, mentioned};
use super::{AbstractState, LIVE, LegacyCfg, LegacyInstruction};
use crate::indexed_collection::{Collection, element_place, place_spelling};
use crate::may_alias::place_root;
use crate::typed_c_ast::{children, kind};

/// Whether `instruction` is the release `callee(place)` of a collection's
/// element.
pub(super) fn releases_element(instruction: &LegacyInstruction, callee: &str, place: &str) -> bool {
    matches!(instruction, LegacyInstruction::ElementRelease { base, index, callee: own, .. }
        if own == callee && place_spelling(base, &index.term()) == place)
}

/// One object a pointer may denote (`QCore.MayAlias.Target`).
struct Target {
    /// This body acquired it.
    own: bool,
    live: bool,
}

/// `QCore.MayAlias.liveDischarge`.
fn every_target_is_live(known: bool, targets: impl Iterator<Item = Target>) -> bool {
    let mut targets = targets.peekable();
    known && targets.peek().is_some() && targets.all(|target| target.own && target.live)
}

/// The **live** discharge: every object `read` may go through is one this body
/// acquired and is live in `state`. `not_new` are the sites of the caller and of
/// the calls whose result may be an argument they took.
pub(super) fn is_live(state: &AbstractState, not_new: &BTreeSet<usize>, read: &SourceRead) -> bool {
    let bound = |name: &str| {
        state.pointers.get(name).filter(|pointer| {
            let targets = pointer.targets.iter().map(|site| Target {
                own: super::is_new_site(not_new, *site),
                live: state.resources.get(site) == Some(&LIVE)
                    && !state.unresolved_effect_sites.contains(site),
            });
            every_target_is_live(!pointer.unknown, targets)
        })
    };
    if read.bound_name {
        return bound(&read.place).is_some();
    }
    // `v[i]` of an array this body acquired: its ranges hold only results of
    // acquisitions of this body (`LegacyInstruction::ElementStore`).
    let words = read
        .place
        .split_inclusive(['[', ']'])
        .flat_map(|word| match word.strip_suffix(['[', ']']) {
            Some(text) => [text, &word[text.len()..]],
            None => [word, ""],
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    let Some((base, index)) = element_place(&words) else {
        return false;
    };
    let owner = if let Some(site) = bound(&base)
        .filter(|pointer| pointer.targets.len() == 1)
        .and_then(|pointer| pointer.targets.first())
    {
        crate::indexed_collection::CollectionOwner::HeapSite(*site)
    } else {
        let auto = crate::indexed_collection::CollectionOwner::AutomaticArray(base);
        if state.collections.contains_key(&auto) {
            auto
        } else {
            return false;
        }
    };
    // No execution takes a vacuous edge, so the element is not read there.
    state.collection_vacuous
        || matches!(state.collections.get(&owner), Some(Collection::Known(ranges))
        if ranges.live_element_sites(&index.term(), state).is_some_and(|mut sites| {
            sites.all(|&site| super::is_new_site(not_new, site))
        }))
}

/// The **older** discharge: what the names of one body hold, whichever
/// statement runs.
#[derive(Debug, Default)]
pub(super) struct Objects {
    /// Names that only ever hold what the caller passed, null, a string
    /// literal or the address of a variable.
    older: BTreeSet<String>,
    /// Names and element places that only ever hold null or a result of an
    /// acquisition this body makes.
    acquired: BTreeSet<String>,
    /// What only ever denotes an object to which the body never copies a
    /// pointer: names and element places of `acquired`, and the addresses of
    /// variables.
    uncaptured: BTreeSet<String>,
    /// Names declared once, automatic.
    pub(super) single: BTreeSet<String>,
    /// Those whose address is never taken: only a write of the name changes
    /// them.
    pub(super) steady: BTreeSet<String>,
    /// Names from whose object the body copies a pointer.
    pub(super) members_out: BTreeSet<String>,
}

/// What one write stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Written {
    Null,
    /// The result of an acquisition.
    Acquired,
    /// A string literal, or the address of a variable or of a part of it.
    Declared,
    Other,
}

fn only(writes: &[Written], kind: Written) -> bool {
    writes
        .iter()
        .all(|one| *one == Written::Null || *one == kind)
}

/// `QCore.MayAlias.holdsOlder`: the name denotes no object acquired here.
fn holds_older(parameter: bool, writes: &[Written]) -> bool {
    (parameter || !writes.is_empty()) && only(writes, Written::Declared)
}

/// `QCore.MayAlias.holdsAcquired`: it denotes no other object.
fn holds_acquired(parameter: bool, writes: &[Written]) -> bool {
    !parameter && !writes.is_empty() && only(writes, Written::Acquired)
}

/// What a body does to one declared name.
#[derive(Debug, Default)]
struct Uses {
    declarations: usize,
    parameter: bool,
    /// Not automatic, or not declared in the body.
    outside: bool,
    address: bool,
    writes: Vec<Written>,
    /// Its declarations and what the body's uses of the name refer to.
    ids: BTreeSet<String>,
    /// Its value may be held elsewhere.
    captured: bool,
    /// So may a pointer read from the object it denotes.
    contents: bool,
    /// So may the address of the variable, or of a part of it.
    located: bool,
    /// The body itself copies something read from the variable's object.
    read_out: bool,
    /// What it copies so may be a pointer.
    members_out: bool,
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

pub(super) fn written(value: &Value, contracts: &ResourceContracts) -> Written {
    let value = past_casts(value);
    match kind(value) {
        "IntegerLiteral" if value["value"].as_str() == Some("0") => Written::Null,
        "GNUNullExpr" => Written::Null,
        "StringLiteral" => Written::Declared,
        "UnaryOperator" if value["opcode"].as_str() == Some("&") => match children(value).first() {
            Some(place) if in_a_variable(place) => Written::Declared,
            _ => Written::Other,
        },
        "DeclRefExpr" | "MemberExpr" if is_array(value) && in_a_variable(value) => {
            Written::Declared
        }
        "CallExpr" if acquires(value, contracts) => Written::Acquired,
        _ => Written::Other,
    }
}

fn is_array(node: &Value) -> bool {
    let ty = &node["type"];
    ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())
        .is_some_and(|text| text.ends_with(']'))
}

/// Whether `place` is a variable or lies in one: no pointer is followed.
fn in_a_variable(place: &Value) -> bool {
    let place = past_casts(place);
    let base = || children(place).first().is_some_and(in_a_variable);
    match kind(place) {
        "DeclRefExpr" => place["referencedDecl"]["kind"].as_str() != Some("FunctionDecl"),
        "MemberExpr" => place["isArrow"].as_bool() != Some(true) && base(),
        "ArraySubscriptExpr" => {
            children(place)
                .first()
                .map(past_casts)
                .is_some_and(is_array)
                && base()
        }
        _ => false,
    }
}

/// Whether the call `value` acquires an object and takes over none of its
/// arguments: one it took over may be what it returns.
fn acquires(value: &Value, contracts: &ResourceContracts) -> bool {
    let Some(name) = children(value)
        .first()
        .map(|callee| &past_casts(callee)["referencedDecl"])
        .filter(|decl| decl["kind"].as_str() == Some("FunctionDecl"))
        .and_then(|decl| decl["name"].as_str())
    else {
        return false;
    };
    let stated = super::declared_member_fill::stated(contracts, name);
    !stated.is_empty()
        && stated.iter().all(|contract| {
            matches!(contract.result, ResourceReturnMode::Owned { .. })
                && contract
                    .parameters
                    .iter()
                    .all(|mode| *mode == ResourceParameterMode::Borrowed)
                && crate::may_alias::taken_positions(contract).is_empty()
        })
}

impl Objects {
    /// `released_elements`: the element places only an element release releases.
    pub(super) fn read(
        function: &Value,
        contracts: &ResourceContracts,
        released_elements: BTreeSet<String>,
    ) -> Self {
        let mut uses = BTreeMap::new();
        read_uses(function, contracts, &mut uses);
        for body in children(function)
            .iter()
            .filter(|child| kind(child) == "CompoundStmt")
        {
            Flow {
                contracts,
                uses: &mut uses,
            }
            .value(body, Fate::Dropped);
        }
        let mut objects = Self::default();
        let mut arrays = BTreeSet::new();
        for (name, uses) in uses {
            if uses.members_out {
                objects.members_out.insert(name.clone());
            }
            if uses.declarations != 1 || uses.ids.len() != 1 || uses.outside {
                continue;
            }
            objects.single.insert(name.clone());
            // `k_regfree(&re)`: the object is the variable itself.
            if !uses.located && !uses.read_out {
                objects.uncaptured.insert(format!("&{name}"));
            }
            if uses.address {
                continue;
            }
            objects.steady.insert(name.clone());
            if holds_older(uses.parameter, &uses.writes) {
                objects.older.insert(name.clone());
            }
            if holds_acquired(uses.parameter, &uses.writes) {
                if !uses.captured {
                    objects.uncaptured.insert(name.clone());
                    if !uses.contents {
                        arrays.insert(name.clone());
                    }
                }
                objects.acquired.insert(name);
            }
        }
        for place in released_elements {
            if place_root(&place).is_some_and(|root| arrays.contains(root)) {
                objects.uncaptured.insert(place.clone());
            }
            objects.acquired.insert(place);
        }
        objects
    }

    /// Whether `name` only ever denotes what the body acquired, or is null.
    pub(super) fn is_acquired(&self, name: &str) -> bool {
        self.acquired.contains(name)
    }

    /// Whether the object released through `released` is not the one a read
    /// denotes: the read goes through the name `read`, if through one, and its
    /// expression has the names `mentions`.
    pub(super) fn are_two(
        &self,
        read: Option<&str>,
        mentions: &BTreeSet<String>,
        released: &str,
    ) -> bool {
        let older =
            read.is_some_and(|name| self.older.contains(name)) && self.acquired.contains(released);
        let uncaptured = self.uncaptured.contains(released)
            && place_root(released.trim_start_matches('&'))
                .is_some_and(|root| !mentions.contains(root));
        older || uncaptured
    }
}

/// The element places that no node but an element release releases. A release
/// the collection does not decide is refused by its own rule.
pub(super) fn released_elements(cfg: &LegacyCfg) -> BTreeSet<String> {
    let of = |node: &super::LegacyCfgNode| match &node.instruction {
        LegacyInstruction::ElementRelease { base, index, .. } => {
            Some(place_spelling(base, &index.term()))
        }
        _ => None,
    };
    let elements = cfg.nodes.iter().filter_map(of).collect::<BTreeSet<_>>();
    elements
        .into_iter()
        .filter(|place| {
            cfg.nodes
                .iter()
                .filter(|node| node.source_releases.contains(place))
                .all(|node| of(node).as_ref() == Some(place))
        })
        .collect()
}

fn read_uses(node: &Value, contracts: &ResourceContracts, uses: &mut BTreeMap<String, Uses>) {
    let inner = children(node);
    let named = |place: &Value| {
        let place = past_casts(place);
        (kind(place) == "DeclRefExpr")
            .then(|| place["referencedDecl"]["name"].as_str().map(str::to_owned))
            .flatten()
    };
    match kind(node) {
        "VarDecl" | "ParmVarDecl" => {
            if let Some(name) = node["name"].as_str() {
                let entry = uses.entry(name.to_owned()).or_default();
                entry.declarations += 1;
                entry.ids.extend(node["id"].as_str().map(str::to_owned));
                entry.parameter |= kind(node) == "ParmVarDecl";
                entry.outside |= !matches!(node["storageClass"].as_str(), None | Some("register"));
                if let Some(value) = inner.last().filter(|_| !node["init"].is_null()) {
                    entry.writes.push(written(value, contracts));
                }
            }
        }
        "DeclRefExpr" => {
            let decl = &node["referencedDecl"];
            if let Some(name) = decl["name"].as_str() {
                let id = decl["id"].as_str().unwrap_or_default();
                uses.entry(name.to_owned())
                    .or_default()
                    .ids
                    .insert(id.to_owned());
            }
        }
        "BinaryOperator" if node["opcode"].as_str() == Some("=") => {
            if let [place, value] = inner
                && let Some(name) = named(place)
            {
                let value = written(value, contracts);
                uses.entry(name).or_default().writes.push(value);
            }
        }
        "CompoundAssignOperator" => {
            if let Some(name) = inner.first().and_then(named) {
                uses.entry(name).or_default().writes.push(Written::Other);
            }
        }
        "UnaryOperator" => {
            if let Some(name) = inner.first().and_then(named) {
                let entry = uses.entry(name).or_default();
                match node["opcode"].as_str() {
                    Some("&") => entry.address = true,
                    Some("++" | "--") => entry.writes.push(Written::Other),
                    _ => {}
                }
            }
        }
        // It may write any operand.
        "GCCAsmStmt" | "MSAsmStmt" => {
            for name in names_in(node) {
                uses.entry(name).or_default().address = true;
            }
        }
        _ => {}
    }
    for child in inner {
        read_uses(child, contracts, uses);
    }
}

/// Every name `node` mentions.
pub(super) fn names_in(node: &Value) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    mentioned(node, &mut names);
    names
}

/// What happens to the value of an expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// It is tested, followed or discarded: nothing holds it afterwards.
    Dropped,
    Captured,
}

/// Where the value of each name goes. An expression it does not know captures
/// every name in it.
struct Flow<'a> {
    contracts: &'a ResourceContracts,
    uses: &'a mut BTreeMap<String, Uses>,
}

impl Flow<'_> {
    fn each(&mut self, nodes: &[Value], fate: Fate) {
        for node in nodes {
            self.value(node, fate);
        }
    }

    /// The value of `node`, or the run of a statement.
    fn value(&mut self, node: &Value, fate: Fate) {
        let inner = children(node);
        match kind(node) {
            "CompoundStmt"
            | "DeclStmt"
            | "IfStmt"
            | "WhileStmt"
            | "DoStmt"
            | "ForStmt"
            | "SwitchStmt"
            | "CaseStmt"
            | "DefaultStmt"
            | "LabelStmt"
            | "NullStmt"
            | "BreakStmt"
            | "ContinueStmt"
            | "GotoStmt"
            | "ReturnStmt"
            | "UnaryExprOrTypeTraitExpr" => self.each(inner, Fate::Dropped),
            "ParenExpr" | "ConstantExpr" | "CStyleCastExpr" | "ImplicitCastExpr" => {
                match node["castKind"].as_str() {
                    Some("LValueToRValue") => {
                        for child in inner {
                            self.load(child, fate);
                        }
                    }
                    Some("ToVoid" | "PointerToBoolean") => self.each(inner, Fate::Dropped),
                    Some("ArrayToPointerDecay") => {
                        for child in inner {
                            self.place(child, fate);
                        }
                    }
                    _ => self.each(inner, fate),
                }
            }
            "BinaryOperator" => {
                let [left, right] = inner else {
                    return self.each(inner, Fate::Captured);
                };
                match node["opcode"].as_str() {
                    Some("==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||") => {
                        self.each(inner, Fate::Dropped);
                    }
                    Some(",") => {
                        self.value(left, Fate::Dropped);
                        self.value(right, fate);
                    }
                    Some("=") => {
                        self.place(left, Fate::Dropped);
                        self.value(right, Fate::Captured);
                    }
                    Some("+" | "-") => self.each(inner, fate),
                    _ => self.each(inner, Fate::Captured),
                }
            }
            "UnaryOperator" => match node["opcode"].as_str() {
                Some("!") => self.each(inner, Fate::Dropped),
                Some("&") => {
                    for child in inner {
                        self.place(child, fate);
                    }
                }
                Some("++" | "--") => {
                    for child in inner {
                        self.place(child, Fate::Dropped);
                    }
                }
                _ => self.each(inner, Fate::Captured),
            },
            "ConditionalOperator" => {
                let (test, arms) = inner.split_at(inner.len().min(1));
                self.each(test, Fate::Dropped);
                self.each(arms, fate);
            }
            "CallExpr" => self.call(node),
            // The value is that of the last statement; assembly may do anything.
            "StmtExpr" | "GCCAsmStmt" | "MSAsmStmt" => {
                for name in names_in(node) {
                    let uses = self.uses.entry(name).or_default();
                    uses.captured = true;
                    uses.contents = true;
                    uses.located = true;
                    uses.read_out = true;
                    uses.members_out = true;
                }
                self.each(inner, Fate::Captured);
            }
            // Reached with no load, as a function or an operand of assembly.
            "DeclRefExpr" => self.load(node, fate),
            "CompoundAssignOperator" => {
                if let [left, right] = inner {
                    self.place(left, Fate::Dropped);
                    self.value(right, Fate::Captured);
                }
            }
            _ => self.each(inner, Fate::Captured),
        }
    }

    /// A value read from `place`.
    fn load(&mut self, place: &Value, fate: Fate) {
        let direct = past_casts(place);
        if fate == Fate::Captured {
            if kind(direct) == "DeclRefExpr" {
                for name in names_in(direct) {
                    self.uses.entry(name).or_default().captured = true;
                }
            } else {
                let pointer = !is_arithmetic(super::source_record_reads::type_of(direct));
                for name in names_in(direct) {
                    let uses = self.uses.entry(name).or_default();
                    uses.contents = true;
                    uses.read_out = true;
                    uses.members_out |= pointer;
                }
            }
        }
        self.place(place, Fate::Dropped);
    }

    /// The place `node`, whose address goes to `address`.
    fn place(&mut self, node: &Value, address: Fate) {
        let inner = children(node);
        match (kind(node), inner) {
            ("ParenExpr", [place]) => self.place(place, address),
            ("DeclRefExpr", _) => {
                if address == Fate::Captured {
                    for name in names_in(node) {
                        self.uses.entry(name).or_default().located = true;
                    }
                }
            }
            ("MemberExpr", [base]) if node["isArrow"].as_bool() != Some(true) => {
                self.place(base, address);
            }
            ("MemberExpr", [base]) => self.value(base, address),
            ("ArraySubscriptExpr", _) => self.each(inner, address),
            ("UnaryOperator", [base]) if node["opcode"].as_str() == Some("*") => {
                self.value(base, address);
            }
            _ => self.value(node, Fate::Captured),
        }
    }

    fn call(&mut self, node: &Value) {
        let Some((callee, arguments)) = children(node).split_first() else {
            return;
        };
        let stated = keeps_nothing(node, callee, self.contracts);
        let owned = stated.as_ref().is_some_and(|(_, owned)| *owned);
        let modes = stated.map(|(modes, _)| modes);
        if modes.is_none() {
            self.value(callee, Fate::Captured);
        }
        for (at, argument) in arguments.iter().enumerate() {
            let mode = modes.as_ref().and_then(|modes| modes.get(at));
            let lent = match mode {
                // What a result that is owned may be is what the call took.
                Some(ResourceParameterMode::Released { .. }) => !owned,
                Some(ResourceParameterMode::Owned { .. } | ResourceParameterMode::Out { .. }) => {
                    true
                }
                Some(ResourceParameterMode::Borrowed) => {
                    // The callee may read what the object holds. A pointer
                    // loaded from an object is another one's.
                    let value = past_casts(argument);
                    let loaded = !is_array(value)
                        && (matches!(kind(value), "MemberExpr" | "ArraySubscriptExpr")
                            || value["opcode"].as_str() == Some("*"));
                    if !loaded {
                        for name in names_in(argument) {
                            self.uses.entry(name).or_default().contents = true;
                        }
                    }
                    true
                }
                _ => false,
            };
            self.value(argument, if lent { Fate::Dropped } else { Fate::Captured });
        }
    }
}

/// The parameter modes of a direct call whose contract is only modes and whose
/// result is no part of an argument, and whether that result is owned.
fn keeps_nothing(
    call: &Value,
    callee: &Value,
    contracts: &ResourceContracts,
) -> Option<(Vec<ResourceParameterMode>, bool)> {
    let decl = &past_casts(callee)["referencedDecl"];
    let name = decl["name"]
        .as_str()
        .filter(|_| decl["kind"].as_str() == Some("FunctionDecl"))?;
    let contract = contracts.contract(name)?;
    let mut plain = contract.clone();
    // These say which object a mode is about, or that plain data is written.
    plain.parameter_kinds.clear();
    plain.result_kind = ResourceKind::Heap;
    plain.confined_writes.clear();
    plain.written.clear();
    plain.failure_uses.clear();
    if plain != ResourceFunctionContract::new(contract.parameters.clone(), contract.result) {
        return None;
    }
    let ty = &call["type"];
    let result = ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())?;
    let owned = matches!(contract.result, ResourceReturnMode::Owned { .. });
    let apart = owned
        || (contract.result == ResourceReturnMode::None
            && (is_arithmetic(result) || result == "void"));
    apart.then(|| (contract.parameters.clone(), owned))
}

#[cfg(test)]
pub(crate) fn vector_live(known: bool, targets: [&str; 2]) -> bool {
    let targets = targets.into_iter().filter_map(|target| {
        let (own, live) = match target {
            "absent" => return None,
            "live" => (true, true),
            "dead" => (true, false),
            "caller" => (false, true),
            other => panic!("unknown target `{other}`"),
        };
        Some(Target { own, live })
    });
    every_target_is_live(known, targets)
}

#[cfg(test)]
pub(crate) fn vector_held(parameter: bool, writes: [&str; 2]) -> &'static str {
    let writes = writes
        .into_iter()
        .filter_map(|write| match write {
            "absent" => None,
            "null" => Some(Written::Null),
            "acquired" => Some(Written::Acquired),
            "declared" => Some(Written::Declared),
            "other" => Some(Written::Other),
            unknown => panic!("unknown write `{unknown}`"),
        })
        .collect::<Vec<_>>();
    match (
        holds_older(parameter, &writes),
        holds_acquired(parameter, &writes),
    ) {
        (true, true) => "both",
        (true, false) => "older",
        (false, true) => "acquired",
        (false, false) => "neither",
    }
}
