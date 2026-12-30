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

//! Cards **MAY-ALIAS-FILE-SCOPE-NAME** and **MAY-ALIAS-LOADED-POINTER** (rule
//! 5f): the record reads whose pointer is no parameter or local.
//!
//! The typed rules relate a read to the released names through the declared
//! class of the *name* it starts from. A file-scope name has no class there,
//! and a pointer read from memory in the same expression has no name. This
//! reader finds both in Clang's tree, for every statement at once, however the
//! statement was lowered: each record a statement reads, writes or passes to a
//! call is kept with the released names that may point to it
//! ([`crate::may_alias::source_read_obliges`]), on the nodes of that
//! statement. A release through a file-scope name is related to the reads of
//! parameters and locals the same way, and so are two names of the body (card
//! MAY-ALIAS-POINTER-MEMBER-TEST): the typed rules ask nothing about a branch
//! on a pointer member.
//!
//! Card **MAY-ALIAS-RELEASED-PLACE**: a release through a pointer with no plain
//! name (`k_free(h->m)`) is read in the same tree. The place has the record of
//! its expression, and every read of that record after it is refused.
//!
//! It only ever adds an `UnknownAlias`. A name whose record is not read is
//! related to every record, and a function whose tree is not read is taken to
//! read one everywhere.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{LegacyCfg, LegacyCfgNode, LegacyInstruction, LegacyNodeId, Token};
use crate::aggregate_value::{AggregateFacts, ClangPointee};
use crate::may_alias::{NameScope, ReadThrough, ReleasedThrough, source_release_obliges};
use crate::typed_access_path::{StatementIndex, a_certificate_is_analysed, definition_ast, offset};
use crate::typed_c_ast::{children, kind};
use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};

/// The released place of a call whose argument this reader does not find.
const UNREAD_PLACE: &str = "an unread argument";

/// A record read of the source and the released names that may be its object.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SourceRead {
    pub place: String,
    pub peers: Vec<String>,
    /// The pointer is a parameter or local, so what this body bound to it can
    /// show that it is another object.
    pub bound_name: bool,
    /// It is read at the pointer itself, and every peer is a name of the body
    /// too, so an inequality of the two names shows the same.
    pub comparable: bool,
    /// The node may release a peer before it reads: its own release counts.
    pub after_own_release: bool,
    /// Card **MAY-ALIAS-VOID-RELEASE**: every peer in `peers` is a plain
    /// function-local `void *` name (not file-scope, not a place). Checked
    /// against the settled incoming states so a freshly locally acquired
    /// `void *` keeps its existing behavior.
    #[serde(default)]
    pub void_release: bool,
}

impl Read {
    fn may_read(&self, released: &ClangPointee) -> bool {
        if self.record {
            may_be_one(released, &self.pointee)
        } else {
            *released == ClangPointee::Unread
        }
    }
}

struct Read {
    through: ReadThrough,
    place: String,
    pointee: ClangPointee,
    /// Whether the read object is, or may be, a record. A read through any
    /// other pointer (`*p` of an `int *`) is related only to a release whose
    /// own class is not read, which a `void *` is.
    record: bool,
    exact: bool,
    at: usize,
    statement: Statement,
    /// The calls on its lines that every run makes before it, by their place.
    after: Vec<usize>,
    /// The arms of tests of two names it stands in, on its lines.
    arms: Vec<Arm>,
}

/// An arm of `if (a != b)` or `if (a == b)`.
#[derive(Clone, Debug)]
struct Arm {
    names: [String; 2],
    lines: (usize, usize),
    /// The successor of the test's node the arm is.
    edge: usize,
}

/// The whole statement or controlling expression a read stands in.
#[derive(Clone, Copy, Debug)]
struct Statement {
    lines: (usize, usize),
    start: usize,
    end: usize,
    /// The part of the innermost loop around it that runs again.
    repeated: Option<(usize, usize)>,
}

impl Statement {
    fn holds(&self, line: usize) -> bool {
        self.lines.0 <= line && line <= self.lines.1
    }
}

fn in_span(offset: usize, span: (usize, usize)) -> bool {
    span.0 <= offset && offset < span.1
}

fn spans_overlap(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.1 && b.0 < a.1
}

/// A call of the body: its callee, its extent and the names it mentions.
struct Call {
    callee: String,
    span: (usize, usize),
    /// Byte span of the enclosing statement or controlling expression.
    stmt_span: (usize, usize),
    line: usize,
    names: BTreeSet<String>,
    /// Its arguments that are a plain name, by position.
    plain: BTreeMap<usize, String>,
    /// The innermost block around the call that is only left by `return`.
    returns: Option<(usize, usize)>,
    arguments: Vec<Argument>,
    /// The lines of its statement.
    lines: (usize, usize),
    /// The places it releases.
    places: BTreeSet<String>,
}

/// An argument of a call: the records it may point to, through its casts too.
struct Argument {
    text: String,
    records: Vec<ClangPointee>,
    /// A plain name whose release the name's own class answers.
    named: bool,
}

struct Walk<'a> {
    index: &'a StatementIndex,
    aggregates: &'a AggregateFacts,
    own: BTreeSet<String>,
    own_ids: BTreeSet<String>,
    file_scope: BTreeSet<String>,
    classes: BTreeMap<String, Vec<ClangPointee>>,
    /// Card **MAY-ALIAS-VOID-RELEASE**: plain names declared as `void *`.
    void_names: BTreeSet<String>,
    reads: Vec<Read>,
    calls: Vec<Call>,
    /// The places this body releases, with the records each may be.
    places: BTreeMap<String, Vec<ClangPointee>>,
    statement: Statement,
    /// Inside a statement expression, whose statements the enclosing full
    /// expression does not order.
    nested: bool,
    /// In an expression that only loads the pointer of an outer read.
    loading: bool,
    /// The part of the innermost loop around the statement that runs again.
    repeated: Option<(usize, usize)>,
    /// The body jumps to a label, so a loop need not be a loop statement.
    jumps: bool,
    /// The calls every run makes before the statement, with their lines.
    after: Vec<(usize, usize)>,
    arms: Vec<Arm>,
    /// Every comparison of two names, with its line.
    comparisons: Vec<([String; 2], usize)>,
    /// The innermost block around the statement that is only left by `return`.
    returns: Option<(usize, usize)>,
}

