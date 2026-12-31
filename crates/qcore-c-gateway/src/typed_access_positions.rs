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

//! Card **W47-ACCESS-PATH-POSITIONS** (plan P3): the Clang-typed access-path
//! reader of [`crate::typed_access_path`] in three more positions — a
//! controlling-expression operand, a `return` expression and a call actual.
//!
//! The per-hop reader is P2's, unchanged, with all of its refusals (unions,
//! bitfields, casts within a path, volatile/atomic, pointer arithmetic, a
//! tracked mixed embedded/indexed path, pointer-valued stores, calls, and
//! missing or ambiguous AST facts). This module adds only the matching of a
//! sub-expression to its unique Clang node and the value forms each position
//! reads:
//!
//! * **Condition operand** ([`StatementIndex::condition`]): a scalar value,
//!   the truthiness of a pointer-valued path read, or a comparison of
//!   pointer operands (a path read, a plain pointer name, a null constant).
//!   No connective is read here: `&&`, `||` and `?:` stay with the condition
//!   desugaring, which applies this reader per operand on the edges where C
//!   evaluates it. The read binds nothing and refines nothing.
//! * **Assignment operand** ([`StatementIndex::assignment`]): `NAME = PATH`
//!   read exactly as P2 reads the statement (a borrowed target-free alias for
//!   a pointer, a forgotten scalar otherwise).
//! * **Return** ([`StatementIndex::returned`]): one scalar value, or one
//!   pointer-valued path read whose every root the body never binds (the
//!   loaded pointer is then outside the tracked graph) and which the
//!   caller's `pointer_root` admits (constraint 5b's `may_bind` premise). An array member decaying to its address is an interior
//!   address — a derived result (rule 5j) — and refuses. Card
//!   K6-RETURN-IDENTITY-CAST: a top-level `qualifier`, `byte-view` or
//!   `typed-view` cast of the returned value (rule 12h) is read as its
//!   operand ([`strips_return_cast`]); every other class refuses.
//! * **Call actual** ([`StatementIndex::argument`]): the actual at `index` of
//!   the unique call of `callee` in the statement, read as a scalar value or,
//!   with every root never bound, as a pointer-valued path read.
//!
//! A node is matched by its internal line and its exact token text and must
//! be unique; implicit-cast wrappers share their operand's range and are not
//! candidates of their own.

use serde_json::Value;

use crate::cast_semantics::ConversionClass;
use crate::typed_access_path::{Reader, StatementIndex, StatementPlan, is_pointer, qual};
use crate::typed_c_ast::{children, kind};
use crate::typed_const_pointer_value::pointer_value;

/// What a call actual turned out to be.
#[derive(Clone, Debug)]
pub(crate) struct ArgumentPlan {
    pub(crate) plan: StatementPlan,
    /// The value handed to the callee is a pointer read from memory.
    pub(crate) pointer_valued: bool,
    /// Card R135-5 (rule 121): true when admitted via a decayed fixed-size
    /// scalar array member (`decayed_address`).
    pub(crate) decayed_scalar_array: bool,
    /// Card FL-05 (`W44-CALL-ARGUMENT-UNTYPED-ACTUAL`, amending rule 10k):
    /// when an explicit identity-preserving pointer cast was peeled around a
    /// typed call actual, the peeled operand's tokens so `ArgumentReads`
    /// keeps the underlying `pointer_places` entry.
    pub(crate) uncast_operand_tokens: Option<Vec<String>>,
}

/// Every node kind that is an expression the matcher may name. Statement
/// nodes, declarations and wrappers sharing their operand's range are not.
fn candidate(node: &Value) -> bool {
    let kind = kind(node);
    !matches!(
        kind,
        "ImplicitCastExpr" | "ConstantExpr" | "FullExpr" | "ExprWithCleanups"
    ) && (kind.ends_with("Expr") || kind.ends_with("Operator") || kind.ends_with("Literal"))
}

fn expressions<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
    if candidate(node) {
        out.push(node);
    }
    for child in children(node) {
        expressions(child, out);
    }
}

