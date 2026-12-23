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

//! Card **FB-MBL-APPEND-REGION-IMPORT** (gateway rules 11l(7) and 92):
//! route T's region reading, an opt-in for one consumer.
//!
//! Route T enumerates a function's paths explicitly, so a body whose
//! top-level statements branch independently has a path count that is the
//! product of their branch counts: Fluent Bit's `input_chunk_append_raw` has
//! more than 2^20. The region reading keeps every path, but stores the paths
//! factored at the function's top-level statement boundaries (the *cuts*):
//!
//! * **Nodes.** At each cut, the continuing paths are grouped by a canonical
//!   key of their state: every local's slot, type and (when a later statement
//!   names the local) its symbolic value, with each symbol replaced by its
//!   first-occurrence number and the content of the operation that produced
//!   it; the address-taken set, the next slot, the pending jump, and which
//!   address-taken locals are defined. The first path with a key is the
//!   node's representative.
//! * **Segments.** Each node's representative runs the next statement once,
//!   with route T's own executor. Each continuation is a *segment path*: the
//!   operations it adds, and either its exit node at the next cut or, for a
//!   path that returned or terminated, its closing operations.
//! * **Expansion.** A whole path is a chain of segment paths. Its operations
//!   are the segments' operations with each symbol renamed: a new symbol is
//!   shifted by the difference of the prefix lengths, and a prefix symbol is
//!   mapped through the canonical numbering, which the key makes the same
//!   for every path in the node.
//!
//! Route T's executor never inspects a symbol's index or a prefix
//! operation: it reads locals' values, appends, and numbers by length. So
//! the continuations of two paths with one key are equal up to that
//! renaming, and the expansion of every chain is exactly the explicit
//! enumeration, in its order (`QCore.TypedSourceRegion.region_exact`;
//! `expand_is_explicit` in the unit tests checks it byte for byte on bodies
//! that fit the explicit budget). Nothing is merged, deduplicated or
//! truncated: a node shares only a computation, never a path. The per-path
//! operation budget (512) is checked over the longest chain, and the node
//! count at any cut is held to the import's path budget (at most 1,024);
//! past either the import is Unknown.
//!
//! The reading also carries the card's three narrow lifts, each only under
//! the consumer that asks for it:
//!
//! * **Floating conversions.** `IntegralToFloating` from a promoted integer
//!   type (no fault: every 64-bit integer is in `double`'s range) is read as
//!   a value-neutral cast, and `FloatingToIntegral` as an obligation-bearing
//!   one (its out-of-range fault is kept, never discharged). Floating and
//!   character literals are admitted by the consumer's node admission.
//! * **Out-parameter reads.** A read of an address-taken local whose value a
//!   call invalidated is a memory `Read` of the local's storage (a fresh
//!   symbol per read), only where the local is defined on the path: written
//!   by the body itself before (an initializer or an assignment), or passed
//!   to a callee whose one definition writes that out-parameter before any
//!   other statement can return ([`prove_out_writers`]). Otherwise the base
//!   refusal stays: the storage may be indeterminate.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use serde_json::Value;

use super::{
    ControlAdmission, Expr, NodeAdmission, Path, SourceExpression, SourceImportProfile,
    SourceOperation, SourcePath, SourceValue, Stmt, c_type, control, execute, finish, import_each,
    prepare, value,
};
use crate::legacy_c::{C11TranslationUnit, validate_unrestricted_c11};
use crate::typed_c_ast::{children, function_ast, kind};
use crate::typed_source_nodes::OPERAND_TYPES;

/// The floating conversions the region reading admits, with their fault and
/// the classification this consumer gives them; `QCore.TypedSourceRegion.
/// castTable` restates it.
pub const CAST_TABLE: [(&str, bool, &str); 2] = [
    ("IntegralToFloating", false, "value-neutral"),
    ("FloatingToIntegral", true, "obligation-bearing"),
];

const FLOATING_TYPES: [&str; 3] = ["float", "double", "long double"];

/// What one region import admits beyond route T's base reading.
#[derive(Debug, Default)]
pub(super) struct Reading {
    /// Callee name to its definition's signature and the out-parameters it
    /// writes before any return.
    writers: BTreeMap<String, (String, BTreeSet<usize>)>,
}

thread_local! {
    static READING: RefCell<Option<Rc<Reading>>> = const { RefCell::new(None) };
}

/// Card UNIT-CFG-BUILD-REUSE: whether no region import is running.
pub(crate) fn idle() -> bool {
    active().is_none()
}

fn active() -> Option<Rc<Reading>> {
    READING.with(|reading| reading.borrow().clone())
}

/// Restores the thread's previous reading on drop, a panic included.
struct Scope(Option<Rc<Reading>>);

impl Drop for Scope {
    fn drop(&mut self) {
        let previous = self.0.take();
        READING.with(|reading| *reading.borrow_mut() = previous);
    }
}

