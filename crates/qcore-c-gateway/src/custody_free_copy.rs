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

//! Card **AG2-UNRESOLVED-ALIAS** (gateway rule 62): copy sources that carry
//! no resource identity of their own.
//!
//! ## The gap
//!
//! Route G lowers `D = S;` (and `T *D = S;`) to one `Alias` node. When `S`
//! has no binding, the generic transfer reports `S` as an *unresolved
//! resource identity* and gives `D` an unknown, possibly-null binding. Rule
//! W43-INDEX-TRAVERSAL already leaves `D` unbound, with no report, when both
//! names are declared scalars or declared non-formal pointer objects; rule 54
//! does the same for a copy of a thread-local pointer object. Three copy
//! sources still took the generic arm in the user's `current` run although
//! none of them can be a resource identity:
//!
//! 1. **A string or character literal** (`s = "Info";`). The tokenizer
//!    collapses every literal to `__qcore_literal__`; the value is the address
//!    of a static array (C11 6.4.5p6) or an `int` (6.4.4.4p10), never an
//!    object a statement of this body acquired.
//! 2. **An enumeration constant** (`rd_kafka_resp_err_t err =
//!    RD_KAFKA_RESP_ERR_NO_ERROR;`). An enumerator is an integer constant
//!    (6.4.4.3p2, 6.7.2.2p3); it designates no object at all. The traversal
//!    exemption missed it because an enumerator is not a declared variable,
//!    and the declaration reader does not classify a typedef of an anonymous
//!    `enum` as a scalar.
//! 3. **A pointer formal no statement binds, copied into a local that is only
//!    read through** (`struct ctx *c = (struct ctx *) context;` in a
//!    callback, `const T *a = _a;` in a comparator). W43-INDEX-TRAVERSAL kept
//!    the unresolved alias for a formal's copy because W4 summary derivation
//!    binds exactly the formals an analysis reports
//!    (`W43-INDEX-TRAVERSAL-FORMAL-COPY`). This module admits the copy as
//!    unbound only where no custody use of the copy can need that binding.
//!
//! ## The reading ([`read`])
//!
//! For one function, from Clang's AST of its body:
//!
//! * **Destinations.** Every reading writes only an *automatic local*: a name
//!   with exactly one declaration in the function, a block-scope `VarDecl`
//!   with automatic storage of a type that is neither `volatile` nor
//!   `_Atomic` at its top level, no parameter of that spelling, and every
//!   reference to the spelling designating that declaration (the projection
//!   names objects by spelling, so a shadowed name is refused).
//! * **Literals** ([`Reading::Literal`]): admitted unless some reference of
//!   the function names an object spelled `__qcore_literal__` (the placeholder
//!   would then be ambiguous).
//! * **Enumeration constants** ([`Reading::Constant`]): a spelling every
//!   reference of which is a `DeclRefExpr` to an `EnumConstantDecl`, and that
//!   no declaration of the function spells.
//! * **Formal copies** ([`Reading::FormalCopy`]): a pointer formal `F`
//!   (single-level object-pointer type, not `T **`, declared once, no other declaration of its
//!   spelling) that is never written (`=`, a compound assignment, `++`/`--`)
//!   nor address-taken, and that the never-bound premise (rule 5b's closure
//!   joined with rule 10l's) answers for; its **copies** are the automatic
//!   locals of object-pointer type that receive its whole value by a plain
//!   `=` or an initializer (through parentheses and pointer-preserving
//!   casts), closed under copying between such locals. Every reference to a
//!   copy must be the target of a plain `=` or a whole read consumed as a
//!   copy into another copy, a null test, the base of a member, subscript or
//!   `*` dereference, or a call actual; and the never-bound closure must
//!   answer for every copy. A `return` of a copy, `&` of it, a compound write
//!   or step, a store of its value anywhere but into another copy, or any
//!   other use withholds the reading for that formal and all its copies.
//!
//! ## Why each reading is sound
//!
//! The transfer (`legacy_transfer`) applies a reading only to an `Alias` node
//! whose source has **no binding** on the incoming state, and its whole
//! effect is to leave the destination unbound, which is exactly what
//! W43-INDEX-TRAVERSAL and rule 54 already do for their copies. An unbound
//! name carries no identity: no obligation is created or discharged, and
//! every custody use of it (a release, an escape, an owned or custody-taking
//! position) finds no binding and refuses. Nothing is admitted that the
//! source itself would not get:
//!
//! * a literal or an enumerator *cannot* be bound by any statement, so its
//!   value is custody-free by C's semantics, not by a premise;
//! * an unbound formal's value is the object the caller handed in, which no
//!   statement of this body bound; its copy denotes the same object and gets
//!   the same answer (unbound) at every later use, decided by the same rules
//!   on the copy's own name (the never-bound premise is required of every
//!   copy, so a read through it is admitted only where a read through the
//!   formal would be).
//!
//! The withheld uses are those where the old answer is still needed: a
//! custody use of a copy is refused either way, but W4 summary derivation
//! must still see the formal named, so that it can retry with the formal
//! bound (`legacy_summary::bind_unresolved_formals`); a `return` of a copy is
//! a formal handed straight back, which only rule 36 decides. Where the
//! reading is withheld every alias keeps its unresolved-identity answer.
//!
//! The decision table is [`decide`], mirrored in Lean by
//! `QCore.CustodyFreeCopy`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::storage_duration::{Storage, atomic, storage_of, top_level_volatile};
use crate::typed_c_ast::{children, kind};

/// The placeholder the tokenizer gives every string and character literal.
pub(crate) const LITERAL: &str = "__qcore_literal__";

/// The custody-free copy sources of one function, and the automatic locals
/// they may be copied into. Empty wherever nothing is admitted.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CustodyFreeCopies {
    /// Whether a literal source (`__qcore_literal__`) is unambiguous here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub literals: bool,
    /// Enumeration constants the function references.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub constants: BTreeSet<String>,
    /// Pointer formals whose copies are only read through.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub formals: BTreeSet<String>,
    /// The copies of those formals.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub copies: BTreeSet<String>,
    /// Every automatic local of the function (the admissible destinations of
    /// a literal or constant copy).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub locals: BTreeSet<String>,
    /// Read-only `const` scalar pointer cursors `(destination, source)` over an
    /// unbound borrowed `const char *` / `const uint8_t *` formal (Lean
    /// `QCore.ConstScalarCursor`).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub const_cursors: BTreeSet<(String, String)>,
    /// Card R135-4 (rule 120): single-level object-pointer formal parameters
    /// receiving a string-literal fallback whose every use in the function is
    /// read-only.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub literal_fallback_formals: BTreeSet<String>,
    /// Card AG2-LITERAL-OR-CONSTANT-INTO-FORMAL (rule 62): by-value scalar or
    /// enumeration formal parameters carrying no custody kind, no non-borrowed
    /// contract custody mode, no shadowing, and never address-taken, which may
    /// be rebound to a literal or enumeration constant when unbound.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub scalar_formals: BTreeSet<String>,
    /// Card W43-INDEX-TRAVERSAL-FORMAL-COPY: read-only/stepping local cursor
    /// copies `(destination, source)` of an unbound single-level object-pointer
    /// formal (Lean `QCore.IndexTraversalFormalCopy`).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub formal_cursor_copies: BTreeSet<(String, String)>,
}

/// Which reading admits one copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Literal,
    Constant,
    FormalCopy,
    ConstScalarCursor,
    FormalCursorCopy,
}