fn bare(mut node: &Value) -> &Value {
    while matches!(kind(node), "ParenExpr" | "ConstantExpr") {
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

/// The type of `node` with no typedef at its top.
fn type_of(node: &Value) -> &str {
    let ty = &node["type"];
    ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())
        .unwrap_or_default()
}

fn is_array(node: &Value) -> bool {
    type_of(node).ends_with(']')
}

fn is_zero(node: &Value) -> bool {
    let node = past_casts(node);
    kind(node) == "IntegerLiteral" && node["value"].as_str() == Some("0")
}

/// Whether control that is in `block` only leaves it by a `return`: its last
/// statement is one, and nothing in it jumps
/// (`QCore.MayAlias.a_block_that_ends_in_return_is_left_by_return`).
fn is_left_by_return(block: &Value) -> bool {
    fn jumps(node: &Value) -> bool {
        matches!(
            kind(node),
            "GotoStmt" | "IndirectGotoStmt" | "BreakStmt" | "ContinueStmt" | "GCCAsmStmt"
        ) || children(node).iter().any(jumps)
    }
    children(block)
        .last()
        .is_some_and(|last| kind(last) == "ReturnStmt")
        && !jumps(block)
}

/// Whether no expression of `definition` has a type that may point to a
/// record: each pointer or array is one of `void` or a builtin type. For a
/// definition read without the declarations of its unit.
fn points_to_no_record(definition: &Value) -> bool {
    let plain = |text: &str| {
        !text.contains(['*', '[', '('])
            || text.contains("(*)(")
            || (!text.contains('(')
                && text
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .filter(|word| {
                        !word.is_empty() && !word.starts_with(|c: char| c.is_ascii_digit())
                    })
                    .all(|word| {
                        matches!(
                            word,
                            "void"
                                | "char"
                                | "short"
                                | "int"
                                | "long"
                                | "signed"
                                | "unsigned"
                                | "float"
                                | "double"
                                | "_Bool"
                                | "const"
                                | "volatile"
                                | "restrict"
                        )
                    }))
    };
    let named_function = kind(definition) == "DeclRefExpr"
        && definition["referencedDecl"]["kind"].as_str() == Some("FunctionDecl");
    (matches!(kind(definition), "FunctionDecl") || named_function || plain(type_of(definition)))
        && !matches!(kind(definition), "GCCAsmStmt" | "MSAsmStmt")
        && children(definition).iter().all(points_to_no_record)
}

/// The two names `node` compares by `==` or `!=`, in order.
fn compared(node: &Value) -> Option<[String; 2]> {
    let node = bare(node);
    if kind(node) != "BinaryOperator" || !matches!(node["opcode"].as_str(), Some("==" | "!=")) {
        return None;
    }
    let [left, right] = children(node) else {
        return None;
    };
    let name = |side: &Value| {
        let side = past_casts(side);
        (kind(side) == "DeclRefExpr")
            .then(|| side["referencedDecl"]["name"].as_str().map(str::to_owned))
            .flatten()
    };
    let mut names = [name(left)?, name(right)?];
    names.sort();
    Some(names)
}

/// Whether control can enter `node` at a label of an enclosing `switch`.
fn has_case(node: &Value) -> bool {
    matches!(kind(node), "CaseStmt" | "DefaultStmt") || children(node).iter().any(has_case)
}

impl Walk<'_> {
    /// The calls every run of `node` makes, which is no control statement.
    fn made(&self, node: &Value, calls: &mut Vec<(usize, usize)>) {
        match kind(node) {
            "ConditionalOperator"
            | "BinaryConditionalOperator"
            | "StmtExpr"
            | "UnaryExprOrTypeTraitExpr"
            | "IfStmt"
            | "SwitchStmt"
            | "WhileStmt"
            | "DoStmt"
            | "ForStmt"
            | "CompoundStmt"
            | "LabelStmt"
            | "CaseStmt"
            | "DefaultStmt" => return,
            "BinaryOperator" if matches!(node["opcode"].as_str(), Some("&&" | "||")) => return,
            "VarDecl" if node["storageClass"].as_str() == Some("static") => return,
            "CallExpr" => calls.push((self.extent(node).0, self.span(node).0)),
            _ => {}
        }
        for child in children(node) {
            self.made(child, calls);
        }
    }

    fn span(&self, node: &Value) -> (usize, usize) {
        let start = offset(&node["range"]["begin"]).unwrap_or(0);
        let end = offset(&node["range"]["end"])
            .and_then(|end| end.checked_add(node["range"]["end"]["tokLen"].as_u64()? as usize))
            .unwrap_or(usize::MAX);
        (start, end)
    }

    fn extent(&self, node: &Value) -> (usize, usize) {
        let first = self.index.node_line(node).unwrap_or(0);
        (
            first,
            self.index.node_end_line(node).unwrap_or(first).max(first),
        )
    }

    /// A name declared in the body and at file scope is in both sets, and has
    /// the record of each.
    fn declare(&mut self, node: &Value, scope: NameScope) {
        let Some(name) = node["name"].as_str() else {
            return;
        };
        match scope {
            NameScope::Own => self.own.insert(name.to_owned()),
            NameScope::File => self.file_scope.insert(name.to_owned()),
        };
        if let Some(class) = self.aggregates.pointed_record(&node["type"]) {
            let known = self.classes.entry(name.to_owned()).or_default();
            if !known.contains(&class) {
                known.push(class);
            }
        } else if self.aggregates.is_void_pointer(&node["type"]) {
            self.void_names.insert(name.to_owned());
        }
    }

    /// Whether `name` is a plain function-local `void *` name (not also
    /// declared as a classed pointer, not file-scope, and not a released
    /// place), so fresh local provenance at its release can discharge it.
    fn is_void_only_own(&self, name: &str) -> bool {
        self.void_names.contains(name)
            && !self.classes.contains_key(name)
            && !self.file_scope.contains(name)
            && !self.places.contains_key(name)
    }

    /// Whether a release through `name` leaves `read` unresolved.
    fn obliges(&self, read: &Read, name: &str) -> bool {
        // A place is no name of the read, even spelled the same: `h->m->n`
        // after a release of `h->m` reads the released object.
        if let Some(records) = self.places.get(name) {
            return source_release_obliges(read.through, ReleasedThrough::Place)
                && records.iter().any(|one| read.may_read(one));
        }
        let scope = if self.file_scope.contains(name) {
            NameScope::File
        } else {
            NameScope::Own
        };
        // The name itself is judged by its own rule, unless it is two names.
        let itself = read.through != ReadThrough::Loaded
            && read.place == name
            && !(self.own.contains(name) && self.file_scope.contains(name));
        let class_matches = self
            .classes
            .get(name)
            .is_some_and(|known| known.iter().any(|one| read.may_read(one)));
        // Card MAY-ALIAS-VOID-RELEASE: a released `void *` is treated as an
        // unread record (related to every classed pointee) unless discharged by
        // fresh local provenance at its release.
        let void_matches = self.void_names.contains(name) && read.may_read(&ClangPointee::Unread);
        !itself
            && source_release_obliges(read.through, ReleasedThrough::Name(scope))
            && (class_matches || void_matches)
    }

    fn scope(&self, decl: &Value) -> NameScope {
        match decl["id"].as_str() {
            Some(id) if self.own_ids.contains(id) => NameScope::Own,
            _ => NameScope::File,
        }
    }

    fn enter(&mut self, lines: (usize, usize), node: &Value) {
        let (start, end) = if self.nested {
            (self.statement.start, self.statement.end)
        } else {
            self.span(node)
        };
        self.statement = Statement {
            lines,
            start,
            end,
            repeated: self.repeated,
        };
    }

    fn declarations(&mut self, node: &Value) {
        if matches!(kind(node), "VarDecl" | "ParmVarDecl") {
            self.declare(node, NameScope::Own);
            if let Some(id) = node["id"].as_str() {
                self.own_ids.insert(id.to_owned());
            }
        }
        for child in children(node) {
            self.declarations(child);
        }
    }

    fn text(&self, node: &Value) -> String {
        let mut out = String::new();
        for token in self.index.node_tokens(node).unwrap_or_default() {
            let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
            if out.ends_with(word) && token.starts_with(word) {
                out.push(' ');
            }
            out.push_str(&token);
        }
        out
    }

    /// The object `pointer` points to is read as the record its type names.
    /// `exact`: it is read at the pointer itself, not at another element.
    fn note(&mut self, pointer: &Value, exact: bool) {
        if let Some(pointee) = self.aggregates.pointed_record(&pointer["type"]) {
            self.note_as(pointer, &pointee, true, exact);
        } else if !self.void_names.is_empty()
            && !self.aggregates.is_void_pointer(&pointer["type"])
            && type_of(pointer).contains('*')
        {
            self.note_as(pointer, &ClangPointee::Unread, false, exact);
        }
    }

    fn note_as(&mut self, pointer: &Value, pointee: &ClangPointee, record: bool, exact: bool) {
        let node = past_casts(pointer);
        let inner = children(node);
        match (kind(node), node["opcode"].as_str()) {
            ("IntegerLiteral" | "GNUNullExpr" | "StringLiteral", _) => return,
            // `(&x)->f` is `x.f`.
            ("UnaryOperator", Some("&")) => {
                self.interior(node);
                return;
            }
            ("UnaryOperator", Some("++" | "--")) => {
                if let Some(operand) = inner.first() {
                    self.note_as(operand, pointee, record, false);
                }
                return;
            }
            ("BinaryOperator", Some("+" | "-")) => {
                for operand in inner {
                    if !is_arithmetic(type_of(operand)) {
                        self.note_as(operand, pointee, record, false);
                    }
                }
                return;
            }
            ("BinaryOperator", Some(",")) => {
                if let Some(operand) = inner.last() {
                    self.note_as(operand, pointee, record, exact);
                }
                return;
            }
            ("ConditionalOperator", _) => {
                for operand in inner.iter().skip(1) {
                    self.note_as(operand, pointee, record, exact);
                }
                return;
            }
            _ => {}
        }
        if is_array(node) {
            self.interior(node);
            return;
        }
        let (through, place) = if kind(node) == "DeclRefExpr" {
            let decl = &node["referencedDecl"];
            let Some(name) = decl["name"].as_str() else {
                return;
            };
            let scope = self.scope(decl);
            let viewed = self.aggregates.pointed_record(&decl["type"]).as_ref() != Some(pointee);
            let through = if scope == NameScope::Own && (self.loading || viewed) {
                ReadThrough::NameToLoad
            } else {
                ReadThrough::Name(scope)
            };
            (through, name.to_owned())
        } else {
            (ReadThrough::Loaded, self.text(node))
        };
        self.reads.push(Read {
            through,
            place,
            pointee: pointee.clone(),
            record,
            exact,
            at: self.span(node).0,
            statement: self.statement,
            after: self
                .after
                .iter()
                .filter(|(line, _)| self.statement.holds(*line))
                .map(|&(_, start)| start)
                .collect(),
            arms: self
                .arms
                .iter()
                .filter(|arm| self.statement.holds(arm.lines.0))
                .cloned()
                .collect(),
        });
    }

    /// The operand `pointer` of a dereference, itself an expression. What it
    /// reads only loads the pointer.
    fn operand(&mut self, pointer: &Value) {
        let loading = self.loading;
        self.loading |= kind(past_casts(pointer)) != "DeclRefExpr";
        self.expression(pointer);
        self.loading = loading;
    }

    /// The address of `place` is computed: its own object is not read.
    fn address(&mut self, place: &Value) {
        let place = bare(place);
        let inner = children(place);
        match kind(place) {
            "MemberExpr" => {
                if let Some(base) = inner.first() {
                    if place["isArrow"].as_bool() == Some(true) {
                        self.expression(base);
                    } else {
                        self.address(base);
                    }
                }
            }
            "UnaryOperator" if place["opcode"].as_str() == Some("*") => {
                if let Some(base) = inner.first() {
                    self.expression(base);
                }
            }
            "ArraySubscriptExpr" => {
                for operand in inner {
                    self.expression(operand);
                }
            }
            _ => self.expression(place),
        }
    }

    fn expression(&mut self, node: &Value) {
        let inner = children(node);
        if kind(node) == "BinaryOperator"
            && let Some(names) = compared(node)
        {
            self.comparisons.push((names, self.extent(node).0));
        }
        match kind(node) {
            "UnaryExprOrTypeTraitExpr" | "OffsetOfExpr" => return,
            "UnaryOperator" if node["opcode"].as_str() == Some("&") => {
                if let Some(place) = inner.first() {
                    self.address(place);
                }
                return;
            }
            "UnaryOperator" if node["opcode"].as_str() == Some("*") => {
                if let Some(base) = inner.first() {
                    self.note(base, true);
                    self.operand(base);
                }
                return;
            }
            "MemberExpr" if node["isArrow"].as_bool() == Some(true) => {
                if let Some(base) = inner.first() {
                    self.note(base, true);
                    self.operand(base);
                }
                return;
            }
            "ArraySubscriptExpr" => {
                let first = inner.iter().any(is_zero);
                for operand in inner {
                    self.note(operand, first);
                    self.operand(operand);
                }
                return;
            }
            "DeclRefExpr" => {
                let decl = &node["referencedDecl"];
                if decl["kind"].as_str() == Some("VarDecl") && self.scope(decl) == NameScope::File {
                    self.declare(decl, NameScope::File);
                }
            }
            "CallExpr" => {
                for argument in inner.iter().skip(1) {
                    self.argument(argument);
                }
                let mut names = BTreeSet::new();
                mentioned(node, &mut names);
                self.calls.push(Call {
                    callee: inner
                        .first()
                        .map(past_casts)
                        .and_then(|callee| callee["referencedDecl"]["name"].as_str())
                        .unwrap_or_default()
                        .to_owned(),
                    span: self.span(node),
                    stmt_span: (self.statement.start, self.statement.end),
                    line: self.extent(node).0,
                    names,
                    plain: inner
                        .iter()
                        .skip(1)
                        .map(past_casts)
                        .enumerate()
                        .filter(|(_, argument)| kind(argument) == "DeclRefExpr")
                        .filter_map(|(at, argument)| {
                            let name = argument["referencedDecl"]["name"].as_str()?;
                            Some((at, name.to_owned()))
                        })
                        .collect(),
                    returns: self.returns,
                    arguments: inner
                        .iter()
                        .skip(1)
                        .map(|argument| self.released_argument(argument))
                        .collect(),
                    lines: self.statement.lines,
                    places: BTreeSet::new(),
                });
            }
            "StmtExpr" => {
                let (statement, nested) = (self.statement, self.nested);
                self.nested = true;
                for child in inner {
                    self.statement(child);
                }
                (self.statement, self.nested) = (statement, nested);
                return;
            }
            _ => {}
        }
        for child in inner {
            self.expression(child);
        }
    }

    /// What a release of `argument` releases.
    fn released_argument(&self, argument: &Value) -> Argument {
        let mut records = Vec::new();
        let mut void_pointer = false;
        let mut typed_pointer = false;
        let mut node = argument;
        loop {
            if let Some(record) = self.aggregates.pointed_record(&node["type"]) {
                if !records.contains(&record) {
                    records.push(record);
                }
            } else if self.aggregates.is_void_pointer(&node["type"]) {
                void_pointer = true;
            } else if type_of(node).contains(['*', '[']) {
                typed_pointer = true;
            }
            node = match kind(node) {
                "ParenExpr" | "ConstantExpr" | "ImplicitCastExpr" | "CStyleCastExpr" => {
                    match children(node).last() {
                        Some(inner) => inner,
                        None => break,
                    }
                }
                _ => break,
            };
        }
        // `(struct s *) v` views `v` as a record that `v` does not declare.
        let named = kind(node) == "DeclRefExpr"
            && records.iter().all(|record| {
                self.aggregates
                    .pointed_record(&node["referencedDecl"]["type"])
                    .as_ref()
                    == Some(record)
            });
        // Card MAY-ALIAS-VOID-RELEASE: a non-null `void *` place (e.g. `h->v`,
        // `*vp`, `get_void()`) is treated as an unread record. `free(h->buf)`
        // with `char *buf` converts to `void *` at the call: that one is typed.
        let of_void =
            self.aggregates.is_void_pointer(&node["type"]) || (void_pointer && !typed_pointer);
        if !named && records.is_empty() && of_void && !is_zero(argument) {
            records.push(ClangPointee::Unread);
        }
        Argument {
            text: self.text(if kind(node) == "DeclRefExpr" {
                argument
            } else {
                node
            }),
            records,
            named,
        }
    }

    /// The places this body releases, at the nodes that release them: every
    /// argument at a released position of its callee that is no plain name,
    /// and (card MAY-ALIAS-RELEASED-IN-CALLEE) every record type a same-TU
    /// callee releases through its formals (transitively).
    fn releases(
        &mut self,
        cfg: &mut LegacyCfg,
        contracts: &ResourceContracts,
        callee_cache: &mut BTreeMap<String, Vec<ClangPointee>>,
    ) {
        let mut at: BTreeMap<LegacyNodeId, BTreeSet<String>> = BTreeMap::new();
        for call in &mut self.calls {
            let positions = releases_at(contracts, &call.callee);
            let (first, last) = call.lines;
            let nodes = cfg
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| node.line != 0 && first <= node.line && node.line <= last)
                .map(|(id, _)| id)
                .collect::<Vec<_>>();
            let own = nodes
                .iter()
                .copied()
                .filter(|&id| {
                    matches!(&cfg.nodes[id].instruction,
                        LegacyInstruction::ContractCall { function, .. } if *function == call.callee)
                })
                .collect::<Vec<_>>();
            // Card MAY-ALIAS-ONE-LINE-PLACEMENT: when every candidate call node
            // on the line carries its source offset, narrow to the statement
            // span of this call (fail-closed: keep `own` otherwise).
            let own =
                if own.len() > 1 && own.iter().all(|&id| cfg.nodes[id].source_offset.is_some()) {
                    let by_offset = own
                        .iter()
                        .copied()
                        .filter(|&id| {
                            cfg.nodes[id]
                                .source_offset
                                .is_some_and(|off| in_span(off, call.stmt_span))
                        })
                        .collect::<Vec<_>>();
                    if by_offset.is_empty() { own } else { by_offset }
                } else {
                    own
                };
            let released_at = match (own.is_empty(), nodes.is_empty()) {
                (false, _) => own.clone(),
                (true, false) => nodes.clone(),
                (true, true) => (0..cfg.nodes.len()).collect(),
            };
            for position in positions {
                let (text, records) = match call.arguments.get(position) {
                    Some(argument) if argument.named => continue,
                    Some(argument) => (argument.text.clone(), argument.records.clone()),
                    None => continue,
                };
                if records.is_empty() {
                    continue;
                }
                let known = self.places.entry(text.clone()).or_default();
                for record in records {
                    if !known.contains(&record) {
                        known.push(record);
                    }
                }
                call.places.insert(text.clone());
                for &id in &released_at {
                    at.entry(id).or_default().insert(text.clone());
                }
            }
            // Card MAY-ALIAS-RELEASED-IN-CALLEE: a call to a same-TU callee
            // whose body (transitively) releases objects through its formals is
            // treated as a release of a place of each such record type.
            let callee_records = callee_released_records(&call.callee, contracts, callee_cache);
            if !callee_records.is_empty() {
                let place = format!("{}()", call.callee);
                let known = self.places.entry(place.clone()).or_default();
                for record in callee_records {
                    if !known.contains(&record) {
                        known.push(record);
                    }
                }
                call.places.insert(place.clone());
                for &id in &released_at {
                    at.entry(id).or_default().insert(place.clone());
                }
            }
        }
        // A release the graph makes and no call of the tree shows.
        for (id, node) in cfg.nodes.iter().enumerate() {
            if releases_a_place(&node.instruction)
                && !self.calls.iter().any(|call| {
                    matches!(&node.instruction,
                        LegacyInstruction::ContractCall { function, .. } if *function == call.callee)
                        && call.lines.0 <= node.line
                        && node.line <= call.lines.1
                })
            {
                self.places
                    .insert(UNREAD_PLACE.to_owned(), vec![ClangPointee::Unread]);
                at.entry(id).or_default().insert(UNREAD_PLACE.to_owned());
            }
        }
        for (id, places) in at {
            cfg.nodes[id].source_releases = places.into_iter().collect();
        }
    }

    /// The callee may read what an argument points to, and the object an
    /// address or an array lies in.
    fn argument(&mut self, argument: &Value) {
        let node = past_casts(argument);
        if self.aggregates.pointed_record(&node["type"]).is_some() {
            self.note(node, true);
        } else {
            self.interior(node);
        }
    }

    /// `&p->m` and `p->array` lie in what `p` points to.
    fn interior(&mut self, node: &Value) {
        let mut node = node;
        if kind(node) == "UnaryOperator" && node["opcode"].as_str() == Some("&") {
            let Some(place) = children(node).first() else {
                return;
            };
            node = place;
        } else if !is_array(node) {
            return;
        }
        loop {
            node = bare(node);
            let inner = children(node);
            let Some(base) = inner.first() else {
                return;
            };
            match kind(node) {
                "MemberExpr" if node["isArrow"].as_bool() == Some(true) => {
                    self.note(base, true);
                    return;
                }
                "MemberExpr" => node = base,
                "UnaryOperator" if node["opcode"].as_str() == Some("*") => {
                    self.note(base, true);
                    return;
                }
                "ArraySubscriptExpr" => {
                    let Some(array) = inner.iter().map(past_casts).find(|one| is_array(one)) else {
                        for operand in inner {
                            self.note(operand, false);
                        }
                        return;
                    };
                    node = array;
                }
                _ => return,
            }
        }
    }

    fn within(&mut self, node: &Value, head: usize, head_start: usize) {
        let (first, last) = self.extent(node);
        let (start, end) = if self.nested {
            (self.statement.start, self.statement.end)
        } else {
            let span = self.span(node);
            (head_start.min(span.0), span.1)
        };
        self.statement = Statement {
            lines: (head.min(first), last.max(head)),
            start,
            end,
            repeated: self.repeated,
        };
        self.expression(node);
    }

    fn statement(&mut self, node: &Value) {
        let (first, last) = self.extent(node);
        let inner = children(node);
        match kind(node) {
            "" | "NullStmt" => {}
            "CompoundStmt" => {
                let returns = self.returns;
                if is_left_by_return(node) {
                    self.returns = Some(self.span(node));
                }
                let outer = self.after.len();
                for child in inner {
                    let labelled = has_case(child);
                    if labelled {
                        self.after.truncate(outer);
                    }
                    self.statement(child);
                    if !labelled {
                        let mut made = Vec::new();
                        self.made(child, &mut made);
                        self.after.extend(made);
                    }
                }
                self.after.truncate(outer);
                self.returns = returns;
            }
            "IfStmt" | "SwitchStmt" => {
                let bodies = if node["hasElse"].as_bool() == Some(true) {
                    2
                } else {
                    1
                };
                let split = inner.len().saturating_sub(bodies);
                let head_start = self.span(node).0;
                for head in &inner[..split] {
                    self.within(head, first, head_start);
                }
                let names = (kind(node) == "IfStmt" && split == 1)
                    .then(|| compared(&inner[0]))
                    .flatten();
                for (edge, body) in inner[split..].iter().enumerate() {
                    let arm = names.as_ref().filter(|_| !has_case(body));
                    if let Some(names) = arm {
                        let last = self.extent(&inner[0]).1.max(first);
                        self.arms.push(Arm {
                            names: names.clone(),
                            lines: (first, last),
                            edge,
                        });
                    }
                    self.statement(body);
                    if arm.is_some() {
                        self.arms.pop();
                    }
                }
            }
            "WhileStmt" | "DoStmt" | "ForStmt" => {
                let body = if kind(node) == "DoStmt" {
                    0
                } else {
                    inner.len().saturating_sub(1)
                };
                let outer = self.repeated;
                let head_start = self.span(node).0;
                for (at, child) in inner.iter().enumerate() {
                    // The first clause of a `for` runs once.
                    self.repeated = if kind(node) == "ForStmt" && at == 0 {
                        outer
                    } else {
                        Some(self.span(node))
                    };
                    if at == body {
                        self.statement(child);
                    } else {
                        self.within(child, first, head_start);
                    }
                }
                self.repeated = outer;
            }
            "CaseStmt" | "DefaultStmt" | "LabelStmt" => {
                self.jumps |= kind(node) == "LabelStmt";
                if let Some(body) = inner.last() {
                    self.statement(body);
                }
            }
            _ => {
                self.enter((first, last), node);
                self.expression(node);
            }
        }
    }
}