fn with_reading<T>(reading: Reading, run: impl FnOnce() -> T) -> T {
    let previous = READING.with(|current| current.borrow_mut().replace(Rc::new(reading)));
    let _scope = Scope(previous);
    run()
}

/// Hook in the importer: a floating conversion this reading admits, by
/// Clang's cast kind. `None` outside a region import or for any other node.
pub(super) fn floating_cast(node: &Value) -> Result<Option<String>, String> {
    if active().is_none() || !matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        return Ok(None);
    }
    let [operand] = children(node) else {
        return Ok(None);
    };
    let (from, to) = (c_type(operand)?, c_type(node)?);
    let admitted = match node["castKind"].as_str() {
        Some("IntegralToFloating") => {
            OPERAND_TYPES.contains(&from.as_str()) && FLOATING_TYPES.contains(&to.as_str())
        }
        Some("FloatingToIntegral") => {
            FLOATING_TYPES.contains(&from.as_str()) && OPERAND_TYPES.contains(&to.as_str())
        }
        _ => false,
    };
    Ok(admitted.then(|| node["castKind"].as_str().unwrap_or_default().to_owned()))
}

/// Hook in the importer: a block-scope compound literal of a complete array
/// type `T[N]` initialised with exactly `N` elements (no implicit fill), as
/// a call passes Fluent Bit's metric label arrays. Its elements, read as an
/// ordered aggregate (layout and lifetime stay the consumer's obligations);
/// `None` outside a region import or for any other node.
pub(super) fn array_literal(node: &Value) -> Result<Option<&[Value]>, String> {
    if active().is_none() || kind(node) != "CompoundLiteralExpr" || node["fileScope"] == true {
        return Ok(None);
    }
    let [list] = children(node) else {
        return Ok(None);
    };
    let ty = c_type(node)?;
    let Some(count) = ty
        .strip_suffix(']')
        .and_then(|rest| rest.rsplit_once('['))
        .and_then(|(_, count)| count.parse::<usize>().ok())
    else {
        return Ok(None);
    };
    if kind(list) != "InitListExpr"
        || c_type(list)? != ty
        || list.get("array_filler").is_some()
        || children(list).len() != count
    {
        return Ok(None);
    }
    Ok(Some(children(list)))
}

fn address_of(value: &SourceValue, local: usize) -> bool {
    matches!(&value.expression, SourceExpression::Unary { operator, value }
        if operator == "&" && value.expression == (SourceExpression::LocalStorage { local }))
}

/// Whether the address-taken local in `slot` is defined on `path`: written
/// by the body (a `LocalWrite`), or passed to a proved out-parameter writer.
fn defined(path: &Path, slot: usize, reading: &Reading) -> bool {
    path.operations.iter().any(|operation| match operation {
        SourceOperation::LocalWrite { local, .. } => *local == slot,
        SourceOperation::Call {
            function,
            signature,
            arguments,
            ..
        } => reading
            .writers
            .get(function)
            .filter(|(proved, _)| proved == signature)
            .is_some_and(|(_, written)| {
                written
                    .iter()
                    .any(|at| arguments.get(*at).is_some_and(|a| address_of(a, slot)))
            }),
        _ => false,
    })
}

/// Hook in `Path::read`: the memory read of an address-taken, defined local
/// whose tracked value a call or indirect write invalidated. `None` keeps
/// route T's refusal.
pub(super) fn out_parameter_read(
    path: &mut Path,
    id: &str,
    ty: &str,
) -> Result<Option<SourceValue>, String> {
    let Some(reading) = active() else {
        return Ok(None);
    };
    let Some((slot, declared, _)) = path.locals.get(id).cloned() else {
        return Ok(None);
    };
    if !path.addressed.contains(id) || declared != ty || !defined(path, slot, &reading) {
        return Ok(None);
    }
    let operation = path.push(SourceOperation::Read {
        place: value(ty.into(), SourceExpression::LocalStorage { local: slot }),
    })?;
    Ok(Some(value(
        ty.into(),
        SourceExpression::Symbol { operation },
    )))
}

// ---------------------------------------------------------------------------
// Out-parameter writers, proved from the callee's one body.
// ---------------------------------------------------------------------------

fn strip(mut node: &Value) -> &Value {
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") && children(node).len() == 1 {
        node = &children(node)[0];
    }
    node
}

/// Whether `node` can change memory or leave the function: a call, an
/// assignment, an increment or a statement expression anywhere inside.
fn effectful(node: &Value) -> bool {
    match kind(node) {
        "CallExpr" | "CompoundAssignOperator" | "StmtExpr" => true,
        "BinaryOperator" if node["opcode"] == "=" => true,
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => true,
        _ => children(node).iter().any(effectful),
    }
}

