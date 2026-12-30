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

//! Card **OTEL-PROTO-NULL-CONDITIONAL-READING** (gateway rule 93): the null
//! walk's conditional reading of protobuf-c messages, behind small hook
//! points of [`super::walk`]. The decisions are
//! [`qcore_core::null_conditional`]'s; this module keys places, records the
//! facts the walk's conditions establish, carries marks on values and checks
//! the `quant wellformed` obligations at calls.
//!
//! * **Marks** originate only from a call whose callee states `ensures
//!   normal wellformed_result();` in force (the protobuf-c unpack
//!   postcondition) and from a formal under a `quant wellformed` clause,
//!   declared or inferred ([`super::wellformed`]). A value read from a
//!   marked one through a member or an element takes the reading's mark.
//! * **Facts** are recorded only in a walk that can hold a mark (an entry
//!   mark, or a call of a well-formed result in the body): elsewhere the walk
//!   is exactly as before. A fact's place is keyed as `t:ID` (a tracked
//!   pointer), `s:ID` (an integer local or formal whose address is not
//!   taken), `KEY^.FIELD`, `KEY.FIELD` and `KEY[s:ID]`; a place the keying
//!   cannot name holds no fact.
//! * **Invalidation**: a store to a variable forgets every fact and every
//!   array mark naming it; a call or a store to memory forgets every fact
//!   with a memory place that does not lie inside a marked message; a store
//!   into a protocol message record forgets every memory fact and every mark
//!   (the premise that no write reaches an unpacked message before its
//!   release is then not relied on for this body).
//!
//! A value without a mark gains nothing, and anything the facts cannot
//! decide stays possibly null.

use std::collections::{BTreeMap, BTreeSet};

use qcore_core::null_conditional::{
    self as model, Fact, Form, Mark, Reading, element_reading, member_reading,
};
use qcore_core::null_deref::{Nullness, Proof};
use serde_json::Value;

use super::ast::{self, is_pointer, kids, render, ty};
use super::walk::{State, Val, Walker, node_key, record_tag};
use crate::typed_c_ast::kind;

/// What a mark rests on: a formal's `quant wellformed` clause (its
/// position) or a well-formed result (its callee).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Root {
    Formal(usize),
    Result(String),
}

/// The assumption a row lists when a check rests on a mark.
pub(super) const PREMISE: &str = "wellformed: protobuf-c's unpack postcondition holds of every value marked from a `wellformed_result` call or a `quant wellformed` formal (an absent sub-message is NULL, no element below a repeated field's count is NULL and the array is non-NULL under a positive count, the selected oneof message or string member is non-NULL, a singular string member is non-NULL, and a bytes member's `data` is non-NULL under a positive `len`), and no write reaches an unpacked message before its release (a premise on the vendored runtime and the callees; an analysed store into a protocol message record forgets every mark; rule 93)";

/// A `quant wellformed` obligation at a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Obligation {
    pub(super) position: usize,
    pub(super) form: Form,
    pub(super) text: String,
    /// `Some(hold)` for a held declaration; `None` in force.
    pub(super) held: Option<String>,
    /// An in-unit inference (its discharge feeds the unit's fixpoint).
    pub(super) inferred: bool,
}

/// The per-walk state of the conditional reading.
#[derive(Debug, Default)]
pub(super) struct Cond {
    /// Whether facts and marks are recorded in this walk.
    pub(super) enabled: bool,
    /// Integer locals and formals whose address is not taken, by id: whether
    /// unsigned.
    pub(super) scalars: BTreeMap<String, bool>,
    /// Formal positions whose mark a proof or a discharge used.
    pub(super) consulted: BTreeSet<usize>,
    /// Inferred callee obligations a call did not discharge.
    pub(super) undischarged: BTreeSet<(String, usize)>,
    /// Each enclosing switch's discriminant key and persistence.
    pub(super) switches: Vec<Option<(String, bool)>>,
}