fn is_arithmetic(ty: &str) -> bool {
    ty.split_whitespace().all(|word| {
        matches!(
            word,
            "const"
                | "volatile"
                | "signed"
                | "unsigned"
                | "short"
                | "long"
                | "char"
                | "int"
                | "_Bool"
                | "bool"
        )
    })
}

fn mentioned(node: &Value, names: &mut BTreeSet<String>) {
    if kind(node) == "DeclRefExpr"
        && let Some(name) = node["referencedDecl"]["name"].as_str()
    {
        names.insert(name.to_owned());
    }
    for child in children(node) {
        mentioned(child, names);
    }
}

/// Whether two types may point to one object under C11 6.5p7
/// (`QCore.MayAlias.related`).
fn may_be_one(one: &ClangPointee, other: &ClangPointee) -> bool {
    one.may_alias(other)
}

fn is_released(mode: Option<&ResourceParameterMode>) -> bool {
    matches!(
        mode,
        Some(ResourceParameterMode::Released { .. } | ResourceParameterMode::ReleasedIfHeap { .. })
    )
}

/// The positions some declaration of `callee` in force releases.
fn releases_at(contracts: &ResourceContracts, callee: &str) -> BTreeSet<usize> {
    let mut stated: Vec<&ResourceFunctionContract> =
        super::declared_member_fill::stated(contracts, callee);
    if let Some(summary) = contracts.member_effect(callee) {
        stated.push(&summary.contract);
    }
    stated
        .iter()
        .flat_map(|contract| {
            (0..contract.parameters.len()).filter(|&at| is_released(contract.parameters.get(at)))
        })
        .collect()
}