/// The out-parameters `definition` writes before any statement that can
/// return: the parameter indices `i` with a top-level `*pᵢ = e;` that only
/// effect-free declarations and such writes precede. Each one is written on
/// every return of the function.
pub fn written_out_parameters(definition: &Value) -> Result<BTreeSet<usize>, String> {
    let Some((body, parameters)) = children(definition).split_last() else {
        return Err("no body".into());
    };
    if kind(body) != "CompoundStmt" || definition["variadic"] == true {
        return Err("not a plain definition".into());
    }
    let ids: Vec<&str> = parameters
        .iter()
        .map(|parameter| parameter["id"].as_str().unwrap_or_default())
        .collect();
    let mut written = BTreeSet::new();
    for statement in children(body) {
        match (kind(statement), children(statement)) {
            ("DeclStmt", _) if !effectful(statement) => {}
            ("BinaryOperator", [left, right])
                if statement["opcode"] == "=" && !effectful(right) =>
            {
                let left = strip(left);
                let [pointer] = children(left) else { break };
                let pointer = strip(pointer);
                if kind(left) != "UnaryOperator"
                    || left["opcode"] != "*"
                    || kind(pointer) != "DeclRefExpr"
                    || pointer["referencedDecl"]["kind"] != "ParmVarDecl"
                {
                    break;
                }
                let Some(at) = ids
                    .iter()
                    .position(|id| pointer["referencedDecl"]["id"] == *id)
                else {
                    break;
                };
                written.insert(at);
            }
            _ => break,
        }
    }
    Ok(written)
}

/// Callees of `caller` passed a local's address, mapped to the out-parameters
/// their one definition (across `unit` and `bodies`) writes before any
/// return. A callee with no definition, more than one, or none written is
/// absent.
fn prove_out_writers(
    source: &str,
    unit: &C11TranslationUnit<'_>,
    bodies: &[&C11TranslationUnit<'_>],
    caller: &Value,
) -> BTreeMap<String, (String, BTreeSet<usize>)> {
    fn callees(node: &Value, found: &mut BTreeSet<String>) {
        if kind(node) == "CallExpr"
            && let [callee, arguments @ ..] = children(node)
            && arguments.iter().any(|argument| {
                let argument = strip(argument);
                kind(argument) == "UnaryOperator" && argument["opcode"] == "&"
            })
            && let [reference] = children(callee)
            && let Some(name) = reference["referencedDecl"]["name"].as_str()
        {
            found.insert(name.into());
        }
        for child in children(node) {
            callees(child, found);
        }
    }
    let mut candidates = BTreeSet::new();
    callees(caller, &mut candidates);
    let texts: Vec<_> = bodies
        .iter()
        .filter_map(|body| {
            validate_unrestricted_c11(body)
                .ok()
                .map(|text| (text, *body))
        })
        .collect();
    let mut writers = BTreeMap::new();
    for name in candidates {
        let definitions: Vec<_> = std::iter::once((source, unit))
            .chain(texts.iter().map(|(text, body)| (text.as_str(), *body)))
            .filter_map(|(text, body)| function_ast(text, body, &name).ok())
            .collect();
        if let [definition] = definitions.as_slice()
            && let (Ok(signature), Ok(written)) =
                (c_type(definition), written_out_parameters(definition))
            && !written.is_empty()
        {
            writers.insert(name, (signature, written));
        }
    }
    writers
}

// ---------------------------------------------------------------------------
// The factored path set.
// ---------------------------------------------------------------------------

/// One node at a cut: its representative's operations so far, and the
/// prefix symbols its state names, in canonical order.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    prefix: Vec<SourceOperation>,
    symbols: Vec<usize>,
}

/// One continuation of a node over one top-level statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentPath {
    /// The node at the cut before the statement.
    pub entry: usize,
    /// The operations this statement adds after the entry representative's
    /// prefix (numbered as on that representative), with the closing
    /// operations of a path that ended here.
    pub operations: Vec<SourceOperation>,
    /// The node at the next cut, or `None` for a path that ended.
    pub exit: Option<usize>,
    /// The exit state's prefix symbols in canonical order, numbered as on the
    /// entry representative followed by `operations`.
    exit_symbols: Vec<usize>,
}

/// A function's paths, factored at its top-level statements. Construction
/// is private to the region reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionSummary {
    function: String,
    source_revision: String,
    signature: String,
    nodes: Vec<Vec<Node>>,
    segments: Vec<Vec<SegmentPath>>,
}

/// A region import's result for one function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegionResult {
    Summary(RegionSummary),
    Unknown { function: String, reason: String },
}

/// A chain of segment paths over a span of cuts, expanded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanPath {
    /// The entry node's representative prefix, then the chain's operations.
    pub path: SourcePath,
    /// Where the span's own operations start in `path`.
    pub start: usize,
    /// Whether the chain ended (returned or terminated) inside the span.
    pub ended: bool,
}