impl Cond {
    /// The integer locals and formals of a definition whose address is not
    /// taken (and that are not static, extern or volatile).
    pub(super) fn scalars_of(function: &Value, taken: &BTreeSet<String>) -> BTreeMap<String, bool> {
        fn declared(node: &Value, out: &mut Vec<Value>) {
            if kind(node) == "VarDecl" {
                out.push(node.clone());
            }
            for child in kids(node) {
                declared(child, out);
            }
        }
        let mut decls = kids(function)
            .filter(|c| kind(c) == "ParmVarDecl")
            .cloned()
            .collect::<Vec<_>>();
        if let Some(body) = kids(function).find(|c| kind(c) == "CompoundStmt") {
            declared(body, &mut decls);
        }
        decls
            .iter()
            .filter(|d| !matches!(d["storageClass"].as_str(), Some("static" | "extern")))
            .filter(|d| !ty(d).contains("volatile"))
            .filter_map(|d| {
                let id = d["id"].as_str()?;
                if taken.contains(id) {
                    return None;
                }
                ast::integer_type(ty(d)).map(|unsigned| (id.to_owned(), unsigned))
            })
            .collect()
    }
}

/// Strip parentheses and value-preserving conversions.
fn strip_value(node: &Value) -> &Value {
    let mut node = node;
    loop {
        match kind(node) {
            "ParenExpr" | "ConstantExpr" | "ExprWithCleanups" => {}
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(node["castKind"].as_str(), Some("LValueToRValue" | "NoOp")) => {}
            _ => return node,
        }
        match kids(node).next() {
            Some(inner) => node = inner,
            None => return node,
        }
    }
}

/// A oneof member read: `B->` (an anonymous union) then `.MEMBER`. The base
/// `B` and the member's name.
fn union_member(node: &Value) -> Option<(&Value, &str)> {
    if kind(node) != "MemberExpr" || node["isArrow"] == true {
        return None;
    }
    let inner = strip_value(kids(node).next()?);
    if kind(inner) != "MemberExpr"
        || inner["isArrow"] != true
        || !inner["name"].as_str().is_none_or(str::is_empty)
    {
        return None;
    }
    Some((kids(inner).next()?, node["name"].as_str()?))
}

/// The value an expression designates as the reading sees it.
#[derive(Clone, Debug, Default)]
pub(super) struct Designated {
    pub(super) key: Option<String>,
    pub(super) mark: Option<Mark>,
    pub(super) roots: BTreeSet<Root>,
    pub(super) non_null: Option<model::Why>,
    /// A singular sub-message's place (for a presence fact).
    pub(super) present: Option<String>,
}

impl<'a> Walker<'a> {
    // -----------------------------------------------------------------------
    // Keys and readings
    // -----------------------------------------------------------------------

    /// The key of an integer expression (an index or a count): a tracked
    /// integer variable or a memory path.
    fn integer_key(&self, node: &Value, state: &State) -> Option<String> {
        let node = strip_value(node);
        if kind(node) == "ImplicitCastExpr" && node["castKind"] == "IntegralCast" {
            return self.integer_key(kids(node).next()?, state);
        }
        self.designated(node, state).key
    }

    /// The key, mark and reading of the value `node` designates, from the
    /// walk's state (nothing is evaluated).
    pub(super) fn designated(&self, node: &Value, state: &State) -> Designated {
        let node = strip_value(node);
        match kind(node) {
            "DeclRefExpr" => {
                let Some(id) = node["referencedDecl"]["id"].as_str() else {
                    return Designated::default();
                };
                if self.tracked.contains(id) {
                    let held = state.vars.get(id);
                    Designated {
                        key: Some(format!("t:{id}")),
                        mark: held.and_then(|v| v.mark.clone()),
                        roots: held.map(|v| v.roots.clone()).unwrap_or_default(),
                        ..Designated::default()
                    }
                } else if self.cond.scalars.contains_key(id) {
                    Designated {
                        key: Some(format!("s:{id}")),
                        ..Designated::default()
                    }
                } else {
                    Designated::default()
                }
            }
            "MemberExpr" => {
                if let Some((base, member)) = union_member(node) {
                    return self.member_designated(base, member, true, state);
                }
                let Some(base) = kids(node).next() else {
                    return Designated::default();
                };
                let field = node["name"].as_str().unwrap_or("");
                if field.is_empty() {
                    return Designated::default();
                }
                if node["isArrow"] == true {
                    self.member_designated(base, field, true, state)
                } else {
                    // A member of an embedded struct: keyed; `data` of a
                    // marked `ProtobufCBinaryData` reads `otp_bytes_data_iff_length`.
                    let base = self.designated(base, state);
                    let key = base.key.map(|k| format!("{k}.{field}"));
                    if field == "data" {
                        let reading = model::bytes_data_reading(base.mark.as_ref(), &state.facts);
                        return self.reading_designated(key, base.roots, reading, None);
                    }
                    Designated {
                        key,
                        ..Designated::default()
                    }
                }
            }
            "ArraySubscriptExpr" => {
                let parts = kids(node).collect::<Vec<_>>();
                let (Some(first), Some(second)) = (parts.first(), parts.get(1)) else {
                    return Designated::default();
                };
                let (base, index) =
                    if is_pointer(ty(strip_value(first))) || !is_pointer(ty(strip_value(second))) {
                        (*first, *second)
                    } else {
                        (*second, *first)
                    };
                let Some(index) = self.index_variable(index) else {
                    return Designated::default();
                };
                let array = self.designated(base, state);
                let reading = element_reading(array.mark.as_ref(), &index, &state.facts);
                let key = array.key.map(|k| format!("{k}[{index}]"));
                self.reading_designated(key, array.roots, reading, None)
            }
            _ => Designated::default(),
        }
    }