/// Card **MAY-ALIAS-RELEASED-IN-CALLEE**: the record types (or `Unread` for
/// `void *` / unreadable bodies) that `callee` releases through its formals or
/// non-fresh places, transitively across same-TU helpers.
fn callee_released_records(
    callee: &str,
    contracts: &ResourceContracts,
    memo: &mut BTreeMap<String, Vec<ClangPointee>>,
) -> Vec<ClangPointee> {
    if callee.is_empty() {
        return Vec::new();
    }
    if let Some(cached) = memo.get(callee) {
        return cached.clone();
    }
    let mut seen = BTreeSet::new();
    let mut work = vec![callee.to_owned()];
    let mut records = Vec::new();
    while let Some(current) = work.pop() {
        if !seen.insert(current.clone()) {
            continue;
        }
        let (direct, sub_callees) = direct_callee_releases(&current, contracts);
        for record in direct {
            if !records.contains(&record) {
                records.push(record);
            }
        }
        for sub in sub_callees {
            if !seen.contains(&sub) {
                work.push(sub);
            }
        }
    }
    memo.insert(callee.to_owned(), records.clone());
    records
}

/// Whether `expr` (past casts/parens) is a direct call to a contract returning
/// a freshly owned pointer.
fn is_fresh_owned_call(expr: &Value, contracts: &ResourceContracts) -> bool {
    let node = past_casts(expr);
    if kind(node) != "CallExpr" {
        return false;
    }
    let Some(callee) = children(node)
        .first()
        .map(past_casts)
        .and_then(|c| c["referencedDecl"]["name"].as_str())
    else {
        return false;
    };
    contracts
        .contract(callee)
        .is_some_and(|c| matches!(c.result, ResourceReturnMode::Owned { .. }))
}

/// Collect the local `VarDecl` IDs that hold a fresh `Owned` result, and any
/// variable IDs that are mutated (assigned another value, address-taken, or
/// incremented). A local holds a fresh result where its initializer is one, or
/// where it has no initializer (`declared`) and is assigned one: `T *ch; ...
/// ch = malloc(n);` is the same object as `T *ch = malloc(n);`. Any other
/// assignment of either form still withholds it.
fn collect_fresh_locals(
    node: &Value,
    contracts: &ResourceContracts,
    declared: &mut BTreeSet<String>,
    candidates: &mut BTreeSet<String>,
    mutated: &mut BTreeSet<String>,
) {
    match kind(node) {
        "VarDecl" => {
            let storage = node["storageClass"].as_str();
            if !matches!(storage, Some("static" | "extern"))
                && let Some(id) = node["id"].as_str()
            {
                if node.get("init").is_none() && node.get("tls").is_none() {
                    declared.insert(id.to_owned());
                } else if let Some(init) = children(node).last()
                    && is_fresh_owned_call(init, contracts)
                {
                    candidates.insert(id.to_owned());
                }
            }
        }
        "BinaryOperator"
            if node["opcode"].as_str() == Some("=")
                && let [lhs, value] = children(node)
                && let lhs = past_casts(lhs)
                && kind(lhs) == "DeclRefExpr"
                && let Some(id) = lhs["referencedDecl"]["id"].as_str()
                && (declared.contains(id) || candidates.contains(id))
                && is_fresh_owned_call(value, contracts) =>
        {
            candidates.insert(id.to_owned());
        }
        "BinaryOperator"
            if matches!(
                node["opcode"].as_str(),
                Some("=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=")
            ) =>
        {
            if let Some(lhs) = children(node).first().map(past_casts)
                && kind(lhs) == "DeclRefExpr"
                && let Some(id) = lhs["referencedDecl"]["id"].as_str()
            {
                mutated.insert(id.to_owned());
            }
        }
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("&" | "++" | "--")) => {
            if let Some(op) = children(node).first().map(past_casts)
                && kind(op) == "DeclRefExpr"
                && let Some(id) = op["referencedDecl"]["id"].as_str()
            {
                mutated.insert(id.to_owned());
            }
        }
        _ => {}
    }
    for child in children(node) {
        collect_fresh_locals(child, contracts, declared, candidates, mutated);
    }
}

