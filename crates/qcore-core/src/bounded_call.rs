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

use std::collections::BTreeSet;
use std::fmt::{self, Write as _};
use std::ops::Range;
use std::sync::Arc;

use crate::ResourceId;
use crate::cfg::{TraceEvent, is_c_identifier};
use crate::iteration_identity::{
    ITERATION_IDENTITY_STRIDE, IdentityRefusal, call_identity, identity_epochs,
};
use crate::scalar_types::{RecordedTarget, ScalarType, c_literal, c_type};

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
    /// A loop names a parameter the function does not have.
    UnknownParameter(usize),
    /// One identity has two acquisition sites.
    DuplicateIdentity(ResourceId),
    ReleaseOfNonLiveResource(ResourceId),
    /// A loop body releases an identity it did not acquire.
    BodyReleasesOuter(ResourceId),
    /// A loop body, or the function, ends with resources live.
    LiveAtEnd(Vec<ResourceId>),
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

/// A function of straight-line custody events and parameter-bounded loops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundedFunction {
    name: String,
    parameters: Vec<ScalarType>,
    /// The one error a refused allocation raises; `None` when nothing is
    /// acquired.
    error: Option<String>,
    steps: Vec<BoundedStep>,
    /// Every identity, in acquisition-site order.
    resources: Vec<ResourceId>,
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
        let mut live = BTreeSet::new();
        let mut bounded = false;
        for step in &steps {
            match step {
                BoundedStep::Event(event) => apply(*event, &mut live, &mut resources)?,
                BoundedStep::Loop { parameter, body } => {
                    bounded = true;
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
                        apply(*event, &mut own, &mut resources)?;
                    }
                    if !own.is_empty() {
                        return Err(BoundedCallRefusal::LiveAtEnd(own.into_iter().collect()));
                    }
                }
            }
        }
        if !bounded {
            return Err(BoundedCallRefusal::NoBoundedLoop);
        }
        if !live.is_empty() {
            return Err(BoundedCallRefusal::LiveAtEnd(live.into_iter().collect()));
        }
        if error.is_some() == resources.is_empty() {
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

    #[must_use]
    pub fn resources(&self) -> &[ResourceId] {
        &self.resources
    }

    /// The recorded target the function's parameter ranges depend on.
    #[must_use]
    pub fn target(&self) -> Option<&RecordedTarget> {
        self.target.as_ref()
    }

    /// Whether a parameter-bounded loop acquires, so that the function's
    /// identities depend on its counter.
    pub(crate) fn acquires_in_loop(&self) -> bool {
        self.steps.iter().any(|step| match step {
            BoundedStep::Event(_) => false,
            BoundedStep::Loop { body, .. } => !body.is_empty(),
        })
    }

    /// The function's C11 definition. It returns `QERR_NONE`, or the tag of
    /// its one error after releasing everything it holds; `error_tag` spells
    /// that enumerator. With `epochs` it takes the call's first identity epoch
    /// and computes each identity; without, every identity is its literal.
    pub(crate) fn emit(&self, epochs: bool, error_tag: Option<&str>, output: &mut String) {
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
        for (index, step) in self.steps.iter().enumerate() {
            match step {
                BoundedStep::Event(event) => {
                    emit_event(*event, epochs.then_some("q_epoch"), "    ", output);
                }
                BoundedStep::Loop { parameter, body } => {
                    let ty = c_type(self.parameters[*parameter]);
                    writeln!(
                        output,
                        "    for ({ty} q_i_{index} = 0; q_i_{index} < q_arg_{parameter}; \
                         q_i_{index}++) {{"
                    )
                    .unwrap();
                    // The counter is not negative inside the loop.
                    let epoch = format!("(q_epoch + (uint64_t)q_i_{index})");
                    for event in body {
                        emit_event(*event, epochs.then_some(epoch.as_str()), "        ", output);
                    }
                    writeln!(output, "    }}").unwrap();
                }
            }
        }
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
        let site = |event: &BoundedEvent| match event {
            BoundedEvent::Acquire(site) => Some(*site),
            BoundedEvent::Release(_) => None,
        };
        let mut counts = Vec::new();
        for step in &self.function.steps {
            match step {
                BoundedStep::Event(event) => counts.extend(site(event).map(|site| (site, 1))),
                BoundedStep::Loop { parameter, body } => {
                    let count = iterations(self.arguments[*parameter]);
                    counts.extend(body.iter().filter_map(site).map(|site| (site, count)));
                }
            }
        }
        counts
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
            .resources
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
        self.function.steps.iter().fold(0, |total, step| {
            total.saturating_add(match step {
                BoundedStep::Event(_) => 1,
                BoundedStep::Loop { parameter, body } => {
                    iterations(self.arguments[*parameter]).saturating_mul(body.len() as u64)
                }
            })
        })
    }

    /// The call's exact reference trace, at most [`MAX_CALL_EVENTS`] long.
    #[must_use]
    pub fn trace(&self) -> Vec<TraceEvent> {
        let mut trace = Vec::new();
        for step in &self.function.steps {
            match step {
                BoundedStep::Event(event) => {
                    trace.push(event.trace(self.epochs.start, 0));
                }
                // An empty body has nothing to repeat, whatever the count.
                BoundedStep::Loop { body, .. } if body.is_empty() => {}
                BoundedStep::Loop { parameter, body } => {
                    for iteration in 0..iterations(self.arguments[*parameter]) {
                        trace.extend(
                            body.iter()
                                .map(|event| event.trace(self.epochs.start, iteration)),
                        );
                    }
                }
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
