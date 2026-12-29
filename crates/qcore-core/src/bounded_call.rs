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

//! A direct call that passes integers to a function whose loops
//! are bounded by its parameters (card `LOOP-SUMMARY-EMISSION`, review row
//! `R06`): the checked callee, the checked arguments, the reference trace and
//! the emitted C.
//!
//! `source.loop-summary.v1` checks `for i in 0..n` as `AtMost(TYPE::MAX)` on
//! one representative iteration. This module is what runs it: the emitted
//! function takes `n` at run time and its loop is a C loop.
//!
//! # The loop, and why its counter cannot overflow
//!
//! ```text
//! for (T i = 0; i < n; i++) { … }
//! ```
//!
//! The counter has the parameter's own type. `i++` runs only after `i < n`
//! held and `n <= T_MAX`, so the largest value it produces is `n` itself. At
//! `n == T_MAX` the last increment gives `T_MAX`, the test fails and the loop
//! ends after `T_MAX` iterations. The comparison is therefore strict: `i <= n`
//! would be true for every value of `T` at `n == T_MAX`, and the increment
//! would overflow (`QCore.SourceLoopEmission.inclusive_loop_overflows_at_maximum`).
//! A negative `n` runs no iteration.
//!
//! # `isize` and `usize`
//!
//! Their `T_MAX` is the builder's recorded target's (card
//! `LOOP-SUMMARY-TARGET-WIDTH`): the argument is checked against that range,
//! the counter is `ptrdiff_t` or `size_t`, and the emitted program asserts the
//! recorded width, so a C compiler for another one refuses to build it. With no
//! recorded target a function taking either has no emitted form.
//!
//! # What an identity in the trace means
//!
//! One allocation. Iteration `k` of a call that starts at epoch `e` acquires
//! `ID + (e + k) * 2^32` where the source writes `ID`, and a statement outside
//! a loop is iteration 0 (`crate::iteration_identity`, card
//! `LOOP-CALL-TRACE-IDENTITY`). The emitted C computes the number from its
//! counter and the epoch its caller passes; [`BoundedCall::trace`] computes the
//! same. A call begins at the first epoch no earlier call used
//! ([`BoundedCall::epochs`]), and the program that holds the calls refuses any
//! other order. The first iteration of a run's first call keeps the literal.
//!
//! [`BoundedCall::new`] refuses a call that would wrap or that would acquire
//! one identity twice.
//!
//! # A call that forwards its caller's parameter
//!
//! A function may pass its own parameter on to another through an acyclic
//! chain of any length ([`BoundedStep::Call`], cards
//! `LOOP-SUMMARY-PARAMETER-FORWARDING` and `LOOP-SUMMARY-LONGER-CALL-CHAIN`),
//! when each callee's parameter holds every value of its caller's
//! ([`forward_admitted`]). The count is then the argument the outer call was
//! given, and the chain means the caller with its callees' steps written in
//! place (`QCore.SourceLoopEmission.forwarded_call_is_inlined`): one epoch
//! serves every function in the chain, and the events, the identities and the
//! collision gate are those of the inlined steps.

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};
use std::ops::Range;
use std::sync::Arc;

use crate::ResourceId;
use crate::c_emit::c_condition;
use crate::cfg::{TraceEvent, is_c_identifier};
use crate::cleanup_lowering::BranchCondition;
use crate::iteration_identity::{
    ITERATION_IDENTITY_STRIDE, IdentityRefusal, call_identity, identity_epochs,
};
use crate::scalar_types::{RecordedTarget, ScalarType, c_literal, c_type, conversion_is_total};

/// The most trace events one call may publish: the reference observation is
/// exact, so a longer one is refused rather than truncated. It admits
/// `u16`'s maximum over a body of one acquisition and one release (131070).
pub const MAX_CALL_EVENTS: u64 = 1 << 18;