/// Every `CallExpr` under `node` whose callee is the plain name `callee`.
fn calls<'a>(node: &'a Value, callee: &str, out: &mut Vec<&'a Value>) {
    if kind(node) == "CallExpr"
        && let Some(target) = children(node).first()
        && let Some(target) = strip_callee(target)
        && kind(target) == "DeclRefExpr"
        && target["referencedDecl"]["name"].as_str() == Some(callee)
        && target["referencedDecl"]["kind"].as_str() == Some("FunctionDecl")
    {
        out.push(node);
    }
    for child in children(node) {
        calls(child, callee, out);
    }
}

fn strip_callee(mut node: &Value) -> Option<&Value> {
    while kind(node) == "ImplicitCastExpr" {
        if node["castKind"].as_str()? != "FunctionToPointerDecay" {
            return None;
        }
        node = children(node).first()?;
    }
    Some(node)
}

/// A null pointer constant through parentheses and null/bit/no-op casts.
fn null_constant(mut node: &Value) -> bool {
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("NullToPointer") | Some("BitCast") | Some("NoOp")
                ) => {}
            "IntegerLiteral" => return node["value"].as_str() == Some("0"),
            "GNUNullExpr" => return true,
            _ => return false,
        }
        let Some(inner) = children(node).first() else {
            return false;
        };
        node = inner;
    }
}

/// A pointer value through parentheses and value-preserving implicit casts.
/// `ArrayToPointerDecay` is excluded: it computes an address, it reads none.
fn strip_pointer_value(mut node: &Value) -> Option<&Value> {
    loop {
        match kind(node) {
            "ParenExpr" => {}
            "ImplicitCastExpr"
                if matches!(
                    node["castKind"].as_str()?,
                    "LValueToRValue" | "NoOp" | "BitCast"
                ) => {}
            _ => return Some(node),
        }
        node = children(node).first()?;
    }
}

/// Card **K6-RETURN-IDENTITY-CAST** (rule 10k (2), rule 12h (3)'s value
/// position): whether a top-level explicit cast of a returned value is read
/// as its operand. Only the identity-preserving classes the discharge names
/// are: a `qualifier` conversion (the same pointee type, C11 6.3.2.3p2), a
/// `byte-view` (an object pointer to `void *` or a character pointer,
/// 6.3.2.3p1/p7) and a `typed-view` (back from `void *` or a character
/// pointer), each with no `volatile` or `_Atomic` result pointee. A
/// `punned-view`, a function pointer, an integer made a pointer, a null
/// pointer and every other class keep the refusal
/// (`QCore.ReturnCastView.stripsReturnCast`).
pub(crate) fn strips_return_cast(class: ConversionClass, qualified_result: bool) -> bool {
    !qualified_result
        && matches!(
            class,
            ConversionClass::Qualifier | ConversionClass::ByteView | ConversionClass::TypedView
        )
}

/// The operand of a returned value's top-level explicit cast (through
/// parentheses) that [`strips_return_cast`] admits and whose result passes
/// the positive pointer test; `None` for every other node.
fn returned_cast_operand(mut node: &Value) -> Option<&Value> {
    while kind(node) == "ParenExpr" {
        node = children(node).first()?;
    }
    if kind(node) != "CStyleCastExpr" || !is_pointer(node) {
        return None;
    }
    let class = crate::cast_semantics::classify_node(node)?;
    let (_, qualifiers) = crate::cast_semantics::type_class(qual(node)?);
    if !strips_return_cast(class, qualifiers.volatile || qualifiers.atomic) {
        return None;
    }
    match children(node) {
        [operand] => Some(operand),
        _ => None,
    }
}

/// The root names of every path the plan read, for the never-bound check a
/// pointer-valued read requires.
fn roots(plan: &StatementPlan) -> Vec<String> {
    let mut names = plan.scalar.bases.clone();
    for chain in &plan.chains {
        if !names.contains(&chain.root) {
            names.push(chain.root.clone());
        }
    }
    names
}

