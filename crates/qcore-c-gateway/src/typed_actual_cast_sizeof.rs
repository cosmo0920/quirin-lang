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

//! Card **FL-05** (`W44-CALL-ARGUMENT-UNTYPED-ACTUAL`, amending gateway rule
//! 10k): pure decisions for explicit identity-preserving pointer casts and
//! unevaluated `sizeof` operands in typed call actuals
//! (`StatementIndex::argument`).
//!
//! ## Soundness boundary
//!
//! 1. **Positions.** `StatementIndex::argument` (rule 10k's typed actual
//!    reading) reads an actual independently of the callee's declared
//!    position, as a `Borrowed` reading, so it calls both decisions with
//!    [`ActualPosition::Borrowed`]. The callee's declared
//!    position is applied afterwards by the contract call the statement is
//!    re-classified into: a peeled cast actual at a custody-taking position
//!    (`Consumed`, `Released`) stays refused exactly as its uncast operand
//!    does, and an uncontracted callee stays refused (controls in
//!    `tests/fl_05_typed_actual_cast_sizeof.rs`). [`ActualPosition::Custody`]
//!    exists for the decision vectors and the Lean theorem that a
//!    custody position is never admitted by these decisions.
//! 2. **Unevaluated `sizeof` operand (C11 6.5.3.4p2).** A `sizeof`
//!    `UnaryExprOrTypeTraitExpr` whose operand Clang's
//!    [`crate::cast_representation::query_operand`] classifies as
//!    [`QueryOperand::Unevaluated`] (not variably modified) reads and writes
//!    nothing (`sizeof(*v)`, `sizeof(p->f)`). Variably modified `sizeof`
//!    operands (`Evaluated`), refused operands (`Refused`), and non-`sizeof`
//!    traits stay refused. Every evaluated sibling sub-expression (such as
//!    `errstack->cnt` in `sizeof(*errstack->errs) * errstack->cnt`) keeps its
//!    full dereference and alias obligations.
//! 3. **Identity-preserving explicit pointer casts.** An explicit
//!    `CStyleCastExpr` at a typed call actual whose conversion class in rule
//!    12h's table ([`crate::cast_semantics::classify_node`]) is an
//!    identity-preserving, non-punned object-pointer conversion (`ByteView`,
//!    `TypedView`, or `Qualifier`; never `PunnedView`), with neither
//!    `volatile` nor `_Atomic` on the result pointee and a positively
//!    classified pointee ([`CastPointee`] other than `Other`), preserves the operand's custody identity
//!    (`QCore.CastSemantics.view_preserves_identity`). Peeling it exposes the
//!    operand to the existing typed actual reader (`&PATH`, interior offset,
//!    decayed scalar array, or pointer-valued path read) with all existing
//!    root premises (`never_bound` / rule 11d `bound_untracked` / rule 121)
//!    and `ArgumentReads` (`pointer_places` on the peeled operand). Every
//!    non-identity-preserving class (`PointerToInteger`, `IntegerToPointer`,
//!    `NullPointer`, `FunctionPointer`, `Scalar`, `Atomic`, `AddressSpace`,
//!    `FunctionObject`, `Discard`, `Unlisted`) and every `volatile`/`_Atomic`
//!    pointee on either side of a cast stays refused. A chain of explicit
//!    casts is peeled only when every link and the composed conversion are
//!    admitted ([`admit_cast_chain`]); otherwise nothing is peeled.
//!
//! Lean parity: `proof/QCore/TypedActualCastSizeof.lean`
//! (`proof/AuditTypedActualCastSizeof.lean`), sharing
//! [`UNEVALUATED_SIZEOF_VECTORS`] and [`POINTER_CAST_VECTORS`] entry for entry.

use serde_json::Value;

#[cfg(test)]
use crate::cast_representation::QueryOperand;
use crate::cast_semantics::{ConversionClass, Pointee, TypeClass, classify_node, type_class};
use crate::typed_access_path::qual;
use crate::typed_c_ast::{children, kind};

/// Where a call actual sits relative to the callee's resource contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActualPosition {
    /// Declared `resource_borrowed(p)`.
    Borrowed,
    /// Trailing position of a callee declaring `resource_variadic_data_tail()`
    /// or `resource_variadic_borrowed_tail()`.
    VariadicDataTail,
    /// Any custody-taking position (`Owned`, `Consumed`, `Released`, `Out`,
    /// `Stored`, `Removed`), beyond-declaration without tail, or uncontracted.
    Custody,
}

/// Evaluation class of a `sizeof` operand (mirroring [`QueryOperand`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeofOperandEval {
    /// C11 6.5.3.4p2: non-VLA operand; not evaluated.
    Unevaluated,
    /// Variably modified type; size expressions execute at run time.
    Evaluated,
    /// Any other or unreadable operand.
    Refused,
}

