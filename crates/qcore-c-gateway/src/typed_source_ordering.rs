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

//! Card **FB-LEDGER-LOG-ARGUMENT-ORDER** (gateway rule 92, route T): the
//! operand-ordering reading of a call's argument list.
//!
//! C does not sequence a call's arguments. Route T projects pure reads in AST
//! order under its exclusive-access boundary and refuses an argument list
//! that holds a call beside another read or call ("unsequenced call/read
//! operands require an explicit ordering model"), since a call may write what
//! a sibling reads. This module is that ordering model, for one case only:
//!
//! * **Covered operands.** Side-effect-free reads, and calls to a **getter
//!   whose read-only effect is proved from its body**: exactly one definition
//!   across the caller's unit and the consumer's body units, with the
//!   caller's signature, not variadic, whose body is built only from
//!   `return`, `if` (no init statement, no condition variable), member and
//!   subscript reads, parameter references, integer and string literals,
//!   value casts and non-assigning, non-dividing operators, with no
//!   `volatile` access anywhere ([`prove_read_only`]). The getter's own
//!   arguments must be call-free. No name list proves anything.
//! * **What it decides.** Every covered operand leaves memory unchanged, so
//!   each one's value is the same in every evaluation order: route T may
//!   sequence the operands in AST order (`QCore.LogArgumentOrder.
//!   readOnly_any_order`).
//! * **What it does not touch.** The enclosing call stays an ordinary opaque
//!   `Call` operation, and so does each getter call: route T inlines nothing
//!   and elides nothing, and the summary's readers see both calls as before.
//! * **Kept refused.** An operand with any other call (a callee with no body,
//!   with more than one, with a different signature, or whose body writes,
//!   increments, assigns, calls, declares, loops, jumps or reads `volatile`),
//!   a getter call with a call among its arguments, and every unsequenced
//!   pair outside a call's argument list (an operator's operands, a
//!   subscript, an aggregate), which keep the base refusal.
//!
//! Only a consumer that asks for it gets the reading
//! ([`import_source_functions_ordering_getters`]); every other entry point
//! passes an empty getter set and keeps the base refusal byte for byte.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{
    ControlAdmission, Expr, NodeAdmission, SourceImportProfile, SourceResult, c_type, effects,
    import_with_getters, reject_unsequenced,
};
use crate::legacy_c::{C11TranslationUnit, validate_unrestricted_c11};
use crate::typed_c_ast::{children, function_ast, kind};

/// The getters proved read-only for one import: name to the signature Clang
/// spells for the definition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadOnlyGetters {
    by_name: BTreeMap<String, String>,
}

impl ReadOnlyGetters {
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// Whether `name` with `signature` is a proved getter.
    pub fn admits(&self, name: &str, signature: &str) -> bool {
        self.by_name
            .get(name)
            .is_some_and(|proved| proved == signature)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.by_name.keys().map(String::as_str)
    }
}

/// One operand of a call's argument list as the ordering reading classifies
/// it; `QCore.LogArgumentOrder.Kind` restates it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperandKind {
    /// No read and no call (a literal, a local's value).
    Inert,
    /// Reads memory, calls nothing.
    Read,
    /// Calls only proved getters, each with call-free arguments.
    Getter,
    /// Any other call.
    Opaque,
}

/// The base refusal over kinds: a call beside more than one effectful
/// operand (`reject_unsequenced`).
pub fn base_admits(kinds: &[OperandKind]) -> bool {
    let calls = kinds
        .iter()
        .any(|kind| matches!(kind, OperandKind::Getter | OperandKind::Opaque));
    let effectful = kinds
        .iter()
        .filter(|kind| **kind != OperandKind::Inert)
        .count();
    !calls || effectful <= 1
}

/// The ordering reading: the base answer, or every operand read-only.
pub fn ordered_admits(kinds: &[OperandKind]) -> bool {
    base_admits(kinds) || kinds.iter().all(|kind| *kind != OperandKind::Opaque)
}