impl CustodyFreeCopies {
    pub fn is_empty(&self) -> bool {
        !self.literals
            && self.constants.is_empty()
            && self.formals.is_empty()
            && self.copies.is_empty()
            && self.const_cursors.is_empty()
            && self.literal_fallback_formals.is_empty()
            && self.scalar_formals.is_empty()
            && self.formal_cursor_copies.is_empty()
    }

    /// Whether `name` is a verified read-only `const` scalar byte-pointer cursor
    /// (either a local cursor or its root formal).
    pub(crate) fn is_const_cursor(&self, name: &str) -> bool {
        self.const_cursors
            .iter()
            .any(|(dst, src)| dst == name || src == name)
    }

    /// Card R135-4 (rule 120): whether `destination = source` is a string
    /// literal fallback into a read-only pointer formal.
    pub(crate) fn admits_literal_fallback(&self, destination: &str, source: &str) -> bool {
        self.literals && source == LITERAL && self.literal_fallback_formals.contains(destination)
    }

    /// Card AG2-LITERAL-OR-CONSTANT-INTO-FORMAL (rule 62): whether
    /// `destination = source` stores a literal or enumeration constant into a
    /// non-custody, non-pointer, non-address-taken by-value scalar formal.
    pub(crate) fn admits_scalar_formal_constant(&self, destination: &str, source: &str) -> bool {
        self.scalar_formals.contains(destination)
            && ((self.literals && source == LITERAL) || self.constants.contains(source))
    }

    /// The reading under which `destination = source` (with `source`
    /// unbound on the incoming state) leaves the destination unbound, if any.
    pub(crate) fn admits(&self, destination: &str, source: &str) -> Option<Reading> {
        if self.copies.contains(destination)
            && (self.formals.contains(source) || self.copies.contains(source))
        {
            return Some(Reading::FormalCopy);
        }
        if self
            .const_cursors
            .contains(&(destination.to_owned(), source.to_owned()))
        {
            return Some(Reading::ConstScalarCursor);
        }
        if self
            .formal_cursor_copies
            .contains(&(destination.to_owned(), source.to_owned()))
        {
            return Some(Reading::FormalCursorCopy);
        }
        if !self.locals.contains(destination) {
            return None;
        }
        if self.literals && source == LITERAL {
            return Some(Reading::Literal);
        }
        if self.constants.contains(source) {
            return Some(Reading::Constant);
        }
        None
    }
}

/// How one reference to a formal or a copy is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Use {
    /// A whole read assigned by a plain `=` to an automatic local.
    CopyToLocal,
    /// A whole read initializing an automatic local.
    InitLocal,
    /// A whole read compared, negated or tested as a condition.
    NullTest,
    /// The base of `->`, `[]` or a unary `*`.
    Dereference,
    /// A whole read passed as a call actual.
    CallArgument,
    /// The target of a plain `=`.
    Rebind,
    /// A whole read returned.
    Return,
    /// A compound assignment or an increment or decrement.
    Write,
    /// `&` of it, or an array decaying.
    Address,
    /// Anything else (a store of its value, arithmetic, a `.` member...).
    Other,
}

/// What a reference is subject to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Subject {
    /// The pointer formal.
    Formal,
    /// An automatic local holding its value.
    Copy,
}

/// The decision for one reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Admit,
    Withhold,
}

/// The decision table (`QCore.CustodyFreeCopy.decide`). A formal's own reads
/// (a dereference, a call actual, a null test, a `return`) are decided by the
/// existing rules on the formal and do not concern its copies; only a write
/// to the formal or its address changes what a copy holds.
pub(crate) fn decide(subject: Subject, used: Use) -> Decision {
    match (subject, used) {
        (Subject::Formal, Use::Rebind | Use::Write | Use::Address | Use::Other) => {
            Decision::Withhold
        }
        (Subject::Formal, _) => Decision::Admit,
        (
            Subject::Copy,
            Use::CopyToLocal
            | Use::InitLocal
            | Use::NullTest
            | Use::Dereference
            | Use::CallArgument
            | Use::Rebind,
        ) => Decision::Admit,
        (Subject::Copy, Use::Return | Use::Write | Use::Address | Use::Other) => Decision::Withhold,
    }
}

/// The spelling of a subject and a use in `tests/vectors/custody_free_copy.vectors.json`.
#[cfg(test)]
pub(crate) fn spelled(subject: Subject, used: Use) -> (&'static str, &'static str) {
    let subject = match subject {
        Subject::Formal => "formal",
        Subject::Copy => "copy",
    };
    let used = match used {
        Use::CopyToLocal => "copyToLocal",
        Use::InitLocal => "initLocal",
        Use::NullTest => "nullTest",
        Use::Dereference => "dereference",
        Use::CallArgument => "callArgument",
        Use::Rebind => "rebind",
        Use::Return => "return",
        Use::Write => "write",
        Use::Address => "address",
        Use::Other => "other",
    };
    (subject, used)
}

/// Every subject and use, for the table test.
#[cfg(test)]
pub(crate) const ALL_USES: [Use; 10] = [
    Use::CopyToLocal,
    Use::InitLocal,
    Use::NullTest,
    Use::Dereference,
    Use::CallArgument,
    Use::Rebind,
    Use::Return,
    Use::Write,
    Use::Address,
    Use::Other,
];

/// The type spelling Clang gives a node, desugared where it prints one.
pub(crate) fn type_of(node: &Value) -> Option<&str> {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
}

/// Whether a Clang type spelling is an object pointer: a `*` declarator at
/// the top level, no function or array declarator, neither `volatile` nor
/// `_Atomic` at its top level.
pub(crate) fn object_pointer(text: &str) -> bool {
    let text = text.trim();
    text.ends_with('*')
        && !text.contains('(')
        && !text.contains('[')
        && !top_level_volatile(text)
        && !atomic(text)
}

/// An object pointer whose pointee is not itself a pointer (`T **` is an
/// out slot's type, whose stores rule 11r decides, not a borrowed object).
pub(crate) fn single_level_pointer(text: &str) -> bool {
    if !object_pointer(text) {
        return false;
    }
    let Some(mut pointee) = text.trim().strip_suffix('*') else {
        return false;
    };
    loop {
        let trimmed = pointee.trim_end();
        let stripped = ["const", "volatile", "restrict", "__restrict"]
            .iter()
            .find_map(|qualifier| trimmed.strip_suffix(qualifier));
        match stripped {
            Some(rest) => pointee = rest,
            None => {
                pointee = trimmed;
                break;
            }
        }
    }
    !pointee.ends_with('*')
}

pub(crate) struct Visit<'a> {
    pub(crate) node: &'a Value,
    pub(crate) ancestors: Vec<&'a Value>,
}

pub(crate) fn visit<'a>(node: &'a Value, ancestors: &mut Vec<&'a Value>, out: &mut Vec<Visit<'a>>) {
    out.push(Visit {
        node,
        ancestors: ancestors.clone(),
    });
    ancestors.push(node);
    for child in children(node) {
        visit(child, ancestors, out);
    }
    ancestors.pop();
}

fn first_child(parent: &Value, child: &Value) -> bool {
    children(parent)
        .first()
        .is_some_and(|first| std::ptr::eq(first, child))
}

fn last_child(parent: &Value, child: &Value) -> bool {
    children(parent)
        .last()
        .is_some_and(|last| std::ptr::eq(last, child))
}

