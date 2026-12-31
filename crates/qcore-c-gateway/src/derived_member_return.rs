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

//! Card **R135-3** (gateway rule **119**): derived pointer-member, decayed
//! fixed-size scalar array-member, and `&local->field` returns on the
//! derived-return CFG (`build_derived_return_cfg`, `admit_derived_returns`).
//!
//! # Soundness contract
//!
//! * **Ordinary CFGs unchanged.** This route is consulted only when
//!   `admit_derived_returns == true` (inside `build_derived_return_cfg`), never
//!   on ordinary CFGs.
//! * **Confirmed non-union pointer/array-decay shapes only.** Every admitted
//!   return expression is confirmed against the Clang AST (`StatementIndex`):
//!   - `base->field` (`Member1`): `isArrow == true`, non-union base pointer,
//!     and `field` has either a non-union pointer type or a fixed-size scalar
//!     array type decaying via `ArrayToPointerDecay` to a pointer.
//!   - `base->field1->field2` (`Member2`): two `isArrow == true` non-union
//!     member hops, intermediate pointer, final pointer or decayed fixed-size
//!     scalar array.
//!   - `&base->field` (`AddressOfMember`): `UnaryOperator("&")` over an
//!     `isArrow == true` non-union member of `base`. `&stack_local.field` has
//!     `isArrow == false` and is refused both syntactically and by the AST.
//!   - `&base->field[index]` (`AddressOfIndexedMember`, card
//!     `AG3-RETURN-MEMBER-ADDRESS-DERIVED`): `UnaryOperator("&")` over an
//!     `ArraySubscriptExpr` whose base is an `isArrow == true` non-union member
//!     of `base` and whose index is a pure integer identifier or bare decimal
//!     literal (never a call, increment, assignment, volatile/atomic, or
//!     pointer expression). `&stack_local.field[i]` has `isArrow == false` and
//!     is refused both syntactically and by the AST.
//!   - `base->field + K` (`MemberOffset`, card FQ-67): `BinaryOperator("+")`
//!     whose left operand is exactly the `Member1` shape and whose right
//!     operand is an `IntegerLiteral` spelled as a bare decimal. Pointer
//!     arithmetic moves within the object `Member1` names and takes no custody,
//!     so it classifies and publishes exactly as `Member1`.
//! * **Name-only derived-base flow invariant.** A binding resolves as a clean
//!   derived base only when:
//!   - `!state.unmodeled && !state.widened`;
//!   - `!pointer.unknown && pointer.targets.len() == 1`;
//!   - the sole target `site` is in `derived_bases` AND **not** in
//!     `state.resources` (never a tracked local allocation or tracked formal);
//!   - `site` has no nullable, unresolved-effect, or field-link entry, and the
//!     variable is not invalidated;
//!   - `pointer.derivation` is `Identity` or `Derived { extent: Borrowed, .. }`;
//!   - for `AddressOfMember` and `AddressOfIndexedMember`,
//!     `!pointer.may_be_null` is additionally required (the local/formal must
//!     be guarded non-null).
//! * **Single-formal, `Derived(Borrowed, nullable)` publication.** `select_base`
//!   and `infer_for_base` in `legacy_derived_summary.rs` enforce that every
//!   non-NULL exit traces to the same single formal `F`, zero unescaped local
//!   allocations exist, and the published contract has
//!   `ResourceReturnMode::Derived { parameter: F, extent: Borrowed, nullable: true }`
//!   (never `Owned`), so callers attempting to free the result are refused.
//!
//! Lean parity: `QCore.DerivedMemberReturn` (`AuditDerivedMemberReturn.lean`).

use std::collections::BTreeSet;

use qcore_schemas::contract::DerivedExtent;
use serde_json::Value;

use super::{
    AbstractPointer, AbstractState, Derivation, LegacyDiagnostic, LegacyDiagnosticKind, Token,
    find_function_body, matching,
};
use crate::typed_access_path::{StatementIndex, is_pointer_type, qual};
use crate::typed_c_ast::{children, kind};

/// Which of rule 119's return shapes a `DerivedMemberReturn` node lowers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DerivedMemberKind {
    /// `base->field` (pointer member or decayed fixed-size scalar array member).
    Member1,
    /// `base->field1->field2` (2-hop pointer member chain).
    Member2,
    /// `&base->field` (address of a member of a non-null derived base).
    AddressOfMember,
    /// Card `AG3-RETURN-MEMBER-ADDRESS-DERIVED`: `&base->field[index]`
    /// (address of an indexed element of a member of a non-null derived base,
    /// with a pure integer identifier or decimal-literal index).
    AddressOfIndexedMember,
    /// Card FQ-67: `base->field + K`, `K` a decimal integer literal (an
    /// interior pointer into what `Member1` names, the same borrowed custody).
    MemberOffset,
}

