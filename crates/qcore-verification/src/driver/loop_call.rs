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
//!   summarized loops, forwarding calls and the final `return;`. It has at
//!   least one parameter-bounded loop or forwarding call, and every parameter
//!   is an integer; `isize` and `usize` need the recorded target.
//! * An argument is an integer literal, which takes the parameter's type, or a
//!   constant `let`, which is an `i32` and is passed to an `i32` parameter
//!   only. Either must be a value the parameter can hold (`Q020`); nothing is
//!   wrapped, truncated or converted.
//! * An argument may also be the calling function's own parameter (cards
//!   `LOOP-SUMMARY-PARAMETER-FORWARDING` and `LOOP-SUMMARY-LONGER-CALL-CHAIN`),
//!   when the callee's parameter holds every value of it. Acyclic forwarding
//!   chains of any length are admitted; recursion is refused by name before any
//!   callee is lowered. A called function that passes a literal only keeps its
//!   `Q500`. Any refusal of a forwarding call's arguments is the `Q500` a
//!   forwarded parameter always had.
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
//!
//! # Checking a function that forwards
//!
//! It is checked once, whatever it is called with, so its own models see a
//! *representative* call that passes 1 for each forwarded parameter, as a
//! parameter-bounded loop is one representative iteration
//! (`super::loop_summary`). It is never run: a function with parameters is not
//! the entry. A call with known arguments checks and observes the composed form.

use super::*;
use qcore_core::bounded_call::{
    BoundedCall, BoundedCallRefusal, BoundedEvent, BoundedFunction, BoundedStep, ForwardedArgument,
    MAX_CALL_EVENTS, check_forward,
};
use qcore_core::scalar_types::ScalarType;
use std::ops::Range;
use std::sync::Arc;

/// Why a function body is being lowered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// The module declares it.
    Declared,
    /// An argument-passing call needs its emitted form. Such a body makes
    /// forwarding calls only; recursion is refused by name via `active_callees`.
    Callee,
}

/// A step whose emitted form depends on a parameter, as the lowering recorded
/// it, and the operations that represent it.
#[derive(Clone)]
pub(super) struct RunTimeStep {
    pub(super) operations: Range<usize>,
    pub(super) kind: RunTimeKind,
}

#[derive(Clone)]
pub(super) enum RunTimeKind {
    /// A parameter-bounded loop; the operations are one iteration's.
    Loop { parameter: String },
    /// A forwarding call, with the flow of its callee's summary.
    Call {
        function: Arc<BoundedFunction>,
        arguments: Vec<ForwardedArgument>,
        flow: Flow,
    },
    /// A branch (`SourceOp::Branch`) with the run-time steps recorded in each
    /// arm (card `LOOP-SUMMARY-ARM-EMISSION`).
    Branch {
        then_steps: Vec<RunTimeStep>,
        else_steps: Vec<RunTimeStep>,
    },
}

enum Argument {
    Literal(i128),
    Constant(String),
    /// The calling function's own parameter, at this position.
    Parameter(usize),
}

/// A call this module reads: its callee has a summarized loop and parameters.
pub(super) struct LoopCall {
    callee: String,
    arguments: Vec<Argument>,
    /// Whether an argument is the caller's own parameter.
    forwards: bool,
}

fn unemittable(span: Span, callee: &str, why: &str) -> SourceDiagnostic {
    diagnostic(
        SemanticPass::CEmission,
        span,
        format!("`{callee}` cannot be called with arguments in the executable subset: {why}"),
    )
}

/// The arguments of `NAME(ARG, …);`, or `None` for any other statement. A name
/// reads as a constant until its function says what it is.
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

/// The function `name` that takes parameters, if the module declares it.
fn function_with_parameters<'a>(
    parsed: &'a SourceProgram,
    name: &str,
) -> Option<&'a SourceDeclaration> {
    parsed
        .declarations
        .iter()
        .map(|declaration| &declaration.value)
        .find(|declaration| {
            declaration.kind == DeclarationKind::Function
                && declaration.name == name
                && !declaration.parameters.is_empty()
        })
}

