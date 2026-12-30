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

//! Card **K7-OWN-ARRAY-ELEMENT-PLACES**: read-only scalar member accesses
//! (`arr[idx].field`) on a function's own block-scope (automatic or `static`)
//! array of records.
//!
//! ## The gap
//!
//! File-scope record arrays (`static const struct { int in; int out; } exp[]`)
//! and local automatic scalar arrays (`record_object_place::decide_array_object`)
//! were already admitted, while a block-scope `static` array of records
//! (`static const struct { int in; int out; } exp[] = { ... }; ... exp[i].in`)
//! was refused because `record_object_place::root_storage` lumped `static` into
//! `RootStorage::Specified` and `typed_place::decide` refused every `ArrayRoot`.
//!
//! ## The rule ([`decide`])
//!
//! A place `arr[idx].f1...fk` (one `ArrayToPointerDecay` subscript with no
//! pointer hop, followed by one or more `.` member selections) is admitted with
//! no base or chain obligation on `arr` (while keeping every obligation carried
//! by `idx`) when:
//!
//! 1. **Shape**: the first step is `[]` with `!seen_hop` (`ArrayToPointerDecay`,
//!    never `LValueToRValue`) and every remaining step is `.` (at least one);
//! 2. **Storage**: the root's Clang declaration inside the enclosing
//!    `FunctionDecl` is a block-scope `VarDecl` with either no storage-class
//!    specifier (`Automatic`, C11 6.2.4p5) or `storageClass == "static"`
//!    (`BlockStatic`, C11 6.2.4p3), and no thread-local specifier (`tls` absent).
//!    Parameters (`ParmVarDecl`, which decay to pointers in C11 6.7.6.3p7),
//!    `extern`, `register`, `_Thread_local` and file-scope objects keep their
//!    own routes or refusals;
//! 3. **Read-only scalar access**: the access is [`ElementAccess::ScalarRead`]
//!    (non-pointer, non-aggregate, non-address-of, non-store);
//! 4. **No union**: neither the array's element type nor any member step on the
//!    path is a `union`;
//! 5. **No `volatile` / `_Atomic`**: neither the array's type nor the accessed
//!    field's type carries `volatile` or `_Atomic`;
//! 6. **Never address-taken**: no reference to the array declaration in the
//!    function escapes its address — every `DeclRefExpr` naming the declaration
//!    is either inside an unevaluated `UnaryExprOrTypeTraitExpr` (`sizeof` /
//!    `_Alignof`) or the direct `ArrayToPointerDecay` base of an
//!    `ArraySubscriptExpr` that is not under unary `&`.
//!
//! Everything else for a block-scope record array keeps a strict fail-closed
//! refusal. The Lean model is `QCore.OwnArrayElementPlace`; its vectors are
//! [`DECISION_VECTORS`].

use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// The root array's storage, read from its Clang declaration inside the
/// enclosing `FunctionDecl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArrayStorage {
    /// A block-scope `VarDecl` of this function with no storage-class
    /// specifier and no thread-local specifier.
    Automatic,
    /// A block-scope `VarDecl` of this function with `storageClass == "static"`
    /// and no thread-local specifier.
    BlockStatic,
    /// A `ParmVarDecl` of this function (decays to a pointer in C11 6.7.6.3p7).
    Parameter,
    /// A block-scope `extern`, `register`, thread-local, or other specified
    /// declaration of this function.
    OtherSpecified,
    /// No declaration of this function has the id: a file-scope object.
    Outside,
}

impl ArrayStorage {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::BlockStatic => "block-static",
            Self::Parameter => "parameter",
            Self::OtherSpecified => "other-specified",
            Self::Outside => "outside",
        }
    }
}

/// What the access does with the array-element member place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ElementAccess {
    /// A read of a non-pointer scalar (arithmetic or enumeration) member.
    ScalarRead,
    /// A store into a scalar member.
    ScalarStore,
    /// A pointer-valued read or store, an address `&PLACE`, or a whole
    /// aggregate read or store.
    Other,
}

impl ElementAccess {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::ScalarRead => "scalar-read",
            Self::ScalarStore => "scalar-store",
            Self::Other => "other",
        }
    }
}