fn rename_value(
    value: &SourceValue,
    rename: &impl Fn(usize) -> Result<usize, String>,
) -> Result<SourceValue, String> {
    use SourceExpression as E;
    let boxed = |inner: &SourceValue| rename_value(inner, rename).map(Box::new);
    let expression = match &value.expression {
        E::Symbol { operation } => E::Symbol {
            operation: rename(*operation)?,
        },
        E::Cast { cast, value } => E::Cast {
            cast: cast.clone(),
            value: boxed(value)?,
        },
        E::Unary { operator, value } => E::Unary {
            operator: operator.clone(),
            value: boxed(value)?,
        },
        E::Binary {
            operator,
            left,
            right,
        } => E::Binary {
            operator: operator.clone(),
            left: boxed(left)?,
            right: boxed(right)?,
        },
        E::Field { base, name } => E::Field {
            base: boxed(base)?,
            name: name.clone(),
        },
        E::Index { base, index } => E::Index {
            base: boxed(base)?,
            index: boxed(index)?,
        },
        E::Aggregate { elements } => E::Aggregate {
            elements: elements
                .iter()
                .map(|element| rename_value(element, rename))
                .collect::<Result<_, _>>()?,
        },
        other => other.clone(),
    };
    Ok(SourceValue {
        c_type: value.c_type.clone(),
        expression,
    })
}

fn rename_operation(
    operation: &SourceOperation,
    rename: &impl Fn(usize) -> Result<usize, String>,
) -> Result<SourceOperation, String> {
    use SourceOperation as O;
    let v = |value: &SourceValue| rename_value(value, rename);
    let region = |region: &super::SourceRegion| -> Result<Box<super::SourceRegion>, String> {
        Ok(Box::new(super::SourceRegion {
            operations: region
                .operations
                .iter()
                .map(|operation| rename_operation(operation, rename))
                .collect::<Result<_, _>>()?,
            result: rename_value(&region.result, rename)?,
        }))
    };
    Ok(match operation {
        O::ScanLoop {
            local,
            initial,
            header,
            matches,
            early_return,
            increment,
        } => O::ScanLoop {
            local: *local,
            initial: v(initial)?,
            header: region(header)?,
            matches: region(matches)?,
            early_return: region(early_return)?,
            increment: v(increment)?,
        },
        O::Read { place } => O::Read { place: v(place)? },
        O::Write { place, value } => O::Write {
            place: v(place)?,
            value: v(value)?,
        },
        O::LocalWrite { local, value } => O::LocalWrite {
            local: *local,
            value: v(value)?,
        },
        O::Call {
            function,
            signature,
            arguments,
            result_type,
        } => O::Call {
            function: function.clone(),
            signature: signature.clone(),
            arguments: arguments.iter().map(v).collect::<Result<_, _>>()?,
            result_type: result_type.clone(),
        },
        O::Guard { condition, taken } => O::Guard {
            condition: v(condition)?,
            taken: *taken,
        },
        O::ReturnValue { value } => O::ReturnValue { value: v(value)? },
        other => other.clone(),
    })
}

/// The canonical key of a continuing path's state at a cut, and its prefix
/// symbols in canonical order. `live` holds the locals a later statement
/// names; the others' values cannot reach a later operation.
fn canonical(
    path: &Path,
    live: &BTreeSet<String>,
    reading: &Reading,
) -> Result<(String, Vec<usize>), String> {
    struct Canon<'p> {
        operations: &'p [SourceOperation],
        numbers: BTreeMap<usize, usize>,
        symbols: Vec<usize>,
        contents: Vec<String>,
    }
    impl Canon<'_> {
        fn value(&mut self, value: &SourceValue) -> Result<SourceValue, String> {
            // Number every symbol first (with its producer's content), then
            // rename through the numbering.
            let mut found = Vec::new();
            super::visit_value(value, |inner| {
                if let SourceExpression::Symbol { operation } = inner.expression {
                    found.push(operation);
                }
                Ok(())
            })?;
            for operation in found {
                self.number(operation)?;
            }
            let numbers = &self.numbers;
            rename_value(value, &|operation| {
                numbers
                    .get(&operation)
                    .copied()
                    .ok_or_else(|| "unnumbered region symbol".to_owned())
            })
        }

        fn number(&mut self, operation: usize) -> Result<(), String> {
            if self.numbers.contains_key(&operation) {
                return Ok(());
            }
            let number = self.symbols.len();
            self.numbers.insert(operation, number);
            self.symbols.push(operation);
            self.contents.push(String::new());
            let content = match self.operations.get(operation) {
                Some(SourceOperation::Read { place }) => {
                    format!("read {:?}", self.value(place)?)
                }
                Some(SourceOperation::Call {
                    function,
                    signature,
                    arguments,
                    result_type,
                }) => {
                    let arguments = arguments
                        .iter()
                        .map(|argument| self.value(argument))
                        .collect::<Result<Vec<_>, _>>()?;
                    format!("call {function} {signature} {result_type} {arguments:?}")
                }
                _ => return Err("region symbol without a read or call producer".into()),
            };
            self.contents[number] = content;
            Ok(())
        }
    }
    let mut canon = Canon {
        operations: &path.operations,
        numbers: BTreeMap::new(),
        symbols: Vec::new(),
        contents: Vec::new(),
    };
    let mut locals = Vec::new();
    for (id, (slot, ty, current)) in &path.locals {
        let current = match current {
            Some(current) if live.contains(id) => Some(canon.value(current)?),
            _ => None,
        };
        let is_defined =
            live.contains(id) && path.addressed.contains(id) && defined(path, *slot, reading);
        locals.push((id, slot, ty, live.contains(id), current, is_defined));
    }
    let key = format!(
        "{:?}",
        (
            path.next_local,
            &path.addressed,
            &path.jump,
            locals,
            &canon.contents
        )
    );
    Ok((key, canon.symbols))
}