impl Reader<'_> {
    /// One condition operand: a scalar value, the truthiness of a pointer
    /// read, or a comparison of pointer operands.
    fn condition(&mut self, node: &Value) -> Option<()> {
        match kind(node) {
            "ParenExpr" => self.condition(children(node).first()?),
            "UnaryOperator" if node["opcode"].as_str() == Some("!") => {
                self.condition(children(node).first()?)
            }
            "BinaryOperator"
                if matches!(
                    node["opcode"].as_str(),
                    Some("==") | Some("!=") | Some("<") | Some(">") | Some("<=") | Some(">=")
                ) =>
            {
                let pair = children(node);
                if pair.len() != 2 {
                    return None;
                }
                if self.scalar(&pair[0]) && self.scalar(&pair[1]) {
                    return self.expression(node);
                }
                self.compared_operand(&pair[0])?;
                self.compared_operand(&pair[1])
            }
            _ if self.scalar(node) => self.expression(node),
            _ => self.pointer_operand(node),
        }
    }

    /// A pointer operand of a condition: a null constant, a plain pointer
    /// name (its value, no access), or a pointer-valued path read.
    fn pointer_operand(&mut self, node: &Value) -> Option<()> {
        if null_constant(node) {
            return Some(());
        }
        let value = strip_pointer_value(node)?;
        match kind(value) {
            "DeclRefExpr"
                if is_pointer(value)
                    && matches!(
                        value["referencedDecl"]["kind"].as_str(),
                        Some("VarDecl") | Some("ParmVarDecl")
                    ) =>
            {
                Some(())
            }
            "MemberExpr" | "ArraySubscriptExpr" => self.path(value, false, true),
            "UnaryOperator" if value["opcode"].as_str() == Some("*") => {
                self.path(value, false, true)
            }
            _ => None,
        }
    }

    /// A pointer operand of a comparison. Rule 10n: an address `&PATH`
    /// compares as a pointer value (never as a truthiness operand, whose
    /// answer C fixes).
    fn compared_operand(&mut self, node: &Value) -> Option<()> {
        match strip_pointer_value(node) {
            Some(value)
                if kind(value) == "UnaryOperator" && value["opcode"].as_str() == Some("&") =>
            {
                self.address(value, false)
            }
            _ => self.pointer_operand(node),
        }
    }

    /// A whole value in a `return` or at a call actual: a scalar value, or a
    /// pointer read from memory (`Some(true)`), whose roots the caller checks.
    fn value(&mut self, node: &Value) -> Option<bool> {
        if self.scalar(node) {
            self.expression(node)?;
            return Some(false);
        }
        let value = strip_pointer_value(node)?;
        if !pointer_value(value) {
            return None;
        }
        match kind(value) {
            "MemberExpr" | "ArraySubscriptExpr" => self.path(value, false, true)?,
            "UnaryOperator" if value["opcode"].as_str() == Some("*") => {
                self.path(value, false, true)?
            }
            _ => return None,
        }
        Some(true)
    }

    /// Every root of the plan satisfies the pointer-return premise.
    pub(crate) fn roots_admit(&self, pointer_root: &dyn Fn(&str) -> bool) -> bool {
        roots(&self.plan).iter().all(|root| pointer_root(root))
    }

    /// Card **CG10-BOUND-UNTRACKED-ROOTS** (rule 11d): every root the
    /// never-bound premise does not cover is the dereferenced root of the
    /// plan's chains, each eligible for the per-path bound-untracked premise,
    /// so the flow decides it at the node (`chain_owner`).
    fn roots_deferred(&self, never_bound: &dyn Fn(&str) -> bool) -> bool {
        roots(&self.plan).iter().all(|root| {
            never_bound(root) || {
                let mut chains = self
                    .plan
                    .chains
                    .iter()
                    .filter(|chain| &chain.root == root)
                    .peekable();
                chains.peek().is_some()
                    && chains.all(|chain| chain.dereferenced_root && chain.root_bound_untracked)
            }
        })
    }
}

impl StatementIndex {
    /// The unique expression node on `line` whose tokens are exactly `texts`.
    pub(crate) fn expression_node(&self, texts: &[&str], line: usize) -> Option<&Value> {
        let body = children(&self.function)
            .iter()
            .find(|node| kind(node) == "CompoundStmt")?;
        let mut all = Vec::new();
        expressions(body, &mut all);
        let matched = all
            .into_iter()
            .filter(|node| {
                self.node_line(node) == Some(line)
                    && self.node_tokens(node).is_some_and(|found| found == texts)
            })
            .collect::<Vec<_>>();
        match matched.as_slice() {
            [node] => Some(node),
            // Rule 10n: several nodes carry the tokens; only those inside a
            // controlling expression or a returned value can be the operand.
            [_, _, ..] => crate::typed_position_shapes::controlling_scope(body, &matched)
                // Card CG06 (rule 10z): asked after rule 10n, the one inside
                // the value region's deciding operand being lowered.
                .or_else(|| crate::value_connective::deciding_candidate(body, &matched)),
            [] => None,
        }
    }