/// Direct non-formal (or cross-typed formal) releases inside `callee`'s body,
/// plus the names of functions `callee` directly calls.
fn direct_callee_releases(
    callee: &str,
    contracts: &ResourceContracts,
) -> (Vec<ClangPointee>, Vec<String>) {
    let Some(index) = StatementIndex::read(callee) else {
        // Fail closed when `callee` is known to carry a member-effect summary
        // in this unit but its AST could not be read.
        if contracts.member_effect(callee).is_some() {
            return (vec![ClangPointee::Unread], Vec::new());
        }
        return (Vec::new(), Vec::new());
    };
    let mut formals: BTreeMap<String, (usize, Option<ClangPointee>, bool)> = BTreeMap::new();
    let mut param_pos = 0usize;
    for child in children(&index.function) {
        if kind(child) == "ParmVarDecl" {
            if let Some(id) = child["id"].as_str() {
                formals.insert(
                    id.to_owned(),
                    (
                        param_pos,
                        index.aggregates.pointed_record(&child["type"]),
                        index.aggregates.is_void_pointer(&child["type"]),
                    ),
                );
            }
            param_pos += 1;
        }
    }
    let mut declared = BTreeSet::new();
    let mut candidates = BTreeSet::new();
    let mut mutated = BTreeSet::new();
    for child in children(&index.function) {
        if kind(child) == "CompoundStmt" {
            collect_fresh_locals(
                child,
                contracts,
                &mut declared,
                &mut candidates,
                &mut mutated,
            );
        }
    }
    let fresh_locals: BTreeSet<String> = candidates.difference(&mutated).cloned().collect();
    let own_released = releases_at(contracts, callee);

    let mut direct_records = Vec::new();
    let mut direct_callees = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn walk_calls(
        node: &Value,
        callee: &str,
        index: &StatementIndex,
        contracts: &ResourceContracts,
        formals: &BTreeMap<String, (usize, Option<ClangPointee>, bool)>,
        fresh_locals: &BTreeSet<String>,
        own_released: &BTreeSet<usize>,
        direct_records: &mut Vec<ClangPointee>,
        direct_callees: &mut Vec<String>,
    ) {
        if kind(node) == "CallExpr" {
            let inner = children(node);
            let sub_callee = inner
                .first()
                .map(past_casts)
                .and_then(|c| c["referencedDecl"]["name"].as_str())
                .unwrap_or_default();
            if !sub_callee.is_empty()
                && sub_callee != callee
                && !direct_callees.iter().any(|c| c == sub_callee)
            {
                direct_callees.push(sub_callee.to_owned());
            }
            for position in releases_at(contracts, sub_callee) {
                let Some(argument) = inner.get(1 + position) else {
                    continue;
                };
                let mut records = Vec::new();
                let mut void_pointer = false;
                let mut typed_pointer = false;
                let mut cur = argument;
                loop {
                    if let Some(record) = index.aggregates.pointed_record(&cur["type"]) {
                        if !records.contains(&record) {
                            records.push(record);
                        }
                    } else if index.aggregates.is_void_pointer(&cur["type"]) {
                        void_pointer = true;
                    } else if type_of(cur).contains(['*', '[']) {
                        typed_pointer = true;
                    }
                    cur = match kind(cur) {
                        "ParenExpr" | "ConstantExpr" | "ImplicitCastExpr" | "CStyleCastExpr" => {
                            match children(cur).last() {
                                Some(next) => next,
                                None => break,
                            }
                        }
                        _ => break,
                    };
                }
                // As in `released_argument`: `free(h->buf)` with `char *buf`
                // converts to `void *` at the call and stays typed.
                let void_pointer = index.aggregates.is_void_pointer(&cur["type"])
                    || (void_pointer && !typed_pointer);
                let leaf_id = (kind(cur) == "DeclRefExpr")
                    .then(|| cur["referencedDecl"]["id"].as_str())
                    .flatten();
                if let Some(id) = leaf_id {
                    if let Some((formal_pos, formal_record, _formal_is_void)) = formals.get(id) {
                        if own_released.contains(formal_pos) {
                            if let Some(own_rec) = formal_record {
                                records.retain(|r| r != own_rec);
                            }
                        } else if records.is_empty() && void_pointer && !is_zero(argument) {
                            records.push(ClangPointee::Unread);
                        }
                    } else if fresh_locals.contains(id) {
                        records.clear();
                    } else if records.is_empty() && void_pointer && !is_zero(argument) {
                        records.push(ClangPointee::Unread);
                    }
                } else if records.is_empty() && void_pointer && !is_zero(argument) {
                    records.push(ClangPointee::Unread);
                }
                for record in records {
                    if !direct_records.contains(&record) {
                        direct_records.push(record);
                    }
                }
            }
        }
        for child in children(node) {
            walk_calls(
                child,
                callee,
                index,
                contracts,
                formals,
                fresh_locals,
                own_released,
                direct_records,
                direct_callees,
            );
        }
    }

    for child in children(&index.function) {
        if kind(child) == "CompoundStmt" {
            walk_calls(
                child,
                callee,
                &index,
                contracts,
                &formals,
                &fresh_locals,
                &own_released,
                &mut direct_records,
                &mut direct_callees,
            );
        }
    }
    (direct_records, direct_callees)
}

/// Whether the call at a node releases a pointer that is no plain name.
fn releases_a_place(instruction: &LegacyInstruction) -> bool {
    let LegacyInstruction::ContractCall {
        arguments,
        contract,
        member_release_actuals,
        ..
    } = instruction
    else {
        return false;
    };
    !member_release_actuals.is_empty()
        || arguments.iter().enumerate().any(|(at, argument)| {
            is_released(contract.parameters.get(at))
                && argument
                    .as_deref()
                    .is_none_or(|place| crate::may_alias::place_root(place) != Some(place))
        })
}

/// Whether `body` or `cfg` calls a function that releases an argument or
/// (card MAY-ALIAS-RELEASED-IN-CALLEE) releases objects through its formals.
fn calls_a_release(
    cfg: &LegacyCfg,
    contracts: &ResourceContracts,
    body: Option<&[Token]>,
    callee_cache: &mut BTreeMap<String, Vec<ClangPointee>>,
) -> bool {
    let mut callees: BTreeSet<&str> = cfg
        .nodes
        .iter()
        .filter_map(|node| match &node.instruction {
            LegacyInstruction::ContractCall { function, .. } => Some(function.as_str()),
            _ => None,
        })
        .collect();
    if let Some(body) = body {
        callees.extend(
            body.windows(2)
                .filter(|pair| pair[1].text == "(")
                .map(|pair| pair[0].text.as_str()),
        );
    } else if callees.is_empty() {
        return true;
    }
    callees.into_iter().any(|callee| {
        !releases_at(contracts, callee).is_empty()
            || !callee_released_records(callee, contracts, callee_cache).is_empty()
    })
}

