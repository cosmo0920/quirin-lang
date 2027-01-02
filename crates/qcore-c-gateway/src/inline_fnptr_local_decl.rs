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

//! Card **CG22-INLINE-FNPTR-LOCAL-DECLARATION**: a local declared with an
//! inline function-pointer declarator (`void (*f)(void *) = 0;`,
//! `int (*cb)(int);`, `void (*f)(void *) = g;`) is not a call to its leading
//! type keyword (`void`, `int`, `char`, etc.).
//!
//! Without this rule, `find_call` in `legacy_classify.rs` reads `void (` /
//! `int (` as a call to an uncontracted function `'void'` / `'int'`, whereas
//! the typedef'd spelling `cb_t f = g;` does not.
//!
//! A local inline function-pointer declaration is lowered to custody-neutral
//! [`LegacyInstruction::NoOp`] ONLY when:
//! 1. The declarator is a single non-`volatile`, non-`_Atomic`, non-`typedef`
//!    inline function-pointer declarator `SPEC+ ( * QUAL* NAME ) ( PARAMS )`
//!    whose `SPEC+` starts with a C declaration specifier keyword or a known
//!    typedef name (so a call expression like `foo(*p)(x)` never matches), and
//!    `NAME` does not shadow a formal parameter.
//! 2. When Clang AST is present for the statement, the matched node is a
//!    `DeclStmt` containing a single `VarDecl` with a function-pointer type
//!    matching `NAME` (never a `CallExpr` or multi-declarator).
//! 3. Its initializer carries no tracked resource identity:
//!    - uninitialized (`int (*cb)(int);`),
//!    - a C11 null pointer constant (`0`, `NULL`, `nullptr`, `(void *)0`),
//!    - a declared function designator (`g` or `&g`, verified as `FunctionDecl`
//!      in Clang AST or a non-shadowed contracted function in token-only mode),
//!    - a non-`volatile`, non-`_Atomic` function-pointer formal (`fp`, verified
//!      as a function-pointer-typed `ParmVarDecl` in Clang AST).
//!
//! Every other initializer (an uncontracted or contracted call `ext_get_cb()`,
//! a local variable / owned allocation `p`, a cast `(void (*)(void *))p`, a
//! struct member `s->cb`, etc.) refuses fail-closed as `LegacyInstruction::Unknown`
//! with conservative write-set poisoning. Calling `f(...)` later without a
//! resolved contracted candidate still refuses fail-closed.
//!
//! Lean parity: `QCore.InlineFnptrLocalDecl` (`proof/AuditInlineFnptrLocalDecl.lean`).

use serde_json::Value;

use super::{
    DECLARATION_SPECIFIERS, LegacyInstruction, Parser, Token, is_identifier,
    is_null_constant_tokens, strip_parentheses,
};
use crate::typed_c_ast::{children, kind};

/// Parsed inline function-pointer declarator on the LHS of a declaration
/// statement: `SPEC+ ( * QUAL* NAME ) ( PARAMS )`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InlineFnptrDecl<'a> {
    pub(crate) name: &'a str,
    pub(crate) has_keyword_spec: bool,
}

/// Classification of the initializer of a local inline function-pointer
/// declaration, mirroring `QCore.InlineFnptrLocalDecl.InitKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InitKind {
    /// No `= ...` initializer (`int (*cb)(int);`).
    Uninitialized,
    /// C11 null pointer constant (`0`, `NULL`, `nullptr`, `(void *)0`).
    NullConstant,
    /// Reference to a declared function (`g` or `&g`).
    DeclaredFunction,
    /// Reference to a function-pointer formal parameter (`fp`).
    FunctionPointerFormal,
    /// Any other initializer (call, local/owned pointer, cast, member, etc.).
    Unmodeled,
}

/// Decision for one local inline function-pointer declaration, mirroring
/// `QCore.InlineFnptrLocalDecl.Decision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    AdmitNoOp,
    RefuseUnmodeledInit,
}

/// Pure decision function corresponding to `QCore.InlineFnptrLocalDecl.decide`.
pub(crate) const fn decide(init: InitKind) -> Decision {
    match init {
        InitKind::Uninitialized
        | InitKind::NullConstant
        | InitKind::DeclaredFunction
        | InitKind::FunctionPointerFormal => Decision::AdmitNoOp,
        InitKind::Unmodeled => Decision::RefuseUnmodeledInit,
    }
}

