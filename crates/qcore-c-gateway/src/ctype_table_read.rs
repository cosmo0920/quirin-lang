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

//! Card **K7-CTYPE-TABLE-READS**: read-only glibc `<ctype.h>` locale-table
//! classification observations (`(*__ctype_b_loc())[expr]`,
//! `(*__ctype_tolower_loc())[expr]`, `(*__ctype_toupper_loc())[expr]`).
//!
//! On glibc Linux, `<ctype.h>` macros (`isspace`, `isblank`, `isprint`,
//! `isdigit`, `tolower`, `toupper`, etc.) expand to an indexed read through a
//! zero-argument external accessor returning a pointer to a pointer to a
//! `const` integer table:
//!
//! - `extern const unsigned short int **__ctype_b_loc (void);`
//! - `extern const __int32_t **__ctype_tolower_loc (void);`
//! - `extern const __int32_t **__ctype_toupper_loc (void);`
//!
//! Reading an element of that `const` table is a custody-neutral scalar
//! observation: the accessor takes no arguments, returns a pointer to static
//! thread-locale table storage (no allocation, no caller custody), and the
//! subscript produces a scalar integer. The index expression `expr` is read
//! recursively by [`crate::typed_access_path::Reader::expression`], so every
//! pointer dereference inside `expr` (for example `(*__ctype_b_loc())[(unsigned
//! char)*p]`) keeps its full liveness and non-null obligation, and any
//! uncontracted call or unsupported construct inside `expr` keeps its refusal.
//!
//! Strict fail-closed boundaries (mirrored in `QCore.CtypeTableRead`):
//! - Only read-only scalar subscript positions (`Position::ScalarRead`) are
//!   admitted; stores (`(*__ctype_b_loc())[c] = ...`), address-of
//!   (`&(*__ctype_b_loc())[c]`), and pointer reads/escapes (`const unsigned
//!   short **p = __ctype_b_loc();`, `const unsigned short *t = *__ctype_b_loc();`)
//!   stay refused.
//! - A translation unit that defines a local body for any of these names is
//!   refused (`external == false`).
//! - Non-`const`, `volatile`, `_Atomic`, wrong-arity, unprototyped, or
//!   wrong-pointee declarations are refused.
//!
//! Faithful Clang AST extraction and Rust/Lean correspondence remain trust
//! boundary 28 premises.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::legacy_c::Token;
use crate::typed_access_path::{is_scalar, qual};
use crate::typed_c_ast::{children, kind};

/// Classification of the callee name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccessorKind {
    CtypeB,
    CtypeTolower,
    CtypeToupper,
    Other,
}

/// The position in which the table expression appears.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Position {
    ScalarRead,
    #[cfg(test)]
    Store,
    #[cfg(test)]
    Address,
    #[cfg(test)]
    PointerRead,
}

/// Whether `name` is one of the three glibc `<ctype.h>` table accessors.
pub(crate) fn is_accessor_name(name: &str) -> bool {
    classify_accessor(name) != AccessorKind::Other
}

/// Map a callee identifier to its [`AccessorKind`].
pub(crate) fn classify_accessor(name: &str) -> AccessorKind {
    match name {
        "__ctype_b_loc" => AccessorKind::CtypeB,
        "__ctype_tolower_loc" => AccessorKind::CtypeTolower,
        "__ctype_toupper_loc" => AccessorKind::CtypeToupper,
        _ => AccessorKind::Other,
    }
}

/// Fast lexical pre-filter: whether `tokens` contains a call-shaped mention of
/// any `<ctype.h>` table accessor (`NAME (`). Used only to decide whether to
/// consult the Clang-typed reader on an already-refused position.
pub(crate) fn mentions_accessor(tokens: &[Token]) -> bool {
    tokens
        .windows(2)
        .any(|pair| is_accessor_name(&pair[0].text) && pair[1].text == "(")
}