fn expression_mentions(expr: &Expr, found: &mut BTreeSet<String>) {
    match expr {
        Expr::Local(id, _) => {
            found.insert(id.clone());
        }
        Expr::Literal(_) => {}
        Expr::Cast(_, _, inner) | Expr::Unary(_, _, inner) | Expr::Read(_, inner) => {
            expression_mentions(inner, found)
        }
        Expr::Field(_, base, _) => expression_mentions(base, found),
        Expr::Binary(_, _, left, right) | Expr::Index(_, left, right) => {
            expression_mentions(left, found);
            expression_mentions(right, found);
        }
        Expr::Call(_, _, _, arguments) | Expr::Aggregate(_, arguments) => {
            for argument in arguments {
                expression_mentions(argument, found);
            }
        }
    }
}

/// Every local a statement names, in any position.
fn mentions(statement: &Stmt, found: &mut BTreeSet<String>) {
    let e = |expr: &Expr, found: &mut BTreeSet<String>| expression_mentions(expr, found);
    match statement {
        Stmt::Block(statements) => statements.iter().for_each(|inner| mentions(inner, found)),
        Stmt::Declare(id, _, initial) => {
            found.insert(id.clone());
            if let Some(initial) = initial {
                e(initial, found);
            }
        }
        Stmt::Assign(place, expr) | Stmt::OrAssign(place, expr) => {
            e(place, found);
            e(expr, found);
        }
        Stmt::Compound(place, _, _, _, _, expr) => {
            e(place, found);
            e(expr, found);
        }
        Stmt::Increment(place, _, _) => e(place, found),
        Stmt::Call(expr) | Stmt::NoReturnCall(expr) => e(expr, found),
        Stmt::DoOnce(body, condition) => {
            mentions(body, found);
            e(condition, found);
        }
        Stmt::ScanLoop(initial, id, _, header, matches, early_return) => {
            found.insert(id.clone());
            mentions(initial, found);
            e(header, found);
            e(matches, found);
            e(early_return, found);
        }
        Stmt::If(condition, yes, no) => {
            e(condition, found);
            mentions(yes, found);
            if let Some(no) = no {
                mentions(no, found);
            }
        }
        Stmt::Return(result) => {
            if let Some(result) = result {
                e(result, found);
            }
        }
        Stmt::Switch(controlling, items) => {
            e(controlling, found);
            for item in items {
                match item {
                    control::SwitchItem::Case(expr) => e(expr, found),
                    control::SwitchItem::Default => {}
                    control::SwitchItem::Statement(inner) => mentions(inner, found),
                }
            }
        }
        Stmt::Label(_, inner) => mentions(inner, found),
        Stmt::Jump(_) => {}
    }
}

/// End the function block's locals on a path that leaves it, innermost
/// first, as route T's block exit does.
fn end_block(path: &mut Path, declared: &[String]) -> Result<(), String> {
    for id in declared.iter().rev() {
        if let Some((local, _, _)) = path.locals.remove(id) {
            path.push(SourceOperation::LocalEnd { local })?;
        }
    }
    Ok(())
}

/// The nodes at each cut and the segment paths of each statement.
type Graph = (Vec<Vec<Node>>, Vec<Vec<SegmentPath>>);