fn has_summary_loop_in(parsed: &SourceProgram, statements: &[Located<StatementKind>]) -> bool {
    statements.iter().any(|statement| {
        loop_summary::is_summary_loop_attribute(parsed, statement)
            || statement
                .value
                .nested_blocks()
                .iter()
                .any(|block| has_summary_loop_in(parsed, &block.statements))
    })
}

fn has_summary_loop(parsed: &SourceProgram, function: &SourceDeclaration) -> bool {
    function
        .body
        .as_ref()
        .is_some_and(|body| has_summary_loop_in(parsed, &body.statements))
}

/// Whether `function` writes a call that passes its own parameter to a function
/// that has or forwards to a summarized loop. Its lowering decides whether that
/// call is admitted.
fn has_forwarding_call(parsed: &SourceProgram, function: &SourceDeclaration) -> bool {
    let mut visiting = BTreeSet::new();
    visiting.insert(function.name.as_str());
    has_forwarding_call_in(parsed, function, &mut visiting)
}

fn has_forwarding_call_in<'a>(
    parsed: &'a SourceProgram,
    function: &'a SourceDeclaration,
    visiting: &mut BTreeSet<&'a str>,
) -> bool {
    function.body.as_ref().is_some_and(|body| {
        body.statements.iter().any(|statement| {
            statement_tokens(parsed, statement.span)
                .ok()
                .and_then(|tokens| read_arguments(&tokens))
                .is_some_and(|(callee, arguments)| {
                    arguments.iter().any(|argument| {
                        matches!(argument, Argument::Constant(name)
                            if function.parameters.iter().any(|own| own.name.value == *name))
                    }) && function_with_parameters(parsed, &callee).is_some_and(|callee| {
                        if has_summary_loop(parsed, callee) {
                            return true;
                        }
                        if !visiting.insert(callee.name.as_str()) {
                            return false;
                        }
                        let found = has_forwarding_call_in(parsed, callee, visiting);
                        visiting.remove(callee.name.as_str());
                        found
                    })
                })
        })
    })
}