/// Parsed syntactic shape of a rule-119 candidate return expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedReturnShape {
    pub(crate) base: String,
    pub(crate) field1: String,
    pub(crate) field2: Option<String>,
    pub(crate) index: Option<String>,
    pub(crate) kind: DerivedMemberKind,
}

/// Flow-level classification of a `DerivedMemberReturn` exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    /// Cleanly derived from the name-only formal site `site`.
    Derived(usize),
    /// Any failed premise: tracked allocation, null-joined, unguarded
    /// `&local->field`, widened/unmodeled state, mixed derivation, or unbound.
    Refuse,
}

fn is_ident(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(
            text,
            "return" | "if" | "else" | "while" | "for" | "do" | "switch" | "sizeof" | "NULL"
        )
}

fn strip_outer_parens<'a>(texts: &'a [&'a str]) -> &'a [&'a str] {
    crate::composable_syntax::strip_outer_parens_in(
        texts,
        |tok| *tok,
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .unwrap_or(texts)
}

/// Parse one of rule 119's exact syntactic return shapes.
pub(crate) fn parse_return_shape(texts: &[&str]) -> Option<ParsedReturnShape> {
    let texts = strip_outer_parens(texts);
    match texts {
        [base, "-", ">", field] if is_ident(base) && is_ident(field) => Some(ParsedReturnShape {
            base: (*base).to_owned(),
            field1: (*field).to_owned(),
            field2: None,
            index: None,
            kind: DerivedMemberKind::Member1,
        }),
        [base, "-", ">", f1, "-", ">", f2] if is_ident(base) && is_ident(f1) && is_ident(f2) => {
            Some(ParsedReturnShape {
                base: (*base).to_owned(),
                field1: (*f1).to_owned(),
                field2: Some((*f2).to_owned()),
                index: None,
                kind: DerivedMemberKind::Member2,
            })
        }
        ["&", rest @ ..] => {
            let inner = strip_outer_parens(rest);
            match inner {
                [base, "-", ">", field] if is_ident(base) && is_ident(field) => {
                    Some(ParsedReturnShape {
                        base: (*base).to_owned(),
                        field1: (*field).to_owned(),
                        field2: None,
                        index: None,
                        kind: DerivedMemberKind::AddressOfMember,
                    })
                }
                [base, "-", ">", field, "[", index, "]"]
                    if is_ident(base)
                        && is_ident(field)
                        && (is_ident(index) || is_decimal_literal(index)) =>
                {
                    Some(ParsedReturnShape {
                        base: (*base).to_owned(),
                        field1: (*field).to_owned(),
                        field2: None,
                        index: Some((*index).to_owned()),
                        kind: DerivedMemberKind::AddressOfIndexedMember,
                    })
                }
                _ => None,
            }
        }
        // Card FQ-67: `base->field + K` with `K` a decimal integer literal.
        [base, "-", ">", field, "+", offset]
            if is_ident(base) && is_ident(field) && is_decimal_literal(offset) =>
        {
            Some(ParsedReturnShape {
                base: (*base).to_owned(),
                field1: (*field).to_owned(),
                field2: None,
                index: None,
                kind: DerivedMemberKind::MemberOffset,
            })
        }
        _ => None,
    }
}

/// Card FQ-67: a decimal integer literal without suffix (`0`, `2`, `16`).
fn is_decimal_literal(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Whether `text` is a positive builtin integer type spelling (no floats,
/// pointers, unions, structs, volatile, or atomics). Used to confirm pure
/// subscript index atoms in `AddressOfIndexedMember`.
pub(crate) fn is_integer_type_spelling(text: &str) -> bool {
    let words = text.split_whitespace().collect::<Vec<_>>();
    let mut base = false;
    for word in words {
        match word {
            "const" | "restrict" => {}
            "signed" | "unsigned" | "short" | "long" => base = true,
            "char" | "int" | "_Bool" | "bool" | "__int128" => {
                base = true;
            }
            _ => return false,
        }
    }
    base
}

fn unwrap_index_parens_and_casts(mut node: &Value) -> &Value {
    loop {
        match kind(node) {
            "ParenExpr" => {
                let Some(child) = children(node).first() else {
                    return node;
                };
                node = child;
            }
            "ImplicitCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("LValueToRValue" | "IntegralCast" | "NoOp")
                ) =>
            {
                let Some(child) = children(node).first() else {
                    return node;
                };
                node = child;
            }
            _ => return node,
        }
    }
}

/// Confirm that a subscript index AST node is a pure, side-effect-free integer
/// atom matching `expected` (either a decimal `IntegerLiteral` or a
/// `DeclRefExpr` of builtin non-volatile/non-atomic integer type).
fn index_matches_ast(node: &Value, expected: &str) -> bool {
    let bare = unwrap_index_parens_and_casts(node);
    if !qual(bare).is_some_and(is_integer_type_spelling) {
        return false;
    }
    if is_decimal_literal(expected) {
        kind(bare) == "IntegerLiteral" && bare["value"].as_str() == Some(expected)
    } else {
        kind(bare) == "DeclRefExpr" && bare["referencedDecl"]["name"].as_str() == Some(expected)
    }
}

/// Whether `text` is a positive builtin scalar type spelling (no pointers,
/// unions, structs, volatile, or atomics).
pub(crate) fn is_scalar_type_spelling(text: &str) -> bool {
    let words = text.split_whitespace().collect::<Vec<_>>();
    let mut base = false;
    for word in words {
        match word {
            "const" | "restrict" => {}
            "signed" | "unsigned" | "short" | "long" => base = true,
            "char" | "int" | "float" | "double" | "_Bool" | "bool" | "__int128" => {
                base = true;
            }
            _ => return false,
        }
    }
    base
}

/// Whether `text` is a fixed-size scalar array type spelling such as
/// `char[64]` or `const unsigned char[16]`. Rejects arrays of pointers
/// (`char *[8]`), multi-dimensional arrays, VLAs, and union/struct arrays.
pub(crate) fn is_fixed_scalar_array_type(text: &str) -> bool {
    let trimmed = text.trim();
    let Some(open) = trimmed.find('[') else {
        return false;
    };
    if !trimmed.ends_with(']') {
        return false;
    }
    let elem = trimmed[..open].trim();
    let bound = &trimmed[open + 1..trimmed.len() - 1];
    if bound.is_empty() || !bound.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if elem.contains('[') || elem.contains(']') || elem.contains('*') {
        return false;
    }
    is_scalar_type_spelling(elem)
}

fn unwrap_parens_and_casts(mut node: &Value) -> &Value {
    loop {
        match kind(node) {
            "ParenExpr" => {
                let Some(child) = children(node).first() else {
                    return node;
                };
                node = child;
            }
            "ImplicitCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("LValueToRValue" | "ArrayToPointerDecay" | "NoOp")
                ) =>
            {
                let Some(child) = children(node).first() else {
                    return node;
                };
                node = child;
            }
            _ => return node,
        }
    }
}

fn decl_ref_name(node: &Value) -> Option<&str> {
    let bare = unwrap_parens_and_casts(node);
    (kind(bare) == "DeclRefExpr")
        .then(|| bare["referencedDecl"]["name"].as_str())
        .flatten()
}

fn member_is_non_union_arrow(node: &Value, expected_name: &str) -> bool {
    if kind(node) != "MemberExpr" {
        return false;
    }
    if node["isArrow"].as_bool() != Some(true) {
        return false;
    }
    if node["name"].as_str() != Some(expected_name) {
        return false;
    }
    let Some(base_node) = children(node).first() else {
        return false;
    };
    let Some(base_ty) = qual(base_node) else {
        return false;
    };
    is_pointer_type(base_ty)
}

fn member_returns_pointer_or_scalar_array(node: &Value) -> bool {
    let Some(ty) = qual(node) else {
        return false;
    };
    is_pointer_type(ty) || is_fixed_scalar_array_type(ty)
}

/// Unwrap outer parentheses and representation-preserving implicit casts on a
/// returned pointer expression, including an implicit pointer-to-pointer
/// `BitCast` (card `LOADER-ABI-MODES-REFINEMENT-ORDERING`, e.g. `char *` to
/// `void *` in `ctr_id_get_buf`) when both the cast result and its operand
/// have non-union pointer types. Explicit casts (`CStyleCastExpr`),
/// integer-to-pointer casts (`IntegralToPointer`), and union conversions are
/// never unwrapped.
fn unwrap_return_pointer_casts(mut node: &Value) -> &Value {
    loop {
        match kind(node) {
            "ParenExpr" => {
                let Some(child) = children(node).first() else {
                    return node;
                };
                node = child;
            }
            "ImplicitCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("LValueToRValue" | "ArrayToPointerDecay" | "NoOp")
                ) =>
            {
                let Some(child) = children(node).first() else {
                    return node;
                };
                node = child;
            }
            "ImplicitCastExpr" if node["castKind"].as_str() == Some("BitCast") => {
                let Some(child) = children(node).first() else {
                    return node;
                };
                if qual(node).is_some_and(is_pointer_type)
                    && qual(child).is_some_and(is_pointer_type)
                {
                    node = child;
                } else {
                    return node;
                }
            }
            _ => return node,
        }
    }
}

fn ast_expr_matches_shape(expr: &Value, shape: &ParsedReturnShape) -> bool {
    // The overall returned expression must evaluate to a pointer type (never a
    // scalar return like `return p->count;`).
    let Some(outer_ty) = qual(expr) else {
        return false;
    };
    if !is_pointer_type(outer_ty) {
        return false;
    }
    let inner = unwrap_return_pointer_casts(expr);
    match shape.kind {
        DerivedMemberKind::Member1 => {
            if !member_is_non_union_arrow(inner, &shape.field1)
                || !member_returns_pointer_or_scalar_array(inner)
            {
                return false;
            }
            children(inner)
                .first()
                .and_then(decl_ref_name)
                .is_some_and(|name| name == shape.base)
        }
        DerivedMemberKind::Member2 => {
            let Some(field2) = shape.field2.as_deref() else {
                return false;
            };
            if !member_is_non_union_arrow(inner, field2)
                || !member_returns_pointer_or_scalar_array(inner)
            {
                return false;
            }
            let Some(mid_raw) = children(inner).first() else {
                return false;
            };
            let mid = unwrap_parens_and_casts(mid_raw);
            if !member_is_non_union_arrow(mid, &shape.field1)
                || !qual(mid).is_some_and(is_pointer_type)
            {
                return false;
            }
            children(mid)
                .first()
                .and_then(decl_ref_name)
                .is_some_and(|name| name == shape.base)
        }
        // Card FQ-67: a `BinaryOperator("+")` whose left operand is exactly
        // the `Member1` shape and whose right operand is an integer literal.
        DerivedMemberKind::MemberOffset => {
            if kind(inner) != "BinaryOperator" || inner["opcode"].as_str() != Some("+") {
                return false;
            }
            let [left, right] = children(inner) else {
                return false;
            };
            if kind(unwrap_parens_and_casts(right)) != "IntegerLiteral" {
                return false;
            }
            let member = unwrap_parens_and_casts(left);
            if !member_is_non_union_arrow(member, &shape.field1)
                || !member_returns_pointer_or_scalar_array(member)
            {
                return false;
            }
            children(member)
                .first()
                .and_then(decl_ref_name)
                .is_some_and(|name| name == shape.base)
        }
        DerivedMemberKind::AddressOfMember => {
            if kind(inner) != "UnaryOperator" || inner["opcode"].as_str() != Some("&") {
                return false;
            }
            let Some(op_raw) = children(inner).first() else {
                return false;
            };
            let op = unwrap_parens_and_casts(op_raw);
            if !member_is_non_union_arrow(op, &shape.field1) {
                return false;
            }
            children(op)
                .first()
                .and_then(decl_ref_name)
                .is_some_and(|name| name == shape.base)
        }
        DerivedMemberKind::AddressOfIndexedMember => {
            let Some(expected_index) = shape.index.as_deref() else {
                return false;
            };
            if kind(inner) != "UnaryOperator" || inner["opcode"].as_str() != Some("&") {
                return false;
            }
            let Some(op_raw) = children(inner).first() else {
                return false;
            };
            let op = unwrap_parens_and_casts(op_raw);
            if kind(op) != "ArraySubscriptExpr" {
                return false;
            }
            let [lhs_raw, rhs_raw] = children(op) else {
                return false;
            };
            let member = unwrap_parens_and_casts(lhs_raw);
            if !member_is_non_union_arrow(member, &shape.field1) {
                return false;
            }
            if qual(member).is_some_and(|ty| {
                ty.contains("union ") || ty.contains("volatile") || ty.contains("_Atomic")
            }) {
                return false;
            }
            if !children(member)
                .first()
                .and_then(decl_ref_name)
                .is_some_and(|name| name == shape.base)
            {
                return false;
            }
            index_matches_ast(rhs_raw, expected_index)
        }
    }
}

/// Confirm `shape` against the function's Clang AST (`StatementIndex`) at
/// `line`. Checks every `ReturnStmt` at `line` (including arms of a top-level
/// `ConditionalOperator` desugared by rule 114). Fail-closed when no matching
/// typed AST node is found.
pub(crate) fn confirm_in_ast(
    index: &StatementIndex,
    line: usize,
    shape: &ParsedReturnShape,
) -> bool {
    let mut stack: Vec<&Value> = vec![index.function.as_ref()];
    while let Some(node) = stack.pop() {
        if kind(node) == "ReturnStmt" && index.node_line(node) == Some(line) {
            if let Some(operand) = children(node).first() {
                if ast_expr_matches_shape(operand, shape) {
                    return true;
                }
                // Also support rule 114's desugaring of `return C ? E1 : E2;`.
                let mut cond_stack = vec![unwrap_return_pointer_casts(operand)];
                while let Some(expr) = cond_stack.pop() {
                    if kind(expr) == "ConditionalOperator" {
                        let kids = children(expr);
                        if kids.len() == 3 {
                            if ast_expr_matches_shape(&kids[1], shape)
                                || ast_expr_matches_shape(&kids[2], shape)
                            {
                                return true;
                            }
                            cond_stack.push(unwrap_return_pointer_casts(&kids[1]));
                            cond_stack.push(unwrap_return_pointer_casts(&kids[2]));
                        }
                    }
                }
            }
            continue;
        }
        for child in children(node) {
            stack.push(child);
        }
    }
    false
}

/// Cheap lexical pre-filter for `body_calls_derived_result` and
/// `legacy_summary.rs`: does `function`'s body contain a `return` matching
/// rule 119's shapes (directly or inside a ternary arm) or a `mk_list_foreach`
/// formal-head lookup returning a local?
pub(crate) fn candidate(tokens: &[Token], function: &str) -> bool {
    let Some((start, _)) = find_function_body(tokens, function) else {
        return false;
    };
    let Some(end) = matching(tokens, start, "{", "}") else {
        return false;
    };
    let body = &tokens[start + 1..end];
    let texts = body
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    let has_list_head_iter = texts.windows(7).any(|w| {
        w[0] == "("
            && w[1] == "&"
            && is_ident(w[2])
            && w[3] == "-"
            && w[4] == ">"
            && is_ident(w[5])
            && w[6] == ")"
    }) && texts.windows(3).any(|w| w == ["-", ">", "next"]);
    for (idx, token) in texts.iter().enumerate() {
        if *token != "return" {
            continue;
        }
        let Some(semi_rel) = texts[idx + 1..].iter().position(|t| *t == ";") else {
            continue;
        };
        let expr = &texts[idx + 1..idx + 1 + semi_rel];
        if parse_return_shape(expr).is_some() {
            return true;
        }
        if has_list_head_iter && matches!(strip_outer_parens(expr), [name] if is_ident(name)) {
            return true;
        }
        // Check ternary arms for `return C ? E1 : E2;`.
        if let Some(q) = expr.iter().position(|t| *t == "?")
            && let Some(colon_rel) = expr[q + 1..].iter().position(|t| *t == ":")
        {
            let arm1 = &expr[q + 1..q + 1 + colon_rel];
            let arm2 = &expr[q + 1 + colon_rel + 1..];
            if parse_return_shape(arm1).is_some() || parse_return_shape(arm2).is_some() {
                return true;
            }
        }
    }
    false
}

/// Extract the formal/root identifier `R` from a list-iteration head
/// `["&", R, "-", ">", member]`.
pub(crate) fn list_head_arrow_root(head: &[String]) -> Option<&str> {
    let words = head.iter().map(String::as_str).collect::<Vec<_>>();
    match words.as_slice() {
        ["&", root, "-", ">", member] if is_ident(root) && is_ident(member) => Some(*root),
        _ => None,
    }
}

/// Whether `name` in `state` is a clean name-only derived base (either the
/// seeded formal itself or a `Derived(Borrowed)` local derived from one), with
/// zero tracked resource status, no invalidation, no unresolved effect, and no
/// field links. Returns `(site, pointer)` when clean.
pub(super) fn clean_derived_base<'a>(
    state: &'a AbstractState,
    derived_bases: &BTreeSet<usize>,
    name: &str,
) -> Option<(usize, &'a AbstractPointer)> {
    if state.unmodeled || state.widened || derived_bases.is_empty() {
        return None;
    }
    let pointer = state.pointers.get(name)?;
    if pointer.unknown || pointer.targets.len() != 1 {
        return None;
    }
    let site = *pointer.targets.first()?;
    if !derived_bases.contains(&site) || state.resources.contains_key(&site) {
        return None;
    }
    if state.unresolved_effect_sites.contains(&site)
        || state.invalidated.contains_key(name)
        || state.field_links.contains_key(&site)
    {
        return None;
    }
    let ok_derivation = matches!(
        pointer.derivation,
        Derivation::Identity
            | Derivation::Derived {
                extent: DerivedExtent::Borrowed,
                ..
            }
    );
    ok_derivation.then_some((site, pointer))
}

