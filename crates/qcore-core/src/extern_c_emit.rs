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

//! Native C11 backend and reference execution for checked
//! `source.extern-call.v1` modules.
//!
//! Scope, stated before anything else. This backend prints a prototype for each
//! admitted callee from the C04 ABI projection and calls it directly. It is
//! therefore evidence that one checked trace, linked against a real C
//! implementation of its callees, performs those calls in that order, takes the
//! declared arm of every nullable acquisition, and leaves no allocation behind
//! under a leak checker. It is **not** evidence about the callee's
//! implementation, its buffer extents, its aliasing, or which object file
//! supplies the symbol: linkage is the builder's premise, recorded on every
//! certificate as `ExternAssumption::LinkageSuppliedByBuilder`.
//!
//! [`interpret_extern_program`] computes the same observation from the checked
//! event list. The two are written against the model, not against each other's
//! output; agreement is a translation check for the selected inputs in the
//! sense of `docs/QCORE_SPEC_r0_3.md` §L15, not a general source refinement.
//!
//! The emitted program does not trust its own literal outcome controls. Every
//! adapter emits a runtime comparison of the real result's nullness against the
//! declared control and exits with status 70 if they disagree, so a fixture
//! whose C implementation stops matching its declared arm fails loudly instead
//! of silently observing the other branch.
//!
//! Card `PIPE-SCALAR-RESULT` adds one statement shape and one argument
//! rendering, both in a namespace disjoint from the identities: a bound scalar
//! is declared at its own ABI spelling under a `v` name beside the `r` names of
//! resources.
//!
//! Card `EXTERN-SCALAR-OUTCOME` (trace half) then makes that binding's *number*
//! observable — but only where a `succeeds INTEGER` outcome is declared, and
//! only because of the check card `STD-IO-COMPOSE` already emits. The reference
//! interpreter still cannot compute a C function's result; what it can do is
//! print the **declared** number, and the emitted program compares the real
//! result against that same declared number and exits 70 before reaching the
//! observation write. So on every run that reaches the line, the declared
//! number *is* the returned number, and the two observations agree by the
//! run-time comparison rather than by assumption. A binding with no declared
//! outcome keeps card `PIPE-SCALAR-RESULT`'s line byte for byte: nothing
//! computes a number for it, so observing one would be publishing fiction.
use std::fmt::Write;

use crate::ResourceId;
use crate::c_program::{self, Fragment, Section};
use crate::extern_call::{
    AbiType, CallParameter, ExternArgument, ExternCallCertificate, ExternCallee, ExternEvent,
    ExternProgram, ValueComputation, ValueId, ValueOperand, ValueStatement,
};
use crate::scalar_calls_c_emit::{Helper, scalar_helper_definition};
use crate::scalar_types::{self as st, ScalarType};

fn c_string(value: &str) -> String {
    let mut result = String::from("\"");
    for byte in value.bytes() {
        write!(result, "\\{byte:03o}").expect("writing to a String cannot fail");
    }
    result.push('"');
    result
}

/// One line of the execution observation. The reference interpreter and the
/// emitted C must produce byte-identical sequences.
pub type ExternObservation = Vec<String>;

/// Why this backend refused to emit. Refusal is the only alternative to
/// emission; there is no partial or approximate lowering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternEmissionRefusal {
    /// The certificate does not describe this program.
    UncheckedProgram,
    /// A call naming a callee the program does not declare.
    UnknownCallee { event: usize, name: String },
    /// A `unit` result cannot be bound; only `resource_return_none()` callees
    /// may declare one, and those bind nothing.
    UnsupportedResult { event: usize },
    /// An argument names an identity no earlier adapter in this trace bound.
    /// The backend declares a C variable per adapter-bound identity and has
    /// nothing to name otherwise; emitting the name anyway would produce a
    /// translation unit that only the C compiler could reject. The reference
    /// interpreter has no such requirement — it prints identities symbolically
    /// — so this refusal is deliberately emission-only.
    UnboundIdentity { event: usize, resource: ResourceId },
    /// An argument names a scalar value no earlier call in this trace bound
    /// (card `PIPE-SCALAR-RESULT`). The mirror of [`Self::UnboundIdentity`] for
    /// the value namespace, and emission-only for the same reason.
    UnboundValue { event: usize, value: ValueId },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternCEmission {
    pub source: String,
}

fn resource_name(resource: ResourceId) -> String {
    format!("r{resource}")
}

/// The C variable of a bound scalar (card `PIPE-SCALAR-RESULT`). A separate
/// prefix from [`resource_name`] on purpose: the two id spaces are disjoint but
/// numerically overlapping, and a reader of the emitted C or of an observation
/// must be able to tell a value from an identity by its name alone.
fn value_name(value: ValueId) -> String {
    format!("v{value}")
}

/// The same name, for a composing backend (card `STD-IO-COMPOSE`). A composed
/// rendering must read exactly the object this backend declared, so the naming
/// rule is published rather than reproduced.
#[must_use]
pub fn value_variable(value: ValueId) -> String {
    value_name(value)
}