/// The consumer of a value: the first ancestor that is not a parenthesis or a
/// pointer-preserving cast, with the value as that ancestor's child.
fn consumer<'a>(mut value: &'a Value, ancestors: &[&'a Value]) -> Option<(&'a Value, &'a Value)> {
    for parent in ancestors.iter().rev() {
        let transparent = kind(parent) == "ParenExpr"
            || (matches!(kind(parent), "ImplicitCastExpr" | "CStyleCastExpr")
                && matches!(parent["castKind"].as_str(), Some("NoOp" | "BitCast")));
        if !transparent {
            return Some((parent, value));
        }
        value = parent;
    }
    None
}

/// Peel enclosing `ParenExpr` ancestors around a reference, returning the
/// outermost parenthesised expression (or `node` itself), its immediate
/// non-`ParenExpr` parent, and the remaining ancestors strictly above that
/// parent (`QCore.CustodyFreeCopy.classifyAncestors`).
///
/// In C11 6.5.1p5 a parenthesised expression is identical in value, type, and
/// lvalue-ness to its operand; Clang wraps `DeclRefExpr` in `ParenExpr` inside
/// `ImplicitCastExpr(LValueToRValue)` or directly under lvalue operators
/// (`&`, `++`, `--`, `=`, `+=`). Peeling `ParenExpr` here ensures `(p)->n`,
/// `((p))->n`, `*(p)`, `(p)[0]`, `&(p)`, `(p) = f`, etc. classify identically
/// to their unparenthesised spellings.
pub(crate) fn unwrap_parens<'a, 'b>(
    mut node: &'a Value,
    ancestors: &'b [&'a Value],
) -> Option<(&'a Value, &'a Value, &'b [&'a Value])> {
    let mut len = ancestors.len();
    while len > 0 {
        let parent = ancestors[len - 1];
        if kind(parent) == "ParenExpr" {
            node = parent;
            len -= 1;
        } else {
            return Some((node, parent, &ancestors[..len - 1]));
        }
    }
    None
}

/// Peel enclosing `ParenExpr` wrappers downwards from an expression node.
pub(crate) fn strip_paren_expr(mut node: &Value) -> &Value {
    while kind(node) == "ParenExpr" {
        let Some(inner) = children(node).first() else {
            break;
        };
        node = inner;
    }
    node
}

/// The use one reference makes, with the automatic local it copies into.
pub(crate) fn classify(
    visit: &Visit<'_>,
    copies_into: &dyn Fn(&Value) -> Option<String>,
) -> (Use, Option<String>) {
    let Some((reference, parent, ancestors)) = unwrap_parens(visit.node, &visit.ancestors) else {
        return (Use::Other, None);
    };
    match (kind(parent), parent["opcode"].as_str()) {
        ("UnaryOperator", Some("&")) => return (Use::Address, None),
        ("UnaryOperator", Some("++" | "--")) => return (Use::Write, None),
        // `F->m` reads the pointer and dereferences it; `F.m` is impossible
        // on a pointer, but a `.` on anything else is not a pointer read.
        ("MemberExpr", _) if parent["isArrow"].as_bool() == Some(true) => {
            return (Use::Dereference, None);
        }
        ("MemberExpr", _) => return (Use::Other, None),
        ("ImplicitCastExpr", _) if parent["castKind"].as_str() == Some("ArrayToPointerDecay") => {
            return (Use::Address, None);
        }
        ("BinaryOperator", Some("=")) if first_child(parent, reference) => {
            return (Use::Rebind, None);
        }
        ("CompoundAssignOperator", _) if first_child(parent, reference) => {
            return (Use::Write, None);
        }
        _ => {}
    }
    if !(kind(parent) == "ImplicitCastExpr"
        && parent["castKind"].as_str() == Some("LValueToRValue"))
    {
        return (Use::Other, None);
    }
    let Some((user, value)) = consumer(parent, ancestors) else {
        return (Use::Other, None);
    };
    match (kind(user), user["opcode"].as_str()) {
        ("BinaryOperator", Some("=")) if last_child(user, value) => {
            match children(user).first().and_then(copies_into) {
                Some(local) => (Use::CopyToLocal, Some(local)),
                None => (Use::Other, None),
            }
        }
        ("VarDecl", _) => match copies_into(user) {
            Some(local) => (Use::InitLocal, Some(local)),
            None => (Use::Other, None),
        },
        ("ReturnStmt", _) => (Use::Return, None),
        ("BinaryOperator", Some("==" | "!=" | "&&" | "||")) | ("UnaryOperator", Some("!")) => {
            (Use::NullTest, None)
        }
        ("IfStmt" | "WhileStmt" | "ConditionalOperator", _) if first_child(user, value) => {
            (Use::NullTest, None)
        }
        ("DoStmt", _) if last_child(user, value) => (Use::NullTest, None),
        ("MemberExpr", _) if user["isArrow"].as_bool() == Some(true) => (Use::Dereference, None),
        ("ArraySubscriptExpr", _) if first_child(user, value) => (Use::Dereference, None),
        ("UnaryOperator", Some("*")) => (Use::Dereference, None),
        ("CallExpr", _) if !first_child(user, value) => (Use::CallArgument, None),
        _ => (Use::Other, None),
    }
}

/// One reference: its visit position, the referenced declaration's kind and
/// id, and the reference's type spelling.
struct Reference<'a> {
    at: usize,
    decl_kind: &'a str,
    id: &'a str,
    ty: Option<&'a str>,
}

/// Static eligibility of a formal parameter to receive a literal or
/// enumeration constant under rule 62
/// (`QCore.CustodyFreeCopy.admitsScalarFormal`).
#[must_use]
pub(crate) const fn admits_scalar_formal(
    is_scalar_or_enum: bool,
    unique_unshadowed: bool,
    no_custody_kind_or_mode: bool,
    never_address_taken: bool,
) -> bool {
    is_scalar_or_enum && unique_unshadowed && no_custody_kind_or_mode && never_address_taken
}

/// Dynamic transfer guard for rule 62's scalar-formal literal/constant store
/// (`QCore.CustodyFreeCopy.admitsScalarFormalTransfer`): admit only when both
/// `source` and `destination` are unbound on the incoming state and the static
/// reader admitted `(destination, source)`.
#[must_use]
pub(crate) const fn admits_scalar_formal_transfer(
    source_bound: bool,
    destination_bound: bool,
    static_admitted: bool,
) -> bool {
    !source_bound && !destination_bound && static_admitted
}

