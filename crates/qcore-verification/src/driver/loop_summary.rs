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

//! `source.loop-summary.v1` on the sequential route (`source.exec12`): the
//! source path into `LoopBoundEvidence` and `summarize_general_loop` (card
//! `CONF-14`, tracker `CONF-SOURCE-LOOP-BOUNDS`, review row `R06`).
//!
//! ```text
//! [| #summarize |]
//! for NAME in 0..BOUND { ( acquisition | drop )* }
//! ```
//!
//! # The two kinds of evidence, and where each comes from
//!
//! The bound decides the evidence ([`qcore_core::source_loop_summary`]):
//!
//! * a **count** — an integer literal or a constant `let` — is
//!   `Exact(count)`. The body runs that many times, so every identity model
//!   (cleanup lowering, ownership, typed errors, usage) is checked on the
//!   unrolled body, and the flow model is given the summary
//!   `summarize_general_loop(body, Exact(count))`, which is compared with the
//!   unrolled flow and must agree. Iteration `k` acquires its own identity
//!   ([`qcore_core::iteration_identity`]). A body that acquires and runs more
//!   than once must be the identity on custody, as under a maximum.
//! * a **parameter** of an integer type is `AtMost(TYPE::MAX)`, the maximum of
//!   `isize`/`usize` being the recorded target's (refused with none, `Q098`).
//!   The count is not known, so the body is not unrolled: the model must admit
//!   the maximum (a nonzero-net body is refused, `Q200`, exactly as
//!   `summarize_general_loop` refuses it), and one iteration must be the
//!   identity on custody (`Q099`, `source_loop::iteration_is_custody_identity`).
//!   Under those two conditions every iteration count from zero to the maximum
//!   leaves the identity models where one iteration leaves them, so the identity
//!   models are checked on one representative iteration and the flow model is
//!   given the summary.
//!
//! # How a maximum-count loop is emitted
//!
//! A parameter exists only in a function that is not the executable entry
//! (the entry takes no parameters, `Q020`). Its representative iteration is a
//! checking device, not an execution claim: the loop runs only when an
//! argument-passing call reaches the function (`super::loop_call`, card
//! `LOOP-SUMMARY-EMISSION`), and then as a C loop over the parameter's value.
//!
//! # A loop inside a branch arm
//!
//! Card `LOOP-SUMMARY-IN-ARM`. An arm is a sequence, and so is a continuation
//! hoisted into the arm that reaches it, so the loop is lowered there as at the
//! top level: the branch joins the arm's flow, whose loop part is the summary,
//! and the arm's identity models. Two things differ:
//!
//! * The body's names end with the loop (`OwnershipOp::Scope`), because the
//!   other arm never bound them. One that still holds a resource is refused, and
//!   a release of an outer resource stays, so an arm that leaks or releases alone
//!   still disagrees at the join (`Q046`).
//! * An arm that a `&&` or `||` writes more than once may not acquire
//!   ([`refuse_repeated_acquisitions`]).
//!
//! # What the body admits
//!
//! An acquisition that succeeds (`qcore_acquire(ID, true, E)`) and a `drop`.
//! Every other statement is refused at `Q097`, and every exit form — `return`,
//! `break`, `continue`, a failing acquisition, a `qcore_check` — by name,
//! because an early exit would make an exact count a maximum one.

use super::loop_call::{RunTimeKind, RunTimeStep};
use super::*;
use qcore_core::iteration_identity::{IdentityRefusal, iteration_identity};
use qcore_core::ownership::OwnershipError;
use qcore_core::resource_accounting::{LoopBoundEvidence, LoopSummaryError};
use qcore_core::scalar_types::ScalarType;
use qcore_core::source_loop::{ITERATION_SCOPE_SEPARATOR, iteration_is_custody_identity};
use qcore_core::source_loop_summary::{
    MAX_EXACT_COUNT, SourceLoopSummaryRefusal, SummaryBound, summarize_source_loop,
};
use qcore_frontend::source_loop::{
    SummaryHeaderBound, is_summary_attribute, read_summary_attribute, read_summary_header,
};