pub(super) fn classify(expr: &Expr, getters: &ReadOnlyGetters) -> OperandKind {
    fn read_only(expr: &Expr, getters: &ReadOnlyGetters) -> bool {
        match expr {
            Expr::Local(..) | Expr::Literal(..) => true,
            Expr::Read(_, child)
            | Expr::Cast(_, _, child)
            | Expr::Unary(_, _, child)
            | Expr::Field(_, child, _) => read_only(child, getters),
            Expr::Binary(_, _, left, right) | Expr::Index(_, left, right) => {
                read_only(left, getters) && read_only(right, getters)
            }
            Expr::Aggregate(_, elements) => elements.iter().all(|e| read_only(e, getters)),
            Expr::Call(_, name, signature, arguments) => {
                getters.admits(name, signature) && arguments.iter().all(|a| !effects(a).1)
            }
        }
    }
    match effects(expr) {
        (false, false) => OperandKind::Inert,
        (true, false) => OperandKind::Read,
        _ if read_only(expr, getters) => OperandKind::Getter,
        _ => OperandKind::Opaque,
    }
}

/// A call's argument list: the base check, then, only where it refuses and
/// the consumer proved getters, the ordering reading. A refusal is the base
/// refusal's text.
pub(super) fn check_call_arguments(
    arguments: &[Expr],
    getters: &ReadOnlyGetters,
) -> Result<(), String> {
    let base = reject_unsequenced(&arguments.iter().collect::<Vec<_>>());
    if base.is_ok() || getters.is_empty() {
        return base;
    }
    let kinds = arguments
        .iter()
        .map(|argument| classify(argument, getters))
        .collect::<Vec<_>>();
    if ordered_admits(&kinds) { Ok(()) } else { base }
}

/// The direct callees of every call that is itself an argument (at any depth)
/// of another call in `ast`: the only getters the reading can use.
fn argument_callees(ast: &Value, out: &mut BTreeSet<String>) {
    fn callee(node: &Value) -> Option<&str> {
        let [callee, ..] = children(node) else {
            return None;
        };
        let [reference] = children(callee) else {
            return None;
        };
        (kind(reference) == "DeclRefExpr" && reference["referencedDecl"]["kind"] == "FunctionDecl")
            .then(|| reference["referencedDecl"]["name"].as_str())
            .flatten()
    }
    fn calls_within(node: &Value, out: &mut BTreeSet<String>) {
        if kind(node) == "CallExpr"
            && let Some(name) = callee(node)
        {
            out.insert(name.into());
        }
        for child in children(node) {
            calls_within(child, out);
        }
    }
    if kind(ast) == "CallExpr" {
        for argument in children(ast).iter().skip(1) {
            calls_within(argument, out);
        }
    }
    for child in children(ast) {
        argument_callees(child, out);
    }
}

/// Why a getter body is not proved read-only, or `Ok` with its signature.
pub fn prove_read_only(definition: &Value) -> Result<String, String> {
    if kind(definition) != "FunctionDecl" || definition["variadic"] == true {
        return Err("getter is not a non-variadic function definition".into());
    }
    let Some((body, parameters)) = children(definition).split_last() else {
        return Err("getter has no body".into());
    };
    if kind(body) != "CompoundStmt" {
        return Err("getter has no body".into());
    }
    for parameter in parameters {
        if kind(parameter) != "ParmVarDecl" || !children(parameter).is_empty() {
            return Err(format!("getter declares `{}`", kind(parameter)));
        }
        no_volatile(parameter)?;
    }
    statement(body, 0)?;
    c_type(definition)
}

const MAX_GETTER_DEPTH: usize = 32;

fn no_volatile(node: &Value) -> Result<(), String> {
    let spelled = |key: &str| {
        node["type"][key]
            .as_str()
            .is_some_and(|ty| ty.contains("volatile"))
    };
    if spelled("qualType") || spelled("desugaredQualType") {
        Err("getter reads a volatile object".into())
    } else {
        Ok(())
    }
}

fn statement(node: &Value, depth: usize) -> Result<(), String> {
    if depth > MAX_GETTER_DEPTH {
        return Err("getter body exceeds the bounded depth".into());
    }
    match (kind(node), children(node)) {
        ("CompoundStmt", statements) => statements
            .iter()
            .try_for_each(|statement_node| statement(statement_node, depth + 1)),
        ("NullStmt", []) | ("ReturnStmt", []) => Ok(()),
        ("ReturnStmt", [value]) => expression(value, depth + 1),
        ("IfStmt", [condition, rest @ ..])
            if node["hasInit"] != true && node["hasVar"] != true && rest.len() <= 2 =>
        {
            expression(condition, depth + 1)?;
            rest.iter()
                .try_for_each(|branch| statement(branch, depth + 1))
        }
        _ => Err(named("statement", node)),
    }
}