/// After the CFG is built: each record read of the body goes to the nodes of
/// its statement, with the released names and places that may be its object.
pub(super) fn settle(cfg: &mut LegacyCfg, contracts: &ResourceContracts, body: Option<&[Token]>) {
    let mut released = cfg
        .nodes
        .iter()
        .flat_map(|node| super::released_names(&node.instruction))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let placed_too = cfg
        .nodes
        .iter()
        .any(|node| releases_a_place(&node.instruction));
    let mut callee_cache = BTreeMap::new();
    if released.is_empty()
        && !placed_too
        && !calls_a_release(cfg, contracts, body, &mut callee_cache)
    {
        return;
    }
    let Some(index) = StatementIndex::read(&cfg.function) else {
        if a_certificate_is_analysed()
            && !definition_ast(&cfg.function).is_some_and(|one| points_to_no_record(&one))
        {
            if released.is_empty() || placed_too {
                released.insert(UNREAD_PLACE.to_owned());
                for node in &mut cfg.nodes {
                    node.source_releases = vec![UNREAD_PLACE.to_owned()];
                }
            }
            unread(cfg, released);
        }
        return;
    };
    let mut walk = Walk {
        index: &index,
        aggregates: &index.aggregates,
        own: BTreeSet::new(),
        own_ids: BTreeSet::new(),
        file_scope: BTreeSet::new(),
        classes: BTreeMap::new(),
        void_names: BTreeSet::new(),
        reads: Vec::new(),
        calls: Vec::new(),
        places: BTreeMap::new(),
        statement: Statement {
            lines: (0, 0),
            start: 0,
            end: 0,
            repeated: None,
        },
        nested: false,
        loading: false,
        repeated: None,
        jumps: false,
        after: Vec::new(),
        arms: Vec::new(),
        comparisons: Vec::new(),
        returns: None,
    };
    walk.declarations(&index.function);
    for child in children(&index.function) {
        if kind(child) == "CompoundStmt" {
            walk.statement(child);
        }
    }
    walk.releases(cfg, contracts, &mut callee_cache);
    released.extend(walk.places.keys().cloned());
    let mut found: BTreeMap<LegacyNodeId, Vec<SourceRead>> = BTreeMap::new();
    for read in &walk.reads {
        let peers = released
            .iter()
            .filter(|name| walk.obliges(read, name))
            .cloned()
            .collect::<Vec<_>>();
        if peers.is_empty() {
            continue;
        }
        let bound_name = read.through != ReadThrough::Loaded
            && !walk.file_scope.contains(&read.place)
            && read.through != ReadThrough::Name(NameScope::File);
        // Card MAY-ALIAS-ELEMENT-INEQUALITY (`QCore.MayAlias.offsetComparable`):
        // an inequality `p != q` separates `p` from `q`, not `p + i` or `p + 1`
        // from `q`. Only exact offset 0 (`p->n`, `(*p).n`, `p[0].n`, `0[p].n`)
        // on a body name against body-name peers is comparable; a file-scope
        // peer or released place can also change between the test and the read,
        // so those are partitioned out rather than withholding comparability
        // from other peers.
        let (named, others) = if bound_name && crate::may_alias::offset_comparable(read.exact) {
            peers.into_iter().partition::<Vec<_>, _>(|peer| {
                !walk.file_scope.contains(peer) && !walk.places.contains_key(peer)
            })
        } else {
            (Vec::new(), peers)
        };
        let (named_void, named_regular): (Vec<_>, Vec<_>) = named
            .into_iter()
            .partition(|peer| walk.is_void_only_own(peer));
        let (other_void, other_regular): (Vec<_>, Vec<_>) = others
            .into_iter()
            .partition(|peer| walk.is_void_only_own(peer));
        for (comparable, void_release, peers) in [
            (true, false, named_regular),
            (true, true, named_void),
            (false, false, other_regular),
            (false, true, other_void),
        ] {
            if peers.is_empty() {
                continue;
            }
            // Only the typed rules placed a read through a name of the body
            // before; they ask at the instruction, so its place is read finer.
            let finer = read.through == ReadThrough::Name(NameScope::Own)
                && peers.iter().all(|peer| !walk.file_scope.contains(peer));
            let (nodes, after_own_release) = finer
                .then(|| at_its_call(cfg, read, &walk.calls).map(|nodes| (nodes, false)))
                .flatten()
                .unwrap_or_else(|| {
                    let structured = finer && !walk.jumps;
                    let nodes = if structured {
                        statement_nodes(cfg, read, &walk)
                    } else {
                        line_nodes(cfg, read)
                    };
                    placed(cfg, read, &peers, &walk.calls, nodes, structured)
                });
            let entry = SourceRead {
                place: read.place.clone(),
                peers,
                bound_name,
                comparable,
                after_own_release,
                void_release,
            };
            for id in nodes {
                let known = found.entry(id).or_default();
                if !known.contains(&entry) {
                    known.push(entry.clone());
                }
            }
        }
    }
    for (id, reads) in found {
        cfg.nodes[id].source_reads = reads;
    }
}

/// A function of the source whose tree is not read may read any record after
/// any release, unless its own definition shows no pointer to one.
fn unread(cfg: &mut LegacyCfg, released: BTreeSet<String>) {
    let read = SourceRead {
        place: "an unread function body".to_owned(),
        peers: released.into_iter().collect(),
        bound_name: false,
        comparable: false,
        after_own_release: true,
        void_release: false,
    };
    for node in &mut cfg.nodes {
        node.source_reads = vec![read.clone()];
    }
}

/// The nodes of `own` on the lines of `statement`, and every call spelled like
/// it there. `None` unless each such call has a node of its own.
fn nodes_of_call<'a>(
    cfg: &LegacyCfg,
    statement: Statement,
    own: &Call,
    calls: &'a [Call],
) -> Option<(BTreeSet<LegacyNodeId>, Vec<&'a Call>)> {
    if own.callee.is_empty() {
        return None;
    }
    let nodes = cfg
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            statement.holds(node.line)
                && matches!(&node.instruction,
                LegacyInstruction::ContractCall { function, arguments, .. }
                    if *function == own.callee
                        && own.plain.iter().all(|(&at, name)| {
                            arguments.get(at).and_then(Option::as_deref) == Some(name)
                        }))
        })
        .map(|(id, _)| id)
        .collect::<BTreeSet<_>>();
    let alike = calls
        .iter()
        .filter(|call| {
            call.callee == own.callee
                && statement.holds(call.line)
                && own
                    .plain
                    .iter()
                    .all(|(at, name)| call.plain.get(at) == Some(name))
        })
        .collect::<Vec<_>>();
    if nodes.is_empty() || alike.len() > nodes.len() {
        return None;
    }
    // Card MAY-ALIAS-ONE-LINE-PLACEMENT: when two or more alike calls share a
    // line and every matching CFG node carries its statement's source offset,
    // distinguish them by statement span. Fail-closed: if any node lacks an
    // offset or the span-filtered counts do not match, keep the line-wide sets.
    if alike.len() > 1
        && nodes
            .iter()
            .all(|&id| cfg.nodes[id].source_offset.is_some())
    {
        let own_nodes = nodes
            .iter()
            .copied()
            .filter(|&id| {
                cfg.nodes[id]
                    .source_offset
                    .is_some_and(|off| in_span(off, own.stmt_span))
            })
            .collect::<BTreeSet<_>>();
        let own_alike = alike
            .iter()
            .copied()
            .filter(|call| spans_overlap(call.stmt_span, own.stmt_span))
            .collect::<Vec<_>>();
        if !own_nodes.is_empty() && own_alike.len() <= own_nodes.len() {
            return Some((own_nodes, own_alike));
        }
    }
    Some((nodes, alike))
}

/// The nodes of the innermost call `read` is an operand of: it runs before the
/// call does.
fn at_its_call(cfg: &LegacyCfg, read: &Read, calls: &[Call]) -> Option<BTreeSet<LegacyNodeId>> {
    let own = calls
        .iter()
        .filter(|call| call.span.0 <= read.at && read.at < call.span.1)
        .min_by_key(|call| call.span.1 - call.span.0)?;
    if own.plain.is_empty() {
        return None;
    }
    nodes_of_call(cfg, read.statement, own, calls).map(|(nodes, _)| nodes)
}

fn line_nodes(cfg: &LegacyCfg, read: &Read) -> BTreeSet<LegacyNodeId> {
    cfg.nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.line != 0 && read.statement.holds(node.line))
        .map(|(id, _)| id)
        .collect()
}

/// The nodes some path from one of `starts` reaches, those included, over the
/// edges that `cut` leaves.
fn reached(
    cfg: &LegacyCfg,
    starts: impl IntoIterator<Item = LegacyNodeId>,
    cut: &dyn Fn(LegacyNodeId, usize) -> bool,
) -> BTreeSet<LegacyNodeId> {
    let mut seen = starts.into_iter().collect::<BTreeSet<_>>();
    let mut work = seen.iter().copied().collect::<Vec<_>>();
    while let Some(id) = work.pop() {
        for (edge, &next) in cfg.nodes[id].successors.iter().enumerate() {
            if !cut(id, edge) && seen.insert(next) {
                work.push(next);
            }
        }
    }
    seen
}