/// The rule's answer (`QCore.OwnArrayElementPlace.Decision`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Admit,
    /// A pointer hop (`->`, `*`, or pointer `[]`) or no `.` member step.
    Shape,
    /// The root is not a block-scope automatic or `static` `VarDecl` of this
    /// function.
    Storage,
    /// Not a read-only scalar read.
    Access,
    /// A union element or union member step.
    Union,
    /// A `volatile` or `_Atomic` array or field.
    Qualifier,
    /// The array's address is taken or decayed outside direct subscripting and
    /// unevaluated `sizeof`/`_Alignof` queries.
    AddressTaken,
}

impl Decision {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Admit => "admit",
            Self::Shape => "shape",
            Self::Storage => "storage",
            Self::Access => "access",
            Self::Union => "union",
            Self::Qualifier => "qualifier",
            Self::AddressTaken => "address-taken",
        }
    }
}

/// `QCore.OwnArrayElementPlace.decide`: pure decision over the six premises.
pub(crate) fn decide(
    no_hop_dot_member: bool,
    storage: ArrayStorage,
    access: ElementAccess,
    no_union: bool,
    no_volatile_or_atomic: bool,
    not_address_taken: bool,
) -> Decision {
    if !no_hop_dot_member {
        Decision::Shape
    } else if !matches!(storage, ArrayStorage::Automatic | ArrayStorage::BlockStatic) {
        Decision::Storage
    } else if access != ElementAccess::ScalarRead {
        Decision::Access
    } else if !no_union {
        Decision::Union
    } else if !no_volatile_or_atomic {
        Decision::Qualifier
    } else if !not_address_taken {
        Decision::AddressTaken
    } else {
        Decision::Admit
    }
}

/// The decision vectors shared with `proof/QCore/OwnArrayElementPlace.lean`
/// (`decisionVectors`):
/// `(no_hop_dot_member, storage, access, no_union, no_volatile_or_atomic, not_address_taken, decision)`.
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[(bool, &str, &str, bool, bool, bool, &str)] = &[
    (true, "automatic", "scalar-read", true, true, true, "admit"),
    (
        true,
        "block-static",
        "scalar-read",
        true,
        true,
        true,
        "admit",
    ),
    (
        false,
        "block-static",
        "scalar-read",
        true,
        true,
        true,
        "shape",
    ),
    (
        true,
        "parameter",
        "scalar-read",
        true,
        true,
        true,
        "storage",
    ),
    (
        true,
        "other-specified",
        "scalar-read",
        true,
        true,
        true,
        "storage",
    ),
    (true, "outside", "scalar-read", true, true, true, "storage"),
    (
        true,
        "block-static",
        "scalar-store",
        true,
        true,
        true,
        "access",
    ),
    (
        true,
        "automatic",
        "scalar-store",
        true,
        true,
        true,
        "access",
    ),
    (true, "block-static", "other", true, true, true, "access"),
    (true, "automatic", "other", true, true, true, "access"),
    (
        true,
        "block-static",
        "scalar-read",
        false,
        true,
        true,
        "union",
    ),
    (true, "automatic", "scalar-read", false, true, true, "union"),
    (
        true,
        "block-static",
        "scalar-read",
        true,
        false,
        true,
        "qualifier",
    ),
    (
        true,
        "automatic",
        "scalar-read",
        true,
        false,
        true,
        "qualifier",
    ),
    (
        true,
        "block-static",
        "scalar-read",
        true,
        true,
        false,
        "address-taken",
    ),
    (
        true,
        "automatic",
        "scalar-read",
        true,
        true,
        false,
        "address-taken",
    ),
];

/// The storage of declaration `decl` (a Clang declaration id) as `function` (a
/// `FunctionDecl` node) declares it.
pub(crate) fn array_storage(function: &Value, decl: &str) -> ArrayStorage {
    let mut found = None;
    visit(function, &mut |node| {
        if found.is_none()
            && matches!(kind(node), "ParmVarDecl" | "VarDecl")
            && node["id"].as_str() == Some(decl)
        {
            found = Some(
                match (
                    kind(node),
                    node["storageClass"].as_str(),
                    node["tls"].as_str(),
                ) {
                    ("ParmVarDecl", None, None) => ArrayStorage::Parameter,
                    ("VarDecl", None, None) => ArrayStorage::Automatic,
                    ("VarDecl", Some("static"), None) => ArrayStorage::BlockStatic,
                    _ => ArrayStorage::OtherSpecified,
                },
            );
        }
    });
    found.unwrap_or(ArrayStorage::Outside)
}