/// The pure admission predicate mirrored by `QCore.CtypeTableRead.eligible`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn eligible(
    accessor: AccessorKind,
    external: bool,
    zero_arg_proto: bool,
    zero_actuals: bool,
    const_table_ptr: bool,
    position: Position,
    scalar_element: bool,
    scalar_index: bool,
) -> bool {
    accessor != AccessorKind::Other
        && external
        && zero_arg_proto
        && zero_actuals
        && const_table_ptr
        && position == Position::ScalarRead
        && scalar_element
        && scalar_index
}

/// Whether `call_ty` is a non-`volatile`, non-`_Atomic`, 2-level pointer to a
/// `const`-qualified pointee and `elem_ty` (the desugared `ArraySubscriptExpr`
/// element type) matches `accessor`:
/// - `CtypeB`: `const unsigned short` (or `const unsigned short int`)
/// - `CtypeTolower` / `CtypeToupper`: `const int` (or `const signed int`)
pub(crate) fn is_const_table_pointer(accessor: AccessorKind, call_ty: &str, elem_ty: &str) -> bool {
    if call_ty.contains("volatile")
        || call_ty.contains("_Atomic")
        || call_ty.contains("union ")
        || call_ty.contains("struct ")
        || call_ty.contains('(')
        || call_ty.contains('[')
        || elem_ty.contains("volatile")
        || elem_ty.contains("_Atomic")
        || elem_ty.contains('*')
        || elem_ty.contains('(')
        || elem_ty.contains('[')
    {
        return false;
    }
    let parts = call_ty.split('*').collect::<Vec<_>>();
    let [pointee, mid, outer] = parts.as_slice() else {
        return false;
    };
    let ok_qualifiers = |s: &str| {
        s.split_whitespace()
            .all(|word| matches!(word, "const" | "restrict"))
    };
    if !ok_qualifiers(mid) || !ok_qualifiers(outer) {
        return false;
    }
    if !pointee.split_whitespace().any(|word| word == "const") {
        return false;
    }
    let mut elem_const = false;
    let mut base = Vec::new();
    for word in elem_ty.split_whitespace() {
        match word {
            "const" => elem_const = true,
            "restrict" => {}
            other => base.push(other),
        }
    }
    if !elem_const {
        return false;
    }
    match accessor {
        AccessorKind::CtypeB => matches!(
            base.as_slice(),
            ["unsigned", "short"]
                | ["unsigned", "short", "int"]
                | ["short", "unsigned"]
                | ["short", "unsigned", "int"]
        ),
        AccessorKind::CtypeTolower | AccessorKind::CtypeToupper => {
            matches!(base.as_slice(), ["int"] | ["signed", "int"] | ["signed"])
        }
        AccessorKind::Other => false,
    }
}

fn is_zero_arg_proto(decl_type: &str) -> bool {
    decl_type.trim_end().ends_with("(void)")
}

fn is_unqualified_scalar(node: &Value) -> bool {
    is_scalar(node)
        && qual(node).is_some_and(|ty| !ty.contains("volatile") && !ty.contains("_Atomic"))
}

fn strip_deref_base(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => node = children(node).first()?,
            "ImplicitCastExpr"
                if matches!(node["castKind"].as_str(), Some("LValueToRValue" | "NoOp")) =>
            {
                node = children(node).first()?;
            }
            _ => return Some(node),
        }
    }
}

fn strip_parens(mut node: &Value) -> Option<&Value> {
    while kind(node) == "ParenExpr" {
        node = children(node).first()?;
    }
    Some(node)
}

fn strip_callee(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => node = children(node).first()?,
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("FunctionToPointerDecay") => {
                node = children(node).first()?;
            }
            _ => return Some(node),
        }
    }
}

/// Inspect an `ArraySubscriptExpr` node in a read-only expression position.
/// Returns `Some(index_node)` iff `node` is an eligible read-only
/// `(*__ctype_*_loc())[index]` observation.
pub(crate) fn table_read_index<'a>(
    node: &'a Value,
    locally_defined: &BTreeSet<String>,
) -> Option<&'a Value> {
    table_read_index_inner(node, Some(locally_defined))
}