    /// A controlling-expression operand read as a typed condition. Here and
    /// in the other position consultations, the reader's parity decisions go
    /// into `decisions` (rule 12q); `None` keeps nothing.
    pub(crate) fn condition(
        &self,
        texts: &[&str],
        line: usize,
        never_bound: impl Fn(&str) -> bool,
        decisions: Option<&crate::consultation_decisions::Decisions>,
    ) -> Option<StatementPlan> {
        let node = self.expression_node(texts, line)?;
        let mut reader = self.reader(&never_bound).recording(decisions);
        reader.condition(node)?;
        Some(reader.plan)
    }

    /// `NAME = PATH` inside a controlling expression, read as P2's statement.
    pub(crate) fn assignment(
        &self,
        texts: &[&str],
        line: usize,
        never_bound: impl Fn(&str) -> bool,
        decisions: Option<&crate::consultation_decisions::Decisions>,
    ) -> Option<StatementPlan> {
        let node = self.expression_node(texts, line)?;
        if kind(node) != "BinaryOperator" || node["opcode"].as_str() != Some("=") {
            return None;
        }
        let mut reader = self.reader(&never_bound).recording(decisions);
        reader.statement(node)?;
        Some(reader.plan)
    }

    /// A `return` expression: one scalar value, or one pointer read whose
    /// every root satisfies `pointer_root` (the caller passes: never bound by
    /// the custody closure, and not `may_bind`, constraint 5b's premise).
    pub(crate) fn returned(
        &self,
        texts: &[&str],
        line: usize,
        never_bound: impl Fn(&str) -> bool,
        pointer_root: impl Fn(&str) -> bool,
        decisions: Option<&crate::consultation_decisions::Decisions>,
    ) -> Option<StatementPlan> {
        let node = self.expression_node(texts, line)?;
        let mut reader = self.reader(&never_bound).recording(decisions);
        // Card K6-RETURN-IDENTITY-CAST: an identity-preserving cast of a
        // returned pointer load is that load. `value` read no explicit cast,
        // so this only answers a return the reader refused; the operand must
        // be a pointer read, under the unchanged never-bound and not-`may_bind`
        // root premise below.
        let pointer = match returned_cast_operand(node) {
            Some(operand) => {
                if !reader.value(operand)? {
                    return None;
                }
                true
            }
            None => reader.value(node)?,
        };
        // Card W45-RETURN-POINTER-RESULT-READS: a pointer-valued return read
        // distinguishes pointer loads (`B->ptr`, `B->a->ptr`, `B->elems[i]`)
        // from interior addresses (`&B->F`, array decay `B->arr`), which never
        // pass `strip_pointer_value` / `value` and stay refused on the
        // escape-free route (validated only as `Derived` under
        // `admit_derived_returns`). A union pointer member is also refused
        // fail-closed here so interprocedural union punning cannot escape.
        if pointer && (reader.saw_union || !reader.roots_admit(&pointer_root)) {
            return None;
        }
        Some(reader.plan)
    }

    /// The unique actual at `index` of a call of `callee` with `arity`
    /// actuals whose tokens there are exactly `texts` on `line`.
    pub(crate) fn argument_node(
        &self,
        callee: &str,
        index: usize,
        arity: usize,
        texts: &[&str],
        line: usize,
    ) -> Option<&Value> {
        let body = children(&self.function)
            .iter()
            .find(|node| kind(node) == "CompoundStmt")?;
        let mut found = Vec::new();
        calls(body, callee, &mut found);
        let mut matched = found.into_iter().filter_map(|call| {
            let actuals = children(call).get(1..)?;
            if actuals.len() != arity {
                return None;
            }
            let actual = actuals.get(index)?;
            // Card CG06 (rule 10z): on a branch edge, a value region at the
            // actual is the arm C evaluates there.
            let actual = crate::value_connective::edge_node(actual).unwrap_or(actual);
            // Card CG10-READER-GAPS (rule 71a): while an uncast returned
            // call is read, its actual is the operand of the view Clang read.
            let actual = crate::return_cast_view::through_view(actual, texts, &|node| {
                self.node_tokens(node)
            })
            .unwrap_or(actual);
            (self.node_line(actual) == Some(line)
                && self.node_tokens(actual).is_some_and(|found| found == texts))
            .then_some(actual)
        });
        let actual = matched.next()?;
        matched.next().is_none().then_some(actual)
    }

