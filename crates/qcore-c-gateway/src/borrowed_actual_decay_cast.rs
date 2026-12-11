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

//! Card **R135-5** (gateway rule 121): pure decisions for fixed-size scalar
//! array-member decay on bound-untracked roots, scalar-typed casts of admitted
//! scalar member chains, constant-index scalar array element members, and
//! `(void *)&scalar_local` / `(const void *)&scalar_local` at `Borrowed` and
//! `resource_variadic_data_tail()` actuals.
//!
//! ## Soundness boundary
//!
//! 1. **Positions.** Every admission here applies **only** at a declared
//!    `Borrowed` parameter or a declared variadic tail (`resource_variadic_data_tail()`
//!    or `resource_variadic_borrowed_tail()`). Custody-taking positions
//!    (`Owned`, `Consumed`, `Released`, `Out`, `Stored`, `Removed`) are never
//!    admitted.
//! 2. **Decayed scalar array member on a `bound_untracked` root.** Rules 35 and
//!    66 already verify that an `ArrayToPointerDecay` operand is a 1D member
//!    array of builtin or agreeing-typedef scalars, neither `volatile` nor
//!    `_Atomic` (never an array of pointers, records, or unions). When its root
//!    is not `never_bound`, rule 121 defers the root check to rule 11d's
//!    per-path `bound_untracked` premise (`root_untracked_only = true`), so the
//!    flow admits the actual only when the root is `BindingClass::TargetFree`,
//!    non-null, non-widened, with no rooted places and `!state.unmodeled`. Any
//!    tracked allocation, nullable binding, or unmodeled state stays refused.
//!    Other address forms (`&p->field`, interior offsets) are not changed here.
//! 3. **`(void *)&scalar_local` / `(const void *)&scalar_local`.** Admitted
//!    only when `scalar_local` is a declared scalar (arithmetic/enumeration,
//!    never a pointer, record, union, or array), carries no integer-carried
//!    resource identity (not a descriptor name), and is not a protected
//!    formal/tracked local. Because the callee may write through the pointer,
//!    every admitted site forgets scalar facts on `scalar_local`
//!    (`ForgetScalar`), matching rule 11w's T7.
//! 4. **Scalar-typed casts of scalar member chains and constant-index scalar
//!    array element members.** Admitted only for scalar elements, modeled
//!    indices (never unmodeled non-constant expressions), scalar-to-scalar
//!    casts (never pointer casts), and valid roots at `Borrowed`/tail
//!    positions.
//!
//! Lean parity: `proof/QCore/BorrowedActualArrayDecayAndScalarCast.lean`
//! (`AuditBorrowedActualArrayDecayAndScalarCast.lean`), sharing the three
//! `*_VECTORS` tables entry for entry.

use std::collections::BTreeSet;

use crate::typed_field_access::{FunctionTypes, is_name};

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

/// Classification of a pointer-valued actual in `StatementIndex::argument`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerActualKind {
    /// Ordinary pointer member/element read (`p->f`, `p[i]`, `*p`).
    MemberRead,
    /// 1D fixed-size scalar array member decaying to `T *` (rules 35/66).
    DecayedScalarArray,
    /// Any other address form (`&p->f`, interior offset `p + n`).
    OtherAddress,
}

/// Input to [`admit_deferred_root`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeferredRootInput {
    pub position: ActualPosition,
    pub kind: PointerActualKind,
    /// Whether every non-`never_bound` root of the plan is a dereferenced
    /// chain eligible for rule 11d's per-path `bound_untracked` check.
    pub roots_deferred: bool,
}

/// Whether a pointer-valued actual whose root is not `never_bound` may defer
/// its root check to rule 11d's per-path `bound_untracked` premise (with
/// `root_untracked_only = true`).
#[must_use]
pub const fn admit_deferred_root(input: DeferredRootInput) -> bool {
    match input.position {
        ActualPosition::Borrowed | ActualPosition::VariadicDataTail => match input.kind {
            PointerActualKind::MemberRead | PointerActualKind::DecayedScalarArray => {
                input.roots_deferred
            }
            PointerActualKind::OtherAddress => false,
        },
        ActualPosition::Custody => false,
    }
}