    /// The tracked integer variable an index expression reads (`s:ID`).
    fn index_variable(&self, index: &Value) -> Option<String> {
        let mut node = strip_value(index);
        while kind(node) == "ImplicitCastExpr" && node["castKind"] == "IntegralCast" {
            node = strip_value(kids(node).next()?);
        }
        if kind(node) != "DeclRefExpr" {
            return None;
        }
        let id = node["referencedDecl"]["id"].as_str()?;
        self.cond
            .scalars
            .contains_key(id)
            .then(|| format!("s:{id}"))
    }

    fn member_designated(
        &self,
        base: &Value,
        field: &str,
        arrow: bool,
        state: &State,
    ) -> Designated {
        let outer = self.designated(base, state);
        let Some(base_key) = outer.key.clone() else {
            return Designated::default();
        };
        let key = format!("{base_key}^.{field}");
        let unit = self.env.unit;
        let layout = record_tag(unit, ty(strip_value(base)), arrow)
            .map(|tag| unit.protocol.field(unit, &tag, field))
            .unwrap_or(super::protocol::RawField::Other);
        let field = layout.keyed(&base_key, field);
        let reading = member_reading(outer.mark.as_ref(), &field, &key, &state.facts);
        let present = matches!(field, model::Field::Singular).then(|| key.clone());
        self.reading_designated(Some(key), outer.roots, reading, present)
    }

    fn reading_designated(
        &self,
        key: Option<String>,
        roots: BTreeSet<Root>,
        reading: Reading,
        present: Option<String>,
    ) -> Designated {
        let marked = reading.mark.is_some();
        Designated {
            key,
            roots: if marked || reading.non_null.is_some() {
                roots
            } else {
                BTreeSet::new()
            },
            mark: reading.mark,
            non_null: reading.non_null,
            present: present.filter(|_| marked),
        }
    }

    fn consult(&mut self, roots: &BTreeSet<Root>) {
        if !self.recording {
            return;
        }
        for root in roots {
            match root {
                Root::Formal(index) => {
                    self.cond.consulted.insert(*index);
                }
                Root::Result(callee) => {
                    self.consulted.insert(format!("wellformed-result:{callee}"));
                }
            }
        }
    }

    fn proof_of(why: model::Why) -> Nullness {
        Nullness::proved(Proof::NonNullResult(format!("wellformed:{}", why.as_str())))
    }

    // -----------------------------------------------------------------------
    // Hooks
    // -----------------------------------------------------------------------

    /// Hook (a member or element read): the read value with the reading's
    /// mark, and non-null by the reading where it was not already.
    pub(super) fn cond_read(&mut self, node: &Value, value: Val, state: &State) -> Val {
        if !self.cond.enabled {
            return value;
        }
        let stripped = strip_value(node);
        if !matches!(kind(stripped), "MemberExpr" | "ArraySubscriptExpr") {
            return value;
        }
        let designated = self.designated(stripped, state);
        let mut value = value;
        value.mark = designated.mark.clone();
        value.roots = if designated.mark.is_some() {
            designated.roots.clone()
        } else {
            BTreeSet::new()
        };
        value.present = designated.present.clone();
        if let Some(why) = designated.non_null
            && !value.null.is_non_null()
        {
            value.null = Self::proof_of(why);
            self.consult(&designated.roots);
        }
        value
    }