/// Rule 62's reading for one function. `formal_root` is the pointer-root
/// premise of a typed position (rule 5b's closure joined with rule 10l's, and
/// the declaration reader's `may_bind`), asked of a formal; `never_bound` is
/// the closure alone, asked of a copy (a copy is written by the copy itself,
/// so `may_bind` always names it). A name either does not answer for is
/// never admitted.
pub(crate) fn read(
    function: &Value,
    contracts: &qcore_schemas::contract::ResourceContracts,
    formal_root: &dyn Fn(&str) -> bool,
    never_bound: &dyn Fn(&str) -> bool,
    is_enum: &dyn Fn(&Value) -> bool,
    excluded_scalar_formal: &dyn Fn(&str) -> bool,
) -> CustodyFreeCopies {
    let mut visits = Vec::new();
    visit(function, &mut Vec::new(), &mut visits);
    // Declarations of the function, by name.
    let mut parameters: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    let mut variables: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for visit in &visits {
        let node = visit.node;
        let Some(name) = node["name"].as_str() else {
            continue;
        };
        match kind(node) {
            "ParmVarDecl" => parameters.entry(name).or_default().push(node),
            "VarDecl" => variables.entry(name).or_default().push(node),
            _ => {}
        }
    }
    // Every declaration reference, by spelling.
    let mut references: BTreeMap<&str, Vec<Reference<'_>>> = BTreeMap::new();
    for (at, visit) in visits.iter().enumerate() {
        let node = visit.node;
        if kind(node) != "DeclRefExpr" {
            continue;
        }
        let declaration = &node["referencedDecl"];
        let (Some(name), Some(decl_kind), Some(id)) = (
            declaration["name"].as_str(),
            declaration["kind"].as_str(),
            declaration["id"].as_str(),
        ) else {
            continue;
        };
        references.entry(name).or_default().push(Reference {
            at,
            decl_kind,
            id,
            ty: type_of(node),
        });
    }
    // An automatic local: exactly one declaration of the spelling in the
    // function, a block-scope `VarDecl` with automatic storage that is
    // neither `volatile` nor `_Atomic`, no parameter of that spelling, and
    // every reference to the spelling designating that declaration (the
    // projection names objects by spelling, so a shadowed name is refused).
    let automatic = |name: &str| {
        let Some([declaration]) = variables.get(name).map(Vec::as_slice) else {
            return false;
        };
        !parameters.contains_key(name)
            && storage_of(declaration, true) == Some(Storage::Automatic)
            && type_of(declaration).is_some_and(|ty| !top_level_volatile(ty) && !atomic(ty))
            && declaration["id"].as_str().is_some_and(|id| {
                references
                    .get(name)
                    .into_iter()
                    .flatten()
                    .all(|reference| reference.id == id)
            })
    };
    let locals: BTreeSet<String> = variables
        .keys()
        .filter(|name| automatic(name))
        .map(|name| (*name).to_owned())
        .collect();
    let literals = !references.contains_key(LITERAL)
        && !parameters.contains_key(LITERAL)
        && !variables.contains_key(LITERAL);
    let constants: BTreeSet<String> = references
        .iter()
        .filter(|(name, uses)| {
            uses.iter()
                .all(|reference| reference.decl_kind == "EnumConstantDecl")
                && !parameters.contains_key(*name)
                && !variables.contains_key(*name)
        })
        .map(|(name, _)| (*name).to_owned())
        .collect();
    let pointer_local = |name: &str| {
        automatic(name)
            && variables[name]
                .iter()
                .all(|declaration| type_of(declaration).is_some_and(object_pointer))
    };
    let copies_into = |node: &Value| -> Option<String> {
        let node = strip_paren_expr(node);
        let name = match kind(node) {
            "DeclRefExpr" if node["referencedDecl"]["kind"].as_str() == Some("VarDecl") => {
                node["referencedDecl"]["name"].as_str()?
            }
            "VarDecl" => node["name"].as_str()?,
            _ => return None,
        };
        pointer_local(name).then(|| name.to_owned())
    };
    let mut formals = BTreeSet::new();
    let mut copies = BTreeSet::new();
    for (name, declarations) in &parameters {
        let [declaration] = declarations.as_slice() else {
            continue;
        };
        let Some(id) = declaration["id"].as_str() else {
            continue;
        };
        if variables.contains_key(name)
            || !type_of(declaration).is_some_and(single_level_pointer)
            || !formal_root(name)
        {
            continue;
        }
        let Some(uses) = references.get(name) else {
            continue;
        };
        if uses.iter().any(|reference| reference.id != id) {
            continue;
        }
        let mut decisions = Vec::new();
        let mut frontier = Vec::new();
        for reference in uses {
            let (used, local) = classify(&visits[reference.at], &copies_into);
            decisions.push((Subject::Formal, used));
            frontier.extend(local);
        }
        if frontier.is_empty() {
            continue;
        }
        let mut own: BTreeSet<String> = BTreeSet::new();
        while let Some(copy) = frontier.pop() {
            if !own.insert(copy.clone()) {
                continue;
            }
            if !never_bound(&copy) {
                decisions.push((Subject::Copy, Use::Other));
            }
            for reference in references.get(copy.as_str()).into_iter().flatten() {
                if !reference.ty.is_some_and(object_pointer) {
                    decisions.push((Subject::Copy, Use::Other));
                    continue;
                }
                let (used, local) = classify(&visits[reference.at], &copies_into);
                decisions.push((Subject::Copy, used));
                frontier.extend(local);
            }
        }
        // A local shared by the copies of two formals is not admitted for
        // either: the reading names one formal per copy.
        if own.iter().any(|copy| copies.contains(copy))
            || decisions
                .iter()
                .any(|(subject, used)| decide(*subject, *used) == Decision::Withhold)
        {
            continue;
        }
        formals.insert((*name).to_owned());
        copies.extend(own);
    }
    let const_cursors = read_const_scalar_cursors(
        &visits,
        &parameters,
        &variables,
        &references,
        contracts,
        &automatic,
        formal_root,
    );
    let ref_index: BTreeMap<&str, Vec<(usize, &str)>> = references
        .iter()
        .map(|(&name, uses)| (name, uses.iter().map(|r| (r.at, r.id)).collect()))
        .collect();
    let literal_fallback_formals =
        crate::derived_null_premise_literal::read_literal_fallback_formals(
            literals,
            &visits,
            &parameters,
            &variables,
            &ref_index,
            &copies_into,
        );
    let scalar_formals = read_scalar_formals(
        &visits,
        &parameters,
        &variables,
        &references,
        contracts,
        is_enum,
        excluded_scalar_formal,
    );
    let formal_cursor_copies = read_formal_cursor_copies(
        &visits,
        &parameters,
        &variables,
        &references,
        contracts,
        &automatic,
        formal_root,
        excluded_scalar_formal,
    );
    CustodyFreeCopies {
        literals,
        constants,
        formals,
        copies,
        locals,
        const_cursors,
        literal_fallback_formals,
        scalar_formals,
        formal_cursor_copies,
    }
}

/// Whether a reference is address-taken (`&x`, `&(x)`, or array decay).
fn is_address_taken(visit: &Visit<'_>) -> bool {
    let Some((_, parent, _)) = unwrap_parens(visit.node, &visit.ancestors) else {
        return false;
    };
    matches!(
        (kind(parent), parent["opcode"].as_str()),
        ("UnaryOperator", Some("&"))
    ) || (kind(parent) == "ImplicitCastExpr"
        && parent["castKind"].as_str() == Some("ArrayToPointerDecay"))
}

