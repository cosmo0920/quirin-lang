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

//! The K2-BUILTIN-BIT-COUNTS remainder (gateway rule 94, amended): three
//! path readings for rule 94's guards, each read from the Clang AST of the
//! function and each fail-closed.
//!
//! 1. **Constant edges** ([`constant`]). A controlling expression that is an
//!    integer constant expression (C17 6.6p6) of the forms read here decides
//!    its edge: the arm it does not take is never executed, so a bit-count
//!    site there has no obligation. The value is computed exactly (in `i128`)
//!    over integer literals, `sizeof` of a standard integer or object-pointer
//!    type, integer conversions, unary `!` and `-`, binary `+ - *`, the six
//!    comparisons, `&&` and `||`; every intermediate value must be
//!    representable in the type Clang gave its node, so no modular wrap or
//!    implementation-defined conversion is ever computed (a value that would
//!    need one refuses the reading). Every width, `sizeof` included, is the
//!    target's: [`TargetIntegerModel`] asks the Clang that analyses the unit,
//!    with the unit's own frontend flags, for its predefined widths
//!    ([`analysed_target`]); a unit whose target cannot be read decides no
//!    edge. `sizeof(long) == 8` is true under LP64 and false under LLP64.
//!    A record, array, function or variably modified type, an object read, a
//!    call, a cast to a non-integer type or any other operator refuses.
//! 2. **Xor after inequality** ([`xor_pair`], [`compares`]). A stable local
//!    `x` whose one initializer is `A ^ B` (through parentheses and widening
//!    conversions) is nonzero on an edge where `A != B` was proved for the
//!    same two values: `a ^ b = 0` exactly when `a = b`. The operands must be
//!    of one unsigned integer type with no conversion, and each is a stable
//!    named object (rule 94's stability: never written, never address-taken),
//!    or a load `*p` / `p[i]` through a stable pointer `p` (and a stable
//!    index `i`) of a non-volatile, non-atomic pointee. A load pair counts
//!    only where no store can intervene: the guard is a statement guard
//!    (`if` branch or early exit) whose condition has no call, assignment,
//!    increment or decrement, and `x`'s single-declarator declaration is the
//!    first statement the guarded edge executes.
//! 3. **Early exits by `continue` and `break`** ([`always_exits`]). An
//!    earlier `if (C) S` whose `S` always ends in `return`, `continue` or
//!    `break` (a statement, or a block whose last statement does, at the top
//!    of `S`: a jump nested in a loop inside `S` binds there and does not
//!    count) leaves the enclosing block on `C`'s true edge: a jump binds to
//!    a loop or `switch` enclosing that block, so its later statements are
//!    reached on the false edge only. Structured flow only, as rule 94's
//!    statement guards.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde_json::Value;

use crate::c_numeric::{IntKind, TargetIntegerModel};
use crate::typed_c_ast::{children, kind};

// ---- (1) Constant edges ----

/// Whether an expression has the shape of an integer constant expression of
/// the forms read here (no target needed yet).
fn constant_shaped(node: &Value) -> bool {
    match kind(node) {
        "IntegerLiteral" => true,
        "UnaryExprOrTypeTraitExpr" => node["name"].as_str() == Some("sizeof"),
        "ParenExpr" => children(node).iter().all(constant_shaped),
        "ImplicitCastExpr" | "CStyleCastExpr" => {
            matches!(node["castKind"].as_str(), Some("IntegralCast" | "NoOp"))
                && children(node).iter().all(constant_shaped)
        }
        "UnaryOperator" => {
            matches!(node["opcode"].as_str(), Some("!" | "-"))
                && children(node).iter().all(constant_shaped)
        }
        "BinaryOperator" => {
            matches!(
                node["opcode"].as_str(),
                Some("==" | "!=" | "<" | ">" | "<=" | ">=" | "&&" | "||" | "+" | "-" | "*")
            ) && children(node).len() == 2
                && children(node).iter().all(constant_shaped)
        }
        _ => false,
    }
}

fn spelling(ty: &Value) -> &str {
    ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())
        .unwrap_or("")
}

/// The standard integer type of a node's type, `_Bool` excluded.
fn integer_kind(node: &Value) -> Option<IntKind> {
    IntKind::parse(spelling(&node["type"])).filter(|kind| *kind != IntKind::Bool)
}

/// `sizeof` a type spelling at the target: a standard integer type (not
/// `_Bool`) or an object pointer; `None` for every other type.
pub(crate) fn size_of(model: &TargetIntegerModel, spelling: &str) -> Option<i128> {
    if let Some(kind) = IntKind::parse(spelling).filter(|kind| *kind != IntKind::Bool) {
        return Some(i128::from(model.ctype(kind).width / model.char_bit));
    }
    let pointer =
        spelling.trim_end().ends_with('*') && !spelling.contains('(') && !spelling.contains('[');
    pointer.then(|| i128::from(model.pointer_width / model.char_bit))
}