/// The most unrolled body events an exact summarized loop may present. The
/// same number `source.loop.v1` bounds an entry by.
const MAX_UNROLLED_EVENTS: usize = qcore_core::source_loop::MAX_UNROLLED_EVENTS;

fn loop_refusal(code: &'static str, span: Span, message: impl Into<String>) -> SourceDiagnostic {
    SourceDiagnostic {
        code,
        pass: SemanticPass::Loop,
        span,
        message: message.into(),
    }
}

fn flow_refusal(span: Span, message: impl Into<String>) -> SourceDiagnostic {
    SourceDiagnostic {
        code: "Q200",
        pass: SemanticPass::ResourceFlow,
        span,
        message: message.into(),
    }
}

/// One body statement, read.
enum BodyOp {
    Acquire {
        span: Span,
        binding: String,
        resource: ResourceId,
        error: String,
    },
    /// `local` when the dropped name is one this body acquired.
    Drop {
        span: Span,
        place: String,
        local: bool,
    },
}

/// A body binding's own name: `loop_index` is the summarized loop's position in
/// its function. No source name holds the separator, so two names are equal only
/// for one binding of one iteration of one loop.
fn scoped(binding: &str, loop_index: u64, iteration: u64) -> String {
    format!(
        "{binding}{ITERATION_SCOPE_SEPARATOR}{loop_index}{ITERATION_SCOPE_SEPARATOR}{iteration}"
    )
}

/// Whether a statement is the head of `source.loop-summary.v1`: its attribute.
pub(super) fn is_summary_loop_attribute(
    parsed: &SourceProgram,
    statement: &Located<StatementKind>,
) -> bool {
    if !matches!(statement.value, StatementKind::LoopAttribute) {
        return false;
    }
    let Ok(tokens) = statement_tokens(parsed, statement.span) else {
        return false;
    };
    let window = tokens.iter().collect::<Vec<_>>();
    is_summary_attribute(&window)
}

/// Whether the operations acquire a resource, inside a branch included.
fn acquires(operations: &[SourceOp]) -> bool {
    operations.iter().any(|operation| match operation {
        SourceOp::Acquire { .. } => true,
        SourceOp::Branch {
            then_arm, else_arm, ..
        } => acquires(then_arm) || acquires(else_arm),
        _ => false,
    })
}

/// Refuse an acquiring arm that the branch's condition writes more than once.
///
/// `&&` and `||` are eliminated by writing an arm in several places
/// (`build_connective_branch`), and an identity has one acquisition in a
/// function. The cleanup lowering refuses the copy too, without saying why.
pub(super) fn refuse_repeated_acquisitions(
    span: Span,
    condition: &ConditionTree,
    then_arm: &[SourceOp],
    else_arm: &[SourceOp],
) -> Result<(), SourceDiagnostic> {
    let (then_copies, else_copies) = condition.arm_copies();
    if then_copies > 1 && acquires(then_arm) || else_copies > 1 && acquires(else_arm) {
        return Err(loop_refusal(
            "Q097",
            span,
            "a summarized loop that acquires stands in an arm, or after a branch that returns, \
             where this branch's `&&` or `||` writes the statements more than once; each resource \
             identity has one acquisition in a function, so write the condition as nested `if` \
             statements over loops with identities of their own",
        ));
    }
    Ok(())
}

