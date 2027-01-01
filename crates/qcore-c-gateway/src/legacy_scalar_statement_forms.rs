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

//! Card **SCALAR-STATEMENT-FORMS** (gateway rule 41): the parser hooks of
//! [`crate::scalar_statement_forms`].
//!
//! Two hooks, each a **fallback** asked only for one of the five refusals the
//! rule reads ([`FAMILIES`]) and only after every older route of its position
//! declined (hard invariant 3): the last step of `expression_statement`
//! (after the statement fallbacks and rules 14a/14b), and a refused `for`
//! clause (which has no fallback table), read from the clause's original
//! spelling. A declined hook leaves the refusal byte for byte. The statement
//! is matched to one Clang node by its line and exact tokens; the typed
//! statement reader decides the value and every place, with its per-hop
//! obligations, and rule 41 adds only the unevaluated `sizeof` operand.
//! Each consultation is recorded on the `QCORE_TYPED_PATH_PARITY` stream with
//! `position: "scalar-statement-form"`.

use serde_json::{Value, json};

use super::{LegacyInstruction, Parser, RefusedWrites, Statement, Token, contains_braces};
use crate::scalar_statement_forms::{
    self as forms, Destination, Form, Refusal, Shape, ValueClass, decide,
};
use crate::typed_access_path::{StatementIndex, StatementPlan, record_row, strip};
use crate::typed_c_ast::kind;

/// The rule's registry id.
pub(crate) const RULE: &str = "41";

/// The refusals the rule reads, byte for byte. A `for` clause is also read
/// after the formal-mutation gate's refusal, where
/// [`crate::protected_pointee_step`] allows it.
pub(crate) const FAMILIES: [&str; 5] = [
    "unsupported assignment expression",
    "unrecognized assignment destination",
    "braced initializer, expression, or declaration is not modeled",
    "unmodeled increment or decrement expression",
    "C operator `sizeof` requires type/operand analysis",
];

fn texts(tokens: &[Token]) -> Vec<&str> {
    tokens.iter().map(|token| token.text.as_str()).collect()
}

/// One declarator's or statement's reading: its instruction.
type Lowered = Result<LegacyInstruction, Refusal>;

/// A store's reading before the decision: its destination and value
/// classes, the reader's plan, and the named object it writes (a
/// [`Destination::ScalarObject`] only).
struct StoreRead<'v> {
    destination: Destination,
    value: ValueClass,
    plan: StatementPlan,
    name: Option<&'v str>,
}

