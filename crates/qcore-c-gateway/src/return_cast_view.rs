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

//! Card **CG10-READER-GAPS** (gateway rule 71a): the return position's
//! placement of rule 12h's identity-preserving-view removal.
//!
//! Rule 12i reads a refused `return f(args);` with rule W44's call-argument
//! access, but declines a returned call one of whose actuals hides a place
//! behind an identity-preserving view (rule 15z's guard,
//! `returned_call_hides_a_place`): W44's re-classification is not asked
//! hook H-U0, so `(void *) t` would be read as no place. Rule 12h's H-U removes
//! such views at a statement and has no return placement, so
//! `return print_string_ptr((unsigned char *)item->valuestring, p);` kept the
//! gate's refusal.
//!
//! Rule 71a, asked at rule 12i's placement and only where that guard
//! declines a **whole-call** return, removes every view the guard names
//! (H-U0's set: a byte, typed, punned or qualifier view of a plain name or a
//! member chain over one, at a call actual or a variadic tail, with no
//! `volatile`/`_Atomic` result) and asks rule 12i on the uncast call,
//! unchanged. The uncast call hides no place, because every such view was
//! removed (`QCore.CastSemantics.view_preserves_identity`: the converted
//! value carries the operand's identity, so the callee is handed exactly what
//! it is handed uncast). It is read only when **every** removed view's
//! pointee is `void`, a character type, a builtin scalar or enumeration, a
//! typedef of the unit naming one, or a `struct` spelled with its tag
//! ([`removable_pointee`]); a view to any other pointee (a typedef of a
//! record, a union: `(LZ4_stream_t *)`) keeps rule 15z's refusal, since a
//! union view is rule 10w's to decide and a record typedef cannot be told
//! from a union one by its spelling. While the uncast call is read, W44's
//! typed actual reader matches an uncast actual to the operand of the cast
//! Clang read there ([`through_view`]), so a typed base the lexical reader
//! does not resolve is still read with every W44 premise. Everything else
//! (a scalar call inside an expression, a call with no unique Clang node, a
//! view left in place) keeps the refusal byte for byte.

use std::cell::Cell;

use serde_json::Value;

use crate::cast_semantics::{ConversionClass, Pointee, TypeClass, type_class};
use crate::typed_c_ast::{children, kind};

thread_local! {
    static TRANSPARENT: Cell<bool> = const { Cell::new(false) };
}

/// Card UNIT-CFG-BUILD-REUSE: whether no uncast call is being read.
pub(crate) fn idle() -> bool {
    !TRANSPARENT.with(Cell::get)
}

/// While alive, W44's typed actual reader matches an uncast actual to its
/// cast's operand ([`through_view`]).
pub(crate) struct Transparent(bool);

impl Transparent {
    pub(crate) fn enter() -> Self {
        Self(TRANSPARENT.with(|flag| flag.replace(true)))
    }
}

impl Drop for Transparent {
    fn drop(&mut self) {
        TRANSPARENT.with(|flag| flag.set(self.0));
    }
}

/// What a removed view points at, for [`removable_pointee`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewPointee {
    /// `void` or a character type.
    Byte,
    /// A builtin scalar, an enumeration, or a typedef of the unit naming one.
    Scalar,
    /// `struct TAG`.
    TaggedStruct,
    /// Anything else: a union, a typedef of a record, a function, unread.
    Other,
}

/// The pointee class of a view's result type `to`; `scalar_typedef` answers
/// whether a name is one typedef of the unit naming a scalar.
pub(crate) fn view_pointee(to: &str, scalar_typedef: &dyn Fn(&str) -> bool) -> ViewPointee {
    let (TypeClass::Pointer(pointee), _) = type_class(to) else {
        return ViewPointee::Other;
    };
    match pointee {
        Pointee::Void | Pointee::Character(_) => ViewPointee::Byte,
        Pointee::Function => ViewPointee::Other,
        Pointee::Object(key) => {
            let words = key.split_whitespace().collect::<Vec<_>>();
            match words.as_slice() {
                ["union", ..] => ViewPointee::Other,
                ["struct", tag] if crate::typed_field_access::is_name(tag) => {
                    ViewPointee::TaggedStruct
                }
                [name] if scalar_typedef(name) => ViewPointee::Scalar,
                _ if type_class(&key).0 == TypeClass::Scalar => ViewPointee::Scalar,
                _ => ViewPointee::Other,
            }
        }
    }
}