impl FunctionLowering<'_> {
    /// Read an argument-passing call to a function with a summarized loop.
    /// `None` leaves the statement to the refusal it has always had.
    pub(super) fn read_loop_call(
        &self,
        tokens: &[Token],
        position: ArmPosition,
    ) -> Option<LoopCall> {
        if position.conditional() {
            return None;
        }
        let (callee, mut arguments) = read_arguments(tokens)?;
        let shadowed = self.local_usage_names.contains_key(&callee)
            || self
                .typed_declaration
                .parameters
                .iter()
                .any(|parameter| parameter.name == callee);
        // A name is a constant of this body or this function's own parameter;
        // any other is not an argument here.
        let mut forwards = false;
        for argument in &mut arguments {
            let Argument::Constant(name) = argument else {
                continue;
            };
            if self.constants.contains_key(name) {
                continue;
            }
            if self.local_usage_names.contains_key(name) || self.owners.contains_key(name) {
                return None;
            }
            let index = self
                .typed_declaration
                .parameters
                .iter()
                .position(|parameter| parameter.name == *name)?;
            *argument = Argument::Parameter(index);
            forwards = true;
        }
        if self.role == Role::Callee && !forwards {
            return None;
        }
        let function = function_with_parameters(self.parsed, &callee)?;
        let runs =
            has_summary_loop(self.parsed, function) || has_forwarding_call(self.parsed, function);
        (!shadowed && runs).then_some(LoopCall {
            callee,
            arguments,
            forwards,
        })
    }

    /// Why a call that would run a parameter-bounded loop is refused, when a
    /// branch arm is the reason (card `LOOP-SUMMARY-IN-ARM`). `None` leaves the
    /// statement to its general refusal, at the same code.
    pub(super) fn refuse_loop_call(
        &self,
        span: Span,
        tokens: &[Token],
        position: ArmPosition,
    ) -> Option<SourceDiagnostic> {
        let (callee, _) = read_arguments(tokens)?;
        let function = function_with_parameters(self.parsed, &callee)?;
        let why = if position.conditional()
            && (has_summary_loop(self.parsed, function)
                || has_forwarding_call(self.parsed, function))
        {
            "a call that passes a loop's count stands at the top level of a body, and this one \
             is in a branch arm or after a branch one arm of which returns"
        } else {
            return None;
        };
        Some(unemittable(span, &callee, why))
    }

    /// Lower the call into every model the route checks.
    pub(super) fn lower_loop_call(
        &mut self,
        span: Span,
        call: &LoopCall,
        output: &mut SequenceLowering,
    ) -> Result<(), SourceDiagnostic> {
        let name = &call.callee;
        if self.active_callees.contains(name) {
            return Err(unemittable(
                span,
                name,
                "the forwarding call chain is recursive",
            ));
        }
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
        let (semantics, steps) = synthesize_function_with_loops(
            self.parsed,
            declaration,
            typed_declaration,
            self.typed,
            self.errors,
            self.target,
            Role::Callee,
            &self.active_callees,
        )?;
        let function = bounded_function(
            span,
            declaration,
            typed_declaration,
            semantics.lowering.operations(),
            &steps,
            self.target,
        )?;
        // A forwarding call's arguments are refused where a forwarded parameter
        // always was, whatever is wrong with them.
        let argument_refusal = |message: String| {
            if call.forwards {
                unemittable(span, name, &message)
            } else {
                diagnostic(SemanticPass::OrdinaryTypes, span, message)
            }
        };

        let mut passed = Vec::new();
        let mut demands = Vec::new();
        for (index, argument) in call.arguments.iter().enumerate() {
            let (value, demand) = match argument {
                Argument::Literal(value) => (ForwardedArgument::Value(*value), UsageExpr::Unit),
                Argument::Parameter(index) => (
                    ForwardedArgument::Parameter(*index),
                    UsageExpr::Variable(self.typed_declaration.parameters[*index].name.clone()),
                ),
                Argument::Constant(constant) => {
                    if let Some(ty) = function.parameters().get(index)
                        && *ty != ScalarType::I32
                    {
                        return Err(argument_refusal(format!(
                            "argument {} is the constant `{constant}`, an `i32`, and the \
                             parameter is a `{ty}`; no argument is converted",
                            index + 1
                        )));
                    }
                    (
                        ForwardedArgument::Value(i128::from(self.constants[constant])),
                        UsageExpr::Variable(self.local_usage_names[constant].clone()),
                    )
                }
            };
            passed.push(value);
            demands.push(demand);
        }
        let function = Arc::new(function);
        if call.forwards {
            let parameters = scalar_parameters(span, self.declaration())?;
            check_forward(&parameters, &function, &passed, self.target)
                .map_err(|refusal| argument_refusal(refusal.to_string()))?;
        }
        let values = passed
            .iter()
            .map(|argument| match argument {
                ForwardedArgument::Value(value) => *value,
                // The representative call: every integer type holds 1.
                ForwardedArgument::Parameter(_) => 1,
            })
            .collect();
        let bounded = BoundedCall::new(Arc::clone(&function), values, self.call_epoch)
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
        let callee_flow = composed_flow(span, name, &semantics.resource_segments, &steps)?;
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
        if call.forwards {
            let at = output.lowering.len();
            output.run_time_steps.push(RunTimeStep {
                operations: at..at + 1,
                kind: RunTimeKind::Call {
                    function,
                    arguments: passed,
                    flow: callee_flow,
                },
            });
        }
        output.lowering.push(SourceOp::BoundedCall(bounded));
        Ok(())
    }

    /// The declaration being lowered.
    fn declaration(&self) -> &SourceDeclaration {
        function_with_parameters(self.parsed, &self.typed_declaration.name)
            .expect("a function that forwards a parameter has one")
    }
}