/// Classify a `DerivedMemberReturn` exit against `state`.
///
/// `null_joined` is `true` when `null_join_route::refuses_premise(state, base)`
/// holds (a reaching path assigned a literal `NULL` to `base` without a guard).
pub(super) fn classify(
    state: &AbstractState,
    base: &str,
    kind: DerivedMemberKind,
    derived_bases: &BTreeSet<usize>,
    null_joined: bool,
) -> Flow {
    let Some((site, pointer)) = clean_derived_base(state, derived_bases, base) else {
        return Flow::Refuse;
    };
    if null_joined {
        return Flow::Refuse;
    }
    match kind {
        DerivedMemberKind::Member1
        | DerivedMemberKind::Member2
        | DerivedMemberKind::MemberOffset => Flow::Derived(site),
        DerivedMemberKind::AddressOfMember | DerivedMemberKind::AddressOfIndexedMember => {
            if pointer.may_be_null {
                Flow::Refuse
            } else {
                Flow::Derived(site)
            }
        }
    }
}

/// Transfer hook for `LegacyInstruction::DerivedMemberReturn`.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    state: &mut AbstractState,
    base: &str,
    kind: DerivedMemberKind,
    derived_bases: &BTreeSet<usize>,
    null_joined: bool,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
    function: &str,
    line: usize,
) {
    if classify(state, base, kind, derived_bases, null_joined) == Flow::Refuse {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::UnknownAlias {
                variable: base.to_owned(),
            },
        });
        state.unmodeled = true;
    }
}