    /// Hook (an element access's pointer operand): non-null when it is a
    /// marked array under a positive count.
    pub(super) fn cond_array_base(&mut self, value: Val, state: &State) -> Val {
        if !self.cond.enabled
            || value.null.is_non_null()
            || !model::array_base(value.mark.as_ref(), &state.facts)
        {
            return value;
        }
        let roots = value.roots.clone();
        self.consult(&roots);
        Val {
            null: Self::proof_of(model::Why::Array),
            ..value
        }
    }

    /// Hook (a NULL test's non-null arm): a tested marked sub-message is
    /// present.
    pub(super) fn cond_present(&self, value: &Val, arm: &mut State) {
        if self.cond.enabled
            && arm.live
            && let Some(member) = &value.present
        {
            arm.facts.add(
                Fact::Present {
                    member: member.clone(),
                },
                true,
            );
        }
    }

    /// Whether a place key lies inside a marked message (its fact survives
    /// calls and stores naming no protocol record).
    fn persistent(&self, node: &Value, state: &State) -> bool {
        let node = strip_value(node);
        let base = match kind(node) {
            "MemberExpr" => {
                if let Some((base, _)) = union_member(node) {
                    Some(base)
                } else {
                    kids(node).next()
                }
            }
            "ImplicitCastExpr" if node["castKind"] == "IntegralCast" => {
                return kids(node).next().is_some_and(|n| self.persistent(n, state));
            }
            _ => None,
        };
        base.is_some_and(|b| {
            matches!(
                self.designated(b, state).mark,
                Some(Mark::Message | Mark::Bytes { .. })
            )
        })
    }

    /// Hook (a comparison that is not a NULL test): the facts each arm
    /// establishes. `op` is the C operator.
    pub(super) fn cond_compare(
        &self,
        op: &str,
        lhs: &Value,
        rhs: &Value,
        on_true: &mut State,
        on_false: &mut State,
    ) {
        if !self.cond.enabled {
            return;
        }
        let (op, lhs, rhs) = match op {
            ">" => ("<", rhs, lhs),
            ">=" => ("<=", rhs, lhs),
            other => (other, lhs, rhs),
        };
        match op {
            "<" => {
                // `index < count`; `k < count` (`k >= 0`) => positive on true;
                // `count < k` (`k >= 1`) => positive on false.
                if constant(rhs, self).is_none() && constant(lhs, self).is_some_and(|n| n >= 0) {
                    self.add_positive(rhs, on_true);
                    return;
                }
                if constant(lhs, self).is_none() && constant(rhs, self).is_some_and(|n| n >= 1) {
                    self.add_positive(lhs, on_false);
                    return;
                }
                let Some(count) = self.integer_key(rhs, on_true) else {
                    return;
                };
                let Some(index) = self.nonnegative_index(lhs) else {
                    return;
                };
                let persistent = self.persistent(rhs, on_true);
                if on_true.live {
                    on_true.facts.add(Fact::Below { index, count }, persistent);
                }
            }
            "<=" => {
                // `k <= count` (`k >= 1`) => positive on true;
                // `count <= k` (`k >= 0`) => positive on false (`count > k >= 0`).
                if constant(lhs, self).is_some_and(|n| n >= 1) {
                    self.add_positive(rhs, on_true);
                }
                if constant(rhs, self).is_some_and(|n| n >= 0) {
                    self.add_positive(lhs, on_false);
                }
            }
            "==" | "!=" => {
                let (case, number) = match (constant(lhs, self), constant(rhs, self)) {
                    (None, Some(n)) => (lhs, n),
                    (Some(n), None) => (rhs, n),
                    _ => return,
                };
                if number == 0 {
                    // `count != 0` on true, `count == 0` on false.
                    if op == "!=" {
                        self.add_positive(case, on_true);
                    } else {
                        self.add_positive(case, on_false);
                    }
                } else if number > 0 {
                    // `count == k` (`k > 0`) on true, `count != k` on false.
                    if op == "==" {
                        self.add_positive(case, on_true);
                    } else {
                        self.add_positive(case, on_false);
                    }
                }
                let arm = if op == "==" { on_true } else { on_false };
                if let Some(key) = self.integer_key(case, arm)
                    && arm.live
                {
                    let persistent = self.persistent(case, arm);
                    arm.facts.add(Fact::Case { case: key, number }, persistent);
                }
            }
            _ => {}
        }
    }

