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

//! Card **OTEL-NULL-SHORT-CIRCUIT-FORMAL**: sound integer-constant local
//! tracking and constant-decided loop-condition short-circuit prefix peeling
//! for the null-dereference walk (`QCore.NullShortCircuitFormal`).
//!
//! Tracks exact integer-constant values of eligible local variables (automatic
//! storage, non-volatile, never address-taken, of standard integer, `_Bool` or
//! enumeration type) across straight-line code and joins (must-equality).
//!
//! Used exclusively to peel the first iteration of a pre-test loop (`for` /
//! `while`) whose condition has a short-circuit prefix (`&&` with a provably
//! true LHS, or `||` with a provably false LHS) that guarantees the RHS is
//! reached on first entry. Never marks a branch or RHS as unreachable dead
//! code: a non-matching constant (`result = 1` on `result == 0 && ...`) or a
//! short-circuiting `||` (`result == 0 || ...` with `result = 0`) leaves the
//! loop unpeeled and fail-closed.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::ast::{self, callee_name, kids, ty};
use crate::typed_c_ast::kind;

/// Known integer-constant values of eligible local variables on every reaching
/// path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct IntConsts {
    values: BTreeMap<String, i128>,
}

impl IntConsts {
    pub(super) fn get(&self, id: &str) -> Option<i128> {
        self.values.get(id).copied()
    }

    pub(super) fn set(&mut self, id: String, value: i128) {
        self.values.insert(id, value);
    }

    pub(super) fn forget(&mut self, id: &str) {
        self.values.remove(id);
    }

    pub(super) fn clear(&mut self) {
        self.values.clear();
    }

    /// Must-equality join: a binding survives iff both sides agree on the exact
    /// same constant value.
    pub(super) fn join(&self, other: &Self) -> Self {
        let values = self
            .values
            .iter()
            .filter(|&(id, value)| other.values.get(id) == Some(value))
            .map(|(id, value)| (id.clone(), *value))
            .collect();
        Self { values }
    }
}