/// A callee's whole flow: its own segments with each forwarding call's summary
/// between them, as the whole-program summary composes them.
fn composed_flow(
    span: Span,
    callee: &str,
    segments: &[Flow],
    steps: &[RunTimeStep],
) -> Result<Flow, SourceDiagnostic> {
    let calls = steps
        .iter()
        .filter_map(|step| match &step.kind {
            RunTimeKind::Call { flow, .. } => Some(flow),
            RunTimeKind::Loop { .. } | RunTimeKind::Branch { .. } => None,
        })
        .collect::<Vec<_>>();
    let [first, rest @ ..] = segments else {
        return Err(unemittable(span, callee, "it has no resource flow"));
    };
    if rest.len() != calls.len() {
        return Err(unemittable(span, callee, "it calls another function"));
    }
    let mut flow = first.clone();
    for (called, segment) in calls.into_iter().zip(rest) {
        flow = flow
            .then(called)
            .and_then(|with_call| with_call.then(segment))
            .map_err(|error| SourceDiagnostic {
                code: "Q200",
                pass: SemanticPass::ResourceFlow,
                span,
                message: error.to_string(),
            })?;
    }
    Ok(flow)
}

/// A function that forwards a parameter has to have a form a call of it could
/// run. Any other function is checked by the call that reaches it.
pub(super) fn check_forwarding_function(
    declaration: &Located<SourceDeclaration>,
    typed_declaration: &TypedSourceDeclaration,
    operations: &[SourceOp],
    steps: &[RunTimeStep],
    target: Option<&RecordedTarget>,
) -> Result<(), SourceDiagnostic> {
    if !steps
        .iter()
        .any(|step| matches!(step.kind, RunTimeKind::Call { .. }))
    {
        return Ok(());
    }
    bounded_function(
        declaration.span,
        declaration,
        typed_declaration,
        operations,
        steps,
        target,
    )
    .map(|_| ())
}