/// One argument's rendering. The prefix names the *declared mode* the argument
/// bridged to, so an observation records which custody rule ran rather than
/// only which identity was passed.
fn argument_line(argument: &ExternArgument, out: ResourceId) -> String {
    match argument {
        ExternArgument::Data(value) => format!("d:{value}"),
        // Card `W48-QR-FLOATING-POINT`: a float literal, observed as its `dec`
        // rendering (a constant of the program, like every other observation).
        ExternArgument::Float { ty, bits } => format!(
            "d:{}",
            st::render(false, *ty, *bits, None).unwrap_or_default()
        ),
        ExternArgument::Borrow(resource) => format!("b:{}", resource_name(*resource)),
        ExternArgument::Consume(resource) => format!("c:{}", resource_name(*resource)),
        ExternArgument::Store(resource) => format!("s:{}", resource_name(*resource)),
        ExternArgument::Owner(resource) => format!("w:{}", resource_name(*resource)),
        ExternArgument::OutSlot => format!("o:{}", resource_name(out)),
        // `f` freed (discharged by a declared `resource_released`), `g` the
        // subject a declared reallocation replaces. Both are distinct from
        // `c:`, so an observation still records which custody rule ran.
        ExternArgument::Release(resource) => format!("f:{}", resource_name(*resource)),
        ExternArgument::Realloc(resource) => format!("g:{}", resource_name(*resource)),
        // `v` a bound scalar read as data. Distinct from `d:` — a literal —
        // because the two are the same *mode* and different provenances, and
        // an observation that could not tell them apart would hide which call
        // produced the number the next call received.
        ExternArgument::Value(value) => format!("v:{}", value_name(*value)),
    }
}

fn argument_lines(arguments: &[ExternArgument], out: ResourceId) -> String {
    arguments
        .iter()
        .map(|argument| format!(" {}", argument_line(argument, out)))
        .collect()
}

fn call_observation(callee: &ExternCallee, arguments: &[ExternArgument]) -> String {
    format!("call {}{}", callee.name, argument_lines(arguments, 0))
}

/// A call whose scalar result is bound (card `PIPE-SCALAR-RESULT`), with the
/// declared outcome appended where the site declares one (card
/// `EXTERN-SCALAR-OUTCOME`).
///
/// The observation names the callee, the value the binding introduces, the
/// arguments and — only for a `succeeds INTEGER` binding — the number. The
/// trailing `-> N` field is spelled with an arrow rather than as a bare token,
/// so that the argument list stays exactly the space-separated `x:y` tokens it
/// was and a reader cannot mistake a number for a positional argument; the
/// arrow is this backend's own existing rendering of a call result, in the
/// `declared outcome violated: NAME -> N` message.
///
/// **Why printing the declared number is an observation and not a claim.** The
/// emitted program compares the real result against this same number and exits
/// 70 before it reaches the write, so control arrives at the line only on a run
/// where the two are equal. The reference interpreter prints the declared
/// number; the native run prints the declared number having just proved it is
/// the returned one. A binding with no declared outcome appends nothing — the
/// card `PIPE-SCALAR-RESULT` line, byte for byte — because nothing in either
/// model computes a number for it.
fn value_observation(
    callee: &ExternCallee,
    arguments: &[ExternArgument],
    value: ValueId,
    outcome: Option<i128>,
) -> String {
    format!(
        "value {} {}{}{}",
        callee.name,
        value_name(value),
        argument_lines(arguments, 0),
        outcome.map_or_else(String::new, |outcome| format!(
            " -> {}",
            outcome_text(callee, outcome)
        ))
    )
}

/// A declared outcome as the observation spells it: the number, and (card
/// `W48-QR-FLOATING-POINT`) a float outcome as its `dec` rendering rather than
/// its bit pattern.
fn outcome_text(callee: &ExternCallee, outcome: i128) -> String {
    match callee.result_abi.scalar() {
        Some(ty) if ty.is_float() => st::render(false, ty, outcome, None).unwrap_or_default(),
        _ => outcome.to_string(),
    }
}

/// A call that establishes fresh custody through a declared out slot, without
/// its outcome word. Both arms share this prefix, so the emitted `printf`
/// formats it once and appends the observed nullness.
fn out_prefix(callee: &ExternCallee, arguments: &[ExternArgument], resource: ResourceId) -> String {
    format!("out {}{}", callee.name, argument_lines(arguments, resource))
}

/// A declared reallocation, without its outcome word. The subject appears among
/// the arguments as `g:`, so the observation records both identities and which
/// arm ran — the two facts a reader needs to tell a replacement from a
/// preserved subject.
fn realloc_prefix(
    callee: &ExternCallee,
    arguments: &[ExternArgument],
    resource: ResourceId,
) -> String {
    format!(
        "realloc {} {}{}",
        callee.name,
        resource_name(resource),
        argument_lines(arguments, resource)
    )
}

/// The prefix of whichever acquisition source this callee declares. An owned
/// return names only the identity it binds; an out slot and a reallocation both
/// name their arguments, because in both the identity's provenance is one of
/// them.
fn acquisition_prefix(
    callee: &ExternCallee,
    arguments: &[ExternArgument],
    resource: ResourceId,
) -> String {
    if callee.out_parameter.is_some() {
        out_prefix(callee, arguments, resource)
    } else if callee.realloc_parameter.is_some() {
        realloc_prefix(callee, arguments, resource)
    } else {
        format!("acquire {} {}", callee.name, resource_name(resource))
    }
}

fn acquisition_observation(
    callee: &ExternCallee,
    arguments: &[ExternArgument],
    resource: ResourceId,
    succeeds: bool,
) -> String {
    format!(
        "{} {}",
        acquisition_prefix(callee, arguments, resource),
        if succeeds { "ok" } else { "null" }
    )
}

/// Reference execution of a checked trace. Mirrors the emitted C statement for
/// statement; neither is derived from the other's output.
pub fn interpret_extern_program(
    program: &ExternProgram,
    certificate: &ExternCallCertificate,
) -> Result<ExternObservation, ExternEmissionRefusal> {
    Ok(trace_extern_events(program, certificate)?
        .into_iter()
        .flat_map(|(_, lines)| lines)
        .collect())
}