/// Whether declaration `decl` has any address-taking or non-subscript escaping
/// reference anywhere inside `function`.
///
/// Only two uses of `decl` are non-escaping:
/// 1. Inside an unevaluated `UnaryExprOrTypeTraitExpr` (`sizeof`, `_Alignof`);
/// 2. As the direct `ArrayToPointerDecay` base (child 0) of an
///    `ArraySubscriptExpr` that is not under unary `&`.
///
/// Every other `DeclRefExpr` naming `decl` — including `&exp`, `&exp[0]`,
/// `&exp[i].f`, `take_ptr(exp)`, `p = exp`, `exp + 1`, `*exp`, or a
/// self-referential initializer — returns `true` (fail-closed).
pub(crate) fn array_is_address_taken(function: &Value, decl: &str) -> bool {
    has_escaping_use(function, decl)
}

fn has_escaping_use(node: &Value, decl: &str) -> bool {
    match kind(node) {
        "UnaryExprOrTypeTraitExpr" => false,
        "UnaryOperator" if node["opcode"].as_str() == Some("&") => children(node)
            .iter()
            .any(|child| contains_decl_ref(child, decl)),
        "ArraySubscriptExpr" => {
            let pair = children(node);
            if pair.len() == 2 && is_direct_array_decay(&pair[0], decl) {
                has_escaping_use(&pair[1], decl)
            } else {
                pair.iter().any(|child| has_escaping_use(child, decl))
            }
        }
        "DeclRefExpr" if node["referencedDecl"]["id"].as_str() == Some(decl) => true,
        _ => children(node)
            .iter()
            .any(|child| has_escaping_use(child, decl)),
    }
}

fn contains_decl_ref(node: &Value, decl: &str) -> bool {
    if kind(node) == "UnaryExprOrTypeTraitExpr" {
        return false;
    }
    if kind(node) == "DeclRefExpr" && node["referencedDecl"]["id"].as_str() == Some(decl) {
        return true;
    }
    children(node)
        .iter()
        .any(|child| contains_decl_ref(child, decl))
}

fn is_direct_array_decay(mut node: &Value, decl: &str) -> bool {
    let mut saw_decay = false;
    loop {
        match kind(node) {
            "ParenExpr" => {
                let Some(inner) = children(node).first() else {
                    return false;
                };
                node = inner;
            }
            "ImplicitCastExpr" => match node["castKind"].as_str() {
                Some("NoOp") => {
                    let Some(inner) = children(node).first() else {
                        return false;
                    };
                    node = inner;
                }
                Some("ArrayToPointerDecay") if !saw_decay => {
                    saw_decay = true;
                    let Some(inner) = children(node).first() else {
                        return false;
                    };
                    node = inner;
                }
                _ => return false,
            },
            "DeclRefExpr" => {
                return saw_decay && node["referencedDecl"]["id"].as_str() == Some(decl);
            }
            _ => return false,
        }
    }
}

fn visit(node: &Value, f: &mut impl FnMut(&Value)) {
    f(node);
    for child in children(node) {
        visit(child, f);
    }
}

/// Parity only: record the decision as a `typed-place` place row.
pub(crate) fn record(
    decisions: Option<&crate::consultation_decisions::Decisions>,
    root: &str,
    storage: ArrayStorage,
    access: ElementAccess,
    decision: Decision,
) {
    let Some(decisions) = decisions else {
        return;
    };
    decisions.place(|| {
        serde_json::json!({
            "rule": "k7-own-array-element-places",
            "own_array_element": {
                "name": root,
                "storage": storage.code(),
                "access": access.code(),
            },
            "admitted": decision == Decision::Admit,
            "refusal": (decision != Decision::Admit).then(|| decision.code()),
        })
    });
}

#[cfg(test)]
#[path = "../tests/unit/own_array_element_place.rs"]
mod tests;