/// A refusal naming the node and its operator, if any.
fn named(role: &str, node: &Value) -> String {
    let operator = node["opcode"]
        .as_str()
        .map(|op| format!(" `{op}`"))
        .unwrap_or_default();
    format!("getter body holds {role} `{}`{operator}", kind(node))
}

fn expression(node: &Value, depth: usize) -> Result<(), String> {
    if depth > MAX_GETTER_DEPTH {
        return Err("getter body exceeds the bounded depth".into());
    }
    no_volatile(node)?;
    let operands = children(node);
    let admitted = match (kind(node), operands) {
        ("IntegerLiteral" | "StringLiteral", []) => true,
        ("DeclRefExpr", []) => node["referencedDecl"]["kind"] == "ParmVarDecl",
        ("ParenExpr" | "MemberExpr", [_]) => true,
        ("ImplicitCastExpr" | "CStyleCastExpr", [_]) => matches!(
            node["castKind"].as_str(),
            Some(
                "LValueToRValue"
                    | "NoOp"
                    | "BitCast"
                    | "ArrayToPointerDecay"
                    | "IntegralCast"
                    | "IntegralToBoolean"
                    | "PointerToBoolean"
                    | "NullToPointer"
            )
        ),
        ("UnaryOperator", [_]) => {
            matches!(node["opcode"].as_str(), Some("!" | "-" | "~" | "*" | "&"))
        }
        ("BinaryOperator", [_, _]) => matches!(
            node["opcode"].as_str(),
            Some(
                "==" | "!="
                    | "<"
                    | ">"
                    | "<="
                    | ">="
                    | "+"
                    | "-"
                    | "*"
                    | "&"
                    | "|"
                    | "^"
                    | "&&"
                    | "||"
            )
        ),
        ("ArraySubscriptExpr", [_, _]) | ("ConditionalOperator", [_, _, _]) => true,
        _ => false,
    };
    if !admitted {
        return Err(named("expression", node));
    }
    operands
        .iter()
        .try_for_each(|operand| expression(operand, depth + 1))
}

/// The getters of `callers` proved read-only: for each callee called inside
/// another call's argument list, its one definition across `unit` and
/// `bodies`, read by [`prove_read_only`]. A callee with no definition, more
/// than one, or a body outside the reading is simply not a getter.
pub(super) fn prove_getters(
    source: &str,
    unit: &C11TranslationUnit<'_>,
    bodies: &[&C11TranslationUnit<'_>],
    callers: &[&Value],
) -> ReadOnlyGetters {
    let mut candidates = BTreeSet::new();
    for caller in callers {
        argument_callees(caller, &mut candidates);
    }
    let body_sources = bodies
        .iter()
        .filter_map(|body| {
            validate_unrestricted_c11(body)
                .ok()
                .map(|text| (text, *body))
        })
        .collect::<Vec<_>>();
    let mut getters = ReadOnlyGetters::default();
    for name in candidates {
        let definitions = std::iter::once((source, unit))
            .chain(
                body_sources
                    .iter()
                    .map(|(text, body)| (text.as_str(), *body)),
            )
            .filter_map(|(text, body)| function_ast(text, body, &name).ok())
            .collect::<Vec<_>>();
        if let [definition] = definitions.as_slice()
            && let Ok(signature) = prove_read_only(definition)
        {
            getters.by_name.insert(name, signature);
        }
    }
    getters
}

/// As `import_source_functions_admitting_control`, with the ordering reading
/// for each selected function's call argument lists: the getters are proved
/// from their bodies in `unit` or in `bodies` (the units that define them).
/// Every other import keeps the base refusal.
pub fn import_source_functions_ordering_getters(
    unit: &C11TranslationUnit<'_>,
    source_revision: &str,
    functions: &[&str],
    profile: &SourceImportProfile<'_>,
    admission: &NodeAdmission,
    control: &ControlAdmission,
    bodies: &[&C11TranslationUnit<'_>],
) -> Result<Vec<SourceResult>, String> {
    import_with_getters(
        unit,
        source_revision,
        functions,
        profile,
        (admission, control),
        Some(bodies),
    )
}
