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

//! Card **OTEL-PROTO-NULL-CONDITIONAL-READING** (gateway rule 93): the
//! `quant wellformed` precondition, declared and inferred, and the unit's
//! fixpoint that keeps an inferred one only where every caller discharges
//! it.
//!
//! * **Declared** (`quant wellformed #B;`, `quant wellformed #B[#N];` in a
//!   bounds declaration, pinned like every bounds declaration): the formal's
//!   mark at the body's entry, and at every call an obligation the actual
//!   must discharge (a candidate otherwise; held when the declaration is).
//! * **Eligible** formals: a pointer to an OpenTelemetry message
//!   ([`Form::Message`]), or a pointer to pointer to one paired with the one
//!   integer formal every comparison `I < N` bounds an index `I` of it with
//!   ([`Form::Array`]). A function whose address the unit takes has none (an
//!   indirect caller discharges nothing).
//! * **Inferred**: an eligible formal whose mark the body's walk used for a
//!   proof or a discharge. The unit is walked bottom-up as before, with every
//!   still-allowed clause in force at its formal; a clause not used, or one a
//!   call site in the unit did not discharge, is removed and the unit is
//!   walked again, until nothing changes. A recursive edge's callee is read
//!   with the previous pass's clauses (the first pass: every eligible one),
//!   so every call site is checked against the final set. The rows of the
//!   stable pass are the unit's rows. A unit with no eligible formal is
//!   walked once, exactly as before.

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::bounds_contract::{BoundsClause, BoundsContracts};
use qcore_core::null_conditional::Form;
use serde_json::Value;

use super::ast::{self, kids, ty};
use super::conditional::Obligation;
use crate::typed_c_ast::kind;

/// A clause: its form and its text (`quant wellformed #B` or `#B[#N]`).
pub(super) type Clauses = BTreeMap<usize, (Form, String)>;

/// A declared `quant wellformed` clause set of one function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Declared {
    pub(super) parameters: usize,
    pub(super) clauses: Clauses,
    /// The hold, when the declaration is not in force.
    pub(super) held: Option<String>,
}

/// What the walk reads of the well-formed clauses.
#[derive(Clone, Copy)]
pub(super) struct View<'a> {
    /// Functions whose `wellformed_result` is in force.
    pub(super) results: &'a BTreeSet<String>,
    pub(super) declared: &'a BTreeMap<String, Declared>,
    /// This pass's inferred clauses of the callees already walked.
    pub(super) summaries: &'a BTreeMap<String, Clauses>,
    /// The previous pass's (a recursive edge's callee).
    pub(super) fallback: &'a BTreeMap<String, Clauses>,
}

impl View<'_> {
    /// The obligations a call of `callee` with `arguments` actuals carries.
    pub(super) fn obligations(
        &self,
        unit: &ast::Unit,
        callee: &str,
        arguments: usize,
    ) -> Vec<Obligation> {
        if let Some(declared) = self.declared.get(callee) {
            if declared.parameters != arguments {
                return Vec::new();
            }
            return declared
                .clauses
                .iter()
                .map(|(position, (form, text))| Obligation {
                    position: *position,
                    form: form.clone(),
                    text: format!("declared `{callee}` {text}"),
                    held: declared.held.clone(),
                    inferred: false,
                })
                .collect();
        }
        let clauses = self
            .summaries
            .get(callee)
            .or_else(|| self.fallback.get(callee));
        let Some(clauses) = clauses else {
            return Vec::new();
        };
        let parameters = unit
            .definitions
            .get(callee)
            .map_or(0, |d| kids(d).filter(|c| kind(c) == "ParmVarDecl").count());
        if parameters != arguments {
            return Vec::new();
        }
        clauses
            .iter()
            .map(|(position, (form, text))| Obligation {
                position: *position,
                form: form.clone(),
                text: format!("inferred `{callee}` {text}"),
                held: None,
                inferred: true,
            })
            .collect()
    }
}