/// Read-only view of `state` for `IndirectScalarAccess` (`frame.is_none()`)
/// when `derived_bases` is non-empty: presents any clean name-only derived base
/// referenced in `bases` or `chains` as an untracked non-null pointer so
/// read-only member checks (e.g. `if (ins->alias)`, `thi = ins->thi;`,
/// `if (chunk->st != NULL)`) resolve identically to an unseeded borrowed formal.
/// Never hides a tracked resource (`!state.resources.contains_key(&site)`).
pub(super) fn read_view(
    state: &AbstractState,
    derived_bases: &BTreeSet<usize>,
    bases: &[String],
    chain_roots: impl Iterator<Item = impl AsRef<str>>,
    refuses_null_premise: impl Fn(&str) -> bool,
) -> Option<AbstractState> {
    if derived_bases.is_empty() || state.unmodeled || state.widened {
        return None;
    }
    let mut to_relax = BTreeSet::new();
    for base in bases {
        if clean_derived_base(state, derived_bases, base).is_some() && !refuses_null_premise(base) {
            to_relax.insert(base.clone());
        }
    }
    for root in chain_roots {
        let root = root.as_ref();
        if clean_derived_base(state, derived_bases, root).is_some() && !refuses_null_premise(root) {
            to_relax.insert(root.to_owned());
        }
    }
    if to_relax.is_empty() {
        return None;
    }
    let mut view = state.clone();
    for name in to_relax {
        if let Some(pointer) = view.pointers.get_mut(&name) {
            pointer.targets.clear();
            pointer.unknown = true;
            pointer.may_be_null = false;
        }
    }
    Some(view)
}

