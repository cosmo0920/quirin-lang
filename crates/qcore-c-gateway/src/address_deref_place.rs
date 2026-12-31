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

//! Card **SCALAR-FORMS-ADDRESS-DEREF-PLACE**: read `*(&X)` (with optional
//! parentheses and qualifier-only pointer conversions) as the named object `X`
//! itself, inheriting `X`'s own storage/type class and never as a dereference
//! of a pointer value (C11 6.5.3.2p3: `*&E` is `E`).
//!
//! ## Fail-closed boundaries
//!
//! * Pointer arithmetic inside `*` (`*(&p + 1)`) is refused.
//! * Type-punning, byte-view, typed-view, `void *`, function-pointer,
//!   `volatile`, `_Atomic`, and `const`-stripping casts between `*` and `&`
//!   are refused.
//! * Dereferences of a pointer variable without `&` (`*(p)`) are NOT rewritten
//!   and remain real pointer dereferences.
//! * Non-scalar named objects (`*(&ptr)` where `ptr` is a pointer, `volatile`,
//!   `static`, shadowed, aggregate, or protected formal) keep their own class
//!   and are never treated as custody-free scalar stores.
//!
//! The Lean 4 parity model is `QCore.AddressDerefPlace`.

use serde_json::Value;

use crate::cast_semantics::{ConversionClass, Pointee, TypeClass, classify_node, type_class};
use crate::typed_access_path::qual;
use crate::typed_c_ast::{children, kind};

/// Bounded nesting depth for repeated `*(&(*(&X)))` unwrapping.
const MAX_UNWRAP_DEPTH: usize = 8;

/// Whether `node` is a qualifier-only pointer conversion (C11 6.3.2.3p2)
/// between `*` and `&` that preserves the exact unqualified object/character
/// pointee type, introduces/removes neither `volatile` nor `_Atomic`, and
/// never casts away `const`.
fn qualifier_only_pointer_cast(node: &Value) -> Option<&Value> {
    if !matches!(kind(node), "CStyleCastExpr" | "ImplicitCastExpr") {
        return None;
    }
    if node["castKind"].as_str() != Some("NoOp") {
        return None;
    }
    if classify_node(node) != Some(ConversionClass::Qualifier) {
        return None;
    }
    let [inner] = children(node) else {
        return None;
    };
    let from = qual(inner)?;
    let to = qual(node)?;
    let (from_class, from_q) = type_class(from);
    let (to_class, to_q) = type_class(to);
    if !matches!(
        from_class,
        TypeClass::Pointer(Pointee::Object(_) | Pointee::Character(_))
    ) || from_class != to_class
    {
        return None;
    }
    if from_q.volatile || to_q.volatile || from_q.atomic || to_q.atomic {
        return None;
    }
    // Never cast away `const` (C11 6.7.3p6).
    if from_q.constant && !to_q.constant {
        return None;
    }
    Some(inner)
}

/// Peel zero or more `ParenExpr` wrappers.
fn peel_parens(mut node: &Value) -> Option<&Value> {
    while kind(node) == "ParenExpr" {
        let [inner] = children(node) else {
            return None;
        };
        node = inner;
    }
    Some(node)
}

/// If `node` has the C11 6.5.3.2p3 form `*(&X)` (with optional parentheses
/// and qualifier-only pointer conversions between `*` and `&`), return the
/// inner `DeclRefExpr` for `X`. Returns `None` for any other expression
/// (including `*(p)`, `*(&p + 1)`, type-punning casts, and non-named places).
pub(crate) fn unwrap_named_object(node: &Value) -> Option<&Value> {
    let mut cur = node;
    for _ in 0..MAX_UNWRAP_DEPTH {
        cur = peel_parens(cur)?;
        if kind(cur) != "UnaryOperator" || cur["opcode"].as_str() != Some("*") {
            return None;
        }
        let [operand] = children(cur) else {
            return None;
        };
        let mut operand = operand;
        loop {
            operand = peel_parens(operand)?;
            if let Some(inner) = qualifier_only_pointer_cast(operand) {
                operand = inner;
                continue;
            }
            break;
        }
        if kind(operand) != "UnaryOperator" || operand["opcode"].as_str() != Some("&") {
            return None;
        }
        let [target] = children(operand) else {
            return None;
        };
        let target = peel_parens(target)?;
        if kind(target) == "DeclRefExpr" {
            return Some(target);
        }
        if kind(target) == "UnaryOperator" && target["opcode"].as_str() == Some("*") {
            cur = target;
            continue;
        }
        return None;
    }
    None
}