#[cfg(test)]
impl SizeofOperandEval {
    pub(crate) fn from_query_operand(operand: &QueryOperand<'_>) -> Self {
        match operand {
            QueryOperand::Unevaluated => Self::Unevaluated,
            QueryOperand::Evaluated(_) => Self::Evaluated,
            QueryOperand::Refused(_) => Self::Refused,
        }
    }
}

/// Input to [`admit_unevaluated_sizeof`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnevaluatedSizeofInput {
    pub position: ActualPosition,
    /// Whether the `UnaryExprOrTypeTraitExpr` is `sizeof`.
    pub is_sizeof: bool,
    pub operand_eval: SizeofOperandEval,
}

/// Pure decision for an unevaluated `sizeof` operand in a typed call actual.
#[must_use]
pub const fn admit_unevaluated_sizeof(input: UnevaluatedSizeofInput) -> bool {
    matches!(
        input.position,
        ActualPosition::Borrowed | ActualPosition::VariadicDataTail
    ) && input.is_sizeof
        && matches!(input.operand_eval, SizeofOperandEval::Unevaluated)
}

/// Conversion class of an explicit `CStyleCastExpr` at a typed call actual
/// (projected from [`ConversionClass`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastClass {
    ByteView,
    TypedView,
    PunnedView,
    Qualifier,
    Scalar,
    PointerToInteger,
    IntegerToPointer,
    NullPointer,
    FunctionPointer,
    Other,
}

impl CastClass {
    pub(crate) const fn from_conversion_class(class: ConversionClass) -> Self {
        match class {
            ConversionClass::ByteView => Self::ByteView,
            ConversionClass::TypedView => Self::TypedView,
            ConversionClass::PunnedView => Self::PunnedView,
            ConversionClass::Qualifier => Self::Qualifier,
            ConversionClass::Scalar => Self::Scalar,
            ConversionClass::PointerToInteger => Self::PointerToInteger,
            ConversionClass::IntegerToPointer => Self::IntegerToPointer,
            ConversionClass::NullPointer => Self::NullPointer,
            ConversionClass::FunctionPointer => Self::FunctionPointer,
            ConversionClass::NullTest
            | ConversionClass::FunctionObject
            | ConversionClass::Discard
            | ConversionClass::Atomic
            | ConversionClass::AddressSpace
            | ConversionClass::ArrayDecay
            | ConversionClass::FunctionDecay
            | ConversionClass::Unlisted => Self::Other,
        }
    }
}

/// Result pointee class of an explicit `CStyleCastExpr` at a typed call actual
/// (positive allowlist matching rule 71a's `return_cast_view::ViewPointee`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastPointee {
    /// `void` or a character type (`char`, `signed char`, `unsigned char`).
    Byte,
    /// A builtin scalar type.
    Scalar,
    /// An explicitly tagged `struct TAG`.
    TaggedStruct,
    /// Anything else: a `union`, an opaque record/union typedef, a function,
    /// or an unclassified spelling (refused fail-closed).
    Other,
}

/// Classify the pointee of a cast's result type spelling positively.
pub(crate) fn cast_pointee(to_text: &str) -> CastPointee {
    let (TypeClass::Pointer(pointee), _) = type_class(to_text) else {
        return CastPointee::Other;
    };
    match pointee {
        Pointee::Void | Pointee::Character(_) => CastPointee::Byte,
        Pointee::Function => CastPointee::Other,
        Pointee::Object(key) => {
            let words = key.split_whitespace().collect::<Vec<_>>();
            match words.as_slice() {
                ["union", ..] => CastPointee::Other,
                ["struct", tag] if crate::typed_field_access::is_name(tag) => {
                    CastPointee::TaggedStruct
                }
                _ if type_class(&key).0 == TypeClass::Scalar => CastPointee::Scalar,
                _ => CastPointee::Other,
            }
        }
    }
}

/// Input to [`admit_pointer_cast_actual`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerCastActualInput {
    pub position: ActualPosition,
    pub cast_class: CastClass,
    /// Whether the cast's result or operand pointee is `volatile` or `_Atomic`.
    pub volatile_or_atomic_result: bool,
    /// Positive classification of the cast result's pointee type.
    pub pointee: CastPointee,
}

/// Pure decision for peeling an explicit `CStyleCastExpr` around a pointer
/// actual in `StatementIndex::argument`.
#[must_use]
pub const fn admit_pointer_cast_actual(input: PointerCastActualInput) -> bool {
    matches!(
        input.position,
        ActualPosition::Borrowed | ActualPosition::VariadicDataTail
    ) && matches!(
        input.cast_class,
        CastClass::ByteView | CastClass::TypedView | CastClass::Qualifier
    ) && !input.volatile_or_atomic_result
        && !matches!(input.pointee, CastPointee::Other)
}