/// The nodes on the lines of `read` that can be its statement's, where several
/// statements share a line. A node is not its statement's when
///
/// * it follows a call that never runs before the read, for then a run would
///   make that call and read after it
///   (`QCore.MayAlias.a_node_after_a_call_has_a_run_through_it`);
/// * the entry reaches it without a call that every run makes before the read,
///   or without the arm of a test the read stands in
///   (`QCore.MayAlias.a_node_reached_around_the_cut_has_a_run_around_it`).
///
/// All of them when the source and the graph do not match.
fn statement_nodes(cfg: &LegacyCfg, read: &Read, walk: &Walk<'_>) -> BTreeSet<LegacyNodeId> {
    let on_lines = line_nodes(cfg, read);
    let mut nodes = on_lines.clone();
    let follows = |call: &Call| {
        let outside = |block: (usize, usize)| read.at < block.0 || block.1 <= read.at;
        (read.statement.repeated.is_none() && read.statement.end <= call.span.0)
            || call.returns.is_some_and(outside)
    };
    let mut later = BTreeSet::new();
    for call in walk
        .calls
        .iter()
        .filter(|call| read.statement.holds(call.line))
    {
        let Some((ids, alike)) = nodes_of_call(cfg, read.statement, call, &walk.calls) else {
            continue;
        };
        if alike.iter().all(|call| follows(call)) {
            later.extend(ids);
        } else if alike.iter().any(|call| read.after.contains(&call.span.0)) {
            let around = reached(cfg, [cfg.entry], &|id, _| ids.contains(&id));
            nodes.retain(|id| !around.contains(id));
        }
    }
    let next = later
        .iter()
        .flat_map(|&id| cfg.nodes[id].successors.iter().copied());
    let behind = reached(cfg, next, &|_, _| false);
    nodes.retain(|id| !behind.contains(id));
    for arm in &read.arms {
        let head = |line: usize| arm.lines.0 <= line && line <= arm.lines.1;
        let alike = walk
            .comparisons
            .iter()
            .filter(|(names, line)| *names == arm.names && head(*line))
            .count();
        let tests = cfg
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                head(node.line)
                    && matches!(&node.instruction,
                        LegacyInstruction::BranchOnDistinct { left, right, .. }
                            if arm.names.contains(left) && arm.names.contains(right))
            })
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>();
        if alike == 1 && !tests.is_empty() {
            let around = reached(cfg, [cfg.entry], &|id, edge| {
                tests.contains(&id) && edge == arm.edge
            });
            nodes.retain(|id| !around.contains(id));
        }
    }
    if nodes.is_empty() { on_lines } else { nodes }
}

/// Those of `nodes` that `read` may run at, and whether it may follow, there, a
/// release of a peer that these same nodes make. `structured`: no label stands in the
/// body, so only a loop around both repeats the release before the read.
fn placed(
    cfg: &LegacyCfg,
    read: &Read,
    peers: &[String],
    calls: &[Call],
    nodes: BTreeSet<LegacyNodeId>,
    structured: bool,
) -> (BTreeSet<LegacyNodeId>, bool) {
    // A statement that no node stands for may run anywhere.
    if nodes.is_empty() {
        return ((0..cfg.nodes.len()).collect(), true);
    }
    let releases = nodes
        .iter()
        .filter(|&&id| {
            super::released_by(&cfg.nodes[id]).any(|name| peers.iter().any(|peer| peer == name))
        })
        .copied()
        .collect::<Vec<_>>();
    let again = |id| repeats(cfg, &nodes, id) && !(structured && read.statement.repeated.is_none());
    if releases
        .iter()
        .any(|&id| again(id) || !read_first(cfg, id, read, peers, calls))
    {
        return (nodes, true);
    }
    if releases.is_empty() {
        return (nodes, false);
    }
    // The read precedes every release on its lines: it runs on entry to them.
    let inside = nodes
        .iter()
        .flat_map(|&id| cfg.nodes[id].successors.iter().map(move |&next| (id, next)))
        .filter(|(from, _)| nodes.contains(from))
        .map(|(_, next)| next)
        .collect::<BTreeSet<_>>();
    let entered = cfg
        .nodes
        .iter()
        .enumerate()
        .filter(|(id, _)| !nodes.contains(id))
        .flat_map(|(_, node)| node.successors.iter().copied())
        .collect::<BTreeSet<_>>();
    let entry = nodes
        .iter()
        .filter(|&&id| id == cfg.entry || entered.contains(&id) || !inside.contains(&id))
        .copied()
        .collect();
    (entry, false)
}

/// Whether `id` can run again without leaving `nodes`.
fn repeats(cfg: &LegacyCfg, nodes: &BTreeSet<LegacyNodeId>, id: LegacyNodeId) -> bool {
    let mut seen = BTreeSet::new();
    let mut work = cfg.nodes[id].successors.clone();
    while let Some(next) = work.pop() {
        if next == id {
            return true;
        }
        if nodes.contains(&next) && seen.insert(next) {
            work.extend(cfg.nodes[next].successors.iter().copied());
        }
    }
    false
}

/// Whether `read` never follows the release at `id`: it is an operand of that
/// call, its whole statement ends before the call, or the call is in a block
/// that is only left by `return` and the read is outside it. C orders the
/// other operands of one full expression in no way this reader uses.
fn read_first(
    cfg: &LegacyCfg,
    id: LegacyNodeId,
    read: &Read,
    peers: &[String],
    calls: &[Call],
) -> bool {
    let node: &LegacyCfgNode = &cfg.nodes[id];
    let function = match &node.instruction {
        LegacyInstruction::ContractCall { function, .. } => Some(function),
        // A place is released by the calls that name it, whatever the node.
        other => {
            let names = super::released_names(other);
            if peers.iter().any(|peer| names.contains(&peer.as_str())) {
                return false;
            }
            None
        }
    };
    let (first, last) = read.statement.lines;
    let matching = calls
        .iter()
        .filter(|call| {
            first <= call.line
                && call.line <= last
                && peers.iter().any(|peer| {
                    (function == Some(&call.callee) && call.names.contains(peer))
                        || (call.places.contains(peer) && node.source_releases.contains(peer))
                })
        })
        .collect::<Vec<_>>();
    if matching.is_empty() {
        return false;
    }
    // Card MAY-ALIAS-ONE-LINE-PLACEMENT: when `node` carries its statement
    // offset and it lands in at least one matching call's statement span, judge
    // only those calls; otherwise judge every matching call on the line
    // (fail-closed).
    let by_offset = node
        .source_offset
        .map(|off| {
            matching
                .iter()
                .copied()
                .filter(|call| in_span(off, call.stmt_span))
                .collect::<Vec<_>>()
        })
        .filter(|found| !found.is_empty());
    let checked = by_offset.as_deref().unwrap_or(&matching);
    checked.iter().all(|call| {
        let within = |span: (usize, usize)| span.0 <= read.at && read.at < span.1;
        read.statement.end <= call.span.0
            || within(call.span)
            || call.returns.is_some_and(|block| !within(block))
    })
}

/// At the node: refuse each read whose object a released peer may have been.
pub(super) fn require(
    function: &str,
    node: &super::LegacyCfgNode,
    state: &super::AbstractState,
    caller_sites: &BTreeSet<usize>,
    alias: &super::NodeAliasFacts,
    diagnostics: &mut BTreeSet<super::LegacyDiagnostic>,
) {
    if node.source_reads.is_empty() {
        return;
    }
    let own = super::released_by(node).collect::<Vec<_>>();
    for read in &node.source_reads {
        if read.void_release {
            continue;
        }
        if read.bound_name && super::distinct_by_provenance(state, caller_sites, &read.place) {
            continue;
        }
        for peer in &read.peers {
            let from_prior = alias.released.contains(peer);
            let from_own = read.after_own_release && own.iter().any(|name| *name == peer);
            if !from_prior && !from_own {
                continue;
            }
            // A file-scope name can change without a statement of this body
            // that names it, so no inequality or released-here discharge is kept.
            if read.comparable
                && (super::distinct_by_guard(state, alias, &read.place, peer)
                    || ((!from_prior
                        || super::distinct_by_released_here(state, alias, &read.place, peer))
                        && (!from_own
                            || super::distinct_by_own_release_here(
                                state,
                                alias,
                                &read.place,
                                peer,
                            ))))
            {
                continue;
            }
            diagnostics.insert(super::LegacyDiagnostic {
                function: function.to_owned(),
                line: node.line,
                kind: super::LegacyDiagnosticKind::UnknownAlias {
                    variable: format!("{}/{peer}", read.place),
                },
            });
        }
    }
}