fn run_regions(
    statement: &Stmt,
    start: Path,
    return_type: &str,
    control: &ControlAdmission,
    reading: &Reading,
) -> Result<Graph, String> {
    let Stmt::Block(statements) = statement else {
        return Err("region reading requires a function block".into());
    };
    let declared: Vec<String> = statements
        .iter()
        .filter_map(|statement| match statement {
            Stmt::Declare(id, _, _) => Some(id.clone()),
            _ => None,
        })
        .collect();
    // later[k]: the locals statements k.. name.
    let mut later = vec![BTreeSet::new(); statements.len() + 1];
    for index in (0..statements.len()).rev() {
        let mut found = later[index + 1].clone();
        mentions(&statements[index], &mut found);
        later[index] = found;
    }
    let limit = super::budget::max_paths();
    let mut representatives = vec![start];
    let mut nodes = vec![vec![Node {
        prefix: Vec::new(),
        symbols: Vec::new(),
    }]];
    let mut segments = Vec::new();
    for index in 0..=statements.len() {
        let mut next: Vec<Path> = Vec::new();
        let mut next_nodes: Vec<Node> = Vec::new();
        let mut keys: HashMap<String, usize> = HashMap::new();
        let mut segment = Vec::new();
        for (entry, representative) in representatives.iter().enumerate() {
            let start = representative.operations.len();
            let continuations = if index == statements.len() {
                vec![representative.clone()]
            } else {
                let mut frontier = vec![representative.clone()];
                control::enter_statement(statements, index, &mut frontier)?;
                execute(&statements[index], frontier)?
            };
            for mut continuation in continuations {
                let ends =
                    continuation.returned || continuation.terminated || index == statements.len();
                if ends {
                    end_block(&mut continuation, &declared)?;
                    let closed = finish(continuation, return_type, control)?;
                    segment.push(SegmentPath {
                        entry,
                        operations: closed.operations[start..].to_vec(),
                        exit: None,
                        exit_symbols: Vec::new(),
                    });
                    continue;
                }
                let (key, symbols) = canonical(&continuation, &later[index + 1], reading)?;
                let operations = continuation.operations[start..].to_vec();
                let exit = match keys.get(&key) {
                    Some(found) => *found,
                    None => {
                        next_nodes.push(Node {
                            prefix: continuation.operations.clone(),
                            symbols: symbols.clone(),
                        });
                        next.push(continuation);
                        keys.insert(key, next.len() - 1);
                        if next.len() > limit {
                            return Err("region node limit exceeded".into());
                        }
                        next.len() - 1
                    }
                };
                segment.push(SegmentPath {
                    entry,
                    operations,
                    exit: Some(exit),
                    exit_symbols: symbols,
                });
            }
        }
        segments.push(segment);
        if index < statements.len() {
            nodes.push(next_nodes);
        }
        representatives = next;
    }
    Ok((nodes, segments))
}

impl RegionSummary {
    pub fn function(&self) -> &str {
        &self.function
    }
    pub fn source_revision(&self) -> &str {
        &self.source_revision
    }
    pub fn signature(&self) -> &str {
        &self.signature
    }

    /// The number of cuts' segments: the function's top-level statements,
    /// plus the block's end.
    pub fn segment_count(&self) -> usize {
        self.segments.len()
    }

    /// The nodes at each cut.
    pub fn widths(&self) -> Vec<usize> {
        self.nodes.iter().map(Vec::len).collect()
    }

    /// The segment paths of segment `index`.
    pub fn segment(&self, index: usize) -> &[SegmentPath] {
        &self.segments[index]
    }

    /// The first segment whose operations call `function`.
    pub fn first_segment_calling(&self, function: &str) -> Option<usize> {
        self.segments.iter().position(|segment| {
            segment.iter().any(|path| {
                path.operations.iter().any(
                    |operation| matches!(operation, SourceOperation::Call { function: f, .. } if f == function),
                )
            })
        })
    }

    /// The number of whole paths (chains), counted without expanding them.
    pub fn path_count(&self) -> u128 {
        self.fold(
            |_, _| 0u128,
            |_, rest| rest.unwrap_or(1),
            u128::saturating_add,
        )
    }

    /// The longest whole path's operation count.
    pub fn longest_path(&self) -> usize {
        self.fold(
            |_, _| 0usize,
            |path, rest| path.operations.len() + rest.unwrap_or(0),
            usize::max,
        )
    }

    // A fold over chains from the first node: `leaf` seeds a node with no
    // segment paths, `link` combines one segment path with its exit's value
    // (`None` when it ended), and `join` combines a node's segment paths.
    fn fold<T: Copy>(
        &self,
        leaf: impl Fn(usize, usize) -> T,
        link: impl Fn(&SegmentPath, Option<T>) -> T,
        join: impl Fn(T, T) -> T,
    ) -> T {
        let mut values: Vec<T> = Vec::new();
        for index in (0..self.segments.len()).rev() {
            let width = self.nodes[index].len();
            let mut current: Vec<Option<T>> = vec![None; width];
            for path in &self.segments[index] {
                let rest = path.exit.map(|exit| values[exit]);
                let one = link(path, rest);
                current[path.entry] = Some(match current[path.entry] {
                    Some(prior) => join(prior, one),
                    None => one,
                });
            }
            values = current
                .into_iter()
                .enumerate()
                .map(|(node, value)| value.unwrap_or_else(|| leaf(index, node)))
                .collect();
        }
        values[0]
    }