/// Pure decision for a chain of explicit casts peeled around one actual
/// (`(struct list *)(void *)&c->waiters`): every link must be admitted by
/// [`admit_pointer_cast_actual`], **and** so must the composed conversion
/// from the innermost operand's type to the outermost result type. Two links
/// that are each non-punned (`ByteView` to `void *`, then `TypedView` out of
/// it) can compose to a `PunnedView` between unrelated object types; the
/// composition keeps rule 12h's punned refusal from being laundered through
/// `void *`.
#[must_use]
pub const fn admit_cast_chain(links_admitted: bool, composed: PointerCastActualInput) -> bool {
    links_admitted && admit_pointer_cast_actual(composed)
}

/// The decision input for an explicit cast from `from_text` to `to_text` of
/// class `class`. A `volatile` or `_Atomic` pointee on **either** side counts:
/// a cast that drops `volatile` from its operand is refused like one that
/// adds it.
fn cast_input(
    class: ConversionClass,
    from_text: &str,
    to_text: &str,
    position: ActualPosition,
) -> PointerCastActualInput {
    let (_, to_qualifiers) = type_class(to_text);
    let (_, from_qualifiers) = type_class(from_text);
    PointerCastActualInput {
        position,
        cast_class: CastClass::from_conversion_class(class),
        volatile_or_atomic_result: to_qualifiers.volatile
            || to_qualifiers.atomic
            || from_qualifiers.volatile
            || from_qualifiers.atomic,
        pointee: cast_pointee(to_text),
    }
}

/// Peel parentheses, value-preserving implicit casts (`LValueToRValue`,
/// `NoOp`, `BitCast`), and admitted explicit identity-preserving pointer casts
/// (`CStyleCastExpr`) around a typed call actual.
///
/// Returns `(peeled_node, peeled_explicit_cast)`:
/// - When no explicit cast was peeled, `peeled_explicit_cast` is `false` and
///   `peeled_node` matches `strip_pointer_value` exactly.
/// - When any explicit cast of the chain is NOT admitted by
///   [`admit_pointer_cast_actual`] (for example a scalar cast `(int)p->n`, a
///   `PointerToInteger` cast, or a `volatile` cast), nothing is peeled: the
///   outermost explicit cast is returned with `false`, so the caller's
///   existing paths decide it fail-closed exactly as before this card.
/// - When the links of a chain are admitted but their composition is not
///   ([`admit_cast_chain`]), nothing is peeled: the outermost explicit cast
///   is returned with `false`, which the caller refuses as before.
pub(crate) fn peel_pointer_actual(
    mut node: &Value,
    position: ActualPosition,
) -> Option<(&Value, bool)> {
    // The outermost explicit cast met and its result type, and the operand
    // type of the innermost explicit cast peeled so far.
    let mut outermost: Option<(&Value, &str)> = None;
    let mut innermost_from: Option<&str> = None;
    loop {
        match kind(node) {
            "ParenExpr" => {
                node = children(node).first()?;
            }
            "ImplicitCastExpr"
                if matches!(
                    node["castKind"].as_str()?,
                    "LValueToRValue" | "NoOp" | "BitCast"
                ) =>
            {
                node = children(node).first()?;
            }
            "CStyleCastExpr" => {
                // A refused link refuses the whole chain: nothing is peeled.
                let refused = Some((outermost.map_or(node, |(outer, _)| outer), false));
                let Some(class) = classify_node(node) else {
                    return refused;
                };
                let Some(to_text) = qual(node) else {
                    return refused;
                };
                let operand = children(node).first()?;
                let Some(from_text) = qual(operand) else {
                    return refused;
                };
                if !admit_pointer_cast_actual(cast_input(class, from_text, to_text, position)) {
                    return refused;
                }
                if outermost.is_none() {
                    outermost = Some((node, to_text));
                }
                innermost_from = Some(from_text);
                node = operand;
            }
            _ => break,
        }
    }
    let Some((outer, to_text)) = outermost else {
        return Some((node, false));
    };
    // Every link was admitted on the way in; decide the composition.
    let composed = innermost_from.map(|from_text| {
        let class = crate::cast_semantics::classify("BitCast", from_text, to_text);
        cast_input(class, from_text, to_text, position)
    });
    match composed {
        Some(composed) if admit_cast_chain(true, composed) => Some((node, true)),
        _ => Some((outer, false)),
    }
}