fn scalar_parameters(
    span: Span,
    declaration: &SourceDeclaration,
) -> Result<Vec<ScalarType>, SourceDiagnostic> {
    declaration
        .parameters
        .iter()
        .map(|parameter| {
            let written = parameter.type_source.trim();
            ScalarType::parse(written).ok_or_else(|| {
                unemittable(
                    span,
                    &declaration.name,
                    &format!(
                        "parameter `{}` is `{written}`, not an integer",
                        parameter.name.value
                    ),
                )
            })
        })
        .collect()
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
/// a representative iteration becomes the loop it represents, a representative
/// call the forwarding call, a branch a [`BoundedStep::Branch`] (card
/// `LOOP-SUMMARY-ARM-EMISSION`), and everything else stays straight-line.
fn bounded_function(
    span: Span,
    declaration: &Located<SourceDeclaration>,
    typed_declaration: &TypedSourceDeclaration,
    operations: &[SourceOp],
    run_time_steps: &[RunTimeStep],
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
    let parameters = scalar_parameters(span, &declaration.value)?;
    let mut errors = BTreeSet::new();
    let steps = read_terminating_steps(
        operations,
        run_time_steps,
        &declaration.value,
        &mut errors,
        &refuse,
    )?;
    if errors.len() > 1 {
        return Err(refuse(
            "its acquisitions name more than one error, and one call has one cleanup edge",
        ));
    }
    BoundedFunction::new(name.clone(), parameters, errors.pop_first(), steps, target)
        .map_err(|refusal| refuse(&refusal.to_string()))
}

/// Read a sequence whose paths all end in `return;`: either one trailing
/// `SourceOp::Return(_)` or a final `SourceOp::Branch` whose arms both
/// terminate (as hoisted continuations lower).
fn read_terminating_steps(
    operations: &[SourceOp],
    run_time_steps: &[RunTimeStep],
    declaration: &SourceDeclaration,
    errors: &mut BTreeSet<String>,
    refuse: &impl Fn(&str) -> SourceDiagnostic,
) -> Result<Vec<BoundedStep>, SourceDiagnostic> {
    if let [leading @ .., SourceOp::Return(_)] = operations {
        return read_steps(leading, run_time_steps, declaration, errors, refuse);
    }
    if let (
        [
            leading @ ..,
            SourceOp::Branch {
                condition,
                then_arm,
                else_arm,
            },
        ],
        [
            leading_steps @ ..,
            RunTimeStep {
                operations: branch_range,
                kind:
                    RunTimeKind::Branch {
                        then_steps,
                        else_steps,
                    },
            },
        ],
    ) = (operations, run_time_steps)
        && *branch_range == (leading.len()..operations.len())
    {
        let mut steps = read_steps(leading, leading_steps, declaration, errors, refuse)?;
        let then_arm = read_terminating_steps(then_arm, then_steps, declaration, errors, refuse)?;
        let else_arm = read_terminating_steps(else_arm, else_steps, declaration, errors, refuse)?;
        steps.push(BoundedStep::Branch {
            condition: condition.clone(),
            then_arm,
            else_arm,
        });
        return Ok(steps);
    }
    Err(refuse("its body does not end in one `return;`"))
}

fn read_events(
    ops: &[SourceOp],
    errors: &mut BTreeSet<String>,
    refuse: &impl Fn(&str) -> SourceDiagnostic,
) -> Result<Vec<BoundedEvent>, SourceDiagnostic> {
    ops.iter()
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
                "its body holds a statement other than a succeeding acquisition, a `drop`, a \
                 summarized loop, a branch and a call that forwards its parameter",
            )),
        })
        .collect()
}

fn read_steps(
    operations: &[SourceOp],
    run_time_steps: &[RunTimeStep],
    declaration: &SourceDeclaration,
    errors: &mut BTreeSet<String>,
    refuse: &impl Fn(&str) -> SourceDiagnostic,
) -> Result<Vec<BoundedStep>, SourceDiagnostic> {
    let mut steps = Vec::new();
    let mut at = 0;
    for step in run_time_steps {
        steps.extend(
            read_events(&operations[at..step.operations.start], errors, refuse)?
                .into_iter()
                .map(BoundedStep::Event),
        );
        steps.push(match &step.kind {
            RunTimeKind::Loop { parameter } => BoundedStep::Loop {
                parameter: declaration
                    .parameters
                    .iter()
                    .position(|own| own.name.value == *parameter)
                    .ok_or_else(|| refuse("a loop's bound is not one of its parameters"))?,
                body: read_events(&operations[step.operations.clone()], errors, refuse)?,
            },
            RunTimeKind::Call {
                function,
                arguments,
                ..
            } => {
                if let Some(error) = function.error() {
                    errors.insert(error.to_owned());
                }
                BoundedStep::Call {
                    function: Arc::clone(function),
                    arguments: arguments.clone(),
                }
            }
            RunTimeKind::Branch {
                then_steps,
                else_steps,
            } => {
                let [
                    SourceOp::Branch {
                        condition,
                        then_arm,
                        else_arm,
                    },
                ] = &operations[step.operations.clone()]
                else {
                    return Err(refuse("a branch step does not match a lowered branch"));
                };
                BoundedStep::Branch {
                    condition: condition.clone(),
                    then_arm: read_steps(then_arm, then_steps, declaration, errors, refuse)?,
                    else_arm: read_steps(else_arm, else_steps, declaration, errors, refuse)?,
                }
            }
        });
        at = step.operations.end;
    }
    steps.extend(
        read_events(&operations[at..], errors, refuse)?
            .into_iter()
            .map(BoundedStep::Event),
    );
    Ok(steps)
}