impl Parser<'_> {
    /// Card SCALAR-FORMS-LOCAL-ADDRESS-POINTER: whether `name` is a verified
    /// frame-local scalar-address pointer (`T *_vp = &_uva;`) in this
    /// function. Fast-paths to `false` without invoking Clang when `&` never
    /// appears in the function's tokens.
    pub(super) fn is_local_address_pointer(&self, name: &str) -> bool {
        if !crate::gateway_rules::enabled(RULE)
            || self.protected_formals.contains(name)
            || self.descriptor_names.contains(name)
            || !self.tokens.iter().any(|token| token.text == "&")
        {
            return false;
        }
        let Some(index) = self.typed_positions_index() else {
            return false;
        };
        let Some(target) = index.local_address_pointers().get(name) else {
            return false;
        };
        !self.protected_formals.contains(&target.target_name)
            && !self.descriptor_names.contains(&target.target_name)
    }

    /// Hook (rule 41), the last step of `expression_statement`: a statement
    /// refused with one of [`FAMILIES`].
    pub(super) fn scalar_statement_form(
        &self,
        tokens: &[Token],
        line: usize,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        let lowered = self.scalar_form_lowering(tokens, instruction, true)?;
        Some(match lowered.as_slice() {
            [one] => Statement::Instruction(one.clone(), line),
            _ => Statement::Block(
                lowered
                    .into_iter()
                    .map(|instruction| Statement::Instruction(instruction, line))
                    .collect(),
            ),
        })
    }

    /// Hook (rule 41): a `for` clause refused with one of [`FAMILIES`], read
    /// from its original spelling. A clause that is one form answers one
    /// instruction; card FQ-20: a comma of forms answers its operands'
    /// instructions in order (C11 6.5.17p2), which the loop lowers as a
    /// sequence of nodes. Several declarators never answer here.
    pub(super) fn scalar_form_clause(
        &self,
        tokens: &[Token],
        instruction: &LegacyInstruction,
    ) -> Option<Vec<LegacyInstruction>> {
        self.scalar_form_lowering(tokens, instruction, false)
            .filter(|lowered| !lowered.is_empty())
    }

    fn scalar_form_lowering(
        &self,
        tokens: &[Token],
        instruction: &LegacyInstruction,
        statement: bool,
    ) -> Option<Vec<LegacyInstruction>> {
        let LegacyInstruction::Unknown { description, .. } = instruction else {
            return None;
        };
        // Card W43-INDIRECT-PROTECTED-FORMAL-INCREMENT: a clause (never a
        // scalar statement, which rule 10s reads) the formal-mutation gate
        // refused.
        // Card FORMAL-MUTATION-POINTER-TO-POINTER-STEP: a statement or clause
        // that steps a non-owned `T **` cursor slot `*pp` (`(*pp)++`,
        // `++(*pp)`, `*pp += n`).
        let formal_refusal = description == super::FORMAL_MUTATION_REFUSAL;
        if !(formal_refusal || FAMILIES.contains(&description.as_str()))
            || !crate::gateway_rules::enabled(RULE)
        {
            return None;
        }
        let wanted = texts(tokens);
        let first = tokens.first()?;
        if self.opaque_callee(tokens)
            || wanted
                .iter()
                .any(|text| self.descriptor_names.contains(text))
            || (!self.list_frames.is_empty() && self.list_iteration_refusal(&wanted).is_some())
        {
            return None;
        }
        let index = self.typed_positions_index()?;
        // Card FQ-20: a `for` clause may also be matched to a comma node.
        let accept: &dyn Fn(&Value) -> bool = if statement {
            &forms::candidate
        } else {
            &forms::clause_candidate
        };
        let node = Self::elaboration_node(index, first.line, &wanted, accept);
        let operands = (!statement)
            .then(|| node.and_then(forms::comma_operands))
            .flatten();
        if formal_refusal {
            let admitted = if statement {
                crate::protected_pointee_step::cursor_statement_reconsidered(
                    node?,
                    &wanted,
                    index.function.as_ref(),
                    &self.protected_formals,
                    &self.fixed_formals,
                    &self.own_out_formals,
                )
            } else {
                let single = [node?];
                let ops = operands.as_deref().unwrap_or(&single);
                crate::protected_pointee_step::clause_reconsidered(
                    ops,
                    &wanted,
                    index.function.as_ref(),
                    &self.protected_formals,
                ) || crate::protected_pointee_step::cursor_clause_reconsidered(
                    ops,
                    &wanted,
                    index.function.as_ref(),
                    &self.protected_formals,
                    &self.fixed_formals,
                    &self.own_out_formals,
                )
            };
            if !admitted {
                return None;
            }
        }
        let outcome = match operands {
            Some(_) if contains_braces(tokens) => Err(Refusal::UnreadValue),
            Some(operands) => self.scalar_form_comma(index, &operands, instruction),
            None => match node.and_then(|node| forms::shape(node).map(|shape| (node, shape))) {
                None => Err(Refusal::UnreadDestination),
                // Braces stand only in a type declaration, an object of an
                // inline type (refused by name below) or a scalar's braced
                // initializer (C11 6.7.9p11), which the declarator reads;
                // every other braced statement keeps its refusal.
                Some((node, shape @ (Shape::TypeDeclaration(_) | Shape::Declarators(_)))) => {
                    self.scalar_form_shape(index, node, &shape, statement, instruction)
                }
                Some(_) if contains_braces(tokens) => Err(Refusal::UnreadValue),
                Some((node, shape)) => {
                    self.scalar_form_shape(index, node, &shape, statement, instruction)
                }
            },
        };
        record_row(json!({
            "function": self.typed_path_function,
            "line": first.line,
            "texts": wanted,
            "position": "scalar-statement-form",
            "old_route": "old_refusal",
            "old_refusal": description,
            "old_admitted": false,
            "new_admitted": outcome.is_ok(),
            "new_refusal": outcome.as_ref().err().map(|refusal| refusal.reason()),
            "disagreement": outcome.is_ok(),
        }));
        outcome.ok()
    }

    /// Card FQ-20: a comma of a `for` clause. Each operand is read as its
    /// own step, compound assignment or plain assignment, in evaluation
    /// order, and the clause is admitted only when [`forms::decide_comma`]
    /// admits every operand; it lowers to the operands' instructions in that
    /// order.
    fn scalar_form_comma(
        &self,
        index: &StatementIndex,
        operands: &[&Value],
        fallback: &LegacyInstruction,
    ) -> Result<Vec<LegacyInstruction>, Refusal> {
        let mut classes = Vec::with_capacity(operands.len());
        let mut lowered = Vec::with_capacity(operands.len());
        for operand in operands {
            if let Some((base, value)) = crate::protected_pointee_step::cursor_slot_step(
                operand,
                index.function.as_ref(),
                &self.protected_formals,
                &self.fixed_formals,
                &self.own_out_formals,
            ) {
                let form = if value.is_some() {
                    Form::Compound
                } else {
                    Form::Step
                };
                let read = self.cursor_step_read(index, base, value);
                classes.push((form, read.destination, read.value));
                lowered.push((Some(base), read));
                continue;
            }
            let (form, place, value) = match forms::shape(operand) {
                Some(Shape::Update { form, place, value }) => (form, place, value),
                Some(Shape::Assignment { place, value }) => (Form::Assignment, place, Some(value)),
                // A comma operand is an expression: no other form, and no
                // form at all, is a store this rule reads.
                Some(Shape::Declarators(_) | Shape::TypeDeclaration(_)) => {
                    return Err(Refusal::Mismatched);
                }
                None => return Err(Refusal::UnreadDestination),
            };
            let read = self.scalar_form_store_read(index, place, value)?;
            classes.push((form, read.destination, read.value));
            lowered.push((None, read));
        }
        forms::decide_comma(&classes)?;
        Ok(lowered
            .into_iter()
            .map(|(cursor_base, read)| match cursor_base {
                Some(base) => self.cursor_step_instruction(base, read.plan, fallback),
                None => self.scalar_form_instruction(read.plan, read.name),
            })
            .collect())
    }

    fn scalar_form_shape(
        &self,
        index: &StatementIndex,
        node: &Value,
        shape: &Shape<'_>,
        statement: bool,
        fallback: &LegacyInstruction,
    ) -> Result<Vec<LegacyInstruction>, Refusal> {
        match shape {
            Shape::TypeDeclaration(node) => {
                decide(
                    Form::TypeDeclaration,
                    forms::type_declaration_class(node, index.function.as_ref()),
                    ValueClass::None,
                )?;
                Ok(vec![LegacyInstruction::NoOp])
            }
            Shape::Update { form, place, value } => {
                if let Some((base, cursor_value)) = crate::protected_pointee_step::cursor_slot_step(
                    node,
                    index.function.as_ref(),
                    &self.protected_formals,
                    &self.fixed_formals,
                    &self.own_out_formals,
                ) {
                    let read = self.cursor_step_read(index, base, cursor_value);
                    decide(*form, read.destination, read.value)?;
                    return Ok(vec![
                        self.cursor_step_instruction(base, read.plan, fallback),
                    ]);
                }
                Ok(vec![self.scalar_form_store(index, *form, place, *value)?])
            }
            Shape::Assignment { place, value } => Ok(vec![self.scalar_form_store(
                index,
                Form::Assignment,
                place,
                Some(value),
            )?]),
            Shape::Declarators(declarations) => {
                let form = if declarations.len() == 1 {
                    Form::Declaration
                } else {
                    Form::Declarators
                };
                if form == Form::Declarators && !statement {
                    return Err(Refusal::Mismatched);
                }
                // An object of a type the statement defines inline is rule
                // 11f's, whatever its class.
                if declarations
                    .iter()
                    .any(|declaration| matches!(kind(declaration), "RecordDecl" | "EnumDecl"))
                {
                    decide(form, Destination::InlineRecordObject, ValueClass::None)?;
                }
                declarations
                    .iter()
                    .map(|declaration| self.scalar_form_declarator(index, form, declaration))
                    .collect()
            }
        }
    }

    /// One `VarDecl` of a declaration.
    fn scalar_form_declarator(
        &self,
        index: &StatementIndex,
        form: Form,
        declaration: &Value,
    ) -> Lowered {
        if kind(declaration) != "VarDecl" {
            return Err(Refusal::UnreadDestination);
        }
        let name = declaration["name"]
            .as_str()
            .ok_or(Refusal::UnreadDestination)?;
        // Card SCALAR-FORMS-LOCAL-ADDRESS-POINTER: a pointer local initialized
        // from `&scalar_local` (`T *_vp = &_uva;`) that never escapes, carries
        // no custody, and is only ever directly dereferenced lowers to `NoOp`.
        if !self.protected_formals.contains(name)
            && !self.descriptor_names.contains(name)
            && let Some(target) = crate::scalar_local_address_pointer::verified_declaration(
                declaration,
                index.local_address_pointers(),
            )
            && !self.protected_formals.contains(&target.target_name)
            && !self.descriptor_names.contains(&target.target_name)
        {
            return Ok(LegacyInstruction::NoOp);
        }
        let never_bound = |name: &str| self.joined_never_bound(name);
        let mut reader = index.reader(&never_bound);
        reader.unevaluated_queries = true;
        let destination = self.scalar_form_object(index, declaration, name, &reader);
        let initializers = crate::typed_c_ast::children(declaration);
        // C11 6.7.9p11: a scalar's initializer may be enclosed in braces;
        // the braced list of one expression is that expression.
        let initializers = match initializers {
            [list] if kind(list) == "InitListExpr" && destination == Destination::ScalarObject => {
                match crate::typed_c_ast::children(list) {
                    [one] => std::slice::from_ref(one),
                    _ => initializers,
                }
            }
            _ => initializers,
        };
        let value = match initializers {
            [] => ValueClass::None,
            [value] => {
                if reader.expression(value).is_some() {
                    ValueClass::Scalar
                } else {
                    forms::refused_value_class(value)
                }
            }
            _ => ValueClass::Unread,
        };
        decide(form, destination, value)?;
        reader.plan.scalar.destination = Some(name.to_owned());
        Ok(self.scalar_form_instruction(reader.plan, Some(name)))
    }

    /// Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP**: the reading of a
    /// sound derived-pointer cursor step (`(*pp)++`, `++(*pp)`, `*pp += E`)
    /// through a non-owned `T **` cursor slot formal `base`. Checks `base`'s
    /// liveness as a write-through-pointer base and validates any offset
    /// expression `value` as a pure scalar expression.
    fn cursor_step_read<'v>(
        &self,
        index: &StatementIndex,
        base: &str,
        value: Option<&'v Value>,
    ) -> StoreRead<'v> {
        let never_bound = |name: &str| self.joined_never_bound(name);
        let mut reader = index.reader(&never_bound);
        reader.unevaluated_queries = true;
        if !reader.plan.scalar.bases.iter().any(|known| known == base) {
            reader.plan.scalar.bases.push(base.to_owned());
        }
        reader.plan.scalar.writes_through_pointer = true;
        reader.plan.accesses += 1;
        let value_class = match value {
            None => ValueClass::None,
            Some(value) => {
                if reader.expression(value).is_some() {
                    ValueClass::Scalar
                } else {
                    forms::refused_value_class(value)
                }
            }
        };
        StoreRead {
            destination: Destination::ScalarPath,
            value: value_class,
            plan: reader.plan,
            name: None,
        }
    }

    /// Card **FORMAL-MUTATION-POINTER-TO-POINTER-STEP**: lower an admitted
    /// cursor step to a rule-10v `PointerStore` (`same-object-derived`), so
    /// transfer enforces an untracked owner and no tracked binding rooted at
    /// `base`, forgets stale bindings of `*base`, falls back byte-for-byte to
    /// `fallback` if any premise fails, and withholds `Borrowed` summary
    /// publication.
    fn cursor_step_instruction(
        &self,
        base: &str,
        plan: StatementPlan,
        fallback: &LegacyInstruction,
    ) -> LegacyInstruction {
        LegacyInstruction::PointerStore {
            store: crate::pointer_store::PointerStore {
                root: base.to_owned(),
                place: format!("*{base}"),
                owner: Some(crate::indirect_chain_access::AccessChain {
                    root: base.to_owned(),
                    dereferenced_root: true,
                    // `cursor_slot_formal` proved from the Clang AST that `base` is an
                    // unowned `ParmVarDecl` never assigned, addressed, aliased, or passed
                    // to a call in this body (the lexical `never_bound` scan conservatively
                    // excludes `base` because `(*base)++` contains `++` beside `base`).
                    // `root_untracked_only: true` still rejects any runtime binding of `base`.
                    root_never_bound: true,
                    root_bound_untracked: false,
                    root_untracked_only: true,
                    links: Vec::new(),
                    member: "*".to_owned(),
                }),
                value: "same-object-derived",
                name: None,
                tracked_out: None,
                needs_nonnull: false,
            },
            access: Box::new(self.scalar_form_instruction(plan, None)),
            fallback: Box::new(fallback.clone()),
        }
    }

    /// A step, compound assignment or plain assignment of `place`.
    fn scalar_form_store(
        &self,
        index: &StatementIndex,
        form: Form,
        place: &Value,
        value: Option<&Value>,
    ) -> Lowered {
        let read = self.scalar_form_store_read(index, place, value)?;
        decide(form, read.destination, read.value)?;
        Ok(self.scalar_form_instruction(read.plan, read.name))
    }

    /// The reading of a store of `place` (with `value`, `None` for a step):
    /// its classes, before the decision, and the reader's plan.
    fn scalar_form_store_read<'v>(
        &self,
        index: &'v StatementIndex,
        place: &'v Value,
        value: Option<&Value>,
    ) -> Result<StoreRead<'v>, Refusal> {
        let never_bound = |name: &str| self.joined_never_bound(name);
        let mut reader = index.reader(&never_bound);
        reader.unevaluated_queries = true;
        let bare = strip(place).ok_or(Refusal::UnreadDestination)?;
        // Card SCALAR-FORMS-ADDRESS-DEREF-PLACE: C11 6.5.3.2p3 `*(&X)` is the
        // named object `X` with `X`'s own class, never a pointer dereference.
        let bare = crate::address_deref_place::unwrap_named_object(bare).unwrap_or(bare);
        // Card SCALAR-FORMS-LOCAL-ADDRESS-POINTER: `*_vp` where `_vp` is a
        // verified frame-local scalar-address pointer (`T *_vp = &_uva;`)
        // lowers to `_uva`'s own scalar place.
        let local_addr_target =
            crate::scalar_local_address_pointer::unwrap_deref(bare, index.local_address_pointers())
                .filter(|target| {
                    !self.protected_formals.contains(&target.target_name)
                        && !self.descriptor_names.contains(&target.target_name)
                });
        let named = if let Some(target) = local_addr_target {
            Some((target.target_id.as_str(), target.target_name.as_str()))
        } else {
            (kind(bare) == "DeclRefExpr")
                .then(|| {
                    Some((
                        bare["referencedDecl"]["id"].as_str()?,
                        bare["referencedDecl"]["name"].as_str()?,
                    ))
                })
                .flatten()
        };
        let destination = match named {
            Some((id, name)) => {
                if local_addr_target.is_none()
                    && !matches!(
                        bare["referencedDecl"]["kind"].as_str(),
                        Some("VarDecl" | "ParmVarDecl")
                    )
                {
                    Destination::Unread
                } else {
                    self.scalar_form_name(index.function.as_ref(), id, name, &reader)
                }
            }
            None => match forms::scalar_class(bare, &|node| reader.scalar(node)) {
                Some(class) => class,
                None => Destination::ScalarPath,
            },
        };
        // The place first: a named scalar sets the destination, a path its
        // bases and per-hop obligations (read and written alike).
        let place_read = matches!(
            destination,
            Destination::ScalarObject | Destination::ScalarPath
        ) && reader.store(place).is_some();
        let destination = if place_read {
            destination
        } else if matches!(
            destination,
            Destination::ScalarObject | Destination::ScalarPath
        ) {
            Destination::Unread
        } else {
            destination
        };
        let value_class = match value {
            None => ValueClass::None,
            Some(value) => {
                if reader.expression(value).is_some() {
                    ValueClass::Scalar
                } else {
                    forms::refused_value_class(value)
                }
            }
        };
        let name = named
            .map(|(_, name)| name)
            .filter(|_| destination == Destination::ScalarObject);
        Ok(StoreRead {
            destination,
            value: value_class,
            plan: reader.plan,
            name,
        })
    }

    /// The class of a named object, with the parser's own premises: a
    /// protected formal and a tracked descriptor are never this rule's.
    fn scalar_form_name(
        &self,
        function: &Value,
        id: &str,
        name: &str,
        reader: &crate::typed_access_path::Reader<'_>,
    ) -> Destination {
        if self.protected_formals.contains(name) || self.descriptor_names.contains(name) {
            return Destination::ProtectedFormal;
        }
        forms::object_class(function, id, name, &|node| reader.scalar(node))
    }

    fn scalar_form_object(
        &self,
        index: &StatementIndex,
        declaration: &Value,
        name: &str,
        reader: &crate::typed_access_path::Reader<'_>,
    ) -> Destination {
        let Some(id) = declaration["id"].as_str() else {
            return Destination::Unread;
        };
        self.scalar_form_name(index.function.as_ref(), id, name, reader)
    }

    /// The lowering of an admitted plan: a named object's write with no
    /// access is `ForgetScalar`; every other plan is the typed reader's
    /// `IndirectScalarAccess`, its bases and chains carrying their per-hop
    /// obligations and a write through a pointer the refusal's frame.
    fn scalar_form_instruction(
        &self,
        plan: StatementPlan,
        name: Option<&str>,
    ) -> LegacyInstruction {
        let destination = name.map(str::to_owned);
        if plan.accesses == 0 {
            return match destination {
                Some(destination) => LegacyInstruction::ForgetScalar { destination },
                None => LegacyInstruction::NoOp,
            };
        }
        LegacyInstruction::IndirectScalarAccess {
            typed_alternative: None,
            alias_reads: plan
                .scalar
                .record_bases
                .iter()
                .filter_map(|base| self.read_alias(Some(base)))
                .collect(),
            bases: plan.scalar.bases,
            destination,
            frame: plan
                .scalar
                .writes_through_pointer
                .then(|| RefusedWrites::Sparing(self.frame_protected.clone())),
            chains: plan.chains,
            borrowed_destination: false,
            readback: None,
        }
    }
}