/// Shared decision table for [`admit_deferred_root`], mirrored in
/// `QCore.BorrowedActualArrayDecayAndScalarCast.deferredRootVectors`.
pub const DEFERRED_ROOT_VECTORS: &[(DeferredRootInput, bool)] = &[
    // Decayed scalar array member on a bound-untracked root at Borrowed / Tail.
    (
        DeferredRootInput {
            position: ActualPosition::Borrowed,
            kind: PointerActualKind::DecayedScalarArray,
            roots_deferred: true,
        },
        true,
    ),
    (
        DeferredRootInput {
            position: ActualPosition::VariadicDataTail,
            kind: PointerActualKind::DecayedScalarArray,
            roots_deferred: true,
        },
        true,
    ),
    // Ineligible root stays refused.
    (
        DeferredRootInput {
            position: ActualPosition::Borrowed,
            kind: PointerActualKind::DecayedScalarArray,
            roots_deferred: false,
        },
        false,
    ),
    // Custody position is never admitted.
    (
        DeferredRootInput {
            position: ActualPosition::Custody,
            kind: PointerActualKind::DecayedScalarArray,
            roots_deferred: true,
        },
        false,
    ),
    // Other address forms (&p->f, p + n) are not changed by rule 121.
    (
        DeferredRootInput {
            position: ActualPosition::Borrowed,
            kind: PointerActualKind::OtherAddress,
            roots_deferred: true,
        },
        false,
    ),
    (
        DeferredRootInput {
            position: ActualPosition::VariadicDataTail,
            kind: PointerActualKind::OtherAddress,
            roots_deferred: true,
        },
        false,
    ),
    // Existing rule 11d member-read deferral preserved.
    (
        DeferredRootInput {
            position: ActualPosition::Borrowed,
            kind: PointerActualKind::MemberRead,
            roots_deferred: true,
        },
        true,
    ),
    (
        DeferredRootInput {
            position: ActualPosition::Custody,
            kind: PointerActualKind::MemberRead,
            roots_deferred: true,
        },
        false,
    ),
];

/// Declared object kind of the operand `x` in `(void *)&x` / `(const void *)&x`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalObjectKind {
    /// Declared arithmetic or enumeration scalar.
    Scalar,
    /// Pointer local (`void *p`, `struct S *p`).
    Pointer,
    /// Record (`struct`) local.
    Record,
    /// Union local.
    Union,
    /// Array local.
    Array,
    /// Unreadable or unknown declaration.
    Other,
}

/// Input to [`admit_void_cast_scalar_address`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoidCastScalarAddressInput {
    pub position: ActualPosition,
    pub types_readable: bool,
    pub object_kind: LocalObjectKind,
    /// Whether the scalar carries an integer-carried resource identity (e.g. fd).
    pub holds_identity: bool,
    /// Whether the name is a protected formal or tracked local.
    pub protected: bool,
}

/// Outcome of deciding `(void *)&x` or `(const void *)&x`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoidCastScalarAddressOutcome {
    /// Admitted; caller must emit `ForgetScalar` on `x` after the call.
    AdmitAndForgetScalar,
    /// Refused fail-closed.
    Refuse,
}

/// Pure decision for `(void *)&x` and `(const void *)&x` at a call actual.
#[must_use]
pub const fn admit_void_cast_scalar_address(
    input: VoidCastScalarAddressInput,
) -> VoidCastScalarAddressOutcome {
    if matches!(
        input.position,
        ActualPosition::Borrowed | ActualPosition::VariadicDataTail
    ) && input.types_readable
        && matches!(input.object_kind, LocalObjectKind::Scalar)
        && !input.holds_identity
        && !input.protected
    {
        VoidCastScalarAddressOutcome::AdmitAndForgetScalar
    } else {
        VoidCastScalarAddressOutcome::Refuse
    }
}