/// Propagate a single clean name-only derived base across a read-only
/// `borrowed_destination` `IndirectScalarAccess` (`thi = ins->thi;`,
/// `chunk = (struct cio_chunk *) input_chunk->chunk;`, or
/// `coll = mk_list_entry(head, ...)` over `&in->collectors`).
pub(super) fn borrowed_member_binding(
    state: &AbstractState,
    derived_bases: &BTreeSet<usize>,
    bases: &[String],
    chain_roots: impl Iterator<Item = impl AsRef<str>>,
) -> Option<AbstractPointer> {
    if derived_bases.is_empty() || state.unmodeled || state.widened {
        return None;
    }
    let mut sites = BTreeSet::new();
    for base in bases {
        let (site, _) = clean_derived_base(state, derived_bases, base)?;
        sites.insert(site);
    }
    for root in chain_roots {
        let (site, _) = clean_derived_base(state, derived_bases, root.as_ref())?;
        sites.insert(site);
    }
    if sites.len() != 1 {
        return None;
    }
    let site = *sites.first()?;
    Some(AbstractPointer {
        targets: BTreeSet::from([site]),
        unknown: false,
        may_be_null: true,
        derivation: Derivation::Derived {
            extent: DerivedExtent::Borrowed,
            nullable: true,
            const_dropped: false,
            stepped: super::Stepped::No,
        },
    })
}