/// The exact value of a constant-shaped expression at the target, each
/// intermediate value representable in its node's type; `None` otherwise.
fn value(node: &Value, model: &TargetIntegerModel) -> Option<i128> {
    let parts = children(node);
    let result = match kind(node) {
        "ParenExpr" => return value(parts.first()?, model),
        "IntegerLiteral" => node["value"].as_str()?.parse::<i128>().ok()?,
        "UnaryExprOrTypeTraitExpr" => {
            let ty = if node["argType"].is_object() {
                spelling(&node["argType"])
            } else {
                spelling(&parts.first()?["type"])
            };
            size_of(model, ty)?
        }
        "ImplicitCastExpr" | "CStyleCastExpr" => value(parts.first()?, model)?,
        "UnaryOperator" => {
            let operand = value(parts.first()?, model)?;
            match node["opcode"].as_str()? {
                "!" => i128::from(operand == 0),
                "-" => operand.checked_neg()?,
                _ => return None,
            }
        }
        "BinaryOperator" => {
            let [left, right] = parts else {
                return None;
            };
            let (l, r) = (value(left, model)?, value(right, model)?);
            match node["opcode"].as_str()? {
                "==" => i128::from(l == r),
                "!=" => i128::from(l != r),
                "<" => i128::from(l < r),
                ">" => i128::from(l > r),
                "<=" => i128::from(l <= r),
                ">=" => i128::from(l >= r),
                "&&" => i128::from(l != 0 && r != 0),
                "||" => i128::from(l != 0 || r != 0),
                "+" => l.checked_add(r)?,
                "-" => l.checked_sub(r)?,
                "*" => l.checked_mul(r)?,
                _ => return None,
            }
        }
        _ => return None,
    };
    // Exact: the value must be one of its node's type, so C computed the
    // same number (no wrap, no implementation-defined conversion).
    model
        .ctype(integer_kind(node)?)
        .contains(result)
        .then_some(result)
}

/// The edge a controlling expression always takes at `model`'s target:
/// `Some(true)` when it is a constant of the forms read here with a nonzero
/// value, `Some(false)` when zero, `None` when it is not one.
pub(crate) fn constant_at(node: &Value, model: &TargetIntegerModel) -> Option<bool> {
    constant_shaped(node)
        .then(|| value(node, model))
        .flatten()
        .map(|value| value != 0)
}

/// [`constant_at`] at the analysed unit's target ([`analysed_target`]); the
/// target is asked for only when the expression has a constant's shape.
pub(crate) fn constant(node: &Value) -> Option<bool> {
    if !constant_shaped(node) {
        return None;
    }
    constant_at(node, &analysed_target()?)
}

static TARGETS: Mutex<BTreeMap<String, Option<TargetIntegerModel>>> = Mutex::new(BTreeMap::new());

/// The integer model of the analysed unit's target: Clang's predefined
/// widths for the frontend flags the unit's AST is read with, cached by the
/// Clang command. `None` when no unit is analysed or Clang cannot say.
pub(crate) fn analysed_target() -> Option<TargetIntegerModel> {
    crate::typed_access_path::with_analysed_unit(|unit| {
        let mut command = crate::clang::command().ok()?;
        unit.append_frontend_flags(&mut command, "");
        let key = format!("{command:?}");
        if let Some(found) = TARGETS.lock().ok()?.get(&key) {
            return found.clone();
        }
        let model = TargetIntegerModel::query(command, None).ok();
        TARGETS.lock().ok()?.insert(key, model.clone());
        model
    })
    .flatten()
}

// ---- (2) Xor after inequality ----

/// One operand of the xor and of the comparison.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum XorOperand {
    /// A stable named object (its declaration id).
    Object(String),
    /// A load `*p` (`index` `None`) or `p[i]` through a stable pointer.
    Load {
        pointer: String,
        index: Option<String>,
    },
}

/// `x = A ^ B`: the operands, their one type, and `x`'s declaration
/// statement (for the adjacency a load pair needs).
#[derive(Clone, Debug)]
pub(crate) struct XorPair<'a> {
    pub(crate) left: XorOperand,
    pub(crate) right: XorOperand,
    pub(crate) ty: String,
    pub(crate) declaration: &'a Value,
}

impl XorPair<'_> {
    /// Whether either operand is a load (the guard must then be adjacent).
    pub(crate) fn loads(&self) -> bool {
        matches!(self.left, XorOperand::Load { .. })
            || matches!(self.right, XorOperand::Load { .. })
    }
}

