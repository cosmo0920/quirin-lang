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

//! Card **SCALAR-FORMS-NESTED-STEP** (Batch 49, gateway rule 10s extension):
//! a scalar index step (`index++`, `++index`, `index--`, `--index`) nested
//! inside a store or a contracted call actual (`result[index++] = val`,
//! `f(..., idx++)`), lowered as a sequenced `ForgetScalar` piece when the
//! stepped variable is a plain non-volatile non-custody automatic scalar local
//! (not a formal, not address-taken, not modified twice or referenced
//! elsewhere in the same statement) and the enclosing store or call is admitted
//! by its own rule.
//!
//! Every pointer step, custody variable, formal parameter, volatile or atomic
//! local, address-taken local, static/file-scope variable, shadowed name,
//! double-modified or unsequenced-use local, conditional/unevaluated step, or
//! unmodeled enclosing statement stays fail-closed (`Unknown`).
//!
//! The Lean model is `QCore.ScalarNestedStep` (`proof/QCore/ScalarNestedStep.lean`),
//! audited by `proof/AuditScalarNestedStep.lean`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::legacy_c::Token;
use crate::scalar_statement_forms::{Destination, declarations_named, scalar_class};
use crate::typed_access_path::{is_pointer, qual};
use crate::typed_c_ast::{children, kind};

/// The enclosing statement form that may host a nested scalar index step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnclosingForm {
    /// A store statement (`=`, `op=`, or single-declarator `DeclStmt` with initializer).
    Store,
    /// A direct call statement (`f(...)` or `(void)f(...)`).
    Call,
    /// Any other statement form (including a top-level step, which is rule 41's).
    Other,
}

/// The classification of a variable targeted by a nested `++`/`--` step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SteppedVarClass {
    /// Plain non-volatile, non-atomic, non-custody automatic scalar local
    /// (not a formal, not address-taken, not shadowed).
    PlainAutoScalarLocal,
    /// A function formal parameter (`ParmVarDecl`).
    Formal,
    /// A pointer-typed variable or expression.
    Pointer,
    /// A `volatile` or `_Atomic` qualified variable.
    Volatile,
    /// A custody/resource/descriptor/bound variable.
    Custody,
    /// An automatic local whose address is taken anywhere in the function.
    AddressTaken,
    /// A static, extern, thread-local, or file-scope variable.
    NonAutoStorage,
    /// A local whose spelling is shadowed by another declaration in the function.
    Shadowed,
    /// Any other target (aggregate, indirect place `*p++`, member `s.f++`, etc.).
    Other,
}

/// Named fail-closed refusals for `SCALAR-FORMS-NESTED-STEP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    UnmodeledEnclosing,
    NoNestedStep,
    StepInConditionalOrUnevaluated,
    PointerStep,
    FormalStep,
    VolatileStep,
    CustodyStep,
    AddressTakenStep,
    NonAutoStorageStep,
    ShadowedStep,
    OtherTargetStep,
    DoubleModifiedOrAliasedUse,
    EnclosingNotAdmitted,
    TokenRewriteMismatch,
}

/// Inputs to the pure decision function (`QCore.ScalarNestedStep.decide`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DecisionInput<'a> {
    pub(crate) enclosing: EnclosingForm,
    pub(crate) steps: &'a [SteppedVarClass],
    pub(crate) step_in_conditional_or_unevaluated: bool,
    pub(crate) stepped_var_used_elsewhere: bool,
    pub(crate) enclosing_admitted: bool,
}

/// Pure decision function mirrored by `QCore.ScalarNestedStep.decide`.
pub(crate) fn decide(input: &DecisionInput<'_>) -> Result<(), Refusal> {
    if input.enclosing == EnclosingForm::Other {
        return Err(Refusal::UnmodeledEnclosing);
    }
    if input.step_in_conditional_or_unevaluated {
        return Err(Refusal::StepInConditionalOrUnevaluated);
    }
    if input.steps.is_empty() {
        return Err(Refusal::NoNestedStep);
    }
    for &class in input.steps {
        match class {
            SteppedVarClass::PlainAutoScalarLocal => {}
            SteppedVarClass::Pointer => return Err(Refusal::PointerStep),
            SteppedVarClass::Formal => return Err(Refusal::FormalStep),
            SteppedVarClass::Volatile => return Err(Refusal::VolatileStep),
            SteppedVarClass::Custody => return Err(Refusal::CustodyStep),
            SteppedVarClass::AddressTaken => return Err(Refusal::AddressTakenStep),
            SteppedVarClass::NonAutoStorage => return Err(Refusal::NonAutoStorageStep),
            SteppedVarClass::Shadowed => return Err(Refusal::ShadowedStep),
            SteppedVarClass::Other => return Err(Refusal::OtherTargetStep),
        }
    }
    if input.stepped_var_used_elsewhere {
        return Err(Refusal::DoubleModifiedOrAliasedUse);
    }
    if !input.enclosing_admitted {
        return Err(Refusal::EnclosingNotAdmitted);
    }
    Ok(())
}