/// Strip `const` / `restrict` qualifiers (never `volatile`: callers reject
/// `volatile` first).
fn strip_const(spelled: &str) -> String {
    spelled
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "restrict" | "__restrict"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a desugared C type spelling is eligible for integer-constant
/// tracking (standard integer, `_Bool`, or enumeration; never pointer, array,
/// function, or volatile).
pub(super) fn is_trackable_type(spelled: &str) -> bool {
    if spelled.contains("volatile") {
        return false;
    }
    if ast::integer_type(spelled).is_some() {
        return true;
    }
    let clean = strip_const(spelled);
    if clean.contains(['*', '[', '(']) || clean.is_empty() {
        return false;
    }
    clean == "_Bool" || clean.starts_with("enum ")
}

/// Whether `value` is guaranteed to fit in the C type `spelled` without
/// truncation or sign-change across both LP64 and LLP64 targets.
pub(super) fn fits_type(value: i128, spelled: &str) -> bool {
    if spelled.contains("volatile") {
        return false;
    }
    let clean = strip_const(spelled);
    if clean.contains(['*', '[', '(']) || clean.is_empty() {
        return false;
    }
    if clean == "_Bool" {
        return (0..=1).contains(&value);
    }
    if clean.starts_with("enum ") {
        // Safe for both `int` (LLP64) and `unsigned int` (LP64) enums.
        return (0..=i128::from(i32::MAX)).contains(&value);
    }
    let words = clean.split_whitespace().collect::<Vec<_>>();
    match words.as_slice() {
        ["char"] => (0..=127).contains(&value),
        ["signed", "char"] => (-128..=127).contains(&value),
        ["unsigned", "char"] => (0..=255).contains(&value),
        ["short"] | ["short", "int"] | ["signed", "short"] | ["signed", "short", "int"] => {
            (i128::from(i16::MIN)..=i128::from(i16::MAX)).contains(&value)
        }
        ["unsigned", "short"] | ["unsigned", "short", "int"] => {
            (0..=i128::from(u16::MAX)).contains(&value)
        }
        ["int"]
        | ["signed"]
        | ["signed", "int"]
        | ["long"]
        | ["long", "int"]
        | ["signed", "long"]
        | ["signed", "long", "int"] => {
            (i128::from(i32::MIN)..=i128::from(i32::MAX)).contains(&value)
        }
        ["unsigned"] | ["unsigned", "int"] | ["unsigned", "long"] | ["unsigned", "long", "int"] => {
            (0..=i128::from(u32::MAX)).contains(&value)
        }
        ["long", "long"]
        | ["long", "long", "int"]
        | ["signed", "long", "long"]
        | ["signed", "long", "long", "int"] => {
            (i128::from(i64::MIN)..=i128::from(i64::MAX)).contains(&value)
        }
        ["unsigned", "long", "long"] | ["unsigned", "long", "long", "int"] => {
            (0..=i128::from(u64::MAX)).contains(&value)
        }
        _ => false,
    }
}

/// Eligible integer locals and formals of `function` whose address is not
/// taken, mapped from declaration id to desugared type spelling.
pub(super) fn eligible_locals(
    function: &Value,
    taken: &BTreeSet<String>,
) -> BTreeMap<String, String> {
    fn collect_decls(node: &Value, out: &mut Vec<Value>) {
        if kind(node) == "VarDecl" {
            out.push(node.clone());
        }
        for child in kids(node) {
            collect_decls(child, out);
        }
    }
    let mut decls = kids(function)
        .filter(|c| kind(c) == "ParmVarDecl")
        .cloned()
        .collect::<Vec<_>>();
    if let Some(body) = kids(function).find(|c| kind(c) == "CompoundStmt") {
        collect_decls(body, &mut decls);
    }
    decls
        .iter()
        .filter(|d| !matches!(d["storageClass"].as_str(), Some("static" | "extern")))
        .filter(|d| !d["q"].as_str().is_some_and(|q| q.contains("volatile")))
        .filter_map(|d| {
            let id = d["id"].as_str()?;
            if taken.contains(id) {
                return None;
            }
            let spelled = ty(d);
            is_trackable_type(spelled).then(|| (id.to_owned(), spelled.to_owned()))
        })
        .collect()
}

/// Pure, side-effect-free integer constant evaluation of `node` under `consts`
/// and `enums`. Rejects any narrowing or sign-changing cast and any expression
/// with side effects.
pub(super) fn const_int(
    node: &Value,
    consts: &IntConsts,
    enums: &BTreeMap<String, i128>,
) -> Option<i128> {
    match kind(node) {
        "ParenExpr" | "ConstantExpr" | "ExprWithCleanups" => {
            const_int(kids(node).next()?, consts, enums)
        }
        "ImplicitCastExpr" | "CStyleCastExpr" => match node["castKind"].as_str() {
            Some("LValueToRValue" | "NoOp") => const_int(kids(node).next()?, consts, enums),
            Some("IntegralCast") => {
                let value = const_int(kids(node).next()?, consts, enums)?;
                fits_type(value, ty(node)).then_some(value)
            }
            _ => None,
        },
        "IntegerLiteral" => node["value"].as_str()?.parse::<i128>().ok(),
        "DeclRefExpr" => {
            let id = node["referencedDecl"]["id"].as_str()?;
            match node["referencedDecl"]["kind"].as_str() {
                Some("EnumConstantDecl") => enums.get(id).copied(),
                Some("VarDecl" | "ParmVarDecl") => consts.get(id),
                _ => None,
            }
        }
        "UnaryOperator" => {
            let value = const_int(kids(node).next()?, consts, enums)?;
            match node["opcode"].as_str()? {
                "+" => Some(value),
                "-" => {
                    let neg = value.checked_neg()?;
                    fits_type(neg, ty(node)).then_some(neg)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Pure, side-effect-free boolean evaluation of `node` under `consts` and
/// `enums`. Returns `None` whenever the expression is not provably constant.
pub(super) fn decide_bool(
    node: &Value,
    consts: &IntConsts,
    enums: &BTreeMap<String, i128>,
) -> Option<bool> {
    match kind(node) {
        "ParenExpr" | "ConstantExpr" | "ExprWithCleanups" => {
            decide_bool(kids(node).next()?, consts, enums)
        }
        "ImplicitCastExpr" | "CStyleCastExpr" => match node["castKind"].as_str() {
            Some("LValueToRValue" | "NoOp" | "IntegralToBoolean") => {
                decide_bool(kids(node).next()?, consts, enums)
            }
            Some("IntegralCast") => const_int(node, consts, enums).map(|v| v != 0),
            _ => None,
        },
        "UnaryOperator" if node["opcode"] == "!" => {
            decide_bool(kids(node).next()?, consts, enums).map(|b| !b)
        }
        "BinaryOperator" => {
            let mut parts = kids(node);
            let (lhs, rhs) = (parts.next()?, parts.next()?);
            match node["opcode"].as_str()? {
                op @ ("==" | "!=") => {
                    let a = const_int(lhs, consts, enums)?;
                    let b = const_int(rhs, consts, enums)?;
                    // Refuse mixed signed-negative vs unsigned comparisons.
                    let lhs_unsigned = ast::integer_type(ty(lhs)) == Some(true);
                    let rhs_unsigned = ast::integer_type(ty(rhs)) == Some(true);
                    if (a < 0 || b < 0) && (lhs_unsigned || rhs_unsigned) {
                        return None;
                    }
                    Some(if op == "==" { a == b } else { a != b })
                }
                "&&" => match decide_bool(lhs, consts, enums) {
                    Some(false) => Some(false),
                    Some(true) => decide_bool(rhs, consts, enums),
                    None => None,
                },
                "||" => match decide_bool(lhs, consts, enums) {
                    Some(true) => Some(true),
                    Some(false) => decide_bool(rhs, consts, enums),
                    None => None,
                },
                _ => None,
            }
        }
        "IntegerLiteral" | "DeclRefExpr" => const_int(node, consts, enums).map(|v| v != 0),
        _ => None,
    }
}

/// Whether `cond` contains a short-circuit `&&` whose LHS is provably true (or
/// `||` whose LHS is provably false) under `consts`, guaranteeing that its RHS
/// is reached on the first evaluation of `cond`.
pub(super) fn has_continuation_prefix(
    node: &Value,
    consts: &IntConsts,
    enums: &BTreeMap<String, i128>,
) -> bool {
    if consts.values.is_empty() {
        return false;
    }
    match kind(node) {
        "ParenExpr" | "ConstantExpr" | "ExprWithCleanups" => kids(node)
            .next()
            .is_some_and(|inner| has_continuation_prefix(inner, consts, enums)),
        "ImplicitCastExpr" | "CStyleCastExpr"
            if matches!(
                node["castKind"].as_str(),
                Some("LValueToRValue" | "NoOp" | "IntegralToBoolean" | "IntegralCast")
            ) =>
        {
            kids(node)
                .next()
                .is_some_and(|inner| has_continuation_prefix(inner, consts, enums))
        }
        "UnaryOperator" if node["opcode"] == "!" => kids(node)
            .next()
            .is_some_and(|inner| has_continuation_prefix(inner, consts, enums)),
        "CallExpr"
            if matches!(
                callee_name(node).as_deref(),
                Some("__builtin_expect" | "__builtin_expect_with_probability")
            ) =>
        {
            kids(node)
                .nth(1)
                .is_some_and(|inner| has_continuation_prefix(inner, consts, enums))
        }
        "BinaryOperator" => {
            let mut parts = kids(node);
            let (Some(lhs), Some(rhs)) = (parts.next(), parts.next()) else {
                return false;
            };
            match node["opcode"].as_str() {
                Some("&&") => {
                    decide_bool(lhs, consts, enums) == Some(true)
                        || has_continuation_prefix(lhs, consts, enums)
                        || has_continuation_prefix(rhs, consts, enums)
                }
                Some("||") => {
                    decide_bool(lhs, consts, enums) == Some(false)
                        || has_continuation_prefix(lhs, consts, enums)
                        || has_continuation_prefix(rhs, consts, enums)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn int_consts_join_keeps_only_agreeing_values() {
        let mut a = IntConsts::default();
        a.set("v1".into(), 0);
        a.set("v2".into(), 1);
        a.set("v3".into(), 5);

        let mut b = IntConsts::default();
        b.set("v1".into(), 0);
        b.set("v2".into(), 2);

        let joined = a.join(&b);
        assert_eq!(joined.get("v1"), Some(0));
        assert_eq!(joined.get("v2"), None);
        assert_eq!(joined.get("v3"), None);
    }

    #[test]
    fn fits_type_rejects_truncation_and_negative_unsigned() {
        assert!(fits_type(0, "int"));
        assert!(fits_type(-1, "int"));
        assert!(!fits_type(-1, "unsigned int"));
        assert!(!fits_type(256, "unsigned char"));
        assert!(fits_type(255, "unsigned char"));
        assert!(!fits_type(0, "volatile int"));
        assert!(fits_type(0, "enum status"));
        assert!(!fits_type(-1, "enum status"));
    }

    #[test]
    fn decide_bool_and_continuation_prefix() {
        let mut consts = IntConsts::default();
        consts.set("r".into(), 0);
        let enums = BTreeMap::from([("e_ok".into(), 0)]);

        let eq = json!({
            "kind": "BinaryOperator",
            "opcode": "==",
            "t": "int",
            "inner": [
                {
                    "kind": "ImplicitCastExpr",
                    "castKind": "LValueToRValue",
                    "t": "int",
                    "inner": [{
                        "kind": "DeclRefExpr",
                        "t": "int",
                        "referencedDecl": { "id": "r", "kind": "VarDecl", "name": "result" }
                    }]
                },
                {
                    "kind": "DeclRefExpr",
                    "t": "int",
                    "referencedDecl": { "id": "e_ok", "kind": "EnumConstantDecl", "name": "OK" }
                }
            ]
        });
        let unknown = json!({
            "kind": "BinaryOperator",
            "opcode": "<",
            "t": "int",
            "inner": [
                { "kind": "IntegerLiteral", "value": "0", "t": "int" },
                { "kind": "DeclRefExpr", "t": "int", "referencedDecl": { "id": "n", "kind": "ParmVarDecl" } }
            ]
        });
        let and_expr = json!({
            "kind": "BinaryOperator",
            "opcode": "&&",
            "t": "int",
            "inner": [eq, unknown]
        });
        let or_expr = json!({
            "kind": "BinaryOperator",
            "opcode": "||",
            "t": "int",
            "inner": [eq, unknown]
        });

        assert_eq!(decide_bool(&eq, &consts, &enums), Some(true));
        assert!(has_continuation_prefix(&and_expr, &consts, &enums));
        assert!(!has_continuation_prefix(&or_expr, &consts, &enums));

        // Non-matching constant: result = 1 -> eq is false -> && does NOT continue, || DOES continue.
        consts.set("r".into(), 1);
        assert_eq!(decide_bool(&eq, &consts, &enums), Some(false));
        assert!(!has_continuation_prefix(&and_expr, &consts, &enums));
        assert!(has_continuation_prefix(&or_expr, &consts, &enums));

        // Forgotten: neither continues.
        consts.forget("r");
        assert_eq!(decide_bool(&eq, &consts, &enums), None);
        assert!(!has_continuation_prefix(&and_expr, &consts, &enums));
        assert!(!has_continuation_prefix(&or_expr, &consts, &enums));
    }
}