/// Parse `lhs` (the tokens before `=`, or the whole statement when there is no
/// `=`) as a single inline function-pointer declarator
/// `SPEC+ ( * QUAL* NAME ) ( PARAMS )`.
pub(crate) fn parse_inline_fnptr_declarator<'a>(
    lhs: &[&'a str],
    is_typedef: impl Fn(&str) -> bool,
) -> Option<InlineFnptrDecl<'a>> {
    if lhs
        .iter()
        .any(|tok| matches!(*tok, "{" | "}" | "[" | "]" | "="))
    {
        return None;
    }
    let open = lhs.iter().position(|tok| *tok == "(")?;
    let specifiers = &lhs[..open];
    if specifiers.is_empty()
        || !specifiers
            .iter()
            .all(|tok| *tok == "*" || is_identifier(tok))
        || !specifiers.iter().any(|tok| is_identifier(tok))
        || specifiers
            .iter()
            .any(|tok| matches!(*tok, "volatile" | "_Atomic" | "typedef"))
    {
        return None;
    }
    let has_keyword_spec = specifiers
        .iter()
        .any(|tok| DECLARATION_SPECIFIERS.contains(tok));
    let has_typedef_spec = !has_keyword_spec && is_typedef(specifiers[0]);
    if !has_keyword_spec && !has_typedef_spec {
        return None;
    }

    // Match `( * QUAL* NAME ) ( PARAMS )`.
    let rest = &lhs[open..];
    if rest.len() < 6 || rest[0] != "(" || rest[1] != "*" {
        return None;
    }
    let mut cursor = 2usize;
    while let Some(&tok) = rest.get(cursor) {
        if matches!(tok, "const" | "restrict" | "__restrict" | "__restrict__") {
            cursor += 1;
        } else {
            break;
        }
    }
    let &name = rest.get(cursor)?;
    if !is_identifier(name)
        || DECLARATION_SPECIFIERS.contains(&name)
        || matches!(name, "NULL" | "nullptr" | "volatile" | "_Atomic")
    {
        return None;
    }
    if rest.get(cursor + 1) != Some(&")") || rest.get(cursor + 2) != Some(&"(") {
        return None;
    }
    let param_tokens = &rest[cursor + 2..];
    if param_tokens.last() != Some(&")") {
        return None;
    }
    let mut depth = 0usize;
    for (index, &tok) in param_tokens.iter().enumerate() {
        match tok {
            "(" => depth += 1,
            ")" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 && index + 1 != param_tokens.len() {
                    return None;
                }
            }
            "{" | "}" | "=" => return None,
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }

    Some(InlineFnptrDecl {
        name,
        has_keyword_spec,
    })
}

fn type_of(node: &Value) -> &str {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or("")
}

/// Whether a Clang type spelling denotes a non-`volatile`, non-`_Atomic`
/// function-pointer type `R (*QUAL*)(P)`.
pub(crate) fn is_function_pointer_type(spelling: &str) -> bool {
    if spelling.contains("volatile") || spelling.contains("_Atomic") {
        return false;
    }
    let Some(open) = spelling.find("(*") else {
        return false;
    };
    let rest = &spelling[open + 2..];
    let Some(close) = rest.find(')') else {
        return false;
    };
    let inner = rest[..close].trim();
    let inner_ok = inner.is_empty()
        || inner
            .split_whitespace()
            .all(|w| matches!(w, "const" | "restrict" | "__restrict" | "__restrict__"));
    inner_ok && rest[close + 1..].trim_start().starts_with('(')
}

fn var_decl_initializer(decl: &Value) -> Option<&Value> {
    if decl["init"].is_null() {
        return None;
    }
    children(decl).last()
}

/// Classify a `VarDecl` initializer expression from Clang AST for an
/// identifier / `&identifier` RHS.
fn classify_ident_init_ast(init: &Value) -> InitKind {
    let mut node = init;
    let mut took_address = false;
    loop {
        match kind(node) {
            "ParenExpr" => {
                let Some(inner) = children(node).first() else {
                    return InitKind::Unmodeled;
                };
                node = inner;
            }
            "ImplicitCastExpr" => {
                if !matches!(
                    node["castKind"].as_str(),
                    Some("FunctionToPointerDecay" | "LValueToRValue" | "NoOp")
                ) {
                    return InitKind::Unmodeled;
                }
                let Some(inner) = children(node).first() else {
                    return InitKind::Unmodeled;
                };
                node = inner;
            }
            "UnaryOperator" if node["opcode"].as_str() == Some("&") && !took_address => {
                took_address = true;
                let Some(inner) = children(node).first() else {
                    return InitKind::Unmodeled;
                };
                node = inner;
            }
            _ => break,
        }
    }
    if kind(node) != "DeclRefExpr" {
        return InitKind::Unmodeled;
    }
    match node["referencedDecl"]["kind"].as_str() {
        Some("FunctionDecl") => InitKind::DeclaredFunction,
        Some("ParmVarDecl") if !took_address && is_function_pointer_type(type_of(node)) => {
            InitKind::FunctionPointerFormal
        }
        _ => InitKind::Unmodeled,
    }
}