/// When a `Derived(Borrowed)` callee takes a member actual such as
/// `flb_input_name(input_chunk->in)` and `input_chunk->in` is not itself bound
/// in `state`, trace its owner (`input_chunk`) if that owner is a clean
/// name-only derived base.
pub(super) fn member_actual_derived_base(
    state: &AbstractState,
    derived_bases: &BTreeSet<usize>,
    actual: &str,
) -> Option<AbstractPointer> {
    let owner = crate::aggregate_store::place_owner(actual)?;
    let (site, _) = clean_derived_base(state, derived_bases, owner)?;
    Some(AbstractPointer {
        targets: BTreeSet::from([site]),
        unknown: false,
        may_be_null: true,
        derivation: Derivation::Derived {
            extent: DerivedExtent::Borrowed,
            nullable: true,
            const_dropped: false,
            stepped: super::Stepped::No,
        },
    })
}

/// Does a CFG contain a `DerivedMemberReturn` exit node?
#[allow(dead_code)]
pub(crate) fn is_derived_member_return(instruction: &super::LegacyInstruction) -> bool {
    matches!(
        instruction,
        super::LegacyInstruction::DerivedMemberReturn { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_three_admitted_shapes_and_refuses_others() {
        assert_eq!(
            parse_return_shape(&["ins", "-", ">", "alias"]),
            Some(ParsedReturnShape {
                base: "ins".into(),
                field1: "alias".into(),
                field2: None,
                index: None,
                kind: DerivedMemberKind::Member1,
            })
        );
        assert_eq!(
            parse_return_shape(&["ins", "-", ">", "config", "-", ">", "evl"]),
            Some(ParsedReturnShape {
                base: "ins".into(),
                field1: "config".into(),
                field2: Some("evl".into()),
                index: None,
                kind: DerivedMemberKind::Member2,
            })
        );
        assert_eq!(
            parse_return_shape(&["&", "collector", "-", ">", "event"]),
            Some(ParsedReturnShape {
                base: "collector".into(),
                field1: "event".into(),
                field2: None,
                index: None,
                kind: DerivedMemberKind::AddressOfMember,
            })
        );
        // Negative controls: stack-local dot address, 3-hop, call, bare ident.
        assert_eq!(parse_return_shape(&["&", "local", ".", "event"]), None);
        assert_eq!(
            parse_return_shape(&["a", "-", ">", "b", "-", ">", "c", "-", ">", "d"]),
            None
        );
        assert_eq!(
            parse_return_shape(&["&", "a", "-", ">", "b", "-", ">", "c"]),
            None
        );
        assert_eq!(parse_return_shape(&["ins"]), None);
    }

    /// Card `AG3-RETURN-MEMBER-ADDRESS-DERIVED`: `&base->field[index]` for a
    /// pure identifier or decimal-literal index, parenthesised or not, and
    /// nothing wider (no stack-local `.`, no side-effecting index, no nested
    /// subscript, no multi-hop chain, no bare subscript without `&`).
    #[test]
    fn parses_indexed_member_address_and_refuses_others() {
        let var_idx = Some(ParsedReturnShape {
            base: "ctx".into(),
            field1: "workers".into(),
            field2: None,
            index: Some("t".into()),
            kind: DerivedMemberKind::AddressOfIndexedMember,
        });
        assert_eq!(
            parse_return_shape(&["&", "ctx", "-", ">", "workers", "[", "t", "]"]),
            var_idx
        );
        assert_eq!(
            parse_return_shape(&["&", "(", "ctx", "-", ">", "workers", "[", "t", "]", ")"]),
            var_idx
        );
        assert_eq!(
            parse_return_shape(&["(", "&", "ctx", "-", ">", "workers", "[", "t", "]", ")"]),
            var_idx
        );
        assert_eq!(
            parse_return_shape(&["&", "ctx", "-", ">", "workers", "[", "0", "]"]),
            Some(ParsedReturnShape {
                base: "ctx".into(),
                field1: "workers".into(),
                field2: None,
                index: Some("0".into()),
                kind: DerivedMemberKind::AddressOfIndexedMember,
            })
        );
        for refused in [
            &["&", "local", ".", "workers", "[", "t", "]"][..],
            &["&", "ctx", "-", ">", "workers", "[", "t", "+", "+", "]"],
            &["&", "ctx", "-", ">", "workers", "[", "+", "+", "t", "]"],
            &["&", "ctx", "-", ">", "workers", "[", "f", "(", ")", "]"],
            &["&", "ctx", "-", ">", "workers", "[", "t", "+", "1", "]"],
            &["&", "ctx", "-", ">", "workers", "[", "t", "=", "0", "]"],
            &[
                "&", "ctx", "-", ">", "workers", "[", "i", "]", "[", "j", "]",
            ],
            &["&", "ctx", "-", ">", "a", "-", ">", "b", "[", "i", "]"],
            &["ctx", "-", ">", "workers", "[", "t", "]"],
        ] {
            assert_eq!(parse_return_shape(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn integer_index_type_accepts_integers_and_rejects_others() {
        assert!(is_integer_type_spelling("int"));
        assert!(is_integer_type_spelling("unsigned int"));
        assert!(is_integer_type_spelling("unsigned long"));
        assert!(is_integer_type_spelling("unsigned long long"));
        assert!(is_integer_type_spelling("const int"));
        assert!(!is_integer_type_spelling("volatile int"));
        assert!(!is_integer_type_spelling("_Atomic int"));
        assert!(!is_integer_type_spelling("float"));
        assert!(!is_integer_type_spelling("double"));
        assert!(!is_integer_type_spelling("int *"));
        assert!(!is_integer_type_spelling("struct foo"));
    }

    /// Card FQ-67: `base->field + K` for a decimal literal `K`, parenthesised
    /// or not, and nothing wider: no variable, suffixed, negative or
    /// subtracted offset, no offset of a two-hop chain or an address.
    #[test]
    fn parses_a_literal_member_offset_and_refuses_others() {
        let offset = Some(ParsedReturnShape {
            base: "cf".into(),
            field1: "map".into(),
            field2: None,
            index: None,
            kind: DerivedMemberKind::MemberOffset,
        });
        assert_eq!(
            parse_return_shape(&["cf", "-", ">", "map", "+", "2"]),
            offset
        );
        assert_eq!(
            parse_return_shape(&["(", "cf", "-", ">", "map", "+", "2", ")"]),
            offset
        );
        for refused in [
            &["cf", "-", ">", "map", "+", "n"][..],
            &["cf", "-", ">", "map", "+", "2u"],
            &["cf", "-", ">", "map", "-", "2"],
            &["cf", "-", ">", "map", "+", "-", "2"],
            &["2", "+", "cf", "-", ">", "map"],
            &["cf", "-", ">", "a", "-", ">", "b", "+", "2"],
            &["&", "cf", "-", ">", "map", "+", "2"],
            &["cf", "-", ">", "map", "+", "2", "+", "2"],
        ] {
            assert_eq!(parse_return_shape(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn fixed_scalar_array_type_accepts_scalar_arrays_and_rejects_pointer_arrays() {
        assert!(is_fixed_scalar_array_type("char[64]"));
        assert!(is_fixed_scalar_array_type("const unsigned char[16]"));
        assert!(is_fixed_scalar_array_type("int[4]"));
        assert!(!is_fixed_scalar_array_type("char *[64]"));
        assert!(!is_fixed_scalar_array_type("void *[8]"));
        assert!(!is_fixed_scalar_array_type("struct foo[4]"));
        assert!(!is_fixed_scalar_array_type("char[]"));
        assert!(!is_fixed_scalar_array_type("char[4][4]"));
    }
}