/// The reference observation of each event, in trace order, paired with the
/// event index that produced it.
///
/// Split out of [`interpret_extern_program`] for the composed route (card
/// `STD-IO-COMPOSE`), which interleaves these lines with its own per-stream
/// records. A raised error still ends the trace: the events after it produce
/// nothing, exactly as they do in the flat observation and in the emitted C.
fn known_condition_value(certificate: &ExternCallCertificate, value: ValueId) -> Option<bool> {
    if let Some((_, outcome)) = certificate
        .declared_outcomes
        .iter()
        .find(|(id, _)| *id == value)
    {
        return Some(*outcome != 0);
    }
    if let Some(computation) = certificate
        .computations
        .iter()
        .find(|computation| computation.value == value)
    {
        return computation.known.map(|v| v != 0);
    }
    None
}

fn trace_events(
    program: &ExternProgram,
    certificate: &ExternCallCertificate,
    events: &[ExternEvent],
    parent_event: Option<usize>,
    parts: &mut Vec<(usize, Vec<String>)>,
) -> Result<bool, ExternEmissionRefusal> {
    for (local_index, event) in events.iter().enumerate() {
        let index = parent_event.unwrap_or(local_index);
        let mut trace = Vec::<String>::new();
        match event {
            ExternEvent::Call(call) => {
                let callee = program.callees.get(&call.callee).ok_or_else(|| {
                    ExternEmissionRefusal::UnknownCallee {
                        event: index,
                        name: call.callee.clone(),
                    }
                })?;
                match (&call.adapter, callee.acquires()) {
                    (Some(adapter), true) => {
                        trace.push(acquisition_observation(
                            callee,
                            &call.arguments,
                            adapter.resource,
                            adapter.succeeds,
                        ));
                        if !adapter.succeeds {
                            for release in &adapter.releases {
                                let released =
                                    program.callees.get(&release.callee).ok_or_else(|| {
                                        ExternEmissionRefusal::UnknownCallee {
                                            event: index,
                                            name: release.callee.clone(),
                                        }
                                    })?;
                                trace.push(call_observation(released, &release.arguments));
                            }
                            trace.push(format!("raise {}", adapter.error));
                            parts.push((index, trace));
                            return Ok(true);
                        }
                    }
                    (None, false) => match call.binding {
                        Some(binding) => {
                            trace.push(value_observation(
                                callee,
                                &call.arguments,
                                binding.value,
                                binding.outcome,
                            ));
                        }
                        None => trace.push(call_observation(callee, &call.arguments)),
                    },
                    _ => return Err(ExternEmissionRefusal::UnsupportedResult { event: index }),
                }
            }
            ExternEvent::Bind(_) | ExternEvent::BindFloat(_) | ExternEvent::Compute(_) => {}
            // Card `W48-QR-EXTERN-VALUE-BRANCHES`: if the condition is statically
            // known, trace the taken arm; if dynamic, record the symbolic branch.
            ExternEvent::Branch(branch) => {
                if let Some(taken) = known_condition_value(certificate, branch.condition) {
                    let arm = if taken {
                        &branch.then_events
                    } else {
                        &branch.else_events
                    };
                    let mut arm_parts = Vec::new();
                    let raised =
                        trace_events(program, certificate, arm, Some(index), &mut arm_parts)?;
                    for (_, lines) in arm_parts {
                        trace.extend(lines);
                    }
                    if raised {
                        parts.push((index, trace));
                        return Ok(true);
                    }
                } else {
                    trace.push(format!("branch {}", value_name(branch.condition)));
                }
            }
            ExternEvent::Return => trace.push("return".to_owned()),
        }
        parts.push((index, trace));
    }
    Ok(false)
}

pub fn trace_extern_events(
    program: &ExternProgram,
    certificate: &ExternCallCertificate,
) -> Result<Vec<(usize, Vec<String>)>, ExternEmissionRefusal> {
    if certificate.entry != program.entry {
        return Err(ExternEmissionRefusal::UncheckedProgram);
    }
    let mut parts: Vec<(usize, Vec<String>)> = Vec::new();
    let _ = trace_events(program, certificate, &program.events, None, &mut parts)?;
    Ok(parts)
}