fn strip_parens(mut node: &Value) -> &Value {
    while kind(node) == "ParenExpr" {
        match children(node).first() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

fn decl_ref(node: &Value) -> Option<&str> {
    let node = strip_parens(node);
    (kind(node) == "DeclRefExpr"
        && matches!(
            node["referencedDecl"]["kind"].as_str(),
            Some("VarDecl" | "ParmVarDecl")
        ))
    .then(|| node["referencedDecl"]["id"].as_str())
    .flatten()
}

/// The object an rvalue read `LValueToRValue(DeclRefExpr)` reads.
fn read_object(node: &Value) -> Option<&str> {
    let node = strip_parens(node);
    (matches!(kind(node), "ImplicitCastExpr")
        && node["castKind"].as_str() == Some("LValueToRValue"))
    .then(|| children(node).first().and_then(|inner| decl_ref(inner)))
    .flatten()
}

fn qualified(node: &Value) -> bool {
    let spelled = node["type"]["qualType"].as_str().unwrap_or("");
    spelled.contains("volatile") || spelled.contains("_Atomic")
}

/// A stable pointer object: a parameter, or an automatic local with an
/// initializer, of an object-pointer type that is not itself volatile, never
/// written, never address-taken, in a function with no `asm`.
fn stable_pointer(function: &Value, id: &str, call: &Value) -> bool {
    let Some(declaration) = crate::bit_count_builtins::find_declaration(function, id) else {
        return false;
    };
    let ty = spelling(&declaration["type"]);
    let pointer = ty.trim_end().ends_with('*') && !ty.contains('(');
    let qualified = declaration["type"]["qualType"].as_str().is_some_and(|q| {
        q.contains("* volatile") || q.contains("*volatile") || q.contains("_Atomic")
    });
    if !pointer || qualified {
        return false;
    }
    match kind(declaration) {
        "ParmVarDecl" => {}
        "VarDecl" => {
            if declaration["storageClass"].is_string()
                || declaration["init"].as_str().is_none()
                || crate::bit_count_builtins::contains(declaration, call)
            {
                return false;
            }
        }
        _ => return false,
    }
    !crate::bit_count_builtins::holds(function, &["GCCAsmStmt", "MSAsmStmt"])
        && !crate::bit_count_builtins::written(function, id)
}

/// The operand an xor or comparison operand is: an rvalue read of a stable
/// named integer object, or of a load through a stable pointer, of type
/// `ty`, with no conversion; `None` otherwise.
fn operand(function: &Value, node: &Value, call: &Value, ty: &str) -> Option<XorOperand> {
    let node = strip_parens(node);
    if kind(node) != "ImplicitCastExpr" || node["castKind"].as_str() != Some("LValueToRValue") {
        return None;
    }
    if spelling(&node["type"]) != ty {
        return None;
    }
    let lvalue = strip_parens(children(node).first()?);
    if qualified(lvalue) {
        return None;
    }
    if let Some(id) = decl_ref(lvalue) {
        return crate::bit_count_builtins::stable(function, id, call)
            .then(|| XorOperand::Object(id.to_owned()));
    }
    let parts = children(lvalue);
    match (kind(lvalue), lvalue["opcode"].as_str(), parts) {
        ("UnaryOperator", Some("*"), [pointer]) => {
            let pointer = read_object(pointer)?;
            stable_pointer(function, pointer, call).then(|| XorOperand::Load {
                pointer: pointer.to_owned(),
                index: None,
            })
        }
        ("ArraySubscriptExpr", _, [base, index]) => {
            let pointer = read_object(base)?;
            let index = read_object(index)?;
            (stable_pointer(function, pointer, call)
                && crate::bit_count_builtins::stable(function, index, call))
            .then(|| XorOperand::Load {
                pointer: pointer.to_owned(),
                index: Some(index.to_owned()),
            })
        }
        _ => None,
    }
}

/// The parent `DeclStmt` of the declaration `id`, when it declares nothing
/// else.
fn sole_declaration<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if kind(node) == "DeclStmt"
        && let [only] = children(node)
        && kind(only) == "VarDecl"
        && only["id"].as_str() == Some(id)
    {
        return Some(node);
    }
    children(node)
        .iter()
        .find_map(|child| sole_declaration(child, id))
}

/// For the operand object `id` of a site (or a premised actual) at `call`:
/// when it is a stable local whose one initializer is `A ^ B`, read through
/// parentheses and widening conversions, of two operands of one unsigned
/// integer type with no conversion each a stable object or a load through a
/// stable pointer, the pair.
pub(crate) fn xor_pair<'a>(function: &'a Value, id: &str, call: &Value) -> Option<XorPair<'a>> {
    let statement = sole_declaration(function, id)?;
    let declaration = children(statement).first()?;
    if declaration["init"].as_str() != Some("c")
        || !crate::bit_count_builtins::stable(function, id, call)
    {
        return None;
    }
    let mut init = strip_parens(children(declaration).first()?);
    while matches!(kind(init), "ImplicitCastExpr" | "CStyleCastExpr")
        && crate::bit_count_builtins::widening(init)
    {
        init = strip_parens(children(init).first()?);
    }
    let [left, right] = children(init) else {
        return None;
    };
    if kind(init) != "BinaryOperator" || init["opcode"].as_str() != Some("^") {
        return None;
    }
    let ty = spelling(&init["type"]).to_owned();
    if !matches!(
        IntKind::parse(&ty),
        Some(IntKind::UInt | IntKind::ULong | IntKind::ULongLong)
    ) {
        return None;
    }
    Some(XorPair {
        left: operand(function, left, call, &ty)?,
        right: operand(function, right, call, &ty)?,
        ty,
        declaration: statement,
    })
}