/// Shared decision table for [`admit_void_cast_scalar_address`], mirrored in
/// `QCore.BorrowedActualArrayDecayAndScalarCast.voidCastVectors`.
pub const VOID_CAST_VECTORS: &[(VoidCastScalarAddressInput, VoidCastScalarAddressOutcome)] = &[
    // Positive: scalar local at Borrowed and VariadicDataTail.
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::Borrowed,
            types_readable: true,
            object_kind: LocalObjectKind::Scalar,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::AdmitAndForgetScalar,
    ),
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::VariadicDataTail,
            types_readable: true,
            object_kind: LocalObjectKind::Scalar,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::AdmitAndForgetScalar,
    ),
    // Negative: pointer local (&tracked_ptr).
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::Borrowed,
            types_readable: true,
            object_kind: LocalObjectKind::Pointer,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
    // Negative: struct/record local (&struct_with_ptr).
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::Borrowed,
            types_readable: true,
            object_kind: LocalObjectKind::Record,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
    // Negative: union, array, unreadable.
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::VariadicDataTail,
            types_readable: true,
            object_kind: LocalObjectKind::Union,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::VariadicDataTail,
            types_readable: true,
            object_kind: LocalObjectKind::Array,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::Borrowed,
            types_readable: false,
            object_kind: LocalObjectKind::Scalar,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
    // Negative: descriptor identity, protected formal, custody position.
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::Borrowed,
            types_readable: true,
            object_kind: LocalObjectKind::Scalar,
            holds_identity: true,
            protected: false,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::VariadicDataTail,
            types_readable: true,
            object_kind: LocalObjectKind::Scalar,
            holds_identity: false,
            protected: true,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
    (
        VoidCastScalarAddressInput {
            position: ActualPosition::Custody,
            types_readable: true,
            object_kind: LocalObjectKind::Scalar,
            holds_identity: false,
            protected: false,
        },
        VoidCastScalarAddressOutcome::Refuse,
    ),
];

/// Element type class for scalar member casts and constant-index scalar array elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    Scalar,
    Pointer,
    Record,
    Other,
}

/// Subscript index class for member array elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexKind {
    None,
    ConstantScalar,
    ModeledScalar,
    Unmodeled,
}

/// Explicit cast class on a scalar member chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastKind {
    None,
    ScalarToScalar,
    PointerOrOther,
}

/// Input to [`admit_scalar_cast_or_element`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScalarCastOrElementInput {
    pub position: ActualPosition,
    pub element_kind: ElementKind,
    pub index_kind: IndexKind,
    pub cast_kind: CastKind,
    pub root_valid: bool,
}

/// Pure decision for scalar-typed casts of admitted scalar member chains and
/// constant-index scalar array element members at call actuals.
#[must_use]
pub const fn admit_scalar_cast_or_element(input: ScalarCastOrElementInput) -> bool {
    matches!(
        input.position,
        ActualPosition::Borrowed | ActualPosition::VariadicDataTail
    ) && matches!(input.element_kind, ElementKind::Scalar)
        && !matches!(input.index_kind, IndexKind::Unmodeled)
        && !matches!(input.cast_kind, CastKind::PointerOrOther)
        && input.root_valid
}

