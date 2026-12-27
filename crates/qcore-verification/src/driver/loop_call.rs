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

//! The argument-passing call of the sequential route (card
//! `LOOP-SUMMARY-EMISSION`, review row `R06`): `NAME(ARG, …);`, where `NAME`
//! has a loop bounded by one of its parameters
//! (`source.loop-summary.v1`, `super::loop_summary`).
//!
//! # What is admitted
//!
//! * The callee returns `unit`, and its body is acquisitions, drops,
//!   summarized loops and the final `return;`. It calls nothing, it has at
//!   least one parameter-bounded loop, and every parameter is an integer;
//!   `isize` and `usize` need the recorded target.
//! * An argument is an integer literal, which takes the parameter's type, or a
//!   constant `let`, which is an `i32` and is passed to an `i32` parameter
//!   only. Either must be a value the parameter can hold (`Q020`); nothing is
//!   wrapped, truncated or converted.
//! * The call stands at the top level of a body.
//!
//! Every other argument-passing call keeps the `Q500` it had.
//!
//! # What the caller is charged
//!
//! The callee's checked summary, whose total is the *maximum's*, not the
//! argument's: `AtMost(TYPE::MAX)` covers every count the argument can name
//! (`QCore.SourceLoopEmission.emitted_count_is_covered`). The reference
//! observation is exact instead: it is the trace of the iterations that run.

use super::*;
use qcore_core::bounded_call::{
    BoundedCall, BoundedCallRefusal, BoundedEvent, BoundedFunction, BoundedStep, MAX_CALL_EVENTS,
};
use qcore_core::scalar_types::ScalarType;
use std::ops::Range;
use std::sync::Arc;

/// Why a function body is being lowered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// The module declares it.
    Declared,
    /// An argument-passing call needs its emitted form. Such a body calls
    /// nothing, so lowering it never lowers another callee.
    Callee,
}

/// One parameter-bounded loop, as the lowering recorded it: the operations of
/// its one representative iteration.
pub(super) struct MaximumLoop {
    pub(super) parameter: String,
    pub(super) operations: Range<usize>,
}

enum Argument {
    Literal(i128),
    Constant(String),
}

/// A call this module reads: its callee has a summarized loop and parameters.
pub(super) struct LoopCall {
    callee: String,
    arguments: Vec<Argument>,
}

fn unemittable(span: Span, callee: &str, why: &str) -> SourceDiagnostic {
    diagnostic(
        SemanticPass::CEmission,
        span,
        format!("`{callee}` cannot be called with arguments in the executable subset: {why}"),
    )
}