/// The declared clauses and the well-formed results in force.
pub(super) fn declared(
    contracts: &BoundsContracts,
) -> (BTreeMap<String, Declared>, BTreeSet<String>) {
    let mut clauses = BTreeMap::new();
    let mut results = BTreeSet::new();
    for (name, contract) in contracts.null_declarations() {
        let held = contract.held().then(|| contract.holds().join("; "));
        let mut forms = Clauses::new();
        for entry in &contract.clauses {
            match &entry.clause {
                BoundsClause::Wellformed { parameter, count } => {
                    let Some((position, _)) = contract.parameter(parameter) else {
                        continue;
                    };
                    let form = match count {
                        Some(count) => match contract.parameter(count) {
                            Some((count, _)) => Form::Array { count },
                            None => continue,
                        },
                        None => Form::Message,
                    };
                    forms.insert(position, (form, entry.text.clone()));
                }
                BoundsClause::WellformedResult if held.is_none() => {
                    results.insert(name.clone());
                }
                _ => {}
            }
        }
        if !forms.is_empty() {
            clauses.insert(
                name.clone(),
                Declared {
                    parameters: contract.parameters.len(),
                    clauses: forms,
                    held,
                },
            );
        }
    }
    (clauses, results)
}

/// Every function the unit names other than as a direct callee (its address
/// is taken).
pub(super) fn address_taken(unit: &ast::Unit) -> BTreeSet<String> {
    fn visit(node: &Value, callee_position: bool, out: &mut BTreeSet<String>) {
        match kind(node) {
            "CallExpr" => {
                for (index, child) in kids(node).enumerate() {
                    visit(child, index == 0, out);
                }
            }
            "ImplicitCastExpr" | "ParenExpr"
                if callee_position
                    && (kind(node) == "ParenExpr"
                        || matches!(
                            node["castKind"].as_str(),
                            Some("FunctionToPointerDecay" | "BuiltinFnToFnPtr")
                        )) =>
            {
                for child in kids(node) {
                    visit(child, true, out);
                }
            }
            "DeclRefExpr" => {
                if !callee_position
                    && node["referencedDecl"]["kind"] == "FunctionDecl"
                    && let Some(name) = node["referencedDecl"]["name"].as_str()
                {
                    out.insert(name.to_owned());
                }
            }
            _ => {
                for child in kids(node) {
                    visit(child, false, out);
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    for definition in unit.definitions.values() {
        for child in kids(definition) {
            visit(child, false, &mut out);
        }
    }
    out
}

/// The eligible clauses of one definition (empty when the unit declares no
/// OpenTelemetry message).
pub(super) fn eligible(unit: &ast::Unit, definition: &Value) -> Clauses {
    let mut out = Clauses::new();
    if !unit.protocol.any() {
        return out;
    }
    let formals = kids(definition)
        .filter(|c| kind(c) == "ParmVarDecl")
        .collect::<Vec<_>>();
    let mut taken = BTreeSet::new();
    if let Some(body) = kids(definition).find(|c| kind(c) == "CompoundStmt") {
        ast::address_taken(body, &mut taken);
    }
    let scalars = formals
        .iter()
        .filter(|f| ast::is_integer_type(ty(f)))
        .filter_map(|f| f["id"].as_str().map(str::to_owned))
        .filter(|id| !taken.contains(id))
        .collect::<BTreeSet<_>>();
    for (position, formal) in formals.iter().enumerate() {
        let Some(id) = formal["id"].as_str() else {
            continue;
        };
        if taken.contains(id) {
            continue;
        }
        let name = formal["name"].as_str().unwrap_or("?");
        let spelled = ty(formal);
        if let Some(tag) = unit.protocol.message_of_pointer(unit, spelled)
            && unit.protocol.is_otel_message(&tag)
        {
            out.insert(
                position,
                (Form::Message, format!("quant wellformed #{name}")),
            );
            continue;
        }
        if let Some(tag) = unit.protocol.message_of_array(unit, spelled)
            && unit.protocol.is_otel_message(&tag)
            && let Some(count) = super::conditional::array_count_formal(definition, id, &scalars)
            && let Some(count_position) = formals
                .iter()
                .position(|f| f["id"].as_str() == Some(count.as_str()))
        {
            let count_name = formals[count_position]["name"].as_str().unwrap_or("?");
            out.insert(
                position,
                (
                    Form::Array {
                        count: count_position,
                    },
                    format!("quant wellformed #{name}[#{count_name}]"),
                ),
            );
        }
    }
    out
}