/// Rule 71a's decision on the table's terms (`RETURN_VIEW_VECTORS`,
/// `QCore.ReturnCastView.readUncast`): the return a whole call, every view
/// the guard names removable by its pointee, and at least one view.
pub(crate) fn read_uncast(whole_call: bool, views: &[ViewPointee]) -> bool {
    whole_call && !views.is_empty() && views.iter().all(|view| removable_pointee(*view))
}

/// A view whose pointee is not [`ViewPointee::Other`] is removed.
pub(crate) fn removable_pointee(view: ViewPointee) -> bool {
    view != ViewPointee::Other
}

/// `(whole call, views, read)`: the vectors `QCore.ReturnCastView` restates.
#[cfg(test)]
pub(crate) const RETURN_VIEW_VECTORS: &[(bool, &[ViewPointee], bool)] = &[
    (true, &[ViewPointee::Byte], true),
    (true, &[ViewPointee::Scalar], true),
    (true, &[ViewPointee::TaggedStruct], true),
    (true, &[ViewPointee::Byte, ViewPointee::Byte], true),
    (true, &[ViewPointee::Other], false),
    (true, &[ViewPointee::Byte, ViewPointee::Other], false),
    (false, &[ViewPointee::Byte], false),
    (true, &[], false),
];

/// Card CG10-UNCAST-VIEW-CONST-TYPEDEF-BASE (amending rule 71a): whether an
/// outer `ImplicitCastExpr` wrapping a call actual's explicit view cast
/// (for example `unsigned char *` -> `void *` or `unsigned char *` ->
/// `const unsigned char *`) may be peeled by [`through_view`] before matching
/// the `CStyleCastExpr`.
///
/// Admits only identity-preserving, non-punned object-pointer conversions
/// (`ByteView`, `TypedView`, `Qualifier`) with neither `volatile` nor
/// `_Atomic` pointee on either side. Bound to
/// `QCore.ReturnCastView.peelsImplicitViewWrapper` via
/// [`IMPLICIT_VIEW_WRAPPER_VECTORS`].
pub(crate) fn peels_implicit_view_wrapper(class: ConversionClass, qualified_pointee: bool) -> bool {
    !qualified_pointee
        && matches!(
            class,
            ConversionClass::ByteView | ConversionClass::TypedView | ConversionClass::Qualifier
        )
}

/// `(class, qualified_pointee, peeled)`: vectors restated in
/// `QCore.ReturnCastView.implicitViewWrapperVectors`.
#[cfg(test)]
pub(crate) const IMPLICIT_VIEW_WRAPPER_VECTORS: &[(ConversionClass, bool, bool)] = &[
    (ConversionClass::ByteView, false, true),
    (ConversionClass::TypedView, false, true),
    (ConversionClass::Qualifier, false, true),
    (ConversionClass::ByteView, true, false),
    (ConversionClass::TypedView, true, false),
    (ConversionClass::Qualifier, true, false),
    (ConversionClass::PunnedView, false, false),
    (ConversionClass::FunctionPointer, false, false),
    (ConversionClass::FunctionObject, false, false),
    (ConversionClass::PointerToInteger, false, false),
    (ConversionClass::IntegerToPointer, false, false),
    (ConversionClass::NullPointer, false, false),
    (ConversionClass::NullTest, false, false),
    (ConversionClass::Scalar, false, false),
    (ConversionClass::Atomic, false, false),
    (ConversionClass::AddressSpace, false, false),
    (ConversionClass::Discard, false, false),
    (ConversionClass::ArrayDecay, false, false),
    (ConversionClass::FunctionDecay, false, false),
    (ConversionClass::Unlisted, false, false),
];

fn node_qualified_pointee(node: &Value) -> Option<bool> {
    let to = crate::typed_access_path::qual(node)?;
    let from = crate::typed_access_path::qual(children(node).first()?)?;
    let (_, to_q) = type_class(to);
    let (_, from_q) = type_class(from);
    Some(to_q.volatile || to_q.atomic || from_q.volatile || from_q.atomic)
}