fn prototype(callee: &ExternCallee) -> String {
    let parameters = if callee.parameters.is_empty() {
        "void".to_owned()
    } else {
        callee
            .parameters
            .iter()
            .enumerate()
            .map(|(index, parameter)| {
                let abi = match parameter {
                    CallParameter::Data(abi) | CallParameter::Borrowed(abi) => *abi,
                    CallParameter::Consumed
                    | CallParameter::Stored { .. }
                    | CallParameter::Owner
                    | CallParameter::Released
                    | CallParameter::ReallocSubject => AbiType::PtrMutU8,
                    CallParameter::OutSlot => AbiType::PtrMutPtrMutU8,
                };
                let spelling = abi.c_spelling();
                if spelling.ends_with('*') {
                    format!("{spelling}p{index}")
                } else {
                    format!("{spelling} p{index}")
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let result = callee.result_abi.c_spelling();
    if result.ends_with('*') {
        format!("{result}{}({parameters});", callee.name)
    } else {
        format!("{result} {}({parameters});", callee.name)
    }
}

/// An integer literal argument, written as the bare number the parameter's type
/// converts, except where no signed C type holds that number's digits: the `i64`
/// minimum, whose magnitude is one past `INT64_MAX`, is its limit macro, and a
/// value past `INT64_MAX` is a `UINT64_C` constant (card
/// `INTEGER-LITERAL-EXTREMA`; `QCore.LiteralRendering.externArgument`).
fn integer_argument(value: i128) -> String {
    if value == i128::from(i64::MIN) {
        "INT64_MIN".to_owned()
    } else if value > i128::from(i64::MAX) {
        format!("UINT64_C({value})")
    } else {
        value.to_string()
    }
}

/// The C expression for one argument. `out` is the identity the adapter binds,
/// which is the only identity an out slot can name.
fn argument_expression(argument: &ExternArgument, out: ResourceId) -> String {
    match argument {
        ExternArgument::Data(value) => integer_argument(*value),
        ExternArgument::Float { ty, bits } => st::c_literal(*ty, *bits),
        ExternArgument::Borrow(resource)
        | ExternArgument::Consume(resource)
        | ExternArgument::Store(resource)
        | ExternArgument::Owner(resource)
        | ExternArgument::Release(resource)
        | ExternArgument::Realloc(resource) => resource_name(*resource),
        ExternArgument::OutSlot => format!("&{}", resource_name(out)),
        ExternArgument::Value(value) => value_name(*value),
    }
}

/// The scalar value an argument reads, if any. The mirror of
/// [`argument_identity`] over the disjoint value namespace: every argument
/// answers exactly one of the two with `Some`, or neither.
const fn argument_value(argument: &ExternArgument) -> Option<ValueId> {
    match argument {
        ExternArgument::Value(value) => Some(*value),
        ExternArgument::Data(_)
        | ExternArgument::Float { .. }
        | ExternArgument::OutSlot
        | ExternArgument::Borrow(_)
        | ExternArgument::Consume(_)
        | ExternArgument::Store(_)
        | ExternArgument::Owner(_)
        | ExternArgument::Release(_)
        | ExternArgument::Realloc(_) => None,
    }
}

/// The caller identity an argument reads, if any. An out slot reads none: it
/// writes the identity the adapter binds.
const fn argument_identity(argument: &ExternArgument) -> Option<ResourceId> {
    match argument {
        ExternArgument::Data(_)
        | ExternArgument::Float { .. }
        | ExternArgument::OutSlot
        | ExternArgument::Value(_) => None,
        ExternArgument::Borrow(resource)
        | ExternArgument::Consume(resource)
        | ExternArgument::Store(resource)
        | ExternArgument::Owner(resource)
        | ExternArgument::Release(resource)
        | ExternArgument::Realloc(resource) => Some(*resource),
    }
}

/// Emit one checked module as a self-contained C11 translation unit whose
/// `main` performs the trace. The callees are declared, never defined: a build
/// must supply them.
pub fn emit_extern_c11(
    program: &ExternProgram,
    certificate: &ExternCallCertificate,
) -> Result<ExternCEmission, ExternEmissionRefusal> {
    let mut body = String::new();
    for (_, statements) in emit_extern_statements(program, certificate)? {
        body.push_str(&statements);
    }
    let mut fragments = preamble(program);
    fragments.extend(scalar_fragments(program, certificate)?);
    Ok(ExternCEmission {
        source: c_program::assemble(&fragments, &c_program::Entry::source_route(body)),
    })
}

/// The one helper a checked step calls, if any (cards `W48-QR-SCALAR-TYPES-R3`
/// and `W48-QR-VALUE-STATEMENT-EXPRESSIONS`): the scalar route's own, so the
/// extern route emits the same operand-first tests. A step that can raise calls
/// the `try` helper, whose tag the entry turns into `80 + tag`; one whose
/// operands the checker knew calls the checked helper, whose `exit(86)` the
/// checker proved never taken. A total conversion and a bare copy call none.
fn step_helper(
    step: &crate::scalar_values::CheckedStep<ValueId>,
    target: Option<&st::RecordedTarget>,
) -> Option<Helper> {
    use crate::scalar_values::StepOp;
    let ty = step.operand_ty;
    match step.op {
        StepOp::Binary(op, ..) => Some(if step.raises {
            Helper::TryOp(op, ty)
        } else {
            Helper::Op(op, ty)
        }),
        StepOp::Negate(_) => Some(if step.raises {
            Helper::TryNeg(ty)
        } else {
            Helper::Neg(ty)
        }),
        StepOp::Convert(_, to) => {
            if st::conversion_is_total(ty, to, target).unwrap_or(false) {
                None
            } else if step.raises {
                Some(Helper::TryConvert(ty, to))
            } else {
                Some(Helper::Convert(ty, to))
            }
        }
        // Card `W48-QR-SCALAR-TYPES-R6` (`W48-QR-INLINE-COMPARISON-WERROR`): a
        // comparison is a two-parameter function, so `x == x` compiles under
        // `-Werror`.
        StepOp::Compare(cmp, ..) => Some(Helper::Compare(cmp, ty)),
        StepOp::Copy(_) => None,
    }
}

/// The certificate's decision about the value statement `statement`.
fn computation_for<'a>(
    certificate: &'a ExternCallCertificate,
    statement: &ValueStatement,
    event: usize,
) -> Result<&'a ValueComputation, ExternEmissionRefusal> {
    certificate
        .computations
        .iter()
        .find(|computation| computation.value == statement.value)
        .ok_or(ExternEmissionRefusal::UnboundValue {
            event,
            value: statement.value,
        })
}

fn collect_compute_helpers(
    events: &[ExternEvent],
    certificate: &ExternCallCertificate,
    target: Option<&st::RecordedTarget>,
    parent_event: Option<usize>,
    computes: &mut bool,
    helpers: &mut std::collections::BTreeSet<Helper>,
) -> Result<(), ExternEmissionRefusal> {
    for (local_index, event) in events.iter().enumerate() {
        let index = parent_event.unwrap_or(local_index);
        match event {
            ExternEvent::Compute(statement) => {
                *computes = true;
                let computation = computation_for(certificate, statement, index)?;
                for step in &computation.steps {
                    if let Some(helper) = step_helper(step, target) {
                        helpers.insert(helper);
                    }
                }
            }
            ExternEvent::Branch(branch) => {
                collect_compute_helpers(
                    &branch.then_events,
                    certificate,
                    target,
                    Some(index),
                    computes,
                    helpers,
                )?;
                collect_compute_helpers(
                    &branch.else_events,
                    certificate,
                    target,
                    Some(index),
                    computes,
                    helpers,
                )?;
            }
            ExternEvent::Call(_)
            | ExternEvent::Bind(_)
            | ExternEvent::BindFloat(_)
            | ExternEvent::Return => {}
        }
    }
    Ok(())
}

/// The file-scope fragments a program with value statements needs (card
/// `W48-QR-SCALAR-TYPES-R3`), empty for every program before the card: the
/// headers, the recorded target's width assertions — also binding the ABI's
/// `intptr_t`/`uintptr_t` to the `ptrdiff_t`/`size_t` a statement computes
/// at — and each helper the statements call, once.
pub fn scalar_fragments(
    program: &ExternProgram,
    certificate: &ExternCallCertificate,
) -> Result<Vec<Fragment>, ExternEmissionRefusal> {
    let target = certificate.target_assumption.as_ref();
    let mut helpers = std::collections::BTreeSet::new();
    let mut computes = false;
    collect_compute_helpers(
        &program.events,
        certificate,
        target,
        None,
        &mut computes,
        &mut helpers,
    )?;
    let mut fragments = Vec::new();
    // Card `W48-QR-FLOATING-POINT`: a program holding a float value asserts
    // the IEEE environment when compiled, whether or not it computes.
    let floats = uses_floats(program);
    if floats {
        fragments.push(Fragment::new(
            Section::Includes,
            "scalar-floats.includes",
            crate::scalar_floats::C_INCLUDES,
        ));
        fragments.push(Fragment::new(
            Section::Prelude,
            "scalar-floats.environment",
            format!("\n{}", crate::scalar_floats::c_environment()),
        ));
    }
    // Card `W48-QRLIB-LONG-SPELLING`: a program using `c_long`/`c_ulong`
    // includes `<limits.h>` and asserts the recorded target's `long` width.
    if uses_c_long(program) {
        fragments.push(Fragment::new(
            Section::Includes,
            "extern.c-long.includes",
            "#include <limits.h>\n",
        ));
        if let Some(long_asserts) = target.and_then(st::c_long_assertions) {
            fragments.push(Fragment::new(
                Section::Prelude,
                "extern.c-long.assertions",
                format!("\n{long_asserts}"),
            ));
        }
    }
    if !computes {
        return Ok(fragments);
    }
    fragments.push(Fragment::new(
        Section::Includes,
        "extern.scalar-types.includes",
        "#include <stdbool.h>\n#include <stddef.h>\n#include <stdlib.h>\n",
    ));
    let mut text = String::new();
    if let Some(target) = target {
        text.push('\n');
        text.push_str(&st::c_target_assertions(target));
        text.push_str(
            "_Static_assert(UINTPTR_MAX == SIZE_MAX, \"the ABI's uintptr_t is the recorded target's size_t\");\n_Static_assert(INTPTR_MAX == PTRDIFF_MAX && INTPTR_MIN == PTRDIFF_MIN, \"the ABI's intptr_t is the recorded target's ptrdiff_t\");\n",
        );
    }
    if !helpers.is_empty() {
        text.push('\n');
    }
    for helper in helpers {
        text.push_str(&scalar_helper_definition(helper, target));
    }
    if !text.is_empty() {
        fragments.push(Fragment::new(
            Section::Prelude,
            "extern.scalar-helpers",
            text,
        ));
    }
    Ok(fragments)
}

/// Whether a program uses `c_long` or `c_ulong` in any callee signature (card
/// `W48-QRLIB-LONG-SPELLING`).
#[must_use]
pub fn uses_c_long(program: &ExternProgram) -> bool {
    let is_long = |abi: AbiType| abi.scalar().is_some_and(ScalarType::is_c_long);
    program.callees.values().any(|callee| {
        is_long(callee.result_abi)
            || callee
                .parameters
                .iter()
                .any(|parameter| matches!(parameter, CallParameter::Data(abi) if is_long(*abi)))
    })
}

fn events_use_floats(events: &[ExternEvent]) -> bool {
    events.iter().any(|event| match event {
        ExternEvent::BindFloat(_) => true,
        ExternEvent::Call(call) => call
            .arguments
            .iter()
            .any(|argument| matches!(argument, ExternArgument::Float { .. })),
        ExternEvent::Compute(statement) => statement.operation.uses_floats(),
        ExternEvent::Branch(branch) => {
            events_use_floats(&branch.then_events) || events_use_floats(&branch.else_events)
        }
        ExternEvent::Bind(_) | ExternEvent::Return => false,
    })
}

/// Whether a program holds a float value anywhere (card
/// `W48-QR-FLOATING-POINT`): a callee's float parameter or result, a float
/// literal argument or binding, or a value statement over or into a float.
#[must_use]
pub fn uses_floats(program: &ExternProgram) -> bool {
    let float = |abi: AbiType| abi.scalar().is_some_and(ScalarType::is_float);
    program.callees.values().any(|callee| {
        float(callee.result_abi)
            || callee
                .parameters
                .iter()
                .any(|parameter| matches!(parameter, CallParameter::Data(abi) if float(*abi)))
    }) || events_use_floats(&program.events)
}

/// The C expression of one flattened step operand.
fn step_operand_expression(
    operand: crate::scalar_values::StepOperand<ValueId>,
    base_name: &str,
) -> String {
    use crate::scalar_values::StepOperand;
    match operand {
        StepOperand::Value(value) => value_name(value),
        StepOperand::Temp(index) => format!("{base_name}_t{index}"),
        StepOperand::Constant { ty, value } => st::c_literal(ty, value),
    }
}

/// The C statements of one checked value statement (cards
/// `W48-QR-SCALAR-TYPES-R3` and `W48-QR-VALUE-STATEMENT-EXPRESSIONS`): one
/// checked step per operation in left-to-right evaluation order.
fn value_statement_text(
    statement: &ValueStatement,
    computation: &ValueComputation,
    target: Option<&st::RecordedTarget>,
) -> String {
    use crate::scalar_values::StepOp;
    let name = value_name(statement.value);
    let mut source = String::new();
    let last = computation.steps.len().saturating_sub(1);
    for (idx, step) in computation.steps.iter().enumerate() {
        let var = if idx == last {
            name.clone()
        } else {
            format!("{name}_t{idx}")
        };
        let result = st::c_type(step.ty);
        let operands: Vec<String> = match step.op {
            StepOp::Binary(_, a, b) | StepOp::Compare(_, a, b) => vec![
                step_operand_expression(a, &name),
                step_operand_expression(b, &name),
            ],
            StepOp::Negate(a) | StepOp::Convert(a, _) | StepOp::Copy(a) => {
                vec![step_operand_expression(a, &name)]
            }
        };
        match (step_helper(step, target), step.op) {
            (Some(helper), _) if step.raises => {
                // The typed error path: the helper returns the tag, and a
                // nonzero tag ends the run with `80 + tag` after the lines
                // already written — the entry's published error outcome.
                let _ = writeln!(source, "    {result} {var} = 0;");
                let _ = writeln!(
                    source,
                    "    int qe_{var} = {}({}, &{var});",
                    helper.name(),
                    operands.join(", ")
                );
                let _ = writeln!(
                    source,
                    "    if (qe_{var} != 0) {{\n        \
                     qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_RUN_OUTCOME, UINT64_C(0), UINT64_C(0), (int64_t)qe_{var}, \"raise ArithmeticError\");\n        \
                     return 80 + qe_{var};\n    }}"
                );
            }
            (Some(helper), _) => {
                let _ = writeln!(
                    source,
                    "    {result} {var} = {}({});",
                    helper.name(),
                    operands.join(", ")
                );
            }
            (None, StepOp::Convert(_, to)) => {
                let _ = writeln!(
                    source,
                    "    {result} {var} = ({})({});",
                    st::c_type(to),
                    operands[0]
                );
            }
            (None, StepOp::Copy(_)) => {
                let _ = writeln!(source, "    {result} {var} = {};", operands[0]);
            }
            (None, _) => unreachable!("an arithmetic step always calls a helper"),
        }
    }
    let _ = writeln!(source, "    (void) {name};");
    source
}

/// The file-scope text `source.extern-call.v1` contributes to a program it is
/// part of, whether alone or composed (card `C-EMIT-MAIN-UNIFY`).
///
/// The composed standard-IO route contributed exactly this list by hand before
/// this card, with its own banner in place of this one; both now name the
/// prototypes and the typed logger through the same keys, so a composition
/// declares each callee once.
#[must_use]
pub fn preamble(program: &ExternProgram) -> Vec<Fragment> {
    vec![
        Fragment::new(
            Section::Banner,
            "extern.banner",
            "/* Generated by qcore `source.extern-call.v1`. */\n",
        ),
        Fragment::new(
            Section::Includes,
            "extern.includes",
            "#include <stddef.h>\n#include <stdint.h>\n",
        ),
        crate::diagnostic_log_c_emit::diagnostic_log_fragment(),
        prototypes_fragment(program),
    ]
}

/// The declared prototypes as one file-scope fragment, with the blank line that
/// separates them from the prelude above.
#[must_use]
pub fn prototypes_fragment(program: &ExternProgram) -> Fragment {
    Fragment::new(
        Section::FileScope,
        "extern.prototypes",
        format!("\n{}", extern_prototypes(program)),
    )
}

/// The declared prototype of every admitted callee, one per line.
///
/// Split out of [`emit_extern_c11`] for the composed route (card
/// `STD-IO-COMPOSE`), which builds its own prologue around exactly these
/// declarations rather than reproducing them.
#[must_use]
pub fn extern_prototypes(program: &ExternProgram) -> String {
    let mut prototypes = String::new();
    for callee in program.callees.values() {
        let _ = writeln!(prototypes, "{}", prototype(callee));
    }
    prototypes
}

/// The C statements of each event of a checked trace, in trace order, paired
/// with the event index they came from.
///
/// This is the whole body of [`emit_extern_c11`]'s `main`, and the composed
/// route (card `STD-IO-COMPOSE`) interleaves these same strings with its
/// `print`/`log`/`flush` statements. Both routes therefore emit one call the
/// one way: there is no second lowering of an extern call site, so a composed
/// module's call statements are byte-identical to the extern route's by
/// construction rather than by comparison.
fn indent_lines(text: &str, spaces: usize) -> String {
    if spaces == 0 || text.is_empty() {
        return text.to_owned();
    }
    let pad = " ".repeat(spaces);
    let mut out = String::with_capacity(text.len() + spaces * 4);
    for line in text.split_inclusive('\n') {
        if line == "\n" {
            out.push('\n');
        } else {
            out.push_str(&pad);
            out.push_str(line);
        }
    }
    out
}

fn emit_events(
    program: &ExternProgram,
    certificate: &ExternCallCertificate,
    events: &[ExternEvent],
    parent_event: Option<usize>,
    bound: &mut std::collections::BTreeSet<ResourceId>,
    bound_values: &mut std::collections::BTreeSet<ValueId>,
    parts: &mut Vec<(usize, String)>,
) -> Result<(), ExternEmissionRefusal> {
    for (local_index, event) in events.iter().enumerate() {
        let index = parent_event.unwrap_or(local_index);
        let mut source = String::new();
        match event {
            ExternEvent::Call(call) => {
                let callee = program.callees.get(&call.callee).ok_or_else(|| {
                    ExternEmissionRefusal::UnknownCallee {
                        event: index,
                        name: call.callee.clone(),
                    }
                })?;
                for argument in &call.arguments {
                    if let Some(resource) = argument_identity(argument)
                        && !bound.contains(&resource)
                    {
                        return Err(ExternEmissionRefusal::UnboundIdentity {
                            event: index,
                            resource,
                        });
                    }
                    if let Some(value) = argument_value(argument)
                        && !bound_values.contains(&value)
                    {
                        return Err(ExternEmissionRefusal::UnboundValue {
                            event: index,
                            value,
                        });
                    }
                }
                let out = call.adapter.as_ref().map_or(0, |adapter| adapter.resource);
                let arguments = call
                    .arguments
                    .iter()
                    .map(|argument| argument_expression(argument, out))
                    .collect::<Vec<_>>()
                    .join(", ");
                match (&call.adapter, callee.acquires()) {
                    (Some(adapter), true) => {
                        let binding = resource_name(adapter.resource);
                        if callee.out_parameter.is_some() {
                            let _ = writeln!(source, "    uint8_t *{binding} = NULL;");
                            if callee.result_abi == AbiType::Unit {
                                let _ = writeln!(source, "    {}({arguments});", callee.name);
                            } else {
                                let _ =
                                    writeln!(source, "    (void) {}({arguments});", callee.name);
                            }
                        } else {
                            let _ = writeln!(
                                source,
                                "    uint8_t *{binding} = {}({arguments});",
                                callee.name
                            );
                        }
                        let _ = writeln!(
                            source,
                            "    if (({binding} != NULL) != {}) {{\n        \
                             qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_EXTERN_OUTCOME, {}, UINT64_C(0), INT64_C(-1), {});\n        \
                             return 70;\n    }}",
                            u8::from(adapter.succeeds), adapter.resource,
                            c_string(&format!("declared outcome violated: {}", callee.name))
                        );
                        let observed = acquisition_observation(
                            callee,
                            &call.arguments,
                            adapter.resource,
                            adapter.succeeds,
                        );
                        let _ = writeln!(
                            source,
                            "    qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_EXTERN_OUTCOME, {}, UINT64_C(0), {binding} != NULL ? INT64_C(1) : INT64_C(0), {});",
                            adapter.resource, c_string(&observed)
                        );
                        let mut arm = String::new();
                        for release in &adapter.releases {
                            let released =
                                program.callees.get(&release.callee).ok_or_else(|| {
                                    ExternEmissionRefusal::UnknownCallee {
                                        event: index,
                                        name: release.callee.clone(),
                                    }
                                })?;
                            for argument in &release.arguments {
                                if let Some(resource) = argument_identity(argument)
                                    && !bound.contains(&resource)
                                {
                                    return Err(ExternEmissionRefusal::UnboundIdentity {
                                        event: index,
                                        resource,
                                    });
                                }
                                if let Some(value) = argument_value(argument)
                                    && !bound_values.contains(&value)
                                {
                                    return Err(ExternEmissionRefusal::UnboundValue {
                                        event: index,
                                        value,
                                    });
                                }
                            }
                            let released_arguments = release
                                .arguments
                                .iter()
                                .map(|argument| argument_expression(argument, 0))
                                .collect::<Vec<_>>()
                                .join(", ");
                            if released.result_abi == AbiType::Unit {
                                let _ = writeln!(
                                    arm,
                                    "        {}({released_arguments});",
                                    released.name
                                );
                            } else {
                                let _ = writeln!(
                                    arm,
                                    "        (void) {}({released_arguments});",
                                    released.name
                                );
                            }
                            let observed = call_observation(released, &release.arguments);
                            let _ = writeln!(arm, "        qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_EXTERN_CALL, UINT64_C(0), UINT64_C(0), INT64_C(0), {});", c_string(&observed));
                        }
                        let _ = writeln!(
                            source,
                            "    if ({binding} == NULL) {{\n{arm}        \
                             qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_RUN_OUTCOME, {}, UINT64_C(0), INT64_C(1), {});\n        return 0;\n    }}",
                            adapter.resource, c_string(&format!("raise {}", adapter.error))
                        );
                        bound.insert(adapter.resource);
                    }
                    (None, false) => match call.binding {
                        Some(binding) => {
                            let value = binding.value;
                            let name = value_name(value);
                            let _ = writeln!(
                                source,
                                "    {} {name} = {}({arguments});",
                                callee.result_abi.c_spelling(),
                                callee.name
                            );
                            let _ = writeln!(source, "    (void) {name};");
                            let float = callee
                                .result_abi
                                .scalar()
                                .filter(|ty| ty.is_float());
                            let logged = if float.is_some() {
                                "INT64_C(0)".to_owned()
                            } else {
                                format!("(int64_t){name}")
                            };
                            if let (Some(outcome), Some(ty)) = (binding.outcome, float) {
                                let _ = writeln!(
                                    source,
                                    "    {{\n        {} q_expected = {};\n        if (memcmp(&{name}, &q_expected, sizeof q_expected) != 0) {{\n            \
                                     qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_EXTERN_OUTCOME, {}, UINT64_C(0), INT64_C(0), {});\n            return 70;\n        }}\n    }}",
                                    st::c_type(ty),
                                    st::c_literal(ty, outcome),
                                    value, c_string(&format!("declared outcome violated: {}", callee.name))
                                );
                            } else if let Some(outcome) = binding.outcome {
                                let spelled = if i32::try_from(outcome).is_ok() {
                                    outcome.to_string()
                                } else {
                                    callee.result_abi.scalar().map_or_else(
                                        || outcome.to_string(),
                                        |ty| st::c_literal(ty, outcome),
                                    )
                                };
                                let _ = writeln!(
                                    source,
                                    "    if ({name} != {spelled}) {{\n        \
                                     qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_EXTERN_OUTCOME, {}, UINT64_C(0), (int64_t){name}, {});\n        return 70;\n    }}",
                                    value, c_string(&format!("declared outcome violated: {}", callee.name))
                                );
                            }
                            let observed = value_observation(
                                callee,
                                &call.arguments,
                                value,
                                binding.outcome,
                            );
                            let _ = writeln!(
                                source,
                                "    qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_EXTERN_OUTCOME, {}, UINT64_C(0), {logged}, {});",
                                value, c_string(&observed)
                            );
                            bound_values.insert(value);
                        }
                        None => {
                            if callee.result_abi == AbiType::Unit {
                                let _ = writeln!(source, "    {}({arguments});", callee.name);
                            } else {
                                let _ =
                                    writeln!(source, "    (void) {}({arguments});", callee.name);
                            }
                            let observed = call_observation(callee, &call.arguments);
                            let _ = writeln!(source, "    qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_EXTERN_CALL, UINT64_C(0), UINT64_C(0), INT64_C(0), {});", c_string(&observed));
                        }
                    },
                    _ => return Err(ExternEmissionRefusal::UnsupportedResult { event: index }),
                }
            }
            ExternEvent::Bind(literal) => {
                let name = value_name(literal.value);
                let _ = writeln!(source, "    int32_t {name} = {};", st::c_i32_constant(literal.literal));
                let _ = writeln!(source, "    (void) {name};");
                bound_values.insert(literal.value);
            }
            ExternEvent::BindFloat(binding) => {
                let name = value_name(binding.value);
                let _ = writeln!(
                    source,
                    "    double {name} = {};",
                    st::c_literal(ScalarType::F64, binding.bits)
                );
                let _ = writeln!(source, "    (void) {name};");
                bound_values.insert(binding.value);
            }
            ExternEvent::Compute(statement) => {
                for operand in statement.operation.operands() {
                    if let ValueOperand::Value(value) = operand
                        && !bound_values.contains(&value)
                    {
                        return Err(ExternEmissionRefusal::UnboundValue {
                            event: index,
                            value,
                        });
                    }
                }
                let computation = computation_for(certificate, statement, index)?;
                source.push_str(&value_statement_text(
                    statement,
                    computation,
                    certificate.target_assumption.as_ref(),
                ));
                bound_values.insert(statement.value);
            }
            // Card `W48-QR-EXTERN-VALUE-BRANCHES`: emit `if (v_cond) { ... } [else { ... }]`.
            // Arm-local C declarations live inside their C block scope and never
            // enter the outer `bound` / `bound_values` sets.
            ExternEvent::Branch(branch) => {
                if !bound_values.contains(&branch.condition) {
                    return Err(ExternEmissionRefusal::UnboundValue {
                        event: index,
                        value: branch.condition,
                    });
                }
                let cond_name = value_name(branch.condition);
                let mut then_bound = bound.clone();
                let mut then_values = bound_values.clone();
                let mut then_parts = Vec::new();
                emit_events(
                    program,
                    certificate,
                    &branch.then_events,
                    Some(index),
                    &mut then_bound,
                    &mut then_values,
                    &mut then_parts,
                )?;
                let mut then_body = String::new();
                for (_, stmt) in then_parts {
                    then_body.push_str(&indent_lines(&stmt, 4));
                }
                if branch.else_events.is_empty() {
                    let _ = writeln!(source, "    if ({cond_name}) {{\n{then_body}    }}");
                } else {
                    let mut else_bound = bound.clone();
                    let mut else_values = bound_values.clone();
                    let mut else_parts = Vec::new();
                    emit_events(
                        program,
                        certificate,
                        &branch.else_events,
                        Some(index),
                        &mut else_bound,
                        &mut else_values,
                        &mut else_parts,
                    )?;
                    let mut else_body = String::new();
                    for (_, stmt) in else_parts {
                        else_body.push_str(&indent_lines(&stmt, 4));
                    }
                    let _ = writeln!(
                        source,
                        "    if ({cond_name}) {{\n{then_body}    }} else {{\n{else_body}    }}"
                    );
                }
            }
            ExternEvent::Return => source.push_str("    qcore_diagnostic_log(QCORE_LOG_DEBUG, QCORE_DIAG_RUN_OUTCOME, UINT64_C(0), UINT64_C(0), INT64_C(0), \"return\");\n"),
        }
        parts.push((index, source));
    }
    Ok(())
}

pub fn emit_extern_statements(
    program: &ExternProgram,
    certificate: &ExternCallCertificate,
) -> Result<Vec<(usize, String)>, ExternEmissionRefusal> {
    if certificate.entry != program.entry {
        return Err(ExternEmissionRefusal::UncheckedProgram);
    }
    let mut parts: Vec<(usize, String)> = Vec::new();
    let mut bound = std::collections::BTreeSet::<ResourceId>::new();
    let mut bound_values = std::collections::BTreeSet::<ValueId>::new();
    emit_events(
        program,
        certificate,
        &program.events,
        None,
        &mut bound,
        &mut bound_values,
        &mut parts,
    )?;
    Ok(parts)
}