    /// The actual at `index` of the one call of `callee` whose actual there is
    /// exactly `texts` on `line`.
    // Rule 12q's `decisions` is the eighth: the call's identity (callee,
    // index, arity), its tokens and line, the premise and the record.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn argument(
        &self,
        callee: &str,
        index: usize,
        arity: usize,
        texts: &[&str],
        line: usize,
        never_bound: impl Fn(&str) -> bool,
        decisions: Option<&crate::consultation_decisions::Decisions>,
    ) -> Option<ArgumentPlan> {
        let actual = self.argument_node(callee, index, arity, texts, line)?;
        let mut reader = self.reader(&never_bound).recording(decisions);
        // Card FL-05 (W44-CALL-ARGUMENT-UNTYPED-ACTUAL, amending rule 10k):
        // unevaluated `sizeof` operands (C11 6.5.3.4p2, `QueryOperand::Unevaluated`)
        // read nothing (as rule 41 reads them); variably modified `sizeof`
        // operands remain refused. A scalar that reads nothing is position
        // independent; the decision is asked at this reading's `Borrowed`.
        reader.unevaluated_queries = crate::typed_actual_cast_sizeof::admit_unevaluated_sizeof(
            crate::typed_actual_cast_sizeof::UnevaluatedSizeofInput {
                position: crate::typed_actual_cast_sizeof::ActualPosition::Borrowed,
                is_sizeof: true,
                operand_eval: crate::typed_actual_cast_sizeof::SizeofOperandEval::Unevaluated,
            },
        );
        // Rule 78a: `P - Q` and `P == Q` over object pointers are scalars.
        reader.pointer_pairs = true;
        // Rule 10n: an address `&PATH` is a pointer value, never a read.
        // Card FL-05: peel admitted explicit identity-preserving pointer casts
        // (`ByteView`, `TypedView`, `Qualifier`; never `PunnedView`;
        // non-volatile, non-atomic; positive pointee) around a typed call
        // actual. The callee's declared position is applied afterwards by the
        // contract call the statement is re-classified into.
        let mut pointer_kind = crate::borrowed_actual_decay_cast::PointerActualKind::MemberRead;
        let peeled = crate::typed_actual_cast_sizeof::peel_pointer_actual(
            actual,
            crate::typed_actual_cast_sizeof::ActualPosition::Borrowed,
        );
        let uncast_operand_tokens = peeled
            .filter(|(_, peeled_cast)| *peeled_cast)
            .and_then(|(node, _)| self.node_tokens(node));
        let pointer_valued = match peeled {
            Some((value, _))
                if kind(value) == "UnaryOperator" && value["opcode"].as_str() == Some("&") =>
            {
                reader.address(value, true)?;
                pointer_kind = crate::borrowed_actual_decay_cast::PointerActualKind::OtherAddress;
                true
            }
            // Card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 2 (rule 14d): an
            // interior offset `P ± n` of a pointer the callee could be handed
            // itself, under the address's never-bound premise.
            Some((value, _)) if crate::residual_access_reading::is_interior_offset(value) => {
                crate::residual_access_reading::read_interior_offset(
                    &mut reader,
                    value,
                    true,
                    &never_bound,
                )?;
                pointer_kind = crate::borrowed_actual_decay_cast::PointerActualKind::OtherAddress;
                true
            }
            // Card W48-BU-SINGLE-LEAF-BODIES (rule 35, arm 2; its own package
            // since card RULE35-PILOT): an array member decayed to a pointer
            // is `&PATH[0]`, read as rule 14c's scalar element address.
            // `value` refuses every decayed actual before it reads anything,
            // so asking this first changes no older answer.
            Some((value, _)) if crate::rule_hosts::decay_reads(value) => {
                reader.decayed_address(value)?;
                pointer_kind =
                    crate::borrowed_actual_decay_cast::PointerActualKind::DecayedScalarArray;
                true
            }
            Some((value, true)) => reader.value(value)?,
            _ => reader.value(actual)?,
        };
        // A borrowed actual hands nothing out of the body: the never-bound
        // premise suffices, and W44's `ArgumentReads` decides what it names.
        // Card CG10-BOUND-UNTRACKED-ROOTS (rule 11d) and Card R135-5 (rule
        // 121): a pointer read or decayed fixed-size scalar array member
        // (never `&p->f` or interior offsets) whose other roots are eligible
        // chain roots is left to the flow's per-path `bound_untracked`
        // premise with `root_untracked_only = true`.
        if pointer_valued && !reader.roots_admit(&never_bound) {
            if !crate::borrowed_actual_decay_cast::admit_deferred_root(
                crate::borrowed_actual_decay_cast::DeferredRootInput {
                    position: crate::borrowed_actual_decay_cast::ActualPosition::Borrowed,
                    kind: pointer_kind,
                    roots_deferred: reader.roots_deferred(&never_bound),
                },
            ) {
                return None;
            }
            // The deferred roots must read as untracked at the flow: rule
            // 10k(3)'s pointer-actual premise is not relaxed to a tracked
            // root.
            for chain in &mut reader.plan.chains {
                if !never_bound(&chain.root) {
                    chain.root_untracked_only = true;
                }
            }
        }
        Some(ArgumentPlan {
            plan: reader.plan,
            pointer_valued,
            decayed_scalar_array: matches!(
                pointer_kind,
                crate::borrowed_actual_decay_cast::PointerActualKind::DecayedScalarArray
            ),
            uncast_operand_tokens,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision_vectors;
    use crate::legacy_c::{CCompilerDialect, tokenize};
    use crate::typed_access_path::enter_source;

    fn texts(text: &str) -> Vec<String> {
        tokenize(text).into_iter().map(|token| token.text).collect()
    }

    fn with_index<T>(source: &str, body: impl FnOnce(&StatementIndex) -> T) -> T {
        let _scope = enter_source(source, CCompilerDialect::C11, None);
        let index = StatementIndex::read("f").expect("typed function");
        body(&index)
    }

    fn condition(source: &str, operand: &str) -> Option<StatementPlan> {
        with_index(source, |index| {
            let wanted = texts(operand);
            let wanted = wanted.iter().map(String::as_str).collect::<Vec<_>>();
            index.condition(&wanted, 1, |_| true, None)
        })
    }

    const S: &str =
        "struct S { struct S *next; int value; union { int a; float b; } u; unsigned bits : 3; }; ";

    #[test]
    fn scalar_and_pointer_condition_operands_read_their_bases() {
        let source = format!(
            "{S}int f(struct S *p) {{ if (p->value > 1) return 1; if (p->next == ((void *)0)) return 2; if (!p->next) return 3; return 0; }}"
        );
        let plan = condition(&source, "p->value > 1").expect("scalar comparison");
        assert_eq!(plan.scalar.bases, ["p"]);
        assert!(condition(&source, "p->next == ((void *)0)").is_some());
        assert!(condition(&source, "!p->next").is_some());
    }

    #[test]
    fn a_connective_is_never_one_operand() {
        let source = format!("{S}int f(struct S *p) {{ if (p && p->value) return 1; return 0; }}");
        assert!(condition(&source, "p && p->value").is_none());
        assert!(condition(&source, "p->value").is_some());
    }

    #[test]
    fn cast_and_call_operands_refuse_and_union_and_bitfield_operands_are_read() {
        let source = format!(
            "{S}int g(int); int f(struct S *p) {{ if (p->u.a) return 1; if (p->bits) return 2; if (*(int *)p->next) return 3; if (g(p->value)) return 4; return 0; }}"
        );
        for operand in ["*(int *)p->next", "g(p->value)"] {
            assert!(condition(&source, operand).is_none(), "{operand}");
        }
        // Card CG13 flip (rule 10w): a scalar union member and a bit-field
        // are read as custody-neutral scalar operands. BEFORE: refused.
        for operand in ["p->u.a", "p->bits"] {
            assert!(condition(&source, operand).is_some(), "{operand}");
        }
        let hidden =
            "typedef union U { int x; int y; } U; int f(U *u) { if (u->x) return 1; return 0; }";
        assert!(condition(hidden, "u->x").is_some());
    }

    #[test]
    fn an_assignment_operand_binds_a_borrowed_alias() {
        let source = format!(
            "{S}int f(struct S *p) {{ struct S *r; if (!(r = p->next)) return 1; return r->value; }}"
        );
        with_index(&source, |index| {
            let wanted = texts("r = p->next");
            let wanted = wanted.iter().map(String::as_str).collect::<Vec<_>>();
            let plan = index
                .assignment(&wanted, 1, |_| true, None)
                .expect("typed assignment");
            assert!(plan.borrowed_destination);
            assert_eq!(plan.scalar.destination.as_deref(), Some("r"));
        });
    }

    #[test]
    fn a_returned_pointer_needs_never_bound_roots_and_an_array_member_refuses() {
        let source = "struct S { struct S *next; char name[8]; int value; }; int f(struct S *p) { return p->next ? 1 : 0; }";
        with_index(source, |index| {
            let ternary = texts("p->next ? 1 : 0");
            let ternary = ternary.iter().map(String::as_str).collect::<Vec<_>>();
            assert!(
                index
                    .returned(&ternary, 1, |_| true, |_| true, None)
                    .is_none()
            );
        });
        let source = "struct S { struct S *next; char name[8]; int value; }; struct S *f(struct S *p) { return p->next; }";
        with_index(source, |index| {
            let wanted = texts("p->next");
            let wanted = wanted.iter().map(String::as_str).collect::<Vec<_>>();
            assert!(
                index
                    .returned(&wanted, 1, |_| true, |_| true, None)
                    .is_some()
            );
            assert!(
                index
                    .returned(&wanted, 1, |_| true, |name| name != "p", None)
                    .is_none()
            );
        });
        let source = "struct S { char name[8]; }; char *f(struct S *p) { return p->name; }";
        with_index(source, |index| {
            let wanted = texts("p->name");
            let wanted = wanted.iter().map(String::as_str).collect::<Vec<_>>();
            assert!(
                index
                    .returned(&wanted, 1, |_| true, |_| true, None)
                    .is_none()
            );
        });
    }

    fn parse_class(name: &str) -> ConversionClass {
        match name {
            "qualifier" => ConversionClass::Qualifier,
            "byteView" => ConversionClass::ByteView,
            "typedView" => ConversionClass::TypedView,
            "punnedView" => ConversionClass::PunnedView,
            "functionPointer" => ConversionClass::FunctionPointer,
            "functionObject" => ConversionClass::FunctionObject,
            "integerToPointer" => ConversionClass::IntegerToPointer,
            "nullPointer" => ConversionClass::NullPointer,
            "pointerToInteger" => ConversionClass::PointerToInteger,
            "scalar" => ConversionClass::Scalar,
            "atomic" => ConversionClass::Atomic,
            "unlisted" => ConversionClass::Unlisted,
            other => panic!("unknown ConvClass `{other}`"),
        }
    }

    /// Card K6-RETURN-IDENTITY-CAST: the single-source vectors
    /// `QCore.Vectors.ReturnCastViewVectors` is generated from.
    #[test]
    fn k6_return_identity_cast_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/return_identity_cast.vectors.json"
        ));
        let mut harness = vf.harness();
        let actuals = harness.assert_table(
            "return_identity_cast",
            |row| strips_return_cast(parse_class(row.str("class")), row.bool("qualified_result")),
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(actuals.len(), 14);
        harness.finish();
    }

    fn returned(source: &str, expression: &str, pointer_root: fn(&str) -> bool) -> bool {
        with_index(source, |index| {
            let wanted = texts(expression);
            let wanted = wanted.iter().map(String::as_str).collect::<Vec<_>>();
            index
                .returned(&wanted, 1, |_| true, pointer_root, None)
                .is_some()
        })
    }

    /// Card K6-RETURN-IDENTITY-CAST: an identity-preserving cast of a
    /// returned pointer load reads as the load (rd_list_elem's shape);
    /// every other class, and a root the premise refuses, keep the refusal.
    #[test]
    fn an_identity_cast_of_a_returned_load_is_the_load() {
        let list = "struct L { void **elems; int cnt; struct S **items; char **names; \
            __INTPTR_TYPE__ *nums; void (**fns)(void); volatile struct S **vols; }; struct S { int v; }; ";
        let open = |_: &str| true;
        for (function, expression) in [
            (
                "void *f(const struct L *l, int i) { return (void *)l->elems[i]; }",
                "(void *)l->elems[i]",
            ),
            (
                "void *f(const struct L *l, int i) { return ((void *)l->elems[i]); }",
                "((void *)l->elems[i])",
            ),
            (
                "struct S *f(struct L *l, int i) { return (struct S *)l->elems[i]; }",
                "(struct S *)l->elems[i]",
            ),
            (
                "char *f(struct L *l, int i) { return (char *)l->items[i]; }",
                "(char *)l->items[i]",
            ),
            (
                "const struct S *f(struct L *l, int i) { return (const struct S *)l->items[i]; }",
                "(const struct S *)l->items[i]",
            ),
        ] {
            let source = format!("{list}{function}");
            assert!(returned(&source, expression, open), "{expression}");
            // A root the pointer-return premise refuses (bound, released or
            // named by `may_bind`) keeps the refusal through the cast.
            assert!(
                !returned(&source, expression, |name| name != "l"),
                "{expression}"
            );
        }
        for (function, expression) in [
            // punned-view
            (
                "struct L *f(struct L *l, int i) { return (struct L *)l->items[i]; }",
                "(struct L *)l->items[i]",
            ),
            // integer-to-pointer
            (
                "void *f(struct L *l, int i) { return (void *)l->nums[i]; }",
                "(void *)l->nums[i]",
            ),
            // function-pointer
            (
                "void (*f(struct L *l, int i))(void) { return (void (*)(void))l->fns[i]; }",
                "(void (*)(void))l->fns[i]",
            ),
            // function-object
            (
                "void *f(struct L *l, int i) { return (void *)l->fns[i]; }",
                "(void *)l->fns[i]",
            ),
            // a volatile result pointee
            (
                "volatile struct S *f(struct L *l, int i) { return (volatile struct S *)l->items[i]; }",
                "(volatile struct S *)l->items[i]",
            ),
            // a cast of a decayed array member: an interior address
            (
                "struct M { char name[8]; }; char *f(struct M *m) { return (char *)m->name; }",
                "(char *)m->name",
            ),
            // a cast of a plain name: no load
            ("void *f(struct L *l) { return (void *)l; }", "(void *)l"),
        ] {
            let source = format!("{list}{function}");
            assert!(!returned(&source, expression, open), "{expression}");
        }
    }

    #[test]
    fn a_call_actual_is_matched_by_callee_and_index() {
        let source = "struct S { int value; struct S *next; }; void g(int, struct S *); int f(struct S *p) { g(p->value, p->next); return 0; }";
        with_index(source, |index| {
            let scalar = texts("p->value");
            let scalar = scalar.iter().map(String::as_str).collect::<Vec<_>>();
            let read = index
                .argument("g", 0, 2, &scalar, 1, |_| true, None)
                .expect("scalar actual");
            assert!(!read.pointer_valued);
            let pointer = texts("p->next");
            let pointer = pointer.iter().map(String::as_str).collect::<Vec<_>>();
            let open = |_: &str| true;
            assert!(
                index
                    .argument("g", 1, 2, &pointer, 1, open, None)
                    .unwrap()
                    .pointer_valued
            );
            // Card CG10-BOUND-UNTRACKED-ROOTS flip (rule 11d): a root the
            // closure does not prove never bound is left to the flow's
            // per-path premise when it is an eligible chain root. BEFORE:
            // refused here.
            let deferred = index
                .argument("g", 1, 2, &pointer, 1, |name| name != "p", None)
                .expect("deferred to the flow");
            assert!(deferred.pointer_valued);
            assert!(deferred.plan.chains.iter().all(|chain| chain.root == "p"
                && !chain.root_never_bound
                && chain.root_bound_untracked
                && chain.root_untracked_only));
            assert!(!deferred.plan.chains.is_empty());
            assert!(index.argument("g", 0, 2, &pointer, 1, open, None).is_none());
            assert!(index.argument("h", 0, 2, &scalar, 1, open, None).is_none());
        });
    }
}