/// W44's typed actual matcher, while [`Transparent`] is alive: the operand
/// of the identity-preserving explicit cast `actual` (through admitted outer
/// identity-preserving implicit view wrappers and inner parentheses) when its
/// tokens are exactly `texts`; `None` otherwise and always when no rule-71a
/// reading is being asked.
pub(crate) fn through_view<'a>(
    mut actual: &'a Value,
    texts: &[&str],
    tokens: &dyn Fn(&Value) -> Option<Vec<String>>,
) -> Option<&'a Value> {
    if !TRANSPARENT.with(Cell::get) {
        return None;
    }
    while kind(actual) == "ImplicitCastExpr" {
        let class = crate::cast_semantics::classify_node(actual)?;
        let qualified = node_qualified_pointee(actual)?;
        if !peels_implicit_view_wrapper(class, qualified) {
            return None;
        }
        actual = children(actual).first()?;
    }
    if kind(actual) != "CStyleCastExpr" {
        return None;
    }
    if !crate::cast_semantics::classify_node(actual)?.preserves_identity() {
        return None;
    }
    let mut operand = children(actual).first()?;
    loop {
        if tokens(operand).is_some_and(|found| found == texts) {
            return Some(operand);
        }
        if kind(operand) != "ParenExpr" {
            return None;
        }
        operand = children(operand).first()?;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        IMPLICIT_VIEW_WRAPPER_VECTORS, RETURN_VIEW_VECTORS, Transparent, ViewPointee,
        peels_implicit_view_wrapper, read_uncast, through_view, view_pointee,
    };

    #[test]
    fn rule_71a_decision_vectors_hold() {
        for (whole, views, expected) in RETURN_VIEW_VECTORS {
            assert_eq!(read_uncast(*whole, views), *expected, "{whole} {views:?}");
        }
    }

    #[test]
    fn rule_71a_implicit_view_wrapper_vectors_hold() {
        for (class, qualified, expected) in IMPLICIT_VIEW_WRAPPER_VECTORS {
            assert_eq!(
                peels_implicit_view_wrapper(*class, *qualified),
                *expected,
                "{class:?} qualified={qualified}"
            );
        }
    }

    #[test]
    fn rule_71a_through_view_peels_admitted_implicit_wrapper_and_refuses_others() {
        let member = json!({
            "kind": "MemberExpr",
            "type": { "qualType": "char *" },
            "name": "valuestring"
        });
        let cstyle = json!({
            "kind": "CStyleCastExpr",
            "castKind": "BitCast",
            "type": { "qualType": "unsigned char *" },
            "inner": [member.clone()]
        });
        let implicit_void = json!({
            "kind": "ImplicitCastExpr",
            "castKind": "BitCast",
            "type": { "qualType": "void *" },
            "inner": [cstyle.clone()]
        });
        let implicit_const = json!({
            "kind": "ImplicitCastExpr",
            "castKind": "NoOp",
            "type": { "qualType": "const unsigned char *" },
            "inner": [cstyle.clone()]
        });
        let implicit_volatile = json!({
            "kind": "ImplicitCastExpr",
            "castKind": "BitCast",
            "type": { "qualType": "volatile void *" },
            "inner": [cstyle.clone()]
        });
        let implicit_ptr_to_int = json!({
            "kind": "ImplicitCastExpr",
            "castKind": "PointerToIntegral",
            "type": { "qualType": "int" },
            "inner": [cstyle]
        });
        let tokens = |node: &serde_json::Value| {
            (node["kind"].as_str() == Some("MemberExpr"))
                .then(|| vec!["item".to_owned(), "->".to_owned(), "valuestring".to_owned()])
        };
        let wanted = ["item", "->", "valuestring"];
        // Outside Transparent, always None.
        assert!(through_view(&implicit_void, &wanted, &tokens).is_none());
        let _guard = Transparent::enter();
        assert_eq!(
            through_view(&implicit_void, &wanted, &tokens),
            Some(&implicit_void["inner"][0]["inner"][0])
        );
        assert_eq!(
            through_view(&implicit_const, &wanted, &tokens),
            Some(&implicit_const["inner"][0]["inner"][0])
        );
        assert!(through_view(&implicit_volatile, &wanted, &tokens).is_none());
        assert!(through_view(&implicit_ptr_to_int, &wanted, &tokens).is_none());
    }

    #[test]
    fn rule_71a_reads_each_pointee_by_its_type() {
        let scalar = |name: &str| name == "pb_byte_t";
        for (to, expected) in [
            ("unsigned char *", ViewPointee::Byte),
            ("const char *", ViewPointee::Byte),
            ("void *", ViewPointee::Byte),
            ("_Bool *", ViewPointee::Scalar),
            ("const pb_byte_t *", ViewPointee::Scalar),
            ("struct item *", ViewPointee::TaggedStruct),
            ("LZ4_stream_t *", ViewPointee::Other),
            ("union LZ4_stream_u *", ViewPointee::Other),
            ("int (*)(void)", ViewPointee::Other),
            ("int", ViewPointee::Other),
        ] {
            assert_eq!(view_pointee(to, &scalar), expected, "{to}");
        }
    }
}