/// The arguments of `NAME(ARG, …);`, or `None` for any other statement.
fn read_arguments(tokens: &[Token]) -> Option<(String, Vec<Argument>)> {
    let [
        Token {
            kind: TokenKind::Word(name),
            ..
        },
        Token {
            kind: TokenKind::Symbol(Symbol::LeftParen),
            ..
        },
        inner @ ..,
        Token {
            kind: TokenKind::Symbol(Symbol::RightParen),
            ..
        },
        Token {
            kind: TokenKind::Symbol(Symbol::Semicolon),
            ..
        },
    ] = tokens
    else {
        return None;
    };
    let arguments = inner
        .split(|token| token.kind == TokenKind::Symbol(Symbol::Comma))
        .map(|argument| match argument {
            [
                Token {
                    kind: TokenKind::Integer(value),
                    ..
                },
            ] => value.parse().ok().map(Argument::Literal),
            [
                Token {
                    kind: TokenKind::Symbol(Symbol::Minus),
                    ..
                },
                Token {
                    kind: TokenKind::Integer(value),
                    ..
                },
            ] => value
                .parse::<i128>()
                .ok()
                .map(|value| Argument::Literal(-value)),
            [
                Token {
                    kind: TokenKind::Word(name),
                    ..
                },
            ] => Some(Argument::Constant(name.clone())),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some((name.clone(), arguments))
}

impl FunctionLowering<'_> {
    /// Read an argument-passing call to a function with a summarized loop.
    /// `None` leaves the statement to the refusal it has always had.
    pub(super) fn read_loop_call(
        &self,
        tokens: &[Token],
        position: ArmPosition,
    ) -> Option<LoopCall> {
        if position.conditional() || self.role == Role::Callee {
            return None;
        }
        let (callee, arguments) = read_arguments(tokens)?;
        let shadowed = self.local_usage_names.contains_key(&callee)
            || self
                .typed_declaration
                .parameters
                .iter()
                .any(|parameter| parameter.name == callee);
        // A name that is not a constant of this body is not an argument here,
        // this function's own parameters included.
        let read = arguments.iter().all(|argument| match argument {
            Argument::Literal(_) => true,
            Argument::Constant(name) => self.constants.contains_key(name),
        });
        let summarizes = self.parsed.declarations.iter().any(|declaration| {
            declaration.value.kind == DeclarationKind::Function
                && declaration.value.name == callee
                && !declaration.value.parameters.is_empty()
                && declaration.value.body.as_ref().is_some_and(|body| {
                    body.statements.iter().any(|statement| {
                        loop_summary::is_summary_loop_attribute(self.parsed, statement)
                    })
                })
        });
        (!shadowed && read && summarizes).then_some(LoopCall { callee, arguments })
    }

    /// Lower the call into every model the route checks.
    pub(super) fn lower_loop_call(
        &mut self,
        span: Span,
        call: &LoopCall,
        output: &mut SequenceLowering,
    ) -> Result<(), SourceDiagnostic> {
        let name = &call.callee;
        let declaration = self
            .parsed
            .declarations
            .iter()
            .find(|declaration| {
                declaration.value.kind == DeclarationKind::Function
                    && declaration.value.name == *name
            })
            .expect("`read_loop_call` found this function");
        let typed_declaration = self
            .typed
            .declarations
            .iter()
            .find(|candidate| candidate.name == *name)
            .expect("elaboration preserves declarations");
        let (semantics, loops) = synthesize_function_with_loops(
            self.parsed,
            declaration,
            typed_declaration,
            self.typed,
            self.errors,
            self.target,
            Role::Callee,
        )?;
        let function = bounded_function(
            span,
            declaration,
            typed_declaration,
            &semantics,
            &loops,
            self.target,
        )?;

        let mut values = Vec::new();
        let mut demands = Vec::new();
        for (index, argument) in call.arguments.iter().enumerate() {
            let (value, demand) = match argument {
                Argument::Literal(value) => (*value, UsageExpr::Unit),
                Argument::Constant(constant) => {
                    if let Some(ty) = function.parameters().get(index)
                        && *ty != ScalarType::I32
                    {
                        return Err(diagnostic(
                            SemanticPass::OrdinaryTypes,
                            span,
                            format!(
                                "argument {} is the constant `{constant}`, an `i32`, and the \
                                 parameter is a `{ty}`; no argument is converted",
                                index + 1
                            ),
                        ));
                    }
                    (
                        i128::from(self.constants[constant]),
                        UsageExpr::Variable(self.local_usage_names[constant].clone()),
                    )
                }
            };
            values.push(value);
            demands.push(demand);
        }
        let bounded = BoundedCall::new(Arc::new(function), values, self.call_epoch)
            .map_err(|refusal| call_refusal(span, name, &refusal))?;
        // The next call's identities start where this one's end.
        self.call_epoch = bounded.epochs().end;
        self.call_events = self.call_events.saturating_add(bounded.event_count());
        if self.call_events > MAX_CALL_EVENTS {
            return Err(call_refusal(span, name, &BoundedCallRefusal::TooManyEvents));
        }

        let usage_name = format!("$function:{}", typed_declaration.symbol.0);
        self.usage_declarations
            .insert(usage_name.clone(), Usage::MANY);
        if self.counters.reachable {
            output.demands.push((
                UsageExpr::Apply {
                    function: Box::new(UsageExpr::Variable(usage_name)),
                    parameter_usages: typed_declaration
                        .parameters
                        .iter()
                        .map(|parameter| semantics.usage_declarations[&parameter.name])
                        .collect(),
                    arguments: demands,
                },
                true,
            ));
        }
        // The whole-program summary composes the callee's flow between these
        // two segments; the caller's derived bounds have to contain it.
        let [callee_flow] = semantics.resource_segments.as_slice() else {
            return Err(unemittable(span, name, "it calls another function"));
        };
        self.counters.peak_live = self.counters.peak_live.max(
            self.counters
                .live
                .saturating_add(callee_flow.peak().get("resources")),
        );
        self.counters.total = self
            .counters
            .total
            .saturating_add(callee_flow.total().get("allocations"));
        self.resource_segments
            .push(std::mem::take(&mut output.flow));
        self.calls.push(CallSite {
            callee: typed_declaration.symbol,
            arguments: Vec::new(),
            result: None,
            span,
            conditional: false,
        });
        output.lowering.push(SourceOp::BoundedCall(bounded));
        Ok(())
    }
}

fn call_refusal(span: Span, callee: &str, refusal: &BoundedCallRefusal) -> SourceDiagnostic {
    match refusal {
        BoundedCallRefusal::ArgumentCount { .. }
        | BoundedCallRefusal::ArgumentOutOfRange { .. } => diagnostic(
            SemanticPass::OrdinaryTypes,
            span,
            format!("the call of `{callee}` is refused: {refusal}"),
        ),
        BoundedCallRefusal::TooManyEvents => SourceDiagnostic {
            code: "Q098",
            pass: SemanticPass::Loop,
            span,
            message: format!("the call of `{callee}` is refused: {refusal}"),
        },
        BoundedCallRefusal::Identity(_) | BoundedCallRefusal::IdentityCollision(_) => {
            SourceDiagnostic {
                code: "Q099",
                pass: SemanticPass::Loop,
                span,
                message: format!("the call of `{callee}` is refused: {refusal}"),
            }
        }
        other => unemittable(span, callee, &other.to_string()),
    }
}

/// The callee's emitted form, read from the operations its own check recorded:
/// a representative iteration becomes the loop it represents, and everything
/// else stays straight-line.
fn bounded_function(
    span: Span,
    declaration: &Located<SourceDeclaration>,
    typed_declaration: &TypedSourceDeclaration,
    semantics: &FunctionSemantics,
    loops: &[MaximumLoop],
    target: Option<&RecordedTarget>,
) -> Result<BoundedFunction, SourceDiagnostic> {
    let name = &declaration.value.name;
    let refuse = |why: &str| unemittable(span, name, why);
    if typed_declaration
        .result_type
        .as_ref()
        .and_then(|annotation| annotation.executable_type())
        != Some(ExecutableResultType::Unit)
    {
        return Err(refuse("its result is not `unit`"));
    }
    let mut parameters = Vec::new();
    for parameter in &declaration.value.parameters {
        let written = parameter.type_source.trim();
        parameters.push(ScalarType::parse(written).ok_or_else(|| {
            refuse(&format!(
                "parameter `{}` is `{written}`, not an integer",
                parameter.name.value
            ))
        })?);
    }
    let [operations @ .., SourceOp::Return(_)] = semantics.lowering.operations() else {
        return Err(refuse("its body does not end in one `return;`"));
    };
    let mut errors = BTreeSet::new();
    let mut read = |operations: &[SourceOp]| {
        operations
            .iter()
            .map(|operation| match operation {
                SourceOp::Acquire {
                    resource,
                    succeeds: true,
                    error,
                } => {
                    errors.insert(error.clone());
                    Ok(BoundedEvent::Acquire(*resource))
                }
                SourceOp::Drop(resource) => Ok(BoundedEvent::Release(*resource)),
                _ => Err(refuse(
                    "its body holds a statement other than a succeeding acquisition, a `drop` and \
                     a summarized loop",
                )),
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let mut steps = Vec::new();
    let mut at = 0;
    for bounded in loops {
        let parameter = declaration
            .value
            .parameters
            .iter()
            .position(|parameter| parameter.name.value == bounded.parameter)
            .ok_or_else(|| refuse("a loop's bound is not one of its parameters"))?;
        steps.extend(
            read(&operations[at..bounded.operations.start])?
                .into_iter()
                .map(BoundedStep::Event),
        );
        steps.push(BoundedStep::Loop {
            parameter,
            body: read(&operations[bounded.operations.clone()])?,
        });
        at = bounded.operations.end;
    }
    steps.extend(read(&operations[at..])?.into_iter().map(BoundedStep::Event));
    if errors.len() > 1 {
        return Err(refuse(
            "its acquisitions name more than one error, and one call has one cleanup edge",
        ));
    }
    BoundedFunction::new(name.clone(), parameters, errors.pop_first(), steps, target)
        .map_err(|refusal| refuse(&refusal.to_string()))
}