    /// Hook (an integer in a truth context): its true arm makes it positive.
    pub(super) fn cond_truth(&self, node: &Value, on_true: &mut State) {
        if self.cond.enabled && !is_pointer(ty(strip_value(node))) {
            self.add_positive(node, on_true);
        }
    }

    fn add_positive(&self, count: &Value, arm: &mut State) {
        if !arm.live {
            return;
        }
        // Only an unsigned count is positive when nonzero.
        let unsigned = ast::integer_type(ty(strip_value(count))) == Some(true);
        if !unsigned {
            return;
        }
        if let Some(key) = self.integer_key(count, arm) {
            let persistent = self.persistent(count, arm);
            arm.facts.add(Fact::Positive { count: key }, persistent);
        }
    }

    /// The index variable of `index < count` when the comparison reads it as
    /// nonnegative: an unsigned variable, or a signed one the comparison
    /// converts to the count's unsigned type.
    fn nonnegative_index(&self, lhs: &Value) -> Option<String> {
        let node = strip_value(lhs);
        let converted = kind(node) == "ImplicitCastExpr"
            && node["castKind"] == "IntegralCast"
            && ast::integer_type(ty(node)) == Some(true);
        let variable = self.index_variable(node)?;
        let id = variable.strip_prefix("s:")?;
        let unsigned = *self.cond.scalars.get(id)?;
        model::converted_index_nonnegative(!unsigned, converted).then_some(variable)
    }

    /// Hook (a store): forget the facts and marks it invalidates.
    pub(super) fn cond_store(
        &self,
        lhs: &Value,
        place: Option<&super::walk::Place>,
        state: &mut State,
    ) {
        if !self.cond.enabled {
            return;
        }
        use super::walk::Place;
        let variable = match place {
            Some(Place::Var(id)) => Some(format!("t:{id}")),
            Some(Place::Path(key)) => key
                .strip_prefix("g:")
                .filter(|id| self.cond.scalars.contains_key(*id))
                .map(|id| format!("s:{id}")),
            None => None,
        };
        if let Some(root) = variable {
            state.facts.write_variable(&root);
            for value in state.vars.values_mut() {
                if let Some(Mark::Array { count: place } | Mark::Bytes { len: place }) = &value.mark
                    && model::key_names_variable(place, &root)
                {
                    value.mark = None;
                    value.roots.clear();
                }
            }
            return;
        }
        if self.writes_protocol_record(lhs, state) {
            state.facts.forget_protocol();
            for value in state.vars.values_mut() {
                value.mark = None;
                value.roots.clear();
                value.present = None;
            }
        }
    }

    /// Whether a store's destination is (a member or element of) a protocol
    /// message record, or is reached through a marked value.
    fn writes_protocol_record(&self, lhs: &Value, state: &State) -> bool {
        let unit = self.env.unit;
        let node = strip_value(lhs);
        if let Some(tag) = record_tag(unit, ty(node), false)
            && unit.protocol.is_message(&tag)
        {
            return true;
        }
        let mut cursor = node;
        loop {
            match kind(cursor) {
                "MemberExpr" => {
                    let Some(base) = kids(cursor).next() else {
                        return false;
                    };
                    if let Some(tag) =
                        record_tag(unit, ty(strip_value(base)), cursor["isArrow"] == true)
                        && unit.protocol.is_message(&tag)
                    {
                        return true;
                    }
                    if self.designated(base, state).mark.is_some() {
                        return true;
                    }
                    cursor = strip_value(base);
                }
                "ArraySubscriptExpr" | "UnaryOperator" => {
                    let Some(base) = kids(cursor).next() else {
                        return false;
                    };
                    if self.designated(base, state).mark.is_some() {
                        return true;
                    }
                    let spelled = ty(strip_value(base));
                    if unit.protocol.message_of_pointer(unit, spelled).is_some()
                        || unit.protocol.message_of_array(unit, spelled).is_some()
                    {
                        return true;
                    }
                    cursor = strip_value(base);
                }
                _ => return false,
            }
        }
    }