/// Shared decision table for [`admit_scalar_cast_or_element`], mirrored in
/// `QCore.BorrowedActualArrayDecayAndScalarCast.scalarCastElementVectors`.
pub const SCALAR_CAST_ELEMENT_VECTORS: &[(ScalarCastOrElementInput, bool)] = &[
    // (uint64_t) tm.tm.tv_sec at variadic tail.
    (
        ScalarCastOrElementInput {
            position: ActualPosition::VariadicDataTail,
            element_kind: ElementKind::Scalar,
            index_kind: IndexKind::None,
            cast_kind: CastKind::ScalarToScalar,
            root_valid: true,
        },
        true,
    ),
    // p->ch_notif[1] at Borrowed position.
    (
        ScalarCastOrElementInput {
            position: ActualPosition::Borrowed,
            element_kind: ElementKind::Scalar,
            index_kind: IndexKind::ConstantScalar,
            cast_kind: CastKind::None,
            root_valid: true,
        },
        true,
    ),
    // Negative: array of pointers.
    (
        ScalarCastOrElementInput {
            position: ActualPosition::Borrowed,
            element_kind: ElementKind::Pointer,
            index_kind: IndexKind::ConstantScalar,
            cast_kind: CastKind::None,
            root_valid: true,
        },
        false,
    ),
    // Negative: non-constant unmodeled index.
    (
        ScalarCastOrElementInput {
            position: ActualPosition::Borrowed,
            element_kind: ElementKind::Scalar,
            index_kind: IndexKind::Unmodeled,
            cast_kind: CastKind::None,
            root_valid: true,
        },
        false,
    ),
    // Negative: pointer cast.
    (
        ScalarCastOrElementInput {
            position: ActualPosition::VariadicDataTail,
            element_kind: ElementKind::Scalar,
            index_kind: IndexKind::None,
            cast_kind: CastKind::PointerOrOther,
            root_valid: true,
        },
        false,
    ),
    // Negative: custody position (e.g. close(config->ch_notif[1])).
    (
        ScalarCastOrElementInput {
            position: ActualPosition::Custody,
            element_kind: ElementKind::Scalar,
            index_kind: IndexKind::ConstantScalar,
            cast_kind: CastKind::None,
            root_valid: true,
        },
        false,
    ),
    // Negative: invalid root.
    (
        ScalarCastOrElementInput {
            position: ActualPosition::Borrowed,
            element_kind: ElementKind::Scalar,
            index_kind: IndexKind::ConstantScalar,
            cast_kind: CastKind::None,
            root_valid: false,
        },
        false,
    ),
];

/// Strip balanced outer parentheses from a token slice.
fn strip_parens<'a, 't>(mut tokens: &'a [&'t str]) -> &'a [&'t str] {
    while tokens.len() >= 2 && tokens.first() == Some(&"(") && tokens.last() == Some(&")") {
        let mut depth = 0usize;
        let mut wraps_all = true;
        for (i, tok) in tokens.iter().enumerate() {
            match *tok {
                "(" => depth += 1,
                ")" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && i + 1 < tokens.len() {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all && depth == 0 {
            tokens = &tokens[1..tokens.len() - 1];
        } else {
            break;
        }
    }
    tokens
}

/// Extract `NAME` from `(void *) &NAME`, `(const void *) &NAME`, or
/// `(void const *) &NAME` (with optional balanced parentheses around the whole
/// expression or around `&NAME`). Returns `None` for any other token shape.
pub(crate) fn parse_void_cast_address<'a>(argument: &[&'a str]) -> Option<&'a str> {
    let stripped = strip_parens(argument);
    let rest = match stripped {
        ["(", "void", "*", ")", rest @ ..]
        | ["(", "const", "void", "*", ")", rest @ ..]
        | ["(", "void", "const", "*", ")", rest @ ..] => rest,
        _ => return None,
    };
    let inner = strip_parens(rest);
    match inner {
        ["&", name] if is_name(name) => Some(*name),
        _ => None,
    }
}