impl Parser<'_> {
    /// Card **CG22-INLINE-FNPTR-LOCAL-DECLARATION**: if `tokens` is a local
    /// inline function-pointer declaration, classify it fail-closed (`NoOp` for
    /// custody-neutral initializers, `Unknown` for unmodeled initializers);
    /// return `None` when `tokens` is not an inline function-pointer
    /// declaration.
    pub(super) fn inline_fnptr_local_decl(
        &self,
        tokens: &[Token],
        texts: &[&str],
        assignment: Option<usize>,
    ) -> Option<LegacyInstruction> {
        let lhs = &texts[..assignment.unwrap_or(texts.len())];
        let decl = parse_inline_fnptr_declarator(lhs, |name| self.callee_types.is_type(name))?;
        if self.formal_parameters.contains(decl.name) {
            return None;
        }

        // Consult Clang AST when available to confirm `DeclStmt` + single
        // function-pointer `VarDecl` and to resolve identifier initializers.
        let line = tokens.first().map_or(0, |token| token.line);
        let ast_node = self.typed_positions_index().and_then(|index| {
            index.statement_node(texts, line, &|| {
                crate::typed_place::occurrence(self.tokens, self.typed_place_origin.get(), tokens)
            })
        });

        let var_decl = if let Some(node) = ast_node {
            if kind(node) != "DeclStmt" {
                return None;
            }
            let [var] = children(node) else {
                return None;
            };
            if kind(var) != "VarDecl"
                || var["name"].as_str() != Some(decl.name)
                || !is_function_pointer_type(type_of(var))
            {
                return None;
            }
            Some(var)
        } else if !decl.has_keyword_spec {
            // Without Clang AST confirmation, a typedef-headed prefix stays
            // with the existing classifier.
            return None;
        } else {
            None
        };

        let init_kind = match assignment {
            None => {
                if var_decl.is_some_and(|var| var_decl_initializer(var).is_some()) {
                    InitKind::Unmodeled
                } else {
                    InitKind::Uninitialized
                }
            }
            Some(equal) => {
                let right_tokens = &tokens[equal + 1..];
                let right_texts = &texts[equal + 1..];
                if is_null_constant_tokens(right_tokens) {
                    InitKind::NullConstant
                } else {
                    let stripped = strip_parentheses(right_texts);
                    let ident_shape = match stripped {
                        [ident] | ["&", ident]
                            if is_identifier(ident) && !DECLARATION_SPECIFIERS.contains(ident) =>
                        {
                            Some(*ident)
                        }
                        _ => None,
                    };
                    match (ident_shape, var_decl.and_then(var_decl_initializer)) {
                        (Some(_), Some(init_ast)) => classify_ident_init_ast(init_ast),
                        (Some(ident), None)
                            if self.typed_types.is_readable()
                                && !self.formal_parameters.contains(ident)
                                && self.typed_types.declared_type(ident).is_none()
                                && self.contracts.contract(ident).is_some() =>
                        {
                            InitKind::DeclaredFunction
                        }
                        _ => InitKind::Unmodeled,
                    }
                }
            }
        };

        match decide(init_kind) {
            Decision::AdmitNoOp => Some(LegacyInstruction::NoOp),
            Decision::RefuseUnmodeledInit => Some(LegacyInstruction::Unknown {
                description:
                    "inline function-pointer local declaration has an unmodeled initializer".into(),
                writes: self.refused_writes(texts),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_inline_fnptr_declarators_and_rejects_calls() {
        let no_typedef = |_: &str| false;
        assert_eq!(
            parse_inline_fnptr_declarator(
                &["void", "(", "*", "f", ")", "(", "void", "*", ")"],
                no_typedef
            ),
            Some(InlineFnptrDecl {
                name: "f",
                has_keyword_spec: true,
            })
        );
        assert_eq!(
            parse_inline_fnptr_declarator(
                &["int", "(", "*", "cb", ")", "(", "int", ")"],
                no_typedef
            ),
            Some(InlineFnptrDecl {
                name: "cb",
                has_keyword_spec: true,
            })
        );
        assert_eq!(
            parse_inline_fnptr_declarator(
                &[
                    "const", "char", "*", "(", "*", "const", "fn", ")", "(", "int", ",", "...", ")"
                ],
                no_typedef
            ),
            Some(InlineFnptrDecl {
                name: "fn",
                has_keyword_spec: true,
            })
        );
        // Call expression `foo(*p)(x)` is NOT a declarator.
        assert_eq!(
            parse_inline_fnptr_declarator(&["foo", "(", "*", "p", ")", "(", "x", ")"], no_typedef),
            None
        );
        // `volatile` and `_Atomic` are rejected fail-closed.
        assert_eq!(
            parse_inline_fnptr_declarator(
                &["void", "(", "*", "volatile", "f", ")", "(", "void", ")"],
                no_typedef
            ),
            None
        );
        assert_eq!(
            parse_inline_fnptr_declarator(
                &["_Atomic", "void", "(", "*", "f", ")", "(", "void", ")"],
                no_typedef
            ),
            None
        );
    }

    #[test]
    fn function_pointer_type_predicate_matches_only_clean_fnptrs() {
        assert!(is_function_pointer_type("void (*)(void *)"));
        assert!(is_function_pointer_type("void (*const)(void *)"));
        assert!(is_function_pointer_type("int (*)(int, ...)"));
        assert!(!is_function_pointer_type("void *"));
        assert!(!is_function_pointer_type("void (**)(void *)"));
        assert!(!is_function_pointer_type("void (*volatile)(void *)"));
        assert!(!is_function_pointer_type("int (*)[4]"));
    }
}