impl FunctionLowering<'_> {
    /// Lower `[| #summarize |] for NAME in 0..BOUND { … }`. `next` is the
    /// statement after the attribute, which must be the `for` it licenses.
    pub(super) fn lower_summary_loop(
        &mut self,
        attribute: &Located<StatementKind>,
        next: Option<&Located<StatementKind>>,
        output: &mut SequenceLowering,
        position: ArmPosition,
    ) -> Result<(), SourceDiagnostic> {
        let attribute_tokens = statement_tokens(self.parsed, attribute.span)?;
        let attribute_window = attribute_tokens.iter().collect::<Vec<_>>();
        read_summary_attribute(&attribute_window, attribute.span)?;
        let Some(statement) = next else {
            return Err(loop_refusal(
                "Q097",
                attribute.span,
                "`[| #summarize |]` licenses the `for` immediately following it, and none follows",
            ));
        };
        let StatementKind::For { body, .. } = &statement.value else {
            return Err(loop_refusal(
                "Q097",
                attribute.span,
                "`[| #summarize |]` licenses the `for` immediately following it, and the next \
                 statement is not a `for`",
            ));
        };
        let span = statement.span;
        let mut header_tokens = statement_tokens(self.parsed, span)?;
        if let Some(brace) = header_tokens
            .iter()
            .position(|token| token.kind == TokenKind::Symbol(Symbol::LeftBrace))
        {
            header_tokens.truncate(brace);
        }
        let header_window = header_tokens.iter().collect::<Vec<_>>();
        let header = read_summary_header(&header_window, span)?;
        let bound = self.summary_bound(&header.bound, &header.variable, span, output)?;
        let operations = self.read_summary_body(&header.variable, body)?;

        // The flow model: the body's flow, then the unedited summary.
        let mut body_flow = Flow::zero();
        for operation in &operations {
            let step = match operation {
                BodyOp::Acquire { .. } => Flow::acquire(
                    Quantity::single("resources", 1),
                    Quantity::single("allocations", 1),
                ),
                BodyOp::Drop { .. } => {
                    Flow::release(Quantity::single("resources", 1), Quantity::zero())
                }
            };
            body_flow = body_flow
                .then(&step)
                .map_err(|error| flow_refusal(span, error.to_string()))?;
        }
        let certificate = summarize_source_loop(&body_flow, bound, self.target).map_err(|refusal| {
            match refusal {
                SourceLoopSummaryRefusal::Bound(bound) => {
                    loop_refusal("Q098", span, bound.to_string())
                }
                SourceLoopSummaryRefusal::Model(LoopSummaryError::NonExactCustody) => flow_refusal(
                    span,
                    format!(
                        "`for {} in 0..…` runs at most a maximum number of times, which may be \
                         zero, and one iteration of its body changes the live resource count; \
                         one exact-net flow cannot describe both zero and one iteration, so a \
                         maximum count is never promoted to an exact live custody \
                         (`summarize_general_loop`, review row R06)",
                        header.variable
                    ),
                ),
                SourceLoopSummaryRefusal::Model(LoopSummaryError::Arithmetic(error)) => {
                    flow_refusal(
                        span,
                        format!(
                            "the summary of `for {} in 0..…` overflows the flow arithmetic: {error}",
                            header.variable
                        ),
                    )
                }
                SourceLoopSummaryRefusal::Model(other) => {
                    flow_refusal(span, format!("the loop summary is refused: {other:?}"))
                }
            }
        })?;

        let own_operations = output.ownership.len();
        let before = output.flow.clone();
        let expected = before
            .then(&certificate.summary)
            .map_err(|error| flow_refusal(span, error.to_string()))?;
        match certificate.evidence {
            LoopBoundEvidence::Exact(count) => {
                self.lower_exact_iterations(&header.variable, span, count, &operations, output)?;
                // The summary and the unrolled flow are two computations of
                // one number; a disagreement is refused, never resolved.
                if output.flow != expected {
                    return Err(flow_refusal(
                        span,
                        "the exact loop summary disagrees with the unrolled body's flow; the \
                         summary is checked rather than trusted",
                    ));
                }
            }
            LoopBoundEvidence::AtMost(_) => {
                let start = output.lowering.len();
                self.lower_representative_iteration(&header.variable, span, &operations, output)?;
                // A step's operations are positions in the function's own
                // sequence, which an arm's are not. A call of a function with a
                // branch has no emitted form (`loop_call::bounded_function`).
                if let SummaryHeaderBound::Name(parameter) = &header.bound
                    && !position.conditional()
                {
                    self.run_time_steps.push(RunTimeStep {
                        operations: start..output.lowering.len(),
                        kind: RunTimeKind::Loop {
                            parameter: parameter.clone(),
                        },
                    });
                }
                let total_before = self.counters.total;
                output.flow = expected;
                self.counters.total = total_before.saturating_add(
                    certificate
                        .summary
                        .total()
                        .get("allocations")
                        .saturating_sub(body_flow.total().get("allocations")),
                );
            }
            _ => {
                return Err(flow_refusal(
                    span,
                    "`source.loop-summary.v1` derives only exact and maximum-count evidence",
                ));
            }
        }
        // The other arm never binds this body's names, and the ownership join
        // compares released bindings too, so in an arm they end with the loop.
        if position.conditional() {
            let body = output.ownership.split_off(own_operations);
            output.ownership.push(OwnershipOp::Scope(body));
        }
        self.summary_loops += 1;
        Ok(())
    }

    /// Resolve the header's bound to the evidence source it is, recording the
    /// read of a named bound as a usage demand.
    fn summary_bound(
        &mut self,
        bound: &SummaryHeaderBound,
        variable: &str,
        span: Span,
        output: &mut SequenceLowering,
    ) -> Result<SummaryBound, SourceDiagnostic> {
        let name = match bound {
            SummaryHeaderBound::Literal(value) => return Ok(SummaryBound::Count(*value)),
            SummaryHeaderBound::Name(name) => name,
        };
        if name == variable {
            return Err(loop_refusal(
                "Q097",
                span,
                format!("`{name}` is the loop's own index and cannot be its bound"),
            ));
        }
        if let Some(&value) = self.constants.get(name) {
            if self.counters.reachable
                && let Some(usage) = self.local_usage_names.get(name)
            {
                output
                    .demands
                    .push((UsageExpr::Variable(usage.clone()), false));
            }
            return Ok(SummaryBound::Count(i128::from(value)));
        }
        let parameter = self
            .parsed
            .declarations
            .iter()
            .find(|declaration| {
                declaration.value.kind == DeclarationKind::Function
                    && declaration.value.name == self.typed_declaration.name
            })
            .and_then(|declaration| {
                declaration
                    .value
                    .parameters
                    .iter()
                    .find(|parameter| parameter.name.value == *name)
            });
        if let Some(parameter) = parameter {
            let written = parameter.type_source.trim();
            let Some(ty) = ScalarType::parse_admitting_floats(written) else {
                return Err(loop_refusal(
                    "Q098",
                    span,
                    format!(
                        "`{name}` is a `{written}` parameter, and a summarized loop's parameter \
                         bound is an integer"
                    ),
                ));
            };
            if self.counters.reachable && self.usage_declarations.contains_key(name) {
                output
                    .demands
                    .push((UsageExpr::Variable(name.clone()), false));
            }
            return Ok(SummaryBound::Parameter(ty));
        }
        Err(loop_refusal(
            "Q098",
            span,
            format!(
                "`{name}` is neither a check-time count (a constant `let`) nor a parameter of this \
                 function; a summarized loop's bound is one of the two"
            ),
        ))
    }

    /// Read the body into the operations it performs, refusing every other
    /// statement at `Q097`.
    fn read_summary_body(
        &self,
        variable: &str,
        body: &SourceBlock,
    ) -> Result<Vec<BodyOp>, SourceDiagnostic> {
        let mut operations = Vec::new();
        let mut locals: BTreeSet<String> = BTreeSet::new();
        for statement in &body.statements {
            let span = statement.span;
            if !statement.value.nested_blocks().is_empty() {
                return Err(loop_refusal(
                    "Q097",
                    span,
                    "a summarized loop body admits acquisitions and drops only; a nested block is \
                     refused",
                ));
            }
            let tokens = statement_tokens(self.parsed, span)?;
            match &statement.value {
                StatementKind::Let {
                    binding: Some(binding),
                } => {
                    let Some((resource, succeeds, error)) = parse_acquire(&tokens) else {
                        return Err(loop_refusal(
                            "Q097",
                            span,
                            "the only `let` a summarized loop body admits is an acquisition, \
                             `let NAME = qcore_acquire(ID, true, ERROR);`",
                        ));
                    };
                    let head = local_binding_head(&tokens).map_err(|message| {
                        diagnostic(SemanticPass::OrdinaryTypes, span, message)
                    })?;
                    check_local_annotation(
                        head.annotation.as_ref(),
                        &ExecutableLocalType::Owned { nominal: None },
                    )
                    .map_err(|message| diagnostic(SemanticPass::OrdinaryTypes, span, message))?;
                    if !succeeds {
                        return Err(loop_refusal(
                            "Q097",
                            span,
                            "a failing acquisition is an early exit from the loop, and an early \
                             exit would make an exact count a maximum one; a summarized body \
                             acquires with `true`",
                        ));
                    }
                    if !self.errors.contains(&error) {
                        return Err(diagnostic(
                            SemanticPass::TypedErrors,
                            span,
                            format!("unknown error type `{error}`"),
                        ));
                    }
                    let shadows = binding == variable
                        || self.owners.contains_key(binding)
                        || self.constants.contains_key(binding)
                        || self
                            .typed_declaration
                            .parameters
                            .iter()
                            .any(|parameter| parameter.name == *binding);
                    if shadows || !locals.insert(binding.clone()) {
                        return Err(loop_refusal(
                            "Q097",
                            span,
                            format!(
                                "`{binding}` is already bound; a summarized body's bindings are \
                                 its own and do not shadow"
                            ),
                        ));
                    }
                    operations.push(BodyOp::Acquire {
                        span,
                        binding: binding.clone(),
                        resource,
                        error,
                    });
                }
                StatementKind::Drop { place: Some(place) } => {
                    self.whole_binding(span)?;
                    let local = locals.contains(place);
                    if !local && !self.owners.contains_key(place) {
                        return Err(diagnostic(
                            SemanticPass::Ownership,
                            span,
                            format!("unknown resource binding `{place}`"),
                        ));
                    }
                    operations.push(BodyOp::Drop {
                        span,
                        place: place.clone(),
                        local,
                    });
                }
                StatementKind::Return
                | StatementKind::Break
                | StatementKind::Continue
                | StatementKind::Raise => {
                    return Err(loop_refusal(
                        "Q097",
                        span,
                        "an early exit from a summarized loop would make an exact count a maximum \
                         one; `return`, `break`, `continue` and `raise` are refused in its body",
                    ));
                }
                _ => {
                    return Err(loop_refusal(
                        "Q097",
                        span,
                        "a summarized loop body admits acquisitions \
                         (`let NAME = qcore_acquire(ID, true, ERROR);`) and drops only; a check, a \
                         call, a move and a constant are refused",
                    ));
                }
            }
        }
        Ok(operations)
    }

    /// Record one iteration's operations in every identity model, with the
    /// body's bindings and identities scoped to the loop and `iteration`. When the body
    /// `repeats`, an identity this function already acquired is refused here,
    /// at the acquisition; the models refuse it in any case.
    fn record_iteration(
        &mut self,
        iteration: u64,
        repeats: bool,
        operations: &[BodyOp],
        output: &mut SequenceLowering,
    ) -> Result<(), SourceDiagnostic> {
        let loop_index = self.summary_loops;
        for operation in operations {
            match operation {
                BodyOp::Acquire {
                    span,
                    binding,
                    resource,
                    error,
                } => {
                    let identity = match iteration_identity(*resource, iteration) {
                        Some(identity) if !repeats || !self.resources.contains(&identity) => {
                            Ok(identity)
                        }
                        Some(identity) => Err(format!(
                            "iteration {iteration} would acquire resource identity {identity}, \
                             which this function already acquired; each identity is acquired at \
                             most once per function"
                        )),
                        None => Err(IdentityRefusal::NoFreshIdentity(*resource).to_string()),
                    };
                    let identity =
                        identity.map_err(|message| loop_refusal("Q099", *span, message))?;
                    self.record_acquisition(
                        *span,
                        &scoped(binding, loop_index, iteration),
                        identity,
                        true,
                        error.clone(),
                        output,
                    )?;
                }
                BodyOp::Drop { span, place, local } => {
                    let owner = if *local {
                        scoped(place, loop_index, iteration)
                    } else {
                        place.clone()
                    };
                    let resource = *self.owners.get(&owner).ok_or_else(|| {
                        diagnostic(
                            SemanticPass::Ownership,
                            *span,
                            format!("unknown resource binding `{place}`"),
                        )
                    })?;
                    self.record_release(*span, &owner, resource, false, output)?;
                }
            }
        }
        Ok(())
    }

    /// `Exact(count)`: every identity model sees every iteration.
    fn lower_exact_iterations(
        &mut self,
        variable: &str,
        span: Span,
        count: u64,
        operations: &[BodyOp],
        output: &mut SequenceLowering,
    ) -> Result<(), SourceDiagnostic> {
        debug_assert!(count <= MAX_EXACT_COUNT);
        let unrolled = usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(operations.len()));
        if unrolled.is_none_or(|events| events > MAX_UNROLLED_EVENTS) {
            return Err(loop_refusal(
                "Q098",
                span,
                format!(
                    "`for {variable} in 0..{count}` checks its body once per iteration, and \
                     {count} iterations of this body are above the {MAX_UNROLLED_EVENTS} events \
                     an exact summarized loop checks"
                ),
            ));
        }
        // Fresh identities make a later iteration checkable; they do not make
        // a leaking body admissible.
        if count > 1
            && operations
                .iter()
                .any(|operation| matches!(operation, BodyOp::Acquire { .. }))
            && let Err(detail) = self
                .one_iteration_is_identity(operations, output)
                .unwrap_or_else(|error| Err(error.to_string()))
        {
            return Err(loop_refusal(
                "Q099",
                span,
                format!(
                    "one iteration of `for {variable} in 0..{count}` does not leave the custody \
                     state it found: {detail}. A body that acquires and runs more than once must \
                     release what it acquires, and nothing else, in the same iteration"
                ),
            ));
        }
        for iteration in 0..count {
            self.record_iteration(iteration, count > 1, operations, output)?;
        }
        Ok(())
    }

    /// `AtMost(maximum)`: one iteration must be the identity on custody; then
    /// one representative iteration is what every count leaves.
    fn lower_representative_iteration(
        &mut self,
        variable: &str,
        span: Span,
        operations: &[BodyOp],
        output: &mut SequenceLowering,
    ) -> Result<(), SourceDiagnostic> {
        // An ownership refusal is the inherited checker's, at its own code;
        // this gate neither silences nor re-labels it.
        let identity = self
            .one_iteration_is_identity(operations, output)
            .map_err(|error| diagnostic(SemanticPass::Ownership, span, error.to_string()))?;
        if let Err(detail) = identity {
            return Err(loop_refusal(
                "Q099",
                span,
                format!(
                    "one iteration of `for {variable} in …` does not leave the custody state it \
                     found: {detail}. A loop bounded by a parameter runs any number of times up \
                     to its maximum, zero included, so its body must be the identity on custody"
                ),
            ));
        }
        self.record_iteration(0, false, operations, output)
    }

    /// Whether one iteration, run from the state this path has reached, is the
    /// identity on custody and releases only what it acquired. The path is the
    /// enclosing sequences' operations and then `output`'s. The outer error is
    /// the ownership model's own refusal of the operations.
    fn one_iteration_is_identity(
        &self,
        operations: &[BodyOp],
        output: &SequenceLowering,
    ) -> Result<Result<(), String>, OwnershipError> {
        let loop_index = self.summary_loops;
        let path = self
            .enclosing_ownership
            .iter()
            .flatten()
            .chain(&output.ownership)
            .cloned()
            .collect::<Vec<_>>();
        let body_ownership = operations
            .iter()
            .map(|operation| match operation {
                BodyOp::Acquire {
                    binding, resource, ..
                } => OwnershipOp::Acquire {
                    id: *resource,
                    owner: scoped(binding, loop_index, 0),
                    resource_type: "Resource".into(),
                    footprint: Footprint::single("resources", 1),
                },
                BodyOp::Drop { place, local, .. } => OwnershipOp::Drop(if *local {
                    scoped(place, loop_index, 0)
                } else {
                    place.clone()
                }),
            })
            .collect::<Vec<_>>();
        let outer_drop = operations.iter().find_map(|operation| match operation {
            BodyOp::Drop {
                place,
                local: false,
                ..
            } => Some(place.clone()),
            _ => None,
        });
        Ok(
            match iteration_is_custody_identity(&path, &body_ownership)? {
                Ok(()) => outer_drop.map_or(Ok(()), |place| {
                    Err(format!("it releases `{place}`, which it did not acquire"))
                }),
                detail => detail,
            },
        )
    }
}