/// AST-only check used by `value_connective::effect_free` (where the unit's
/// local-definition set is not carried; lowering still runs through
/// [`table_read_index`] with `locally_defined`).
pub(crate) fn effect_free_table_read_index(node: &Value) -> Option<&Value> {
    table_read_index_inner(node, None)
}

fn table_read_index_inner<'a>(
    node: &'a Value,
    locally_defined: Option<&BTreeSet<String>>,
) -> Option<&'a Value> {
    if kind(node) != "ArraySubscriptExpr" {
        return None;
    }
    let [base, index] = children(node) else {
        return None;
    };
    let deref = strip_deref_base(base)?;
    if kind(deref) != "UnaryOperator" || deref["opcode"].as_str() != Some("*") {
        return None;
    }
    let call = strip_parens(children(deref).first()?)?;
    if kind(call) != "CallExpr" {
        return None;
    }
    let call_children = children(call);
    let zero_actuals = call_children.len() == 1;
    let callee = strip_callee(call_children.first()?)?;
    if kind(callee) != "DeclRefExpr" {
        return None;
    }
    let referenced = &callee["referencedDecl"];
    if referenced["kind"].as_str() != Some("FunctionDecl") {
        return None;
    }
    let name = referenced["name"].as_str()?;
    let accessor = classify_accessor(name);
    let external = locally_defined.is_none_or(|defs| !defs.contains(name));
    let decl_type = referenced["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| referenced["type"]["qualType"].as_str())?;
    let zero_arg_proto = is_zero_arg_proto(decl_type);
    let const_table_ptr = qual(call)
        .zip(qual(node))
        .is_some_and(|(call_ty, elem_ty)| is_const_table_pointer(accessor, call_ty, elem_ty));
    let scalar_element = is_unqualified_scalar(node);
    let scalar_index = is_unqualified_scalar(index);
    eligible(
        accessor,
        external,
        zero_arg_proto,
        zero_actuals,
        const_table_ptr,
        Position::ScalarRead,
        scalar_element,
        scalar_index,
    )
    .then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligibility_matches_lean_model() {
        let proof = include_str!("../../../proof/QCore/CtypeTableRead.lean");
        assert!(proof.contains("theorem vectors_match : evaluatedVectors = vectors := by decide"));
        let accessors = [
            AccessorKind::CtypeB,
            AccessorKind::CtypeTolower,
            AccessorKind::CtypeToupper,
            AccessorKind::Other,
        ];
        let positions = [
            Position::ScalarRead,
            Position::Store,
            Position::Address,
            Position::PointerRead,
        ];
        let mut admitted = 0usize;
        for accessor in accessors {
            for pos in positions {
                for bits in 0..64u8 {
                    let external = bits & 32 != 0;
                    let zero_arg_proto = bits & 16 != 0;
                    let zero_actuals = bits & 8 != 0;
                    let const_table_ptr = bits & 4 != 0;
                    let scalar_element = bits & 2 != 0;
                    let scalar_index = bits & 1 != 0;
                    let expected = accessor != AccessorKind::Other
                        && pos == Position::ScalarRead
                        && bits == 63;
                    let actual = eligible(
                        accessor,
                        external,
                        zero_arg_proto,
                        zero_actuals,
                        const_table_ptr,
                        pos,
                        scalar_element,
                        scalar_index,
                    );
                    assert_eq!(actual, expected);
                    if actual {
                        admitted += 1;
                    }
                }
            }
        }
        // Exactly the 3 glibc ctype accessors in ScalarRead with all 6 flags true.
        assert_eq!(admitted, 3);
    }

    #[test]
    fn const_table_pointer_spelling_is_fail_closed() {
        assert!(is_const_table_pointer(
            AccessorKind::CtypeB,
            "const unsigned short **",
            "const unsigned short",
        ));
        assert!(is_const_table_pointer(
            AccessorKind::CtypeB,
            "const unsigned short int **",
            "const unsigned short int",
        ));
        assert!(is_const_table_pointer(
            AccessorKind::CtypeB,
            "const unsigned short *const *",
            "const unsigned short",
        ));
        assert!(is_const_table_pointer(
            AccessorKind::CtypeTolower,
            "const __int32_t **",
            "const int",
        ));
        assert!(is_const_table_pointer(
            AccessorKind::CtypeToupper,
            "const signed int **",
            "const signed int",
        ));
        // Missing const, wrong pointee, wrong pointer depth, volatile/_Atomic: refused.
        assert!(!is_const_table_pointer(
            AccessorKind::CtypeB,
            "unsigned short **",
            "unsigned short",
        ));
        assert!(!is_const_table_pointer(
            AccessorKind::CtypeB,
            "const int **",
            "const int",
        ));
        assert!(!is_const_table_pointer(
            AccessorKind::CtypeTolower,
            "const unsigned short **",
            "const unsigned short",
        ));
        assert!(!is_const_table_pointer(
            AccessorKind::CtypeB,
            "const unsigned short *",
            "const unsigned short",
        ));
        assert!(!is_const_table_pointer(
            AccessorKind::CtypeB,
            "const unsigned short ***",
            "const unsigned short",
        ));
        assert!(!is_const_table_pointer(
            AccessorKind::CtypeB,
            "const volatile unsigned short **",
            "const volatile unsigned short",
        ));
        assert!(!is_const_table_pointer(
            AccessorKind::CtypeB,
            "const _Atomic unsigned short **",
            "const _Atomic unsigned short",
        ));
        assert!(!is_const_table_pointer(
            AccessorKind::Other,
            "const unsigned short **",
            "const unsigned short",
        ));
    }

    #[test]
    fn end_to_end_gateway_cases() {
        use std::collections::BTreeMap;

        use crate::legacy_c::{
            AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
            analyze_unrestricted_c11, check_legacy_safety_certificate,
        };
        use qcore_contract::contract_loader::load_resource_contract_sources;

        if crate::clang_command().is_err() {
            return;
        }
        let contracts = load_resource_contract_sources(&BTreeMap::from([(
            "descriptor_generic.qv".to_owned(),
            include_str!("../tests/fixtures/contracts/descriptor_generic.qv").to_owned(),
        )]))
        .expect("contracts load");
        let decls = "\
            typedef int __int32_t; \
            extern const unsigned short int **__ctype_b_loc(void); \
            extern const __int32_t **__ctype_tolower_loc(void); \
            extern const __int32_t **__ctype_toupper_loc(void); \
            void *k_alloc(__SIZE_TYPE__ size); \
            void k_free(void *p); \
            int ext(int);";
        let run = |source: &str| {
            let result = analyze_unrestricted_c11(
                &C11TranslationUnit {
                    source,
                    ..Default::default()
                },
                "w",
                &contracts,
            )
            .unwrap_or_else(|e| panic!("clang rejected fixture: {e:?}\n{source}"));
            match result {
                UnrestrictedLegacyResult::Safe(cert) => {
                    check_legacy_safety_certificate(&cert).expect("certificate rechecks");
                    assert_eq!(cert.summary.functions["w"].status, AnalysisStatus::Safe);
                    ("Safe", Vec::new())
                }
                UnrestrictedLegacyResult::Unsafe(summary) => {
                    let keys = summary.functions["w"]
                        .diagnostics
                        .iter()
                        .map(|d| format!("{:?}", d.kind))
                        .collect();
                    ("Unsafe", keys)
                }
                UnrestrictedLegacyResult::Unknown { partial, .. } => {
                    let keys = partial
                        .and_then(|s| s.functions.get("w").cloned())
                        .map(|f| {
                            f.diagnostics
                                .iter()
                                .map(|d| match &d.kind {
                                    LegacyDiagnosticKind::Unsupported { description } => {
                                        description.clone()
                                    }
                                    other => format!("{other:?}"),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    ("Unknown", keys)
                }
            }
        };

        // Admitted read-only forms -> Safe
        for body in [
            "int w(int c) { if ((*__ctype_b_loc())[(int)(c)] & (unsigned short int)8192) return 1; return 0; }",
            "int w(const char *p) { while (*p && ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)1)) { p++; } return (int)(unsigned char)*p; }",
            "__SIZE_TYPE__ w(const char *s, __SIZE_TYPE__ len) { while (len > 0 && ((*__ctype_b_loc())[(int)((unsigned char)s[len - 1])] & (unsigned short int)8192)) { len--; } return len; }",
            "int w(const char *p) { int ch = ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)16384) ? (int)(unsigned char)*p : '.'; return ch; }",
            "void w(char *out, const char *in, __SIZE_TYPE__ i) { out[i] = ((*__ctype_b_loc())[(int)((unsigned char)in[i])] & (unsigned short int)16384) ? in[i] : '.'; }",
            "int w(const char *p) { int lo = (*__ctype_tolower_loc())[(int)((unsigned char)*p)]; int hi = (*__ctype_toupper_loc())[(int)((unsigned char)*p)]; return lo + hi; }",
            "int w(const char *p) { return (*__ctype_tolower_loc())[(int)((unsigned char)*p)]; }",
            "int w(void) { char *p = k_alloc(16); if (!p) return 0; int r = ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)8192) != 0; k_free(p); return r; }",
        ] {
            let (status, keys) = run(&format!("{decls} {body}"));
            assert_eq!(status, "Safe", "expected Safe for {body}, got {keys:?}");
        }

        // UAF inside index -> Unsafe
        let uaf = format!(
            "{decls} int w(void) {{ char *p = k_alloc(16); if (!p) return 0; k_free(p); \
             if ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)8192) return 1; return 0; }}"
        );
        let (status, keys) = run(&uaf);
        assert_eq!(status, "Unsafe", "UAF must be Unsafe, got {keys:?}");

        // Unchecked null inside index -> not Safe
        let unchecked = format!(
            "{decls} int w(void) {{ char *p = k_alloc(16); \
             int r = ((*__ctype_b_loc())[(int)((unsigned char)*p)] & (unsigned short int)8192) != 0; \
             if (p) k_free(p); return r; }}"
        );
        let (status, keys) = run(&unchecked);
        assert_ne!(status, "Safe", "unchecked null must not be Safe: {keys:?}");

        // Fail-closed refusals -> Unknown
        for body in [
            "void w(int c) { ((unsigned short *)*__ctype_b_loc())[c] = 0; }",
            "int w(void) { const unsigned short **p = __ctype_b_loc(); return p != 0; }",
            "int w(int c) { const unsigned short *t = *__ctype_b_loc(); return t[c]; }",
            "const unsigned short **w(void) { return __ctype_b_loc(); }",
            "int w(int c) { const unsigned short *p = &(*__ctype_b_loc())[c]; return p != 0; }",
            "int w(int c) { if ((*__ctype_b_loc())[ext(c)] & (unsigned short int)8192) return 1; return 0; }",
        ] {
            let (status, keys) = run(&format!("{decls} {body}"));
            assert_eq!(
                status, "Unknown",
                "expected Unknown for {body}, got {keys:?}"
            );
        }

        // Local definition -> Unknown
        let local_def = "static const unsigned short tbl[1] = {0}; \
            static const unsigned short *ptr = tbl; \
            const unsigned short **__ctype_b_loc(void) { return &ptr; } \
            int w(int c) { if ((*__ctype_b_loc())[c] & 1) return 1; return 0; }";
        let (status, keys) = run(local_def);
        assert_eq!(status, "Unknown", "local def must be Unknown: {keys:?}");
    }
}