/// One custody event of a bounded function. Every acquisition succeeds in the
/// model; the emitted C still handles an allocator that refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundedEvent {
    Acquire(ResourceId),
    Release(ResourceId),
}

impl BoundedEvent {
    fn acquired(self) -> Option<ResourceId> {
        match self {
            Self::Acquire(site) => Some(site),
            Self::Release(_) => None,
        }
    }

    /// The event as iteration `iteration` of a call at `epoch` performs it.
    fn trace(self, epoch: u64, iteration: u64) -> TraceEvent {
        let identity = |site| {
            call_identity(site, epoch, iteration)
                .expect("`BoundedCall::new` admits only iterations that have an identity")
        };
        match self {
            Self::Acquire(site) => TraceEvent::Acquire(identity(site)),
            Self::Release(site) => TraceEvent::Release(identity(site)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundedStep {
    Event(BoundedEvent),
    /// `for i in 0..PARAMETER { body }`.
    Loop {
        parameter: usize,
        body: Vec<BoundedEvent>,
    },
    /// `FUNCTION(ARGUMENT, …);`, in an acyclic forwarding chain.
    Call {
        function: Arc<BoundedFunction>,
        arguments: Vec<ForwardedArgument>,
    },
    /// `if (condition) { then_arm } else { else_arm }` (card
    /// `LOOP-SUMMARY-ARM-EMISSION`). Both arms are validated and emitted; the
    /// call's events, epochs and trace are those of the arm `condition` takes.
    Branch {
        condition: BranchCondition,
        then_arm: Vec<BoundedStep>,
        else_arm: Vec<BoundedStep>,
    },
}

/// What a function passes to one it calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardedArgument {
    /// The caller's own parameter at this position.
    Parameter(usize),
    Value(i128),
}

/// Why a function or a call has no emitted form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoundedCallRefusal {
    InvalidCIdentifier(String),
    /// A parameter that is not an integer, or an `isize`/`usize` one with no
    /// recorded target.
    ParameterType(ScalarType),
    /// No loop is bounded by a parameter.
    NoBoundedLoop,
    /// A loop or a call names a parameter the function does not have.
    UnknownParameter(usize),
    /// One identity has two acquisition sites.
    DuplicateIdentity(ResourceId),
    ReleaseOfNonLiveResource(ResourceId),
    /// A loop body releases an identity it did not acquire.
    BodyReleasesOuter(ResourceId),
    /// A loop body, or the function, ends with resources live.
    LiveAtEnd(Vec<ResourceId>),
    /// The two arms of a branch leave different live resource sets.
    BranchArmsDisagree,
    /// The function acquires and names no error, or the reverse.
    ErrorMismatch,
    ArgumentCount {
        expected: usize,
        actual: usize,
    },
    ArgumentOutOfRange {
        position: usize,
        value: i128,
        ty: ScalarType,
    },
    /// A forwarded parameter has values the callee's cannot hold.
    ForwardNarrows {
        position: usize,
        from: ScalarType,
        to: ScalarType,
    },
    TooManyEvents,
    /// An acquisition of the call has no identity of its own.
    Identity(IdentityRefusal),
    /// Two acquisitions of the call would have this identity.
    IdentityCollision(ResourceId),
}

impl fmt::Display for BoundedCallRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ArgumentCount { expected, actual } => write!(
                f,
                "the call passes {actual} argument(s) and the function takes {expected}"
            ),
            Self::ArgumentOutOfRange {
                position,
                value,
                ty,
            } => write!(
                f,
                "argument {} is {value}, which a `{ty}` parameter cannot hold; it is refused \
                 rather than wrapped or truncated",
                position + 1
            ),
            Self::ForwardNarrows { position, from, to } => write!(
                f,
                "argument {} forwards a `{from}` parameter, and a `{to}` parameter does not hold \
                 every `{from}`; no argument is converted",
                position + 1
            ),
            Self::TooManyEvents => write!(
                f,
                "the call runs more than the {MAX_CALL_EVENTS} custody events its reference \
                 observation may publish; the observation is refused rather than truncated"
            ),
            Self::Identity(refusal) => write!(f, "{refusal}"),
            Self::IdentityCollision(identity) => write!(
                f,
                "two acquisitions of the call would have resource identity {identity}; each \
                 identity is acquired at most once in a run"
            ),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for BoundedCallRefusal {}

/// How many times `for i in 0..argument` runs: `max(0, argument)`.
/// `QCore.SourceLoopEmission.iterations` is the same function.
#[must_use]
pub fn iterations(argument: i128) -> u64 {
    // Every integer type's positive values fit `u64`.
    u64::try_from(argument.max(0)).unwrap_or(u64::MAX)
}

/// Whether a parameter of type `ty` can hold `value` on `target`. A type that
/// is not an integer holds nothing here, and neither does `isize` or `usize`
/// with no recorded target.
#[must_use]
pub fn argument_admitted(ty: ScalarType, value: i128, target: Option<&RecordedTarget>) -> bool {
    ty.is_integer() && ty.contains(value, target)
}

/// Whether a caller's parameter of type `from` may be passed to a parameter of
/// type `to`: every value of `from` is a value of `to`, so the count is the one
/// the caller was given. `QCore.SourceLoopEmission.forwardAdmitted`.
#[must_use]
pub fn forward_admitted(from: ScalarType, to: ScalarType, target: Option<&RecordedTarget>) -> bool {
    from.is_integer() && to.is_integer() && conversion_is_total(from, to, target) == Ok(true)
}

/// Whether a function with `parameters` may call `function` with `arguments`.
pub fn check_forward(
    parameters: &[ScalarType],
    function: &BoundedFunction,
    arguments: &[ForwardedArgument],
    target: Option<&RecordedTarget>,
) -> Result<(), BoundedCallRefusal> {
    if function.parameters.len() != arguments.len() {
        return Err(BoundedCallRefusal::ArgumentCount {
            expected: function.parameters.len(),
            actual: arguments.len(),
        });
    }
    for (position, (to, argument)) in function.parameters.iter().zip(arguments).enumerate() {
        match argument {
            ForwardedArgument::Parameter(index) => {
                let from = parameters
                    .get(*index)
                    .ok_or(BoundedCallRefusal::UnknownParameter(*index))?;
                if !forward_admitted(*from, *to, target) {
                    return Err(BoundedCallRefusal::ForwardNarrows {
                        position,
                        from: *from,
                        to: *to,
                    });
                }
            }
            ForwardedArgument::Value(value) => {
                if !argument_admitted(*to, *value, function.target()) {
                    return Err(BoundedCallRefusal::ArgumentOutOfRange {
                        position,
                        value: *value,
                        ty: *to,
                    });
                }
            }
        }
    }
    Ok(())
}

/// A function of straight-line custody events, parameter-bounded loops and
/// calls that forward its parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundedFunction {
    name: String,
    parameters: Vec<ScalarType>,
    /// The one error a refused allocation raises; `None` when nothing is
    /// acquired.
    error: Option<String>,
    steps: Vec<BoundedStep>,
    /// The function's own identities, in acquisition-site order.
    resources: Vec<ResourceId>,
    /// Those and its callees', in the order the call runs them.
    sites: Vec<ResourceId>,
    /// The recorded target; present exactly when a parameter is `isize` or
    /// `usize`.
    target: Option<RecordedTarget>,
}

impl BoundedFunction {
    pub fn new(
        name: impl Into<String>,
        parameters: Vec<ScalarType>,
        error: Option<String>,
        steps: Vec<BoundedStep>,
        target: Option<&RecordedTarget>,
    ) -> Result<Self, BoundedCallRefusal> {
        let name = name.into();
        if !is_c_identifier(&name) {
            return Err(BoundedCallRefusal::InvalidCIdentifier(name));
        }
        if let Some(ty) = parameters.iter().find(|ty| ty.bits(target).is_err()) {
            return Err(BoundedCallRefusal::ParameterType(*ty));
        }
        let mut resources = Vec::new();
        let mut sites = Vec::new();
        let mut live = BTreeSet::new();
        let mut bounded = false;
        validate_steps(
            &steps,
            &parameters,
            error.as_deref(),
            target,
            &mut live,
            &mut resources,
            &mut sites,
            &mut bounded,
        )?;
        if !bounded {
            return Err(BoundedCallRefusal::NoBoundedLoop);
        }
        if !live.is_empty() {
            return Err(BoundedCallRefusal::LiveAtEnd(live.into_iter().collect()));
        }
        if error.is_some() == sites.is_empty() {
            return Err(BoundedCallRefusal::ErrorMismatch);
        }
        let target = target
            .filter(|_| parameters.iter().any(|ty| ty.is_target_width()))
            .cloned();
        Ok(Self {
            name,
            parameters,
            error,
            steps,
            resources,
            sites,
            target,
        })
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn parameters(&self) -> &[ScalarType] {
        &self.parameters
    }

    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Every identity the function writes, its callees' included.
    #[must_use]
    pub fn sites(&self) -> &[ResourceId] {
        &self.sites
    }

    /// The functions this one calls.
    pub fn forwarded(&self) -> impl Iterator<Item = &BoundedFunction> {
        let mut callees = Vec::new();
        collect_forwarded(&self.steps, &mut callees);
        callees.into_iter()
    }

    /// What the function performs at `arguments`, callees in place: each run of
    /// events with how many times it repeats.
    fn runs(&self, arguments: &[i128]) -> Vec<(&[BoundedEvent], u64)> {
        let mut runs = Vec::new();
        runs_steps(&self.steps, arguments, &mut runs);
        runs
    }

    /// The recorded target the function's parameter ranges depend on.
    #[must_use]
    pub fn target(&self) -> Option<&RecordedTarget> {
        self.target.as_ref()
    }

    /// Whether a parameter-bounded loop acquires, a callee's included, so that
    /// the function's identities depend on its counter.
    pub(crate) fn acquires_in_loop(&self) -> bool {
        steps_acquire_in_loop(&self.steps)
    }

    /// The function's C11 definition. It returns `QERR_NONE`, or the tag of
    /// its one error after releasing everything it holds; `error_tag` spells
    /// that enumerator. A function named in `epochs` takes the call's first
    /// identity epoch and computes each identity; for any other, every identity
    /// is its literal.
    pub(crate) fn emit(
        &self,
        epochs: &BTreeSet<&str>,
        error_tag: Option<&str>,
        output: &mut String,
    ) {
        let computed = epochs;
        let epochs = computed.contains(self.name());
        let parameters = epochs
            .then(|| "uint64_t q_epoch".to_owned())
            .into_iter()
            .chain(
                self.parameters
                    .iter()
                    .enumerate()
                    .map(|(index, ty)| format!("{} q_arg_{index}", c_type(*ty))),
            )
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(
            output,
            "static enum qcore_error_tag qcore_fn_{}({parameters})",
            self.name
        )
        .unwrap();
        writeln!(output, "{{").unwrap();
        for resource in &self.resources {
            writeln!(output, "    void *q_res_{resource} = NULL;").unwrap();
            if epochs {
                writeln!(output, "    uint64_t q_id_{resource} = UINT64_C(0);").unwrap();
            }
        }
        for index in 0..self.parameters.len() {
            writeln!(output, "    (void)q_arg_{index};").unwrap();
        }
        let mut step_index = 0;
        self.emit_steps(
            &self.steps,
            computed,
            epochs,
            "    ",
            &mut step_index,
            output,
        );
        writeln!(output, "    return QERR_NONE;").unwrap();
        if let Some(tag) = error_tag {
            writeln!(output, "q_failed:").unwrap();
            // A slot is null exactly when its identity is not live.
            for resource in self.resources.iter().rev() {
                writeln!(output, "    if (q_res_{resource} != NULL) {{").unwrap();
                emit_event(
                    BoundedEvent::Release(*resource),
                    epochs.then_some("q_epoch"),
                    "        ",
                    output,
                );
                writeln!(output, "    }}").unwrap();
            }
            writeln!(output, "    return {tag};").unwrap();
        }
        writeln!(output, "}}\n").unwrap();
    }

    fn emit_steps(
        &self,
        steps: &[BoundedStep],
        computed: &BTreeSet<&str>,
        epochs: bool,
        indent: &str,
        step_index: &mut usize,
        output: &mut String,
    ) {
        for step in steps {
            let index = *step_index;
            *step_index += 1;
            match step {
                BoundedStep::Event(event) => {
                    emit_event(*event, epochs.then_some("q_epoch"), indent, output);
                }
                BoundedStep::Loop { parameter, body } => {
                    let ty = c_type(self.parameters[*parameter]);
                    writeln!(
                        output,
                        "{indent}for ({ty} q_i_{index} = 0; q_i_{index} < q_arg_{parameter}; \
                         q_i_{index}++) {{"
                    )
                    .unwrap();
                    // The counter is not negative inside the loop.
                    let epoch = format!("(q_epoch + (uint64_t)q_i_{index})");
                    let body_indent = format!("{indent}    ");
                    for event in body {
                        emit_event(
                            *event,
                            epochs.then_some(epoch.as_str()),
                            &body_indent,
                            output,
                        );
                    }
                    writeln!(output, "{indent}}}").unwrap();
                }
                BoundedStep::Call {
                    function,
                    arguments,
                } => {
                    // The callee's identities begin at this call's own epoch.
                    let passed =
                        computed
                            .contains(function.name())
                            .then(|| "q_epoch".to_owned())
                            .into_iter()
                            .chain(function.parameters.iter().zip(arguments).map(
                                |(ty, argument)| match argument {
                                    // `forward_admitted`: the cast keeps the value.
                                    ForwardedArgument::Parameter(index) => {
                                        format!("({})q_arg_{index}", c_type(*ty))
                                    }
                                    ForwardedArgument::Value(value) => c_literal(*ty, *value),
                                },
                            ))
                            .collect::<Vec<_>>()
                            .join(", ");
                    let call = format!("qcore_fn_{}({passed})", function.name);
                    if function.error.is_some() {
                        writeln!(output, "{indent}if ({call} != QERR_NONE) {{").unwrap();
                        writeln!(output, "{indent}    goto q_failed;").unwrap();
                        writeln!(output, "{indent}}}").unwrap();
                    } else {
                        writeln!(output, "{indent}(void){call};").unwrap();
                    }
                }
                BoundedStep::Branch {
                    condition,
                    then_arm,
                    else_arm,
                } => {
                    writeln!(output, "{indent}if ({}) {{", c_condition(condition)).unwrap();
                    let arm_indent = format!("{indent}    ");
                    self.emit_steps(then_arm, computed, epochs, &arm_indent, step_index, output);
                    if else_arm.is_empty() {
                        writeln!(output, "{indent}}}").unwrap();
                    } else {
                        writeln!(output, "{indent}}} else {{").unwrap();
                        self.emit_steps(
                            else_arm,
                            computed,
                            epochs,
                            &arm_indent,
                            step_index,
                            output,
                        );
                        writeln!(output, "{indent}}}").unwrap();
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_steps(
    steps: &[BoundedStep],
    parameters: &[ScalarType],
    error: Option<&str>,
    target: Option<&RecordedTarget>,
    live: &mut BTreeSet<ResourceId>,
    resources: &mut Vec<ResourceId>,
    sites: &mut Vec<ResourceId>,
    bounded: &mut bool,
) -> Result<(), BoundedCallRefusal> {
    for step in steps {
        match step {
            BoundedStep::Event(event) => {
                apply(*event, live, sites)?;
                resources.extend(event.acquired());
            }
            BoundedStep::Loop { parameter, body } => {
                *bounded = true;
                if *parameter >= parameters.len() {
                    return Err(BoundedCallRefusal::UnknownParameter(*parameter));
                }
                // The body starts from nothing of its own: what is live
                // outside is not its to release.
                let mut own = BTreeSet::new();
                for event in body {
                    if let BoundedEvent::Release(resource) = event
                        && !own.contains(resource)
                        && live.contains(resource)
                    {
                        return Err(BoundedCallRefusal::BodyReleasesOuter(*resource));
                    }
                    apply(*event, &mut own, sites)?;
                    resources.extend(event.acquired());
                }
                if !own.is_empty() {
                    return Err(BoundedCallRefusal::LiveAtEnd(own.into_iter().collect()));
                }
            }
            // The callee was built, so it leaves the ledger it found.
            BoundedStep::Call {
                function,
                arguments,
            } => {
                *bounded = true;
                check_forward(parameters, function, arguments, target)?;
                if function.error.is_some() && function.error.as_deref() != error {
                    return Err(BoundedCallRefusal::ErrorMismatch);
                }
                for site in &function.sites {
                    if sites.contains(site) {
                        return Err(BoundedCallRefusal::DuplicateIdentity(*site));
                    }
                    sites.push(*site);
                }
            }
            BoundedStep::Branch {
                condition: _,
                then_arm,
                else_arm,
            } => {
                let mut then_live = live.clone();
                validate_steps(
                    then_arm,
                    parameters,
                    error,
                    target,
                    &mut then_live,
                    resources,
                    sites,
                    bounded,
                )?;
                let mut else_live = live.clone();
                validate_steps(
                    else_arm,
                    parameters,
                    error,
                    target,
                    &mut else_live,
                    resources,
                    sites,
                    bounded,
                )?;
                if then_live != else_live {
                    return Err(BoundedCallRefusal::BranchArmsDisagree);
                }
                *live = then_live;
            }
        }
    }
    Ok(())
}

fn collect_forwarded<'a>(steps: &'a [BoundedStep], callees: &mut Vec<&'a BoundedFunction>) {
    for step in steps {
        match step {
            BoundedStep::Call { function, .. } => callees.push(function.as_ref()),
            BoundedStep::Branch {
                then_arm, else_arm, ..
            } => {
                collect_forwarded(then_arm, callees);
                collect_forwarded(else_arm, callees);
            }
            BoundedStep::Event(_) | BoundedStep::Loop { .. } => {}
        }
    }
}

fn runs_steps<'a>(
    steps: &'a [BoundedStep],
    arguments: &[i128],
    runs: &mut Vec<(&'a [BoundedEvent], u64)>,
) {
    for step in steps {
        match step {
            BoundedStep::Event(event) => runs.push((std::slice::from_ref(event), 1)),
            BoundedStep::Loop { parameter, body } => {
                runs.push((body.as_slice(), iterations(arguments[*parameter])));
            }
            BoundedStep::Call {
                function,
                arguments: passed,
            } => {
                let values = passed
                    .iter()
                    .map(|argument| match argument {
                        ForwardedArgument::Parameter(index) => arguments[*index],
                        ForwardedArgument::Value(value) => *value,
                    })
                    .collect::<Vec<_>>();
                runs.extend(function.runs(&values));
            }
            BoundedStep::Branch {
                condition,
                then_arm,
                else_arm,
            } => {
                let arm = if condition.evaluate() {
                    then_arm
                } else {
                    else_arm
                };
                runs_steps(arm, arguments, runs);
            }
        }
    }
}

fn steps_acquire_in_loop(steps: &[BoundedStep]) -> bool {
    steps.iter().any(|step| match step {
        BoundedStep::Event(_) => false,
        BoundedStep::Loop { body, .. } => !body.is_empty(),
        BoundedStep::Call { function, .. } => function.acquires_in_loop(),
        BoundedStep::Branch {
            then_arm, else_arm, ..
        } => steps_acquire_in_loop(then_arm) || steps_acquire_in_loop(else_arm),
    })
}

fn apply(
    event: BoundedEvent,
    live: &mut BTreeSet<ResourceId>,
    acquired: &mut Vec<ResourceId>,
) -> Result<(), BoundedCallRefusal> {
    match event {
        BoundedEvent::Acquire(resource) => {
            if acquired.contains(&resource) {
                return Err(BoundedCallRefusal::DuplicateIdentity(resource));
            }
            acquired.push(resource);
            live.insert(resource);
        }
        BoundedEvent::Release(resource) => {
            if !live.remove(&resource) {
                return Err(BoundedCallRefusal::ReleaseOfNonLiveResource(resource));
            }
        }
    }
    Ok(())
}

/// One event. With an `epoch` expression the acquisition computes its identity
/// into `q_id_ID`, which its release, the cleanup's included, reads back.
fn emit_event(event: BoundedEvent, epoch: Option<&str>, indent: &str, output: &mut String) {
    let identity = |resource: ResourceId| match epoch {
        Some(_) => format!("q_id_{resource}"),
        None => format!("UINT64_C({resource})"),
    };
    match event {
        BoundedEvent::Acquire(resource) => {
            if let Some(epoch) = epoch {
                writeln!(
                    output,
                    "{indent}q_id_{resource} = UINT64_C({resource}) + {epoch} * \
                     UINT64_C({ITERATION_IDENTITY_STRIDE});"
                )
                .unwrap();
            }
            writeln!(
                output,
                "{indent}if (!q_acquire(&q_res_{resource}, true, {})) {{",
                identity(resource)
            )
            .unwrap();
            writeln!(output, "{indent}    goto q_failed;").unwrap();
            writeln!(output, "{indent}}}").unwrap();
        }
        BoundedEvent::Release(resource) => {
            writeln!(
                output,
                "{indent}q_release(&q_res_{resource}, {});",
                identity(resource)
            )
            .unwrap();
        }
    }
}

/// One call of a [`BoundedFunction`] with checked arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundedCall {
    function: Arc<BoundedFunction>,
    arguments: Vec<i128>,
    /// The epochs its acquisitions use; the start is the call's own even when
    /// it acquires nothing.
    epochs: Range<u64>,
}

impl BoundedCall {
    /// A call whose identities begin at `epoch`, which must be the end of the
    /// epochs of the run's previous call, or 0 for its first.
    pub fn new(
        function: Arc<BoundedFunction>,
        arguments: Vec<i128>,
        epoch: u64,
    ) -> Result<Self, BoundedCallRefusal> {
        if function.parameters.len() != arguments.len() {
            return Err(BoundedCallRefusal::ArgumentCount {
                expected: function.parameters.len(),
                actual: arguments.len(),
            });
        }
        for (position, (ty, value)) in function.parameters.iter().zip(&arguments).enumerate() {
            if !argument_admitted(*ty, *value, function.target()) {
                return Err(BoundedCallRefusal::ArgumentOutOfRange {
                    position,
                    value: *value,
                    ty: *ty,
                });
            }
        }
        let mut call = Self {
            function,
            arguments,
            epochs: epoch..epoch,
        };
        if call.event_count() > MAX_CALL_EVENTS {
            return Err(BoundedCallRefusal::TooManyEvents);
        }
        // Each site's identities by lower half, then epoch: a collision is an
        // overlap of neighbours.
        let mut taken = Vec::new();
        for (site, count) in call.acquisition_counts() {
            let epochs =
                identity_epochs(site, epoch, count).map_err(BoundedCallRefusal::Identity)?;
            if !epochs.is_empty() {
                call.epochs.end = call.epochs.end.max(epochs.end);
                taken.push((site % ITERATION_IDENTITY_STRIDE, epochs.start, epochs.end));
            }
        }
        taken.sort_unstable();
        for pair in taken.windows(2) {
            let ((site, _, end), (other, start, _)) = (pair[0], pair[1]);
            if site == other && start < end {
                return Err(BoundedCallRefusal::IdentityCollision(
                    site + start * ITERATION_IDENTITY_STRIDE,
                ));
            }
        }
        Ok(call)
    }

    /// Every acquisition site, with how many times the call runs it.
    fn acquisition_counts(&self) -> Vec<(ResourceId, u64)> {
        self.function
            .runs(&self.arguments)
            .into_iter()
            .flat_map(|(events, count)| {
                events
                    .iter()
                    .filter_map(|event| event.acquired())
                    .map(move |site| (site, count))
            })
            .collect()
    }

    /// The epochs the call's identities use. The next call starts at the end.
    #[must_use]
    pub fn epochs(&self) -> Range<u64> {
        self.epochs.clone()
    }

    /// The first of `identities`, a caller's own, that the call's function
    /// writes or the call acquires.
    #[must_use]
    pub fn shared_identity(&self, identities: &BTreeSet<ResourceId>) -> Option<ResourceId> {
        if let Some(site) = self
            .function
            .sites
            .iter()
            .find(|site| identities.contains(site))
        {
            return Some(*site);
        }
        self.acquisition_counts()
            .into_iter()
            .find_map(|(site, count)| {
                let epochs = identity_epochs(site, self.epochs.start, count)
                    .expect("`BoundedCall::new` admits only acquisitions that have identities");
                let base = site % ITERATION_IDENTITY_STRIDE;
                identities.iter().copied().find(|identity| {
                    identity % ITERATION_IDENTITY_STRIDE == base
                        && epochs.contains(&(identity / ITERATION_IDENTITY_STRIDE))
                })
            })
    }

    #[must_use]
    pub fn function(&self) -> &BoundedFunction {
        &self.function
    }

    #[must_use]
    pub fn arguments(&self) -> &[i128] {
        &self.arguments
    }

    /// How many custody events the call performs, saturating.
    #[must_use]
    pub fn event_count(&self) -> u64 {
        self.function
            .runs(&self.arguments)
            .into_iter()
            .fold(0, |total, (events, count)| {
                total.saturating_add(count.saturating_mul(events.len() as u64))
            })
    }

    /// The call's exact reference trace, at most [`MAX_CALL_EVENTS`] long.
    #[must_use]
    pub fn trace(&self) -> Vec<TraceEvent> {
        let mut trace = Vec::new();
        for (events, count) in self.function.runs(&self.arguments) {
            // An empty body has nothing to repeat, whatever the count.
            if events.is_empty() {
                continue;
            }
            for iteration in 0..count {
                trace.extend(
                    events
                        .iter()
                        .map(|event| event.trace(self.epochs.start, iteration)),
                );
            }
        }
        trace
    }

    /// The C11 call expression; `epochs` as the function was emitted.
    pub(crate) fn emit(&self, epochs: bool) -> String {
        let arguments = epochs
            .then(|| format!("UINT64_C({})", self.epochs.start))
            .into_iter()
            .chain(
                self.function
                    .parameters
                    .iter()
                    .zip(&self.arguments)
                    .map(|(ty, value)| c_literal(*ty, *value)),
            )
            .collect::<Vec<_>>()
            .join(", ");
        format!("qcore_fn_{}({arguments})", self.function.name)
    }
}

#[cfg(test)]
#[path = "../tests/unit/bounded_call.rs"]
mod tests;
