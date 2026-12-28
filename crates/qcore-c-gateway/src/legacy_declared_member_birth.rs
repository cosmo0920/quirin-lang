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
//! Card **DECLARED-MEMBER-FILLED-BY-CALLEE**: the birth of an object in the
//! body, and whether a fill initialises an object that was just born.
//!
//! `t = malloc(sizeof(*t)); if (!t) return -1; memset(t, 0, sizeof(*t));`
//! writes a counter or a cell of no object any caller, any formal or any
//! earlier statement knows. [`initialises`] proves that from the order of the
//! statements, with no list of functions:
//!
//! * the object is born by a statement that always runs before the fill: a
//!   declaration of a record, or an assignment to the name of the result of a
//!   function that is declared to return new untyped memory
//!   ([`AggregateFacts::allocates`]) and whose contract in force returns
//!   custody;
//! * the name is a local or a formal whose address the body never takes;
//! * between the two the name is only compared with null, so nothing else can
//!   have reached the object;
//! * no label stands between them, and no loop or `switch` holds the fill but
//!   not the birth.

use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// Whether a function is declared to return a new object nobody else holds.
pub(super) type Allocates<'a> = &'a dyn Fn(&str) -> bool;

/// The expression under parentheses and conversions.
fn bare(mut node: &Value) -> &Value {
    while matches!(
        kind(node),
        "ParenExpr" | "ImplicitCastExpr" | "CStyleCastExpr"
    ) {
        let Some(inner) = children(node).last() else {
            break;
        };
        node = inner;
    }
    node
}

fn names(node: &Value, id: &str) -> bool {
    kind(node) == "DeclRefExpr" && node["referencedDecl"]["id"].as_str() == Some(id)
}

/// How often `node` evaluates the name `id`. The operand of `sizeof` is not
/// evaluated.
fn mentions(node: &Value, id: &str) -> usize {
    if kind(node) == "UnaryExprOrTypeTraitExpr" {
        return 0;
    }
    usize::from(names(node, id))
        + children(node)
            .iter()
            .map(|child| mentions(child, id))
            .sum::<usize>()
}

fn any(node: &Value, test: &dyn Fn(&Value) -> bool) -> bool {
    test(node) || children(node).iter().any(|child| any(child, test))
}

/// The name of the one object the fill's actual designates, and whether that
/// name is a pointer to it: `t`, `&t->in`, `t->sub`; `&s`, `&s.in`.
fn root(actual: &Value) -> Option<(&str, bool)> {
    let mut node = actual;
    let mut arrow = false;
    let mut place = false;
    loop {
        match kind(node) {
            "ParenExpr" => node = children(node).first()?,
            "CStyleCastExpr" | "ImplicitCastExpr" => {
                if node["castKind"].as_str() == Some("ArrayToPointerDecay") {
                    place = true;
                }
                node = children(node).last()?;
            }
            "UnaryOperator" if !place && node["opcode"].as_str() == Some("&") => {
                place = true;
                node = children(node).first()?;
            }
            "MemberExpr" if place && !arrow => {
                arrow = node["isArrow"].as_bool() == Some(true);
                node = children(node).first()?;
            }
            "DeclRefExpr" => {
                let id = node["referencedDecl"]["id"].as_str()?;
                return Some((id, arrow || !place));
            }
            _ => return None,
        }
    }
}

/// Whether evaluating the condition only compares `id` with null.
fn only_tested(node: &Value, id: &str) -> bool {
    if mentions(node, id) == 0 {
        return true;
    }
    if names(bare(node), id) {
        return true;
    }
    let inner = bare(node);
    matches!(
        (kind(inner), inner["opcode"].as_str()),
        ("UnaryOperator", Some("!")) | ("BinaryOperator", Some("==" | "!=" | "&&" | "||"))
    ) && children(inner).iter().all(|part| only_tested(part, id))
}