/// Shared decision vectors for [`admit_unevaluated_sizeof`], mirrored entry
/// for entry in `QCore.TypedActualCastSizeof.unevaluatedSizeofVectors`.
#[cfg(test)]
pub(crate) const UNEVALUATED_SIZEOF_VECTORS: &[(UnevaluatedSizeofInput, bool)] = &[
    (
        UnevaluatedSizeofInput {
            position: ActualPosition::Borrowed,
            is_sizeof: true,
            operand_eval: SizeofOperandEval::Unevaluated,
        },
        true,
    ),
    (
        UnevaluatedSizeofInput {
            position: ActualPosition::VariadicDataTail,
            is_sizeof: true,
            operand_eval: SizeofOperandEval::Unevaluated,
        },
        true,
    ),
    (
        UnevaluatedSizeofInput {
            position: ActualPosition::Custody,
            is_sizeof: true,
            operand_eval: SizeofOperandEval::Unevaluated,
        },
        false,
    ),
    (
        UnevaluatedSizeofInput {
            position: ActualPosition::Borrowed,
            is_sizeof: false,
            operand_eval: SizeofOperandEval::Unevaluated,
        },
        false,
    ),
    (
        UnevaluatedSizeofInput {
            position: ActualPosition::Borrowed,
            is_sizeof: true,
            operand_eval: SizeofOperandEval::Evaluated,
        },
        false,
    ),
    (
        UnevaluatedSizeofInput {
            position: ActualPosition::Borrowed,
            is_sizeof: true,
            operand_eval: SizeofOperandEval::Refused,
        },
        false,
    ),
    (
        UnevaluatedSizeofInput {
            position: ActualPosition::VariadicDataTail,
            is_sizeof: true,
            operand_eval: SizeofOperandEval::Evaluated,
        },
        false,
    ),
];

/// Shared decision vectors for [`admit_pointer_cast_actual`], mirrored entry
/// for entry in `QCore.TypedActualCastSizeof.pointerCastVectors`.
#[cfg(test)]
pub(crate) const POINTER_CAST_VECTORS: &[(PointerCastActualInput, bool)] = &[
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::ByteView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        true,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::TypedView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::TaggedStruct,
        },
        true,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::PunnedView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Scalar,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::Qualifier,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        true,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::VariadicDataTail,
            cast_class: CastClass::ByteView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        true,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Custody,
            cast_class: CastClass::ByteView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::ByteView,
            volatile_or_atomic_result: true,
            pointee: CastPointee::Byte,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::TypedView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Other,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::Scalar,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Scalar,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::PointerToInteger,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Other,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::IntegerToPointer,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::NullPointer,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::FunctionPointer,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Other,
        },
        false,
    ),
    (
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::Other,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        false,
    ),
];

/// Shared decision vectors for [`admit_cast_chain`], mirrored entry for
/// entry in `QCore.TypedActualCastSizeof.castChainVectors`.
#[cfg(test)]
pub(crate) const CAST_CHAIN_VECTORS: &[(bool, PointerCastActualInput, bool)] = &[
    (
        true,
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::ByteView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        true,
    ),
    (
        true,
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::PunnedView,
            volatile_or_atomic_result: false,
            pointee: CastPointee::TaggedStruct,
        },
        false,
    ),
    (
        false,
        PointerCastActualInput {
            position: ActualPosition::Borrowed,
            cast_class: CastClass::Qualifier,
            volatile_or_atomic_result: false,
            pointee: CastPointee::Byte,
        },
        false,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unevaluated_sizeof_decision_vectors_hold() {
        for (input, expected) in UNEVALUATED_SIZEOF_VECTORS {
            assert_eq!(admit_unevaluated_sizeof(*input), *expected, "{input:?}");
        }
    }

    #[test]
    fn pointer_cast_decision_vectors_hold() {
        for (input, expected) in POINTER_CAST_VECTORS {
            assert_eq!(admit_pointer_cast_actual(*input), *expected, "{input:?}");
        }
    }

    #[test]
    fn cast_chain_decision_vectors_hold() {
        for (links, composed, expected) in CAST_CHAIN_VECTORS {
            assert_eq!(
                admit_cast_chain(*links, *composed),
                *expected,
                "{composed:?}"
            );
        }
    }

    #[test]
    fn query_operand_mapping_preserves_evaluation_class() {
        assert_eq!(
            SizeofOperandEval::from_query_operand(&QueryOperand::Unevaluated),
            SizeofOperandEval::Unevaluated
        );
        assert_eq!(
            SizeofOperandEval::from_query_operand(&QueryOperand::Evaluated(Vec::new())),
            SizeofOperandEval::Evaluated
        );
        assert_eq!(
            SizeofOperandEval::from_query_operand(&QueryOperand::Refused("vla")),
            SizeofOperandEval::Refused
        );
    }
}