/// When `node` compares the pair's two operands (in either order) with `!=`
/// or `==`: `Some(true)` for `!=`, `Some(false)` for `==`.
pub(crate) fn compares(
    function: &Value,
    node: &Value,
    call: &Value,
    pair: &XorPair<'_>,
) -> Option<bool> {
    let node = strip_parens(node);
    let [left, right] = children(node) else {
        return None;
    };
    let unequal = match (kind(node), node["opcode"].as_str()) {
        ("BinaryOperator", Some("!=")) => true,
        ("BinaryOperator", Some("==")) => false,
        _ => return None,
    };
    let left = operand(function, left, call, &pair.ty)?;
    let right = operand(function, right, call, &pair.ty)?;
    let same =
        (left == pair.left && right == pair.right) || (left == pair.right && right == pair.left);
    same.then_some(unequal)
}

/// Whether evaluating `node` can store: a call, an assignment, a compound
/// assignment, an increment or a decrement inside it.
pub(crate) fn may_store(node: &Value) -> bool {
    let here = matches!(
        (kind(node), node["opcode"].as_str()),
        ("CallExpr" | "CompoundAssignOperator" | "StmtExpr", _)
            | ("BinaryOperator", Some("="))
            | ("UnaryOperator", Some("++" | "--"))
    );
    here || children(node).iter().any(may_store)
}

/// Whether `region` (the statement a guarded edge executes) begins with the
/// pair's declaration statement.
pub(crate) fn begins_with(region: &Value, declaration: &Value) -> bool {
    let first = if kind(region) == "CompoundStmt" {
        children(region).first()
    } else {
        Some(region)
    };
    first.is_some_and(|first| std::ptr::eq(first, declaration))
}

// ---- (3) Early exits ----

/// Whether a statement always leaves the enclosing block: a `return`,
/// `continue` or `break`, or a block whose last statement does. A jump
/// nested in a loop or `switch` inside the statement binds there and is not
/// read (only blocks are descended).
pub(crate) fn always_exits(node: &Value) -> bool {
    match kind(node) {
        "ReturnStmt" | "ContinueStmt" | "BreakStmt" => true,
        "CompoundStmt" => children(node).last().is_some_and(always_exits),
        _ => false,
    }
}

/// Shared with `QCore.BitCountPaths.exitVectors`: a statement shape and
/// whether it always leaves the enclosing block.
#[cfg(test)]
pub(crate) const EXIT_VECTORS: [(&str, bool); 8] = [
    ("return", true),
    ("continue", true),
    ("break", true),
    ("block_ending_continue", true),
    ("block_ending_inner_loop", false),
    ("block_ending_if", false),
    ("empty_block", false),
    ("expression", false),
];

/// Shared with `QCore.BitCountPaths.iceVectors`: a condition shape, the
/// target, and the edge it always takes (`"none"` when it is not read as a
/// constant).
#[cfg(test)]
pub(crate) const ICE_VECTORS: [(&str, &str, &str); 12] = [
    ("sizeof(unsigned long long) == 8", "LP64", "true"),
    ("sizeof(unsigned long long) == 8", "LLP64", "true"),
    ("sizeof(unsigned long) == 8", "LP64", "true"),
    ("sizeof(unsigned long) == 8", "LLP64", "false"),
    ("sizeof(void *) == 8", "LLP64", "true"),
    ("sizeof(unsigned) == 8", "LP64", "false"),
    ("0", "LP64", "false"),
    ("!0 && 2 * 4 == 8", "LP64", "true"),
    ("-1 < sizeof(int)", "LP64", "none"),
    ("sizeof(struct s) == 8", "LP64", "none"),
    ("x == 8", "LP64", "none"),
    ("sizeof(_Bool) == 1", "LP64", "none"),
];