/// Whether a reference to a scalar formal is passed directly (through
/// parentheses and scalar/pointer casts) at a custody-bearing parameter
/// position (non-`Borrowed` mode or any non-heap `ResourceKind`) of a
/// contracted direct callee.
fn is_custody_call_argument(
    visit: &Visit<'_>,
    contracts: &qcore_schemas::contract::ResourceContracts,
) -> bool {
    let Some((_, parent, ancestors)) = unwrap_parens(visit.node, &visit.ancestors) else {
        return false;
    };
    if !(kind(parent) == "ImplicitCastExpr"
        && parent["castKind"].as_str() == Some("LValueToRValue"))
    {
        return false;
    }
    let mut value = parent;
    let mut call_user = None;
    for anc in ancestors.iter().rev() {
        let transparent = kind(anc) == "ParenExpr"
            || (matches!(kind(anc), "ImplicitCastExpr" | "CStyleCastExpr")
                && matches!(
                    anc["castKind"].as_str(),
                    Some("NoOp" | "BitCast" | "IntegralCast" | "IntegralToBoolean")
                ));
        if !transparent {
            call_user = Some((*anc, value));
            break;
        }
        value = anc;
    }
    let Some((user, value)) = call_user else {
        return false;
    };
    if kind(user) != "CallExpr" {
        return false;
    }
    let args = children(user);
    let Some(callee_expr) = args.first() else {
        return false;
    };
    let Some(arg_index) = args[1..]
        .iter()
        .position(|child| std::ptr::eq(child, value))
    else {
        return false;
    };
    let Some(callee_name) = direct_callee_name(callee_expr) else {
        return false;
    };
    let Some(contract) = contracts.contract(callee_name) else {
        return false;
    };
    contract.parameter_kinds.contains_key(&arg_index)
        || !matches!(
            contract.parameters.get(arg_index),
            None | Some(qcore_schemas::contract::ResourceParameterMode::Borrowed)
        )
}