    /// Hook (a switch): its discriminant's key, for the labels.
    pub(super) fn cond_switch_enter(&mut self, discriminant: &Value, state: &State) {
        let entry = if self.cond.enabled {
            self.integer_key(discriminant, state)
                .map(|key| (key, self.persistent(discriminant, state)))
        } else {
            None
        };
        self.cond.switches.push(entry);
    }

    pub(super) fn cond_switch_leave(&mut self) {
        self.cond.switches.pop();
    }

    /// Hook (a `case` label): the switch's entry state with the label's
    /// discriminant fact.
    pub(super) fn cond_case_label(&self, label: &Value, entry: &mut State) {
        if !self.cond.enabled || kind(label) != "CaseStmt" || !entry.live {
            return;
        }
        let Some(Some((key, persistent))) = self.cond.switches.last() else {
            return;
        };
        let Some(value) = kids(label)
            .next()
            .and_then(|c| ast::constant_value(c, &self.env.unit.enum_values))
        else {
            return;
        };
        entry.facts.add(
            Fact::Case {
                case: key.clone(),
                number: value,
            },
            *persistent,
        );
    }

    /// Hook (a call's result): marked when the callee states a well-formed
    /// result in force.
    pub(super) fn cond_result(&self, callee: Option<&str>, value: Val) -> Val {
        let Some(callee) = callee else {
            return value;
        };
        if !self.cond.enabled || !self.env.wellformed.results.contains(callee) {
            return value;
        }
        Val {
            mark: Some(Mark::Message),
            roots: BTreeSet::from([Root::Result(callee.to_owned())]),
            ..value
        }
    }

    /// Hook (a call): the callee's `quant wellformed` obligations, each
    /// checked against its actual. A declared obligation in force that is
    /// not discharged is a candidate check; an inferred one also records the
    /// undischarged site (the unit's fixpoint then removes the clause). A
    /// recursive call is checked too, against the previous walk's clauses.
    pub(super) fn cond_call(
        &mut self,
        callee: &str,
        arguments: &[&Value],
        values: &[Val],
        state: &mut State,
    ) {
        let obligations = self
            .env
            .wellformed
            .obligations(self.env.unit, callee, values.len());
        if obligations.is_empty() {
            return;
        }
        for obligation in obligations {
            let (Some(argument), Some(value)) = (
                arguments.get(obligation.position),
                values.get(obligation.position),
            ) else {
                continue;
            };
            let count_key = match obligation.form {
                Form::Array { count } => arguments
                    .get(count)
                    .and_then(|a| self.integer_key(a, state)),
                Form::Message => None,
            };
            let actual_null = matches!(value.null, Nullness::Null);
            let mark = if self.cond.enabled {
                value.mark.as_ref()
            } else {
                None
            };
            let discharged =
                model::discharged(&obligation.form, mark, actual_null, count_key.as_deref());
            if discharged {
                let roots = value.roots.clone();
                self.consult(&roots);
                if self.recording {
                    self.consulted.insert(if obligation.inferred {
                        format!("inferred-wellformed:{callee}")
                    } else {
                        callee.to_owned()
                    });
                }
            } else if obligation.inferred && self.recording && state.live {
                self.cond
                    .undischarged
                    .insert((callee.to_owned(), obligation.position));
            }
            if !self.recording || !state.live {
                continue;
            }
            let at = serde_json::json!({
                "id": format!("{}#wellformed:{}", node_key(argument), obligation.position),
                "o": argument["o"],
            });
            let id = self.site(&at);
            let outcome = if discharged {
                qcore_core::null_deref::Outcome::Proved(BTreeSet::from([Proof::NonNullResult(
                    "wellformed:discharged".into(),
                )]))
            } else if let Some(hold) = &obligation.held {
                qcore_core::null_deref::Outcome::Held(hold.clone())
            } else {
                qcore_core::null_deref::Outcome::Candidate(BTreeSet::from([
                    qcore_core::null_deref::Source::Other(format!(
                        "unmarked actual: {}",
                        render(argument)
                    )),
                ]))
            };
            if discharged {
                self.assumptions.insert(PREMISE.to_owned());
            }
            let record = super::walk::CheckRecord {
                id,
                key: at["id"].as_str().unwrap_or("").to_owned(),
                kind: "call-precondition",
                line: self.line(argument),
                subject: format!("{} at {}", render(argument), obligation.text),
                outcome,
            };
            self.record_check(record);
        }
    }
}