    /// Every chain from cut `from` to cut `to` (or to its end inside the
    /// span), each after its entry node's representative prefix. A chain's
    /// own operations are renamed exactly as the whole path's are.
    pub fn span(&self, from: usize, to: usize, limit: usize) -> Result<Vec<SpanPath>, String> {
        let mut output = Vec::new();
        self.for_each_span(from, to, limit, |span| {
            output.push(span.clone());
            Ok(())
        })?;
        Ok(output)
    }

    /// `span` as a visitor (card APPEND-REGION-MEMORY): the same chains in
    /// the same depth-first order, renamed the same way, with the same
    /// `start` and `ended`, each handed to `visit` as it is completed. The
    /// limit counts visited chains exactly as `span` counts pushed ones and
    /// refuses the `limit + 1`-th with the same text, before `visit` sees it.
    /// Only the current chain is held (one operation list, extended and cut
    /// back per depth), so a reader that folds each chain needs memory for
    /// one path, not for every chain. An error from `visit` stops the walk
    /// and is returned.
    pub fn for_each_span(
        &self,
        from: usize,
        to: usize,
        limit: usize,
        mut visit: impl FnMut(&SpanPath) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut walk = SpanWalk {
            region: self,
            to,
            limit,
            visited: 0,
            current: SpanPath {
                path: SourcePath {
                    operations: Vec::new(),
                },
                start: 0,
                ended: false,
            },
            visit: &mut visit,
        };
        for (entry, node) in self.nodes[from].iter().enumerate() {
            walk.current.path.operations.clear();
            walk.current.path.operations.extend_from_slice(&node.prefix);
            walk.current.start = node.prefix.len();
            walk.step(from, entry, &node.symbols)?;
        }
        Ok(())
    }

    /// The vector-building walk `span` used before APPEND-REGION-MEMORY,
    /// kept for the equivalence test against `for_each_span`.
    #[cfg(test)]
    pub(crate) fn span_by_vector(
        &self,
        from: usize,
        to: usize,
        limit: usize,
    ) -> Result<Vec<SpanPath>, String> {
        let mut output = Vec::new();
        for (entry, node) in self.nodes[from].iter().enumerate() {
            self.walk(
                from,
                to,
                entry,
                node.prefix.clone(),
                node.symbols.clone(),
                node.prefix.len(),
                &mut output,
                limit,
            )?;
        }
        Ok(output)
    }

    /// Every whole path, expanded (at most `limit`).
    pub fn expand(&self, limit: usize) -> Result<Vec<SourcePath>, String> {
        Ok(self
            .span(0, self.segments.len(), limit)?
            .into_iter()
            .map(|span| span.path)
            .collect())
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn walk(
        &self,
        index: usize,
        to: usize,
        entry: usize,
        operations: Vec<SourceOperation>,
        symbols: Vec<usize>,
        start: usize,
        output: &mut Vec<SpanPath>,
        limit: usize,
    ) -> Result<(), String> {
        if index == to {
            if output.len() >= limit {
                return Err("region span limit exceeded".into());
            }
            output.push(SpanPath {
                path: SourcePath { operations },
                start,
                ended: false,
            });
            return Ok(());
        }
        let node = &self.nodes[index][entry];
        let (base, actual) = (node.prefix.len(), operations.len());
        let rename = |operation: usize| -> Result<usize, String> {
            if operation >= base {
                Ok(operation - base + actual)
            } else {
                node.symbols
                    .iter()
                    .position(|symbol| *symbol == operation)
                    .map(|at| symbols[at])
                    .ok_or_else(|| "region continuation names an unkeyed prefix symbol".into())
            }
        };
        for path in self.segments[index]
            .iter()
            .filter(|path| path.entry == entry)
        {
            let mut whole = operations.clone();
            for operation in &path.operations {
                whole.push(rename_operation(operation, &rename)?);
            }
            match path.exit {
                None => {
                    if output.len() >= limit {
                        return Err("region span limit exceeded".into());
                    }
                    output.push(SpanPath {
                        path: SourcePath { operations: whole },
                        start,
                        ended: true,
                    });
                }
                Some(exit) => {
                    let exit_symbols = path
                        .exit_symbols
                        .iter()
                        .map(|symbol| rename(*symbol))
                        .collect::<Result<_, _>>()?;
                    self.walk(
                        index + 1,
                        to,
                        exit,
                        whole,
                        exit_symbols,
                        start,
                        output,
                        limit,
                    )?;
                }
            }
        }
        Ok(())
    }
}

/// `RegionSummary::for_each_span`'s state: the chain being built and the
/// count of chains visited.
struct SpanWalk<'r, 'v> {
    region: &'r RegionSummary,
    to: usize,
    limit: usize,
    visited: usize,
    current: SpanPath,
    visit: &'v mut dyn FnMut(&SpanPath) -> Result<(), String>,
}

impl SpanWalk<'_, '_> {
    /// The vector walk's step at cut `index`, node `entry`, whose prefix
    /// symbols are `symbols` in the current chain; the current chain is
    /// restored to its length on entry after each segment path.
    fn step(&mut self, index: usize, entry: usize, symbols: &[usize]) -> Result<(), String> {
        if index == self.to {
            return self.emit(false);
        }
        let region = self.region;
        let node = &region.nodes[index][entry];
        let (base, actual) = (node.prefix.len(), self.current.path.operations.len());
        let rename = |operation: usize| -> Result<usize, String> {
            if operation >= base {
                Ok(operation - base + actual)
            } else {
                node.symbols
                    .iter()
                    .position(|symbol| *symbol == operation)
                    .map(|at| symbols[at])
                    .ok_or_else(|| "region continuation names an unkeyed prefix symbol".into())
            }
        };
        for path in region.segments[index]
            .iter()
            .filter(|path| path.entry == entry)
        {
            for operation in &path.operations {
                let renamed = rename_operation(operation, &rename)?;
                self.current.path.operations.push(renamed);
            }
            match path.exit {
                None => self.emit(true)?,
                Some(exit) => {
                    let exit_symbols = path
                        .exit_symbols
                        .iter()
                        .map(|symbol| rename(*symbol))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.step(index + 1, exit, &exit_symbols)?;
                }
            }
            self.current.path.operations.truncate(actual);
        }
        Ok(())
    }