/// One validated nested step found in the Clang AST.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NestedStep {
    pub(crate) decl_id: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) class: SteppedVarClass,
    pub(crate) is_postfix: bool,
    pub(crate) sign: &'static str,
}

/// Result of inspecting a Clang statement node for nested scalar steps.
pub(crate) struct Analysis {
    pub(crate) enclosing: EnclosingForm,
    pub(crate) steps: Vec<NestedStep>,
    pub(crate) step_in_conditional_or_unevaluated: bool,
    pub(crate) stepped_var_used_elsewhere: bool,
}

fn strip_parens(mut node: &Value) -> &Value {
    while kind(node) == "ParenExpr" {
        match children(node).first() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

fn is_qualified_volatile_or_atomic(node: &Value) -> bool {
    ["qualType", "desugaredQualType"].iter().any(|key| {
        node["type"][key]
            .as_str()
            .is_some_and(|text| text.contains("volatile") || text.contains("_Atomic"))
    })
}

/// Classify the enclosing statement node. Returns `(EnclosingForm, optional declared VarDecl id)`.
pub(crate) fn classify_enclosing(node: &Value) -> (EnclosingForm, Option<&str>) {
    let bare = strip_parens(node);
    match kind(bare) {
        "BinaryOperator" if bare["opcode"].as_str() == Some("=") => (EnclosingForm::Store, None),
        "CompoundAssignOperator" => (EnclosingForm::Store, None),
        "DeclStmt" => {
            if let [decl] = children(bare)
                && kind(decl) == "VarDecl"
                && decl["storageClass"].as_str().is_none()
                && children(decl).len() == 1
            {
                (EnclosingForm::Store, decl["id"].as_str())
            } else {
                (EnclosingForm::Other, None)
            }
        }
        "CallExpr" => (EnclosingForm::Call, None),
        "CStyleCastExpr" if bare["castKind"].as_str() == Some("ToVoid") => {
            if let [inner] = children(bare)
                && kind(strip_parens(inner)) == "CallExpr"
            {
                (EnclosingForm::Call, None)
            } else {
                (EnclosingForm::Other, None)
            }
        }
        _ => (EnclosingForm::Other, None),
    }
}

/// Context needed to classify stepped variables in a function.
pub(crate) struct StepContext<'a> {
    pub(crate) function: &'a Value,
    pub(crate) automatic: &'a BTreeSet<String>,
    pub(crate) taken: &'a BTreeSet<String>,
    pub(crate) protected_formals: &'a BTreeSet<String>,
    pub(crate) descriptor_names: &'a BTreeSet<String>,
    pub(crate) enum_scalar: &'a dyn Fn(&Value) -> bool,
    pub(crate) never_bound: &'a dyn Fn(&str) -> bool,
}

fn classify_step_operand(
    operand: &Value,
    step_node: &Value,
    ctx: &StepContext<'_>,
) -> (Option<String>, Option<String>, SteppedVarClass) {
    let bare = strip_parens(operand);
    if is_qualified_volatile_or_atomic(step_node) || is_qualified_volatile_or_atomic(bare) {
        return (None, None, SteppedVarClass::Volatile);
    }
    if is_pointer(bare) || qual(bare).is_some_and(|t| t.trim_end().ends_with('*')) {
        return (None, None, SteppedVarClass::Pointer);
    }
    if kind(bare) != "DeclRefExpr" {
        return (None, None, SteppedVarClass::Other);
    }
    let reference = &bare["referencedDecl"];
    let decl_id = reference["id"].as_str().map(str::to_owned);
    let name = reference["name"].as_str().map(str::to_owned);
    match reference["kind"].as_str() {
        Some("ParmVarDecl") => (decl_id, name, SteppedVarClass::Formal),
        Some("VarDecl") => {
            let (Some(id), Some(var_name)) = (decl_id.as_deref(), name.as_deref()) else {
                return (decl_id, name, SteppedVarClass::Other);
            };
            let mut named = Vec::new();
            declarations_named(ctx.function, var_name, &mut named);
            let Some(own) = named
                .iter()
                .find(|declaration| declaration["id"].as_str() == Some(id))
            else {
                return (decl_id, name, SteppedVarClass::NonAutoStorage);
            };
            if crate::storage_duration::storage_of(own, true)
                .is_none_or(crate::storage_duration::Storage::outlives_frame)
            {
                return (decl_id, name, SteppedVarClass::NonAutoStorage);
            }
            if let Some(dest) = scalar_class(own, ctx.enum_scalar) {
                let class = match dest {
                    Destination::Volatile => SteppedVarClass::Volatile,
                    Destination::Pointer => SteppedVarClass::Pointer,
                    _ => SteppedVarClass::Other,
                };
                return (decl_id, name, class);
            }
            if named.len() != 1 {
                return (decl_id, name, SteppedVarClass::Shadowed);
            }
            if ctx.protected_formals.contains(var_name)
                || ctx.descriptor_names.contains(var_name)
                || !(ctx.never_bound)(var_name)
            {
                return (decl_id, name, SteppedVarClass::Custody);
            }
            if !ctx.automatic.contains(id) {
                return (decl_id, name, SteppedVarClass::NonAutoStorage);
            }
            if ctx.taken.contains(id) {
                return (decl_id, name, SteppedVarClass::AddressTaken);
            }
            (decl_id, name, SteppedVarClass::PlainAutoScalarLocal)
        }
        _ => (decl_id, name, SteppedVarClass::Other),
    }
}

fn is_forbidden_nested_context(node: &Value) -> bool {
    match kind(node) {
        "BinaryOperator" => matches!(node["opcode"].as_str(), Some("&&" | "||" | "," | "=")),
        "CompoundAssignOperator"
        | "ConditionalOperator"
        | "BinaryConditionalOperator"
        | "UnaryExprOrTypeTraitExpr"
        | "GenericSelectionExpr"
        | "StmtExpr"
        | "CompoundLiteralExpr"
        | "InitListExpr" => true,
        _ => false,
    }
}

/// Inspect a Clang statement node for nested scalar steps.
pub(crate) fn analyze_node(node: &Value, ctx: &StepContext<'_>) -> Analysis {
    let (enclosing, enclosing_decl_id) = classify_enclosing(node);
    if enclosing == EnclosingForm::Other {
        return Analysis {
            enclosing,
            steps: Vec::new(),
            step_in_conditional_or_unevaluated: false,
            stepped_var_used_elsewhere: false,
        };
    }

    let mut steps = Vec::new();
    let mut decl_ref_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut step_in_forbidden = false;

    #[allow(clippy::too_many_arguments)]
    fn walk(
        node: &Value,
        in_forbidden: bool,
        ctx: &StepContext<'_>,
        steps: &mut Vec<NestedStep>,
        decl_ref_counts: &mut BTreeMap<String, usize>,
        step_in_forbidden: &mut bool,
    ) {
        let now_forbidden = in_forbidden || is_forbidden_nested_context(node);
        if kind(node) == "UnaryOperator"
            && let Some(op) = node["opcode"].as_str()
            && matches!(op, "++" | "--")
        {
            if now_forbidden {
                *step_in_forbidden = true;
            }
            let sign = if op == "++" { "+" } else { "-" };
            let is_postfix = node["isPostfix"].as_bool() == Some(true);
            if let [operand] = children(node) {
                let (decl_id, name, class) = classify_step_operand(operand, node, ctx);
                if let Some(id) = &decl_id {
                    *decl_ref_counts.entry(id.clone()).or_insert(0) += 1;
                }
                steps.push(NestedStep {
                    decl_id,
                    name,
                    class,
                    is_postfix,
                    sign,
                });
                // If the operand was not a direct DeclRefExpr, still walk it to
                // count any DeclRefExprs inside (e.g. `a[i++]++`).
                if kind(strip_parens(operand)) != "DeclRefExpr" {
                    walk(
                        operand,
                        now_forbidden,
                        ctx,
                        steps,
                        decl_ref_counts,
                        step_in_forbidden,
                    );
                }
            } else {
                steps.push(NestedStep {
                    decl_id: None,
                    name: None,
                    class: SteppedVarClass::Other,
                    is_postfix,
                    sign,
                });
            }
            return;
        }
        if kind(node) == "DeclRefExpr" {
            if let Some(id) = node["referencedDecl"]["id"].as_str() {
                *decl_ref_counts.entry(id.to_owned()).or_insert(0) += 1;
            }
            return;
        }
        for child in children(node) {
            walk(
                child,
                now_forbidden,
                ctx,
                steps,
                decl_ref_counts,
                step_in_forbidden,
            );
        }
    }

    let bare = strip_parens(node);
    // Start walking from the children of the enclosing node so the enclosing
    // `=`, `op=`, `DeclStmt`, or `CallExpr` itself does not trigger
    // `is_forbidden_nested_context`.
    let roots: &[Value] = if kind(bare) == "CStyleCastExpr" {
        children(bare)
            .first()
            .map(|inner| children(strip_parens(inner)))
            .unwrap_or(&[])
    } else if kind(bare) == "DeclStmt" {
        children(bare).first().map(children).unwrap_or(&[])
    } else {
        children(bare)
    };
    for child in roots {
        walk(
            child,
            false,
            ctx,
            &mut steps,
            &mut decl_ref_counts,
            &mut step_in_forbidden,
        );
    }

    let mut stepped_var_used_elsewhere = false;
    for step in &steps {
        if let Some(id) = step.decl_id.as_deref() {
            if decl_ref_counts.get(id).copied().unwrap_or(0) != 1 {
                stepped_var_used_elsewhere = true;
            }
            if enclosing_decl_id == Some(id) {
                stepped_var_used_elsewhere = true;
            }
        }
    }

    Analysis {
        enclosing,
        steps,
        step_in_conditional_or_unevaluated: step_in_forbidden,
        stepped_var_used_elsewhere,
    }
}

/// Strip the exact validated `++`/`--` token pairs for each nested step from
/// `tokens`, leaving the stepped variable's plain read in place.
///
/// Fails closed (`Err(Refusal::TokenRewriteMismatch)`) if any step cannot be
/// uniquely matched to its expected adjacent step pair, or if any step pair
/// remains in the rewritten token stream.
pub(crate) fn rewrite_tokens(
    tokens: &[Token],
    steps: &[NestedStep],
) -> Result<Vec<Token>, Refusal> {
    let mut remove = vec![false; tokens.len()];
    for step in steps {
        let Some(name) = step.name.as_deref() else {
            return Err(Refusal::TokenRewriteMismatch);
        };
        let mut matched: Option<(usize, usize)> = None;
        for (i, token) in tokens.iter().enumerate() {
            if token.text != name {
                continue;
            }
            // Skip struct/union member names (`s.idx`, `s->idx`).
            if i > 0 && matches!(tokens[i - 1].text.as_str(), "." | "->") {
                continue;
            }
            let pair = if step.is_postfix {
                // Allow optional closing parens around `(name)++`.
                let mut pos = i + 1;
                while pos < tokens.len() && tokens[pos].text == ")" {
                    pos += 1;
                }
                if pos + 1 < tokens.len()
                    && tokens[pos].text == step.sign
                    && Token::is_step_pair(&tokens[pos..pos + 2])
                    && !remove[pos]
                    && !remove[pos + 1]
                {
                    Some((pos, pos + 1))
                } else {
                    None
                }
            } else {
                // Allow optional opening parens around `++(name)`.
                let mut pos = i;
                while pos > 0 && tokens[pos - 1].text == "(" {
                    pos -= 1;
                }
                if pos >= 2
                    && tokens[pos - 2].text == step.sign
                    && Token::is_step_pair(&tokens[pos - 2..pos])
                    && !remove[pos - 2]
                    && !remove[pos - 1]
                {
                    Some((pos - 2, pos - 1))
                } else {
                    None
                }
            };
            if let Some(p) = pair {
                if matched.is_some() {
                    return Err(Refusal::TokenRewriteMismatch);
                }
                matched = Some(p);
            }
        }
        let Some((a, b)) = matched else {
            return Err(Refusal::TokenRewriteMismatch);
        };
        remove[a] = true;
        remove[b] = true;
    }

    let rewritten: Vec<Token> = tokens
        .iter()
        .enumerate()
        .filter(|&(i, _)| !remove[i])
        .map(|(_, tok)| tok.clone())
        .collect();

    if rewritten.windows(2).any(Token::is_step_pair) {
        return Err(Refusal::TokenRewriteMismatch);
    }

    Ok(rewritten)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(text: &str) -> Token {
        Token {
            text: text.to_owned(),
            line: 1,
            separated_sign: false,
            offset: None,
        }
    }

    #[test]
    fn decision_admits_plain_auto_scalar_local_in_store_or_call() {
        for enclosing in [EnclosingForm::Store, EnclosingForm::Call] {
            let input = DecisionInput {
                enclosing,
                steps: &[SteppedVarClass::PlainAutoScalarLocal],
                step_in_conditional_or_unevaluated: false,
                stepped_var_used_elsewhere: false,
                enclosing_admitted: true,
            };
            assert_eq!(decide(&input), Ok(()));
        }
    }

    #[test]
    fn decision_refuses_every_fail_closed_boundary() {
        let base = DecisionInput {
            enclosing: EnclosingForm::Store,
            steps: &[SteppedVarClass::PlainAutoScalarLocal],
            step_in_conditional_or_unevaluated: false,
            stepped_var_used_elsewhere: false,
            enclosing_admitted: true,
        };
        assert_eq!(
            decide(&DecisionInput {
                enclosing: EnclosingForm::Other,
                ..base.clone()
            }),
            Err(Refusal::UnmodeledEnclosing)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[],
                ..base.clone()
            }),
            Err(Refusal::NoNestedStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                step_in_conditional_or_unevaluated: true,
                ..base.clone()
            }),
            Err(Refusal::StepInConditionalOrUnevaluated)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::Pointer],
                ..base.clone()
            }),
            Err(Refusal::PointerStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::Formal],
                ..base.clone()
            }),
            Err(Refusal::FormalStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::Volatile],
                ..base.clone()
            }),
            Err(Refusal::VolatileStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::Custody],
                ..base.clone()
            }),
            Err(Refusal::CustodyStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::AddressTaken],
                ..base.clone()
            }),
            Err(Refusal::AddressTakenStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::NonAutoStorage],
                ..base.clone()
            }),
            Err(Refusal::NonAutoStorageStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::Shadowed],
                ..base.clone()
            }),
            Err(Refusal::ShadowedStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                steps: &[SteppedVarClass::Other],
                ..base.clone()
            }),
            Err(Refusal::OtherTargetStep)
        );
        assert_eq!(
            decide(&DecisionInput {
                stepped_var_used_elsewhere: true,
                ..base.clone()
            }),
            Err(Refusal::DoubleModifiedOrAliasedUse)
        );
        assert_eq!(
            decide(&DecisionInput {
                enclosing_admitted: false,
                ..base
            }),
            Err(Refusal::EnclosingNotAdmitted)
        );
    }

    #[test]
    fn rewrite_strips_postfix_and_prefix_steps() {
        let tokens = vec![
            tok("result"),
            tok("["),
            tok("index"),
            tok("+"),
            tok("+"),
            tok("]"),
            tok("="),
            tok("val"),
        ];
        let step = NestedStep {
            decl_id: Some("0x1".to_owned()),
            name: Some("index".to_owned()),
            class: SteppedVarClass::PlainAutoScalarLocal,
            is_postfix: true,
            sign: "+",
        };
        let rewritten = rewrite_tokens(&tokens, &[step]).expect("rewrite succeeds");
        let texts: Vec<&str> = rewritten.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, vec!["result", "[", "index", "]", "=", "val"]);

        let pre_tokens = vec![tok("f"), tok("("), tok("-"), tok("-"), tok("idx"), tok(")")];
        let pre_step = NestedStep {
            decl_id: Some("0x2".to_owned()),
            name: Some("idx".to_owned()),
            class: SteppedVarClass::PlainAutoScalarLocal,
            is_postfix: false,
            sign: "-",
        };
        let pre_rewritten = rewrite_tokens(&pre_tokens, &[pre_step]).expect("rewrite succeeds");
        let pre_texts: Vec<&str> = pre_rewritten.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(pre_texts, vec!["f", "(", "idx", ")"]);
    }
}