/// Check whether `argument` is an admitted `(void *)&scalar_local` or
/// `(const void *)&scalar_local` at `position`, returning the scalar local's
/// name (whose scalar facts must be forgotten after the call).
pub(crate) fn admitted_void_cast_scalar_address(
    argument: &[&str],
    position: ActualPosition,
    types: &FunctionTypes,
    holds_identity: &dyn Fn(&str) -> bool,
    protected: &BTreeSet<String>,
) -> Option<String> {
    let name = parse_void_cast_address(argument)?;
    let object_kind = if !types.is_readable() {
        LocalObjectKind::Other
    } else if types.declared_is_scalar(name) {
        LocalObjectKind::Scalar
    } else {
        LocalObjectKind::Other
    };
    let outcome = admit_void_cast_scalar_address(VoidCastScalarAddressInput {
        position,
        types_readable: types.is_readable(),
        object_kind,
        holds_identity: holds_identity(name),
        protected: protected.contains(name),
    });
    matches!(outcome, VoidCastScalarAddressOutcome::AdmitAndForgetScalar).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::decision_vectors;

    fn parse_actual_position(name: &str) -> ActualPosition {
        match name {
            "borrowed" => ActualPosition::Borrowed,
            "variadicDataTail" => ActualPosition::VariadicDataTail,
            "custody" => ActualPosition::Custody,
            other => panic!("unknown ActualPosition `{other}`"),
        }
    }

    fn parse_pointer_actual_kind(name: &str) -> PointerActualKind {
        match name {
            "memberRead" => PointerActualKind::MemberRead,
            "decayedScalarArray" => PointerActualKind::DecayedScalarArray,
            "otherAddress" => PointerActualKind::OtherAddress,
            other => panic!("unknown PointerActualKind `{other}`"),
        }
    }

    fn parse_local_object_kind(name: &str) -> LocalObjectKind {
        match name {
            "scalar" => LocalObjectKind::Scalar,
            "pointer" => LocalObjectKind::Pointer,
            "record" => LocalObjectKind::Record,
            "union_" => LocalObjectKind::Union,
            "array" => LocalObjectKind::Array,
            "other" => LocalObjectKind::Other,
            other => panic!("unknown LocalObjectKind `{other}`"),
        }
    }

    fn parse_void_cast_outcome(name: &str) -> VoidCastScalarAddressOutcome {
        match name {
            "admitAndForgetScalar" => VoidCastScalarAddressOutcome::AdmitAndForgetScalar,
            "refuse" => VoidCastScalarAddressOutcome::Refuse,
            other => panic!("unknown VoidCastScalarAddressOutcome `{other}`"),
        }
    }

    fn parse_element_kind(name: &str) -> ElementKind {
        match name {
            "scalar" => ElementKind::Scalar,
            "pointer" => ElementKind::Pointer,
            "record" => ElementKind::Record,
            "other" => ElementKind::Other,
            other => panic!("unknown ElementKind `{other}`"),
        }
    }

    fn parse_index_kind(name: &str) -> IndexKind {
        match name {
            "none" => IndexKind::None,
            "constantScalar" => IndexKind::ConstantScalar,
            "modeledScalar" => IndexKind::ModeledScalar,
            "unmodeled" => IndexKind::Unmodeled,
            other => panic!("unknown IndexKind `{other}`"),
        }
    }

    fn parse_cast_kind(name: &str) -> CastKind {
        match name {
            "none" => CastKind::None,
            "scalarToScalar" => CastKind::ScalarToScalar,
            "pointerOrOther" => CastKind::PointerOrOther,
            other => panic!("unknown CastKind `{other}`"),
        }
    }

    #[test]
    fn decision_vectors_match_legacy_tables() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/borrowed_actual_decay_cast.vectors.json"
        ));
        let mut harness = vf.harness();

        let deferred_actuals = harness.assert_table(
            "deferred_root",
            |row| {
                let input = DeferredRootInput {
                    position: parse_actual_position(row.str("position")),
                    kind: parse_pointer_actual_kind(row.str("kind")),
                    roots_deferred: row.bool("roots_deferred"),
                };
                (input, admit_deferred_root(input))
            },
            |row| {
                let input = DeferredRootInput {
                    position: parse_actual_position(row.str("position")),
                    kind: parse_pointer_actual_kind(row.str("kind")),
                    roots_deferred: row.bool("roots_deferred"),
                };
                (input, row.expected_bool())
            },
        );
        assert_eq!(deferred_actuals.as_slice(), DEFERRED_ROOT_VECTORS);

        let void_cast_actuals = harness.assert_table(
            "void_cast",
            |row| {
                let input = VoidCastScalarAddressInput {
                    position: parse_actual_position(row.str("position")),
                    types_readable: row.bool("types_readable"),
                    object_kind: parse_local_object_kind(row.str("object_kind")),
                    holds_identity: row.bool("holds_identity"),
                    protected: row.bool("protected"),
                };
                (input, admit_void_cast_scalar_address(input))
            },
            |row| {
                let input = VoidCastScalarAddressInput {
                    position: parse_actual_position(row.str("position")),
                    types_readable: row.bool("types_readable"),
                    object_kind: parse_local_object_kind(row.str("object_kind")),
                    holds_identity: row.bool("holds_identity"),
                    protected: row.bool("protected"),
                };
                (input, parse_void_cast_outcome(row.expected_str()))
            },
        );
        assert_eq!(void_cast_actuals.as_slice(), VOID_CAST_VECTORS);

        let scalar_cast_actuals = harness.assert_table(
            "scalar_cast_element",
            |row| {
                let input = ScalarCastOrElementInput {
                    position: parse_actual_position(row.str("position")),
                    element_kind: parse_element_kind(row.str("element_kind")),
                    index_kind: parse_index_kind(row.str("index_kind")),
                    cast_kind: parse_cast_kind(row.str("cast_kind")),
                    root_valid: row.bool("root_valid"),
                };
                (input, admit_scalar_cast_or_element(input))
            },
            |row| {
                let input = ScalarCastOrElementInput {
                    position: parse_actual_position(row.str("position")),
                    element_kind: parse_element_kind(row.str("element_kind")),
                    index_kind: parse_index_kind(row.str("index_kind")),
                    cast_kind: parse_cast_kind(row.str("cast_kind")),
                    root_valid: row.bool("root_valid"),
                };
                (input, row.expected_bool())
            },
        );
        assert_eq!(scalar_cast_actuals.as_slice(), SCALAR_CAST_ELEMENT_VECTORS);

        harness.finish();
    }

    #[test]
    fn deferred_root_vectors_hold() {
        for &(input, expected) in DEFERRED_ROOT_VECTORS {
            assert_eq!(admit_deferred_root(input), expected, "{input:?}");
        }
    }

    #[test]
    fn void_cast_vectors_hold() {
        for &(input, expected) in VOID_CAST_VECTORS {
            assert_eq!(admit_void_cast_scalar_address(input), expected, "{input:?}");
        }
    }

    #[test]
    fn scalar_cast_element_vectors_hold() {
        for &(input, expected) in SCALAR_CAST_ELEMENT_VECTORS {
            assert_eq!(admit_scalar_cast_or_element(input), expected, "{input:?}");
        }
    }

    #[test]
    fn parse_void_cast_address_shapes() {
        assert_eq!(
            parse_void_cast_address(&["(", "void", "*", ")", "&", "val"]),
            Some("val")
        );
        assert_eq!(
            parse_void_cast_address(&["(", "const", "void", "*", ")", "&", "val"]),
            Some("val")
        );
        assert_eq!(
            parse_void_cast_address(&["(", "void", "const", "*", ")", "(", "&", "val", ")"]),
            Some("val")
        );
        assert_eq!(
            parse_void_cast_address(&["(", "(", "void", "*", ")", "&", "val", ")"]),
            Some("val")
        );
        // Refused shapes.
        assert_eq!(parse_void_cast_address(&["&", "val"]), None);
        assert_eq!(
            parse_void_cast_address(&["(", "int", "*", ")", "&", "val"]),
            None
        );
        assert_eq!(
            parse_void_cast_address(&["(", "void", "*", "*", ")", "&", "val"]),
            None
        );
        assert_eq!(
            parse_void_cast_address(&["(", "void", "*", ")", "val"]),
            None
        );
        assert_eq!(
            parse_void_cast_address(&["(", "void", "*", ")", "&", "p", "-", ">", "f"]),
            None
        );
    }
}