/// An integer constant expression's value (a literal, an enumerator).
fn constant(node: &Value, walker: &Walker<'_>) -> Option<i128> {
    let node = strip_value(node);
    match kind(node) {
        "IntegerLiteral" => node["value"].as_str()?.parse().ok(),
        "DeclRefExpr" if node["referencedDecl"]["kind"] == "EnumConstantDecl" => {
            node["referencedDecl"]["id"]
                .as_str()
                .and_then(|id| walker.env.unit.enum_values.get(id))
                .copied()
        }
        "ImplicitCastExpr" | "CStyleCastExpr"
            if matches!(node["castKind"].as_str(), Some("IntegralCast")) =>
        {
            constant(kids(node).next()?, walker)
        }
        _ => None,
    }
}

/// Card OTEL-PROTO-NULL-CONDITIONAL-READING: the `quant wellformed` formal
/// a pre-scan of a body pairs with an element array formal: the integer
/// formal `N` of every comparison `I < N` whose `I` indexes `B` (`B[I]`),
/// and of every call passing `B` and `N` both as actuals (a body handing the
/// array on with its count), when there is exactly one.
pub(super) fn array_count_formal(
    function: &Value,
    array: &str,
    scalars: &BTreeSet<String>,
) -> Option<String> {
    let mut indexes = BTreeSet::new();
    let mut bounds: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut passed = BTreeSet::new();
    fn passed_with(
        node: &Value,
        array: &str,
        scalars: &BTreeSet<String>,
        out: &mut BTreeSet<String>,
    ) {
        if kind(node) == "CallExpr" {
            let actuals = kids(node)
                .skip(1)
                .filter_map(|a| {
                    let a = strip_value(a);
                    (kind(a) == "DeclRefExpr")
                        .then(|| a["referencedDecl"]["id"].as_str())
                        .flatten()
                })
                .collect::<Vec<_>>();
            if actuals.contains(&array) {
                out.extend(
                    actuals
                        .iter()
                        .filter(|id| scalars.contains(**id))
                        .map(|id| (*id).to_owned()),
                );
            }
        }
        for child in kids(node) {
            passed_with(child, array, scalars, out);
        }
    }
    passed_with(function, array, scalars, &mut passed);
    fn decl_of(node: &Value) -> Option<&str> {
        let node = strip_value(node);
        let mut node = node;
        while kind(node) == "ImplicitCastExpr" && node["castKind"] == "IntegralCast" {
            node = strip_value(kids(node).next()?);
        }
        (kind(node) == "DeclRefExpr")
            .then(|| node["referencedDecl"]["id"].as_str())
            .flatten()
    }
    fn scan(
        node: &Value,
        array: &str,
        scalars: &BTreeSet<String>,
        indexes: &mut BTreeSet<String>,
        bounds: &mut BTreeMap<String, BTreeSet<String>>,
    ) {
        match kind(node) {
            "ArraySubscriptExpr" => {
                let parts = kids(node).collect::<Vec<_>>();
                if let (Some(base), Some(index)) = (parts.first(), parts.get(1))
                    && decl_of(base) == Some(array)
                    && let Some(i) = decl_of(index)
                {
                    indexes.insert(i.to_owned());
                }
            }
            "BinaryOperator" if matches!(node["opcode"].as_str(), Some("<" | ">")) => {
                let parts = kids(node).collect::<Vec<_>>();
                if let (Some(a), Some(b)) = (parts.first(), parts.get(1)) {
                    let (i, n) = if node["opcode"] == "<" {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    if let (Some(i), Some(n)) = (decl_of(i), decl_of(n))
                        && scalars.contains(n)
                    {
                        bounds.entry(i.to_owned()).or_default().insert(n.to_owned());
                    }
                }
            }
            _ => {}
        }
        for child in kids(node) {
            scan(child, array, scalars, indexes, bounds);
        }
    }
    scan(function, array, scalars, &mut indexes, &mut bounds);
    let counts = indexes
        .iter()
        .filter_map(|i| bounds.get(i))
        .flatten()
        .cloned()
        .chain(passed)
        .collect::<BTreeSet<_>>();
    let mut counts = counts.into_iter();
    match (counts.next(), counts.next()) {
        (Some(count), None) => Some(count),
        _ => None,
    }
}