/// Card **MAY-ALIAS-VOID-RELEASE**: refuse each record read after a release of
/// a plain function-local `void *` that lacks fresh local provenance at any
/// reachable release node. Read-only over the settled incoming states so it
/// never perturbs the custody work list.
pub(super) fn require_void_releases(
    cfg: &LegacyCfg,
    incoming: &[Option<super::AbstractState>],
    caller_sites: &BTreeSet<usize>,
    alias: &[super::NodeAliasFacts],
    diagnostics: &mut BTreeSet<super::LegacyDiagnostic>,
) {
    let void_peers = cfg
        .nodes
        .iter()
        .flat_map(|node| node.source_reads.iter())
        .filter(|read| read.void_release)
        .flat_map(|read| read.peers.iter().cloned())
        .collect::<BTreeSet<_>>();
    if void_peers.is_empty() {
        return;
    }
    let mut discharged = BTreeSet::new();
    for peer in &void_peers {
        let mut saw_reachable_release = false;
        let mut all_fresh = true;
        for (id, node) in cfg.nodes.iter().enumerate() {
            if !super::released_by(node).any(|name| name == peer) {
                continue;
            }
            let Some(state) = &incoming[id] else {
                continue;
            };
            saw_reachable_release = true;
            if !super::has_fresh_local_void_provenance(state, caller_sites, peer) {
                all_fresh = false;
                break;
            }
        }
        if saw_reachable_release && all_fresh {
            discharged.insert(peer.clone());
        }
    }
    for (id, node) in cfg.nodes.iter().enumerate() {
        let Some(state) = &incoming[id] else {
            continue;
        };
        if node.source_reads.is_empty() {
            continue;
        }
        let own = super::released_by(node).collect::<Vec<_>>();
        for read in &node.source_reads {
            if !read.void_release {
                continue;
            }
            if read.bound_name && super::distinct_by_provenance(state, caller_sites, &read.place) {
                continue;
            }
            for peer in &read.peers {
                if discharged.contains(peer) {
                    continue;
                }
                if read.comparable && super::distinct_by_guard(state, &alias[id], &read.place, peer)
                {
                    continue;
                }
                if alias[id].released.contains(peer)
                    || (read.after_own_release && own.iter().any(|name| *name == peer))
                {
                    diagnostics.insert(super::LegacyDiagnostic {
                        function: cfg.function.clone(),
                        line: node.line,
                        kind: super::LegacyDiagnosticKind::UnknownAlias {
                            variable: format!("{}/{peer}", read.place),
                        },
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::LegacyCfgNode;

    fn releases_q() -> LegacyCfg {
        LegacyCfg::fixture(
            "w",
            0,
            vec![
                LegacyCfgNode::fixture(
                    LegacyInstruction::Release {
                        source: "q".to_owned(),
                    },
                    vec![1],
                    1,
                    false,
                ),
                LegacyCfgNode::fixture(LegacyInstruction::NoOp, vec![], 1, true),
            ],
        )
    }

    /// A function the analysed source does not show is not read, and that is
    /// no permission to relate nothing.
    #[test]
    fn a_function_whose_tree_is_not_read_is_refused_everywhere() {
        let mut cfg = releases_q();
        settle(&mut cfg, &ResourceContracts::default(), None);
        assert!(cfg.nodes.iter().all(|node| node.source_reads.is_empty()));
        if crate::clang_command().is_err() {
            return;
        }
        let _scope = crate::typed_access_path::enter_source(
            "int other(void) { return 0; }",
            crate::legacy_c::CCompilerDialect::C11,
            Some(&crate::legacy_c::LegacyCertificateRequest {
                include_paths: Vec::new(),
                definitions: Vec::new(),
                preprocessor_options: Vec::new(),
                input: Default::default(),
            }),
        );
        settle(&mut cfg, &ResourceContracts::default(), None);
        for node in &cfg.nodes {
            assert_eq!(node.source_reads[0].peers, ["q"]);
            assert!(node.source_reads[0].after_own_release);
        }
        // The release itself is on the way to the read, whatever follows it.
        let mut diagnostics = BTreeSet::new();
        require(
            "w",
            &cfg.nodes[0],
            &Default::default(),
            &BTreeSet::new(),
            &Default::default(),
            &mut diagnostics,
        );
        assert_eq!(diagnostics.len(), 1);
    }

    fn call_node(callee: &str, argument: &str, next: LegacyNodeId) -> LegacyCfgNode {
        let mode = ResourceParameterMode::Borrowed;
        call_of(callee, argument, mode, next)
    }

    fn call_of(
        callee: &str,
        argument: &str,
        mode: ResourceParameterMode,
        next: LegacyNodeId,
    ) -> LegacyCfgNode {
        LegacyCfgNode::fixture(
            LegacyInstruction::ContractCall {
                function: callee.to_owned(),
                destination: None,
                arguments: vec![Some(argument.to_owned())],
                contract: crate::legacy_c::ResourceFunctionContract::new(
                    [mode],
                    crate::legacy_c::ResourceReturnMode::None,
                ),
                produced_sites: Vec::new(),
                aggregate_reads: Vec::new(),
                aggregate_consumed: Vec::new(),
                aggregate_addresses: Vec::new(),
                alias_reads: Vec::new(),
                nested: Vec::new(),
                container: None,
                retention: None,
                scalar_actuals: Vec::new(),
                reallocation_reads: Vec::new(),
                member_release_actuals: Vec::new(),
                characterised_touched: None,
                borrowed_actual_bases: Vec::new(),
                refused_writes: Default::default(),
            },
            vec![next],
            1,
            false,
        )
    }

    /// A call the graph dropped may be the read's own, so the node of the call
    /// spelled like it does not stand for both.
    #[test]
    fn a_call_without_a_node_of_its_own_places_no_read() {
        let call = |start: usize| Call {
            callee: "f".to_owned(),
            plain: BTreeMap::from([(0, "p".to_owned())]),
            span: (start, start + 10),
            stmt_span: (start, start + 10),
            line: 1,
            names: BTreeSet::from(["p".to_owned()]),
            returns: None,
            arguments: Vec::new(),
            lines: (1, 1),
            places: BTreeSet::new(),
        };
        let read = Read {
            through: ReadThrough::Name(NameScope::Own),
            place: "p".to_owned(),
            pointee: ClangPointee::Unread,
            record: true,
            exact: true,
            at: 25,
            statement: Statement {
                lines: (1, 1),
                start: 20,
                end: 30,
                repeated: None,
            },
            after: Vec::new(),
            arms: Vec::new(),
        };
        let graph = |nodes: usize| {
            let mut body = (0..nodes)
                .map(|id| call_node("f", "p", id + 1))
                .collect::<Vec<_>>();
            body.push(LegacyCfgNode::fixture(
                LegacyInstruction::NoOp,
                vec![],
                1,
                true,
            ));
            LegacyCfg::fixture("w", 0, body)
        };
        let calls = [call(0), call(20)];
        assert_eq!(at_its_call(&graph(1), &read, &calls), None);
        assert_eq!(
            at_its_call(&graph(2), &read, &calls),
            Some(BTreeSet::from([0, 1]))
        );

        // Card MAY-ALIAS-ONE-LINE-PLACEMENT: when every matching call node on
        // the line carries its statement offset, the read is placed at its own
        // call node alone; if any node lacks an offset, both nodes are kept
        // (fail-closed).
        let mut located = graph(2);
        located.nodes[0].source_offset = Some(0);
        located.nodes[1].source_offset = Some(20);
        assert_eq!(
            at_its_call(&located, &read, &calls),
            Some(BTreeSet::from([1]))
        );
        located.nodes[0].source_offset = None;
        assert_eq!(
            at_its_call(&located, &read, &calls),
            Some(BTreeSet::from([0, 1]))
        );
    }

    fn releases_a_member() -> LegacyCfg {
        let mode = ResourceParameterMode::Released { nullable: false };
        let exit = LegacyCfgNode::fixture(LegacyInstruction::NoOp, vec![], 1, true);
        LegacyCfg::fixture("w", 0, vec![call_of("k_free", "h->m", mode, 1), exit])
    }

    /// A body that is not read may release a place before every read.
    #[test]
    fn a_place_released_in_a_body_that_is_not_read_is_refused_everywhere() {
        let mut cfg = releases_a_member();
        if crate::clang_command().is_err() {
            return;
        }
        let _scope = crate::typed_access_path::enter_source(
            "int other(void) { return 0; }",
            crate::legacy_c::CCompilerDialect::C11,
            Some(&crate::legacy_c::LegacyCertificateRequest {
                include_paths: Vec::new(),
                definitions: Vec::new(),
                preprocessor_options: Vec::new(),
                input: Default::default(),
            }),
        );
        settle(&mut cfg, &ResourceContracts::default(), None);
        for node in &cfg.nodes {
            assert_eq!(node.source_releases, [UNREAD_PLACE]);
            assert_eq!(node.source_reads[0].peers, [UNREAD_PLACE]);
        }
    }

    /// The graph releases a place that no call of the source shows: its record
    /// is not known, and every read behind it is refused.
    #[test]
    fn a_release_no_call_of_the_source_shows_is_of_an_unread_place() {
        let mut cfg = releases_a_member();
        if crate::clang_command().is_err() {
            return;
        }
        let _scope = crate::typed_access_path::enter_source(
            "struct s { int n; }; int w(struct s *q) { return q->n; }",
            crate::legacy_c::CCompilerDialect::C11,
            Some(&crate::legacy_c::LegacyCertificateRequest {
                include_paths: Vec::new(),
                definitions: Vec::new(),
                preprocessor_options: Vec::new(),
                input: Default::default(),
            }),
        );
        settle(&mut cfg, &ResourceContracts::default(), None);
        assert_eq!(cfg.nodes[0].source_releases, [UNREAD_PLACE]);
        assert!(cfg.nodes.iter().any(|node| {
            node.source_reads
                .iter()
                .any(|read| read.place == "q" && read.peers == [UNREAD_PLACE])
        }));
    }
}