/// Card **AG2-LITERAL-OR-CONSTANT-INTO-FORMAL** (rule 62): collect the
/// by-value scalar or enumeration formal parameters of a function that carry
/// no custody kind, no non-borrowed contract custody mode, no shadowing, and
/// are never address-taken.
fn read_scalar_formals(
    visits: &[Visit<'_>],
    parameters: &BTreeMap<&str, Vec<&Value>>,
    variables: &BTreeMap<&str, Vec<&Value>>,
    references: &BTreeMap<&str, Vec<Reference<'_>>>,
    contracts: &qcore_schemas::contract::ResourceContracts,
    is_enum: &dyn Fn(&Value) -> bool,
    excluded_scalar_formal: &dyn Fn(&str) -> bool,
) -> BTreeSet<String> {
    let mut admitted = BTreeSet::new();
    for (name, declarations) in parameters {
        let [declaration] = declarations.as_slice() else {
            continue;
        };
        let Some(id) = declaration["id"].as_str() else {
            continue;
        };
        let is_scalar_or_enum = (crate::typed_access_path::is_scalar(declaration)
            || is_enum(declaration))
            && type_of(declaration).is_some_and(|ty| !top_level_volatile(ty) && !atomic(ty));
        let uses = references.get(name).map(Vec::as_slice).unwrap_or(&[]);
        let unique_unshadowed =
            !variables.contains_key(name) && uses.iter().all(|reference| reference.id == id);
        let no_custody_kind_or_mode = !excluded_scalar_formal(name)
            && uses
                .iter()
                .all(|reference| !is_custody_call_argument(&visits[reference.at], contracts));
        let never_address_taken = uses
            .iter()
            .all(|reference| !is_address_taken(&visits[reference.at]));
        if admits_scalar_formal(
            is_scalar_or_enum,
            unique_unshadowed,
            no_custody_kind_or_mode,
            never_address_taken,
        ) {
            admitted.insert((*name).to_owned());
        }
    }
    admitted
}

/// Whether `text` is a single-level pointer to a `const` scalar byte/char type
/// (`const char *`, `const unsigned char *`, `const signed char *`, `const uint8_t *`).
fn const_scalar_byte_pointer(text: &str) -> bool {
    if !single_level_pointer(text) {
        return false;
    }
    let Some(pointee) = text.trim().strip_suffix('*') else {
        return false;
    };
    let words: Vec<&str> = pointee.split_whitespace().collect();
    words.contains(&"const")
        && words.iter().all(|w| {
            matches!(
                *w,
                "const" | "restrict" | "__restrict" | "char" | "unsigned" | "signed" | "uint8_t"
            )
        })
        && words.iter().any(|w| matches!(*w, "char" | "uint8_t"))
}

/// Whether a `Use::CallArgument` reference is passed directly at a
/// `ResourceParameterMode::Borrowed` parameter position of a contracted callee
/// (`QCore.ConstScalarCursor.CursorUse.borrowedCallArg`). Uncontracted callees,
/// indirect callees, and non-borrowed parameter modes fail closed (`false`).
fn is_borrowed_call_argument(
    visit: &Visit<'_>,
    contracts: &qcore_schemas::contract::ResourceContracts,
) -> bool {
    let Some((_, parent, ancestors)) = unwrap_parens(visit.node, &visit.ancestors) else {
        return false;
    };
    if !(kind(parent) == "ImplicitCastExpr"
        && parent["castKind"].as_str() == Some("LValueToRValue"))
    {
        return false;
    }
    let Some((user, value)) = consumer(parent, ancestors) else {
        return false;
    };
    if kind(user) != "CallExpr" {
        return false;
    }
    let args = children(user);
    let Some(callee_expr) = args.first() else {
        return false;
    };
    let Some(arg_index) = args[1..]
        .iter()
        .position(|child| std::ptr::eq(child, value))
    else {
        return false;
    };
    let Some(callee_name) = direct_callee_name(callee_expr) else {
        return false;
    };
    let Some(contract) = contracts.contract(callee_name) else {
        return false;
    };
    matches!(
        contract.parameters.get(arg_index),
        Some(qcore_schemas::contract::ResourceParameterMode::Borrowed)
    )
}

fn direct_callee_name(mut node: &Value) -> Option<&str> {
    loop {
        match kind(node) {
            "DeclRefExpr" if node["referencedDecl"]["kind"].as_str() == Some("FunctionDecl") => {
                return node["referencedDecl"]["name"].as_str();
            }
            "ImplicitCastExpr" | "ParenExpr" => {
                node = children(node).first()?;
            }
            _ => return None,
        }
    }
}

/// Whether a cursor reference is a custody-free read-only cursor operation
/// (stepping `p++`/`p += n`, pointer arithmetic `p + i`/`end - p`, comparison
/// `p < end`, dereference `*p`/`p[i]`, null test, borrowed call actual,
/// copying into another const-byte-pointer local, or returning a const cursor).
fn cursor_use_admitted(
    visit: &Visit<'_>,
    is_formal: bool,
    contracts: &qcore_schemas::contract::ResourceContracts,
    const_cursor_local: &dyn Fn(&Value) -> Option<String>,
) -> (bool, Option<String>) {
    let (used, copy_target) = classify(visit, const_cursor_local);
    match used {
        Use::CopyToLocal | Use::InitLocal => return (true, copy_target),
        Use::NullTest | Use::Dereference => return (true, None),
        Use::CallArgument => return (is_borrowed_call_argument(visit, contracts), None),
        Use::Rebind if !is_formal => return (true, None),
        Use::Return if !is_formal => return (true, None),
        Use::Address => return (false, None),
        _ => {}
    }
    let Some((reference, parent, ancestors)) = unwrap_parens(visit.node, &visit.ancestors) else {
        return (false, None);
    };
    // Local cursor stepping: `p++`, `p--`, `p += n`, `p -= n`.
    if !is_formal {
        match (kind(parent), parent["opcode"].as_str()) {
            ("UnaryOperator", Some("++" | "--")) => return (true, None),
            ("CompoundAssignOperator", Some("+=" | "-=")) if first_child(parent, reference) => {
                return (true, None);
            }
            _ => {}
        }
    }
    if !(kind(parent) == "ImplicitCastExpr"
        && parent["castKind"].as_str() == Some("LValueToRValue"))
    {
        return (false, None);
    }
    let Some((user, _)) = consumer(parent, ancestors) else {
        return (false, None);
    };
    match (kind(user), user["opcode"].as_str()) {
        // Pointer arithmetic (`buf + len`, `p + i`, `end - p`) and ordered comparisons.
        ("BinaryOperator", Some("+" | "-" | "<" | "<=" | ">" | ">=")) => {
            // If `buf + len` directly initializes a const-byte-pointer local,
            // track that local in the cursor closure too.
            let target = ancestors
                .iter()
                .rev()
                .skip_while(|a| !std::ptr::eq(**a, user))
                .nth(1)
                .and_then(|grand| match kind(grand) {
                    "VarDecl" => const_cursor_local(grand),
                    "BinaryOperator" if grand["opcode"].as_str() == Some("=") => {
                        children(grand).first().and_then(const_cursor_local)
                    }
                    _ => None,
                });
            (true, target)
        }
        _ => (false, None),
    }
}

/// Read-only `const` scalar byte-pointer cursors over unbound borrowed formals
/// (Lean `QCore.ConstScalarCursor`).
fn read_const_scalar_cursors(
    visits: &[Visit<'_>],
    parameters: &BTreeMap<&str, Vec<&Value>>,
    variables: &BTreeMap<&str, Vec<&Value>>,
    references: &BTreeMap<&str, Vec<Reference<'_>>>,
    contracts: &qcore_schemas::contract::ResourceContracts,
    automatic: &dyn Fn(&str) -> bool,
    formal_root: &dyn Fn(&str) -> bool,
) -> BTreeSet<(String, String)> {
    let const_cursor_local = |node: &Value| -> Option<String> {
        let node = strip_paren_expr(node);
        let name = match kind(node) {
            "DeclRefExpr" if node["referencedDecl"]["kind"].as_str() == Some("VarDecl") => {
                node["referencedDecl"]["name"].as_str()?
            }
            "VarDecl" => node["name"].as_str()?,
            _ => return None,
        };
        (automatic(name)
            && variables.get(name).is_some_and(|decls| {
                decls
                    .iter()
                    .all(|d| type_of(d).is_some_and(const_scalar_byte_pointer))
            }))
        .then(|| name.to_owned())
    };
    let mut pairs = BTreeSet::new();
    for (name, declarations) in parameters {
        let [declaration] = declarations.as_slice() else {
            continue;
        };
        let Some(id) = declaration["id"].as_str() else {
            continue;
        };
        if variables.contains_key(name)
            || !type_of(declaration).is_some_and(const_scalar_byte_pointer)
            || !formal_root(name)
        {
            continue;
        }
        let Some(uses) = references.get(name) else {
            continue;
        };
        if uses.iter().any(|r| r.id != id) {
            continue;
        }
        let mut ok = true;
        let mut frontier = Vec::new();
        for reference in uses {
            let (admitted, target) =
                cursor_use_admitted(&visits[reference.at], true, contracts, &const_cursor_local);
            if !admitted {
                ok = false;
                break;
            }
            frontier.extend(target);
        }
        if !ok || frontier.is_empty() {
            continue;
        }
        let mut own = BTreeSet::new();
        while let Some(cursor) = frontier.pop() {
            if !own.insert(cursor.clone()) {
                continue;
            }
            // Verify every initializer / plain assignment into `cursor` comes
            // only from `name` or another cursor (never a resource-acquiring call).
            for decl in variables.get(cursor.as_str()).into_iter().flatten() {
                if let Some(init) = children(decl).first()
                    && contains_call_expr(init)
                {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
            for reference in references.get(cursor.as_str()).into_iter().flatten() {
                if !reference.ty.is_some_and(const_scalar_byte_pointer) {
                    ok = false;
                    break;
                }
                let (admitted, target) = cursor_use_admitted(
                    &visits[reference.at],
                    false,
                    contracts,
                    &const_cursor_local,
                );
                if !admitted {
                    ok = false;
                    break;
                }
                // If this reference is the LHS of `=`, refuse any call on the RHS.
                if let Some((lhs, parent, _)) =
                    unwrap_parens(visits[reference.at].node, &visits[reference.at].ancestors)
                    && kind(parent) == "BinaryOperator"
                    && parent["opcode"].as_str() == Some("=")
                    && first_child(parent, lhs)
                    && children(parent).last().is_some_and(contains_call_expr)
                {
                    ok = false;
                    break;
                }
                frontier.extend(target);
            }
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        for dst in &own {
            pairs.insert((dst.clone(), (*name).to_owned()));
            for src in &own {
                if dst != src {
                    pairs.insert((dst.clone(), src.clone()));
                }
            }
        }
    }
    pairs
}

fn contains_call_expr(node: &Value) -> bool {
    kind(node) == "CallExpr" || children(node).iter().any(contains_call_expr)
}

/// Like [`consumer`], also returning the ancestor slice strictly above the
/// consuming node.
fn consumer_with_ancestors<'a, 'b>(
    mut value: &'a Value,
    ancestors: &'b [&'a Value],
) -> Option<(&'a Value, &'a Value, &'b [&'a Value])> {
    let mut len = ancestors.len();
    while len > 0 {
        let parent = ancestors[len - 1];
        let transparent = kind(parent) == "ParenExpr"
            || (matches!(kind(parent), "ImplicitCastExpr" | "CStyleCastExpr")
                && matches!(parent["castKind"].as_str(), Some("NoOp" | "BitCast")));
        if !transparent {
            return Some((parent, value, &ancestors[..len - 1]));
        }
        value = parent;
        len -= 1;
    }
    None
}

/// Whether `deref_node` (`*p`, `p[i]`, or `p->m`) is strictly consumed as a
/// read (wrapped, through optional `ParenExpr` and direct `.` member chains,
/// in `ImplicitCastExpr(LValueToRValue)`), never as a store target (`*p = v`,
/// `p->m = v`, `(*p)++`) or address-of operand (`&*p`, `&p[i]`, `&p->m`).
fn is_read_only_deref_lvalue(ancestors_above_deref: &[&Value]) -> bool {
    let mut len = ancestors_above_deref.len();
    while len > 0 {
        let parent = ancestors_above_deref[len - 1];
        if kind(parent) == "ParenExpr"
            || (kind(parent) == "MemberExpr" && parent["isArrow"].as_bool() == Some(false))
        {
            len -= 1;
            continue;
        }
        return kind(parent) == "ImplicitCastExpr"
            && parent["castKind"].as_str() == Some("LValueToRValue");
    }
    false
}

/// Whether `expr` sits in a discarded statement position (e.g., `p++;`,
/// `for (...; ...; p++)`, `p += 2;`), so its pointer result cannot be handed
/// to a call, store, or return.
fn is_discarded_stmt_position<'a>(mut expr: &'a Value, ancestors_above_expr: &[&'a Value]) -> bool {
    let mut len = ancestors_above_expr.len();
    while len > 0 {
        let parent = ancestors_above_expr[len - 1];
        let transparent = kind(parent) == "ParenExpr"
            || (kind(parent) == "CStyleCastExpr" && parent["castKind"].as_str() == Some("ToVoid"));
        if !transparent {
            let inner = children(parent);
            return match kind(parent) {
                "CompoundStmt" => true,
                "IfStmt" => {
                    let arms = if parent["hasElse"].as_bool() == Some(true) {
                        2
                    } else {
                        1
                    };
                    inner
                        .iter()
                        .position(|c| std::ptr::eq(c, expr))
                        .is_some_and(|idx| idx >= inner.len().saturating_sub(arms))
                }
                "ForStmt" => {
                    inner.len() == 5
                        && inner
                            .iter()
                            .position(|c| std::ptr::eq(c, expr))
                            .is_some_and(|idx| matches!(idx, 0 | 3 | 4))
                }
                "WhileStmt" | "SwitchStmt" | "LabelStmt" | "CaseStmt" | "DefaultStmt"
                | "AttributedStmt" => last_child(parent, expr),
                "DoStmt" => first_child(parent, expr),
                _ => false,
            };
        }
        expr = parent;
        len -= 1;
    }
    false
}

/// Whether `value` is passed directly to a contracted direct callee at a
/// strictly `Borrowed` parameter position with no non-heap custody kind.
fn is_strict_borrowed_call_consumer(
    user: &Value,
    value: &Value,
    contracts: &qcore_schemas::contract::ResourceContracts,
) -> bool {
    if kind(user) != "CallExpr" {
        return false;
    }
    let args = children(user);
    let Some(callee_expr) = args.first() else {
        return false;
    };
    let Some(arg_index) = args[1..]
        .iter()
        .position(|child| std::ptr::eq(child, value))
    else {
        return false;
    };
    let Some(callee_name) = direct_callee_name(callee_expr) else {
        return false;
    };
    let Some(contract) = contracts.contract(callee_name) else {
        return false;
    };
    !contract.parameter_kinds.contains_key(&arg_index)
        && matches!(
            contract.parameters.get(arg_index),
            Some(qcore_schemas::contract::ResourceParameterMode::Borrowed)
        )
}

/// Peel parentheses and pointer-preserving casts downwards.
fn peel_pointer_expr(mut node: &Value) -> &Value {
    loop {
        let transparent = kind(node) == "ParenExpr"
            || (matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr")
                && matches!(
                    node["castKind"].as_str(),
                    Some("LValueToRValue" | "NoOp" | "BitCast")
                ));
        if !transparent {
            return node;
        }
        let Some(inner) = children(node).first() else {
            return node;
        };
        node = inner;
    }
}

/// Extract the root pointer variable name of an initializer or assignment RHS
/// for a cursor local: either a direct reference `src`, or pointer arithmetic
/// `src ± offset` (or `offset + src`) where `offset` contains no call.
fn cursor_rhs_root(rhs: &Value) -> Option<&str> {
    let expr = peel_pointer_expr(rhs);
    if kind(expr) == "DeclRefExpr"
        && matches!(
            expr["referencedDecl"]["kind"].as_str(),
            Some("ParmVarDecl" | "VarDecl")
        )
    {
        return expr["referencedDecl"]["name"].as_str();
    }
    if kind(expr) == "BinaryOperator"
        && matches!(expr["opcode"].as_str(), Some("+" | "-"))
        && children(expr).len() == 2
    {
        let left = &children(expr)[0];
        let right = &children(expr)[1];
        let left_peeled = peel_pointer_expr(left);
        if kind(left_peeled) == "DeclRefExpr"
            && matches!(
                left_peeled["referencedDecl"]["kind"].as_str(),
                Some("ParmVarDecl" | "VarDecl")
            )
            && type_of(left_peeled).is_some_and(single_level_pointer)
            && !contains_call_expr(right)
        {
            return left_peeled["referencedDecl"]["name"].as_str();
        }
        if expr["opcode"].as_str() == Some("+") {
            let right_peeled = peel_pointer_expr(right);
            if kind(right_peeled) == "DeclRefExpr"
                && matches!(
                    right_peeled["referencedDecl"]["kind"].as_str(),
                    Some("ParmVarDecl" | "VarDecl")
                )
                && type_of(right_peeled).is_some_and(single_level_pointer)
                && !contains_call_expr(left)
            {
                return right_peeled["referencedDecl"]["name"].as_str();
            }
        }
    }
    None
}

/// Card **W43-INDEX-TRAVERSAL-FORMAL-COPY**: classify one reference to a
/// single-level object-pointer formal (`is_formal = true`) or one of its
/// automatic cursor copies (`is_formal = false`). Admits strictly read-only
/// observations, discarded/read-dereferenced local steps, pointer comparisons
/// and differences, safe pointer arithmetic, copies into automatic single-level
/// pointer locals, and strictly `Borrowed` call arguments. Any escape, return
/// of a copy, pointee write, address-taking, or custody/uncontracted call fails
/// closed (`(false, None)`).
fn formal_cursor_use_admitted(
    visit: &Visit<'_>,
    is_formal: bool,
    contracts: &qcore_schemas::contract::ResourceContracts,
    cursor_local: &dyn Fn(&Value) -> Option<String>,
) -> (bool, Option<String>) {
    let Some((reference, parent, ancestors_above_parent)) =
        unwrap_parens(visit.node, &visit.ancestors)
    else {
        return (false, None);
    };
    match (kind(parent), parent["opcode"].as_str()) {
        ("UnaryOperator", Some("&")) => return (false, None),
        ("ImplicitCastExpr", _) if parent["castKind"].as_str() == Some("ArrayToPointerDecay") => {
            return (false, None);
        }
        ("UnaryOperator", Some("++" | "--")) => {
            if is_formal {
                return (false, None);
            }
            if is_discarded_stmt_position(parent, ancestors_above_parent) {
                return (true, None);
            }
            // Read-only stepped dereference `*p++` / `*p--`.
            if let Some((_, star, ancestors_above_star)) =
                unwrap_parens(parent, ancestors_above_parent)
                && kind(star) == "UnaryOperator"
                && star["opcode"].as_str() == Some("*")
                && is_read_only_deref_lvalue(ancestors_above_star)
            {
                return (true, None);
            }
            return (false, None);
        }
        ("CompoundAssignOperator", Some("+=" | "-=")) if first_child(parent, reference) => {
            if is_formal {
                return (false, None);
            }
            let ok = is_discarded_stmt_position(parent, ancestors_above_parent)
                && !children(parent).last().is_some_and(contains_call_expr);
            return (ok, None);
        }
        ("CompoundAssignOperator", _) => return (false, None),
        ("BinaryOperator", Some("=")) if first_child(parent, reference) => {
            // Rebinding the formal itself is refused; rebinding a cursor copy
            // is admitted here and its RHS root is verified after closure.
            return (!is_formal, None);
        }
        ("MemberExpr", _) if parent["isArrow"].as_bool() == Some(true) => {
            return (is_read_only_deref_lvalue(ancestors_above_parent), None);
        }
        ("MemberExpr", _) => return (false, None),
        _ => {}
    }
    if !(kind(parent) == "ImplicitCastExpr"
        && parent["castKind"].as_str() == Some("LValueToRValue"))
    {
        return (false, None);
    }
    let Some((user, value, ancestors_above_user)) =
        consumer_with_ancestors(parent, ancestors_above_parent)
    else {
        return (false, None);
    };
    match (kind(user), user["opcode"].as_str()) {
        ("ImplicitCastExpr", _) if user["castKind"].as_str() == Some("PointerToBoolean") => {
            (true, None)
        }
        ("BinaryOperator", Some("=")) if last_child(user, value) => {
            match children(user).first().and_then(cursor_local) {
                Some(local) => (true, Some(local)),
                None => (false, None),
            }
        }
        ("VarDecl", _) => match cursor_local(user) {
            Some(local) => (true, Some(local)),
            None => (false, None),
        },
        ("ReturnStmt", _) => (is_formal, None),
        ("BinaryOperator", Some("==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||"))
        | ("UnaryOperator", Some("!")) => (true, None),
        ("IfStmt" | "WhileStmt" | "ConditionalOperator", _) if first_child(user, value) => {
            (true, None)
        }
        ("DoStmt", _) if last_child(user, value) => (true, None),
        ("MemberExpr", _) if user["isArrow"].as_bool() == Some(true) => {
            (is_read_only_deref_lvalue(ancestors_above_user), None)
        }
        ("ArraySubscriptExpr", _) if first_child(user, value) => {
            (is_read_only_deref_lvalue(ancestors_above_user), None)
        }
        ("UnaryOperator", Some("*")) => (is_read_only_deref_lvalue(ancestors_above_user), None),
        ("CallExpr", _) if !first_child(user, value) => (
            is_strict_borrowed_call_consumer(user, value, contracts),
            None,
        ),
        ("BinaryOperator", Some("+" | "-")) => {
            // Pointer difference (`end - p`) yields a scalar integer and cannot
            // escape a pointer identity.
            if user["opcode"].as_str() == Some("-") && !type_of(user).is_some_and(object_pointer) {
                return (true, None);
            }
            // Pointer arithmetic (`s + n`, `p + 1`) is admitted only when its
            // consumer is itself a safe cursor destination, read-only deref,
            // comparison/null test, or strictly borrowed call argument.
            let Some((grand, gval, ancestors_above_grand)) =
                consumer_with_ancestors(user, ancestors_above_user)
            else {
                return (false, None);
            };
            match (kind(grand), grand["opcode"].as_str()) {
                ("VarDecl", _) => match cursor_local(grand) {
                    Some(local) => (true, Some(local)),
                    None => (false, None),
                },
                ("BinaryOperator", Some("=")) if last_child(grand, gval) => {
                    match children(grand).first().and_then(cursor_local) {
                        Some(local) => (true, Some(local)),
                        None => (false, None),
                    }
                }
                ("UnaryOperator", Some("*")) => {
                    (is_read_only_deref_lvalue(ancestors_above_grand), None)
                }
                ("ArraySubscriptExpr", _) if first_child(grand, gval) => {
                    (is_read_only_deref_lvalue(ancestors_above_grand), None)
                }
                ("MemberExpr", _) if grand["isArrow"].as_bool() == Some(true) => {
                    (is_read_only_deref_lvalue(ancestors_above_grand), None)
                }
                ("ImplicitCastExpr", _)
                    if grand["castKind"].as_str() == Some("PointerToBoolean") =>
                {
                    (true, None)
                }
                ("BinaryOperator", Some("==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||"))
                | ("UnaryOperator", Some("!")) => (true, None),
                ("CallExpr", _) if !first_child(grand, gval) => (
                    is_strict_borrowed_call_consumer(grand, gval, contracts),
                    None,
                ),
                _ => (false, None),
            }
        }
        _ => (false, None),
    }
}

/// Card **W43-INDEX-TRAVERSAL-FORMAL-COPY**: read-only/stepping local cursor
/// copies over unbound single-level object-pointer formals (Lean
/// `QCore.IndexTraversalFormalCopy`).
#[allow(clippy::too_many_arguments)]
fn read_formal_cursor_copies(
    visits: &[Visit<'_>],
    parameters: &BTreeMap<&str, Vec<&Value>>,
    variables: &BTreeMap<&str, Vec<&Value>>,
    references: &BTreeMap<&str, Vec<Reference<'_>>>,
    contracts: &qcore_schemas::contract::ResourceContracts,
    automatic: &dyn Fn(&str) -> bool,
    formal_root: &dyn Fn(&str) -> bool,
    excluded_formal: &dyn Fn(&str) -> bool,
) -> BTreeSet<(String, String)> {
    let cursor_local = |node: &Value| -> Option<String> {
        let node = strip_paren_expr(node);
        let name = match kind(node) {
            "DeclRefExpr" if node["referencedDecl"]["kind"].as_str() == Some("VarDecl") => {
                node["referencedDecl"]["name"].as_str()?
            }
            "VarDecl" => node["name"].as_str()?,
            _ => return None,
        };
        (automatic(name)
            && variables.get(name).is_some_and(|decls| {
                decls
                    .iter()
                    .all(|d| type_of(d).is_some_and(single_level_pointer))
            }))
        .then(|| name.to_owned())
    };
    let mut pairs = BTreeSet::new();
    let mut claimed_copies = BTreeSet::new();
    for (name, declarations) in parameters {
        let [declaration] = declarations.as_slice() else {
            continue;
        };
        let Some(id) = declaration["id"].as_str() else {
            continue;
        };
        if variables.contains_key(name)
            || excluded_formal(name)
            || !type_of(declaration).is_some_and(single_level_pointer)
            || !formal_root(name)
        {
            continue;
        }
        let Some(uses) = references.get(name) else {
            continue;
        };
        if uses.iter().any(|r| r.id != id) {
            continue;
        }
        let mut ok = true;
        let mut frontier = Vec::new();
        for reference in uses {
            let (admitted, target) =
                formal_cursor_use_admitted(&visits[reference.at], true, contracts, &cursor_local);
            if !admitted {
                ok = false;
                break;
            }
            frontier.extend(target);
        }
        if !ok || frontier.is_empty() {
            continue;
        }
        let mut own = BTreeSet::new();
        while let Some(cursor) = frontier.pop() {
            if !own.insert(cursor.clone()) {
                continue;
            }
            for reference in references.get(cursor.as_str()).into_iter().flatten() {
                if !reference.ty.is_some_and(single_level_pointer) {
                    ok = false;
                    break;
                }
                let (admitted, target) = formal_cursor_use_admitted(
                    &visits[reference.at],
                    false,
                    contracts,
                    &cursor_local,
                );
                if !admitted {
                    ok = false;
                    break;
                }
                frontier.extend(target);
            }
            if !ok {
                break;
            }
        }
        if !ok || own.iter().any(|c| claimed_copies.contains(c)) {
            continue;
        }
        // Post-closure verification: every initializer and every plain
        // assignment into a cursor in `own` must come strictly from `name` or
        // another cursor in `own` (never an external/tracked pointer or call).
        let is_own_root = |root: &str| root == *name || own.contains(root);
        for cursor in &own {
            for decl in variables.get(cursor.as_str()).into_iter().flatten() {
                if let Some(init) = children(decl).first()
                    && !cursor_rhs_root(init).is_some_and(is_own_root)
                {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
            for reference in references.get(cursor.as_str()).into_iter().flatten() {
                if let Some((lhs, parent, _)) =
                    unwrap_parens(visits[reference.at].node, &visits[reference.at].ancestors)
                    && kind(parent) == "BinaryOperator"
                    && parent["opcode"].as_str() == Some("=")
                    && first_child(parent, lhs)
                    && !children(parent)
                        .last()
                        .and_then(cursor_rhs_root)
                        .is_some_and(is_own_root)
                {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        for dst in &own {
            claimed_copies.insert(dst.clone());
            pairs.insert((dst.clone(), (*name).to_owned()));
            for src in &own {
                if dst != src {
                    pairs.insert((dst.clone(), src.clone()));
                }
            }
        }
    }
    pairs
}

#[cfg(test)]
#[path = "../tests/unit/custody_free_copy.rs"]
mod tests;