/// Whether running `node` always gives `id` a new object and does nothing
/// else with the name.
fn births(node: &Value, id: &str, pointer: bool, allocates: Allocates<'_>) -> bool {
    let new = |value: &Value| {
        let call = bare(value);
        kind(call) == "CallExpr"
            && children(call)
                .first()
                .map(bare)
                .filter(|callee| callee["referencedDecl"]["kind"].as_str() == Some("FunctionDecl"))
                .and_then(|callee| callee["referencedDecl"]["name"].as_str())
                .is_some_and(allocates)
    };
    match kind(node) {
        "DeclStmt" => {
            mentions(node, id) == 0
                && children(node).iter().any(|declared| {
                    declared["id"].as_str() == Some(id)
                        && declared["storageClass"].is_null()
                        && if pointer {
                            children(declared).first().is_some_and(new)
                        } else {
                            true
                        }
                })
        }
        "IfStmt" => {
            let parts = children(node);
            parts
                .first()
                .is_some_and(|condition| births(condition, id, pointer, allocates))
                && parts.iter().skip(1).all(|branch| mentions(branch, id) == 0)
        }
        "ParenExpr" | "ImplicitCastExpr" | "CStyleCastExpr" => children(node)
            .last()
            .is_some_and(|inner| births(inner, id, pointer, allocates)),
        "UnaryOperator" if node["opcode"].as_str() == Some("!") => children(node)
            .first()
            .is_some_and(|inner| births(inner, id, pointer, allocates)),
        "BinaryOperator" => {
            let [left, right] = children(node) else {
                return false;
            };
            match node["opcode"].as_str() {
                Some("=") => {
                    pointer && names(bare(left), id) && mentions(right, id) == 0 && new(right)
                }
                Some("==" | "!=") => {
                    mentions(right, id) == 0 && births(left, id, pointer, allocates)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// The nodes from `node` down to `target`, both included.
fn path_to<'a>(node: &'a Value, target: &Value, path: &mut Vec<&'a Value>) -> bool {
    path.push(node);
    if std::ptr::eq(node, target)
        || children(node)
            .iter()
            .any(|child| path_to(child, target, path))
    {
        return true;
    }
    path.pop();
    false
}

/// Whether the call `fill`, in the body of `function`, writes through its
/// `actual` into an object that was born in this body and that nothing but
/// the birth and null tests has touched since.
pub(super) fn initialises(
    function: &Value,
    fill: &Value,
    actual: &Value,
    allocates: Allocates<'_>,
) -> bool {
    let Some((id, pointer)) = root(actual) else {
        return false;
    };
    let taken = pointer
        && any(function, &|node| {
            kind(node) == "UnaryOperator"
                && node["opcode"].as_str() == Some("&")
                && children(node)
                    .first()
                    .is_some_and(|place| names(bare(place), id))
        });
    let own = any(function, &|node| {
        node["id"].as_str() == Some(id)
            && (kind(node) == "ParmVarDecl"
                || kind(node) == "VarDecl" && node["storageClass"].is_null())
    });
    // `memset(t, f(t), n)`: what `f` did to the object is not read.
    let elsewhere = children(fill)
        .iter()
        .any(|other| !std::ptr::eq(other, actual) && mentions(other, id) > 0);
    let mut path = Vec::new();
    if taken || !own || elsewhere || !path_to(function, fill, &mut path) {
        return false;
    }
    for pair in path.windows(2).rev() {
        let [parent, child] = pair else { continue };
        let before = children(parent)
            .iter()
            .take_while(|sibling| !std::ptr::eq(*sibling, *child));
        match kind(parent) {
            "CompoundStmt" => {
                for sibling in before.collect::<Vec<_>>().into_iter().rev() {
                    // A jump could arrive after the birth.
                    if any(sibling, &|node| {
                        matches!(kind(node), "LabelStmt" | "CaseStmt" | "DefaultStmt")
                    }) {
                        return false;
                    }
                    if births(sibling, id, pointer, allocates) {
                        return true;
                    }
                    let tested = kind(sibling) == "IfStmt"
                        && children(sibling)
                            .first()
                            .is_some_and(|test| only_tested(test, id))
                        && children(sibling)
                            .iter()
                            .skip(1)
                            .all(|branch| mentions(branch, id) == 0);
                    if mentions(sibling, id) > 0 && !tested {
                        return false;
                    }
                }
            }
            "IfStmt" => {
                for condition in before.take(1) {
                    if births(condition, id, pointer, allocates) {
                        return true;
                    }
                    if !only_tested(condition, id) {
                        return false;
                    }
                }
            }
            "WhileStmt" | "ForStmt" | "DoStmt" | "SwitchStmt" | "LabelStmt" | "CaseStmt"
            | "DefaultStmt" | "StmtExpr" => return false,
            // The rest of the fill's own statement.
            _ => {
                // `t && memset(t, …)` only tests the name.
                let tests = matches!(
                    (kind(parent), parent["opcode"].as_str()),
                    ("BinaryOperator", Some("&&" | "||" | "==" | "!="))
                );
                if children(parent).iter().any(|other| {
                    !std::ptr::eq(other, *child)
                        && mentions(other, id) > 0
                        && !(tests && only_tested(other, id))
                }) {
                    return false;
                }
            }
        }
    }
    false
}