    /// One completed chain: refused past the limit, as `span` refuses its
    /// `limit + 1`-th push, else visited.
    fn emit(&mut self, ended: bool) -> Result<(), String> {
        if self.visited >= self.limit {
            return Err("region span limit exceeded".into());
        }
        self.visited += 1;
        self.current.ended = ended;
        (self.visit)(&self.current)
    }
}

/// Route T's explicit enumeration under a region import's reading (the same
/// lifts, the same budget), for the exactness tests: the region expansion
/// must be this list, in this order.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn explicit_under_reading(
    unit: &C11TranslationUnit<'_>,
    functions: &[&str],
    profile: &SourceImportProfile<'_>,
    admission: &NodeAdmission,
    control: &ControlAdmission,
    bodies: &[&C11TranslationUnit<'_>],
    budget: super::budget::PathBudget,
) -> Result<Vec<Result<Vec<SourcePath>, String>>, String> {
    let results = super::budget::with_budget(budget, || {
        import_each(
            unit,
            functions,
            profile,
            (admission, control),
            Some(bodies),
            |read| {
                let reading = Reading {
                    writers: prove_out_writers(read.source, unit, bodies, read.ast),
                };
                with_reading(reading, || {
                    let prepared = prepare(
                        read.ast,
                        read.function,
                        read.fields,
                        read.constants,
                        read.arrays,
                        (profile, admission, control, read.getters),
                    )?;
                    execute(&prepared.statement, vec![prepared.path])?
                        .into_iter()
                        .map(|path| finish(path, &prepared.return_type, control))
                        .collect::<Result<Vec<_>, _>>()
                })
            },
        )
    })?;
    Ok(results.into_iter().map(|(_, result)| result).collect())
}

/// The region import: route T's reading of each selected function, factored
/// at its top-level statements, under `admission` and `control`, with the
/// ordering reading's getters and the out-parameter writers proved from
/// `unit` and `bodies`, and at most `budget` nodes per cut.
#[allow(clippy::too_many_arguments)]
pub fn import_source_functions_regions(
    unit: &C11TranslationUnit<'_>,
    source_revision: &str,
    functions: &[&str],
    profile: &SourceImportProfile<'_>,
    admission: &NodeAdmission,
    control: &ControlAdmission,
    bodies: &[&C11TranslationUnit<'_>],
    budget: super::budget::PathBudget,
) -> Result<Vec<RegionResult>, String> {
    let results = super::budget::with_budget(budget, || {
        import_each(
            unit,
            functions,
            profile,
            (admission, control),
            Some(bodies),
            |read| {
                let reading = Reading {
                    writers: prove_out_writers(read.source, unit, bodies, read.ast),
                };
                with_reading(reading, || {
                    let prepared = prepare(
                        read.ast,
                        read.function,
                        read.fields,
                        read.constants,
                        read.arrays,
                        (profile, admission, control, read.getters),
                    )?;
                    let reading = active().unwrap_or_default();
                    let (nodes, segments) = run_regions(
                        &prepared.statement,
                        prepared.path,
                        &prepared.return_type,
                        control,
                        &reading,
                    )?;
                    let summary = RegionSummary {
                        function: read.function.into(),
                        source_revision: source_revision.into(),
                        signature: prepared.signature,
                        nodes,
                        segments,
                    };
                    if summary.longest_path() > super::MAX_OPERATIONS {
                        return Err("callback operation limit exceeded".into());
                    }
                    Ok(summary)
                })
            },
        )
    })?;
    Ok(results
        .into_iter()
        .map(|(function, result)| match result {
            Ok(summary) => RegionResult::Summary(summary),
            Err(reason) => RegionResult::Unknown { function, reason },
        })
        .collect())
}
