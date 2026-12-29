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

use super::*;
use crate::iteration_identity::IDENTITY_EPOCHS;

use crate::cleanup_lowering::{BranchCondition, CompareOp};
use BoundedEvent::{Acquire, Release};
use BoundedStep::{Branch, Call, Event, Loop};
use ForwardedArgument::{Parameter, Value};

fn function(
    ty: ScalarType,
    steps: Vec<BoundedStep>,
) -> Result<BoundedFunction, BoundedCallRefusal> {
    BoundedFunction::new("helper", vec![ty], Some("Failure".to_owned()), steps, None)
}

fn churn(ty: ScalarType) -> Arc<BoundedFunction> {
    Arc::new(
        function(
            ty,
            vec![Loop {
                parameter: 0,
                body: vec![Acquire(2), Release(2)],
            }],
        )
        .unwrap(),
    )
}

const FIXED_WIDTH: [ScalarType; 8] = [
    ScalarType::I8,
    ScalarType::I16,
    ScalarType::I32,
    ScalarType::I64,
    ScalarType::U8,
    ScalarType::U16,
    ScalarType::U32,
    ScalarType::U64,
];

#[test]
fn an_argument_is_admitted_exactly_in_the_parameters_range() {
    for ty in FIXED_WIDTH {
        let (minimum, maximum) = ty.range(None).unwrap();
        for (value, admitted) in [
            (minimum - 1, false),
            (minimum, true),
            (0, true),
            (maximum, true),
            (maximum + 1, false),
        ] {
            assert_eq!(argument_admitted(ty, value, None), admitted, "{ty} {value}");
            if !admitted {
                assert!(matches!(
                    BoundedCall::new(churn(ty), vec![value], 0),
                    Err(BoundedCallRefusal::ArgumentOutOfRange { position: 0, .. })
                ));
            }
        }
    }
    for ty in [
        ScalarType::Bool,
        ScalarType::Isize,
        ScalarType::Usize,
        ScalarType::F32,
        ScalarType::F64,
    ] {
        assert!(!argument_admitted(ty, 1, None), "{ty}");
        assert_eq!(
            function(
                ty,
                vec![Loop {
                    parameter: 0,
                    body: vec![Acquire(2), Release(2)],
                }],
            ),
            Err(BoundedCallRefusal::ParameterType(ty))
        );
    }
}

#[test]
fn the_reference_trace_repeats_the_body_once_per_iteration() {
    for (argument, count) in [(-128, 0_u64), (-1, 0), (0, 0), (1, 1), (64, 64), (127, 127)] {
        let call = BoundedCall::new(churn(ScalarType::I8), vec![argument], 0).unwrap();
        let expected = (0..count)
            .flat_map(|iteration| {
                let identity = 2 + iteration * ITERATION_IDENTITY_STRIDE;
                [TraceEvent::Acquire(identity), TraceEvent::Release(identity)]
            })
            .collect::<Vec<_>>();
        assert_eq!(call.trace(), expected, "argument {argument}");
        assert_eq!(call.event_count(), 2 * count);
        assert_eq!(call.epochs(), 0..count);
    }
}

#[test]
fn a_trace_above_the_ceiling_is_refused_and_not_truncated() {
    let at = i128::from(MAX_CALL_EVENTS / 2);
    assert!(BoundedCall::new(churn(ScalarType::U32), vec![at], 0).is_ok());
    assert_eq!(
        BoundedCall::new(churn(ScalarType::U32), vec![at + 1], 0),
        Err(BoundedCallRefusal::TooManyEvents)
    );
    assert_eq!(
        BoundedCall::new(churn(ScalarType::U64), vec![i128::from(u64::MAX)], 0),
        Err(BoundedCallRefusal::TooManyEvents)
    );
    // An empty body publishes nothing, so no count is too long, and reading
    // its trace does not count to the maximum.
    let empty = BoundedFunction::new(
        "helper",
        vec![ScalarType::U64],
        None,
        vec![Loop {
            parameter: 0,
            body: Vec::new(),
        }],
        None,
    )
    .unwrap();
    let call = BoundedCall::new(Arc::new(empty), vec![i128::from(u64::MAX)], 0).unwrap();
    assert!(call.trace().is_empty());
}

#[test]
fn only_a_balanced_function_with_a_bounded_loop_is_built() {
    let bounded = |body| Loop { parameter: 0, body };
    let ty = ScalarType::U8;
    assert_eq!(
        function(ty, vec![Event(Acquire(1)), Event(Release(1))]),
        Err(BoundedCallRefusal::NoBoundedLoop)
    );
    assert_eq!(
        function(ty, vec![bounded(vec![Acquire(1)])]),
        Err(BoundedCallRefusal::LiveAtEnd(vec![1]))
    );
    assert_eq!(
        function(ty, vec![Event(Acquire(1)), bounded(vec![Release(1)])]),
        Err(BoundedCallRefusal::BodyReleasesOuter(1))
    );
    assert_eq!(
        function(ty, vec![Event(Acquire(1)), bounded(Vec::new())]),
        Err(BoundedCallRefusal::LiveAtEnd(vec![1]))
    );
    assert_eq!(
        function(ty, vec![bounded(vec![Release(1)])]),
        Err(BoundedCallRefusal::ReleaseOfNonLiveResource(1))
    );
    assert_eq!(
        function(
            ty,
            vec![
                bounded(vec![Acquire(1), Release(1)]),
                bounded(vec![Acquire(1), Release(1)]),
            ]
        ),
        Err(BoundedCallRefusal::DuplicateIdentity(1))
    );
    assert_eq!(
        function(
            ty,
            vec![Loop {
                parameter: 1,
                body: Vec::new(),
            }]
        ),
        Err(BoundedCallRefusal::UnknownParameter(1))
    );
    // An error with nothing to raise it, and an acquisition with no error.
    assert_eq!(
        function(ty, vec![bounded(Vec::new())]),
        Err(BoundedCallRefusal::ErrorMismatch)
    );
    assert_eq!(
        BoundedFunction::new(
            "helper",
            vec![ty],
            None,
            vec![bounded(vec![Acquire(1), Release(1)])],
            None,
        ),
        Err(BoundedCallRefusal::ErrorMismatch)
    );
    assert_eq!(
        BoundedCall::new(churn(ty), Vec::new(), 0),
        Err(BoundedCallRefusal::ArgumentCount {
            expected: 1,
            actual: 0
        })
    );
}

/// The emitted counter has the parameter's type and a strict comparison, the
/// two things its overflow argument needs.
#[test]
fn every_emitted_loop_counts_in_the_parameters_type_with_a_strict_test() {
    for ty in FIXED_WIDTH {
        let mut output = String::new();
        churn(ty).emit(
            &BTreeSet::from(["helper"]),
            Some("QERR_FAILURE"),
            &mut output,
        );
        let expected = format!(
            "    for ({} q_i_0 = 0; q_i_0 < q_arg_0; q_i_0++) {{\n",
            c_type(ty)
        );
        assert!(output.contains(&expected), "{ty}:\n{output}");
        assert!(!output.contains("<="), "{output}");
    }
}

// --- A call that forwards its caller's parameter. --------------------------

fn forwarding(
    parameters: Vec<ScalarType>,
    steps: Vec<BoundedStep>,
) -> Result<BoundedFunction, BoundedCallRefusal> {
    BoundedFunction::new(
        "forward",
        parameters,
        Some("Failure".to_owned()),
        steps,
        None,
    )
}

fn pass(function: &Arc<BoundedFunction>, arguments: Vec<ForwardedArgument>) -> BoundedStep {
    Call {
        function: Arc::clone(function),
        arguments,
    }
}

/// The rule is the inclusion of the ranges, and construction applies it.
#[test]
fn a_forward_is_admitted_exactly_when_the_range_is_included() {
    for from in FIXED_WIDTH {
        for to in FIXED_WIDTH {
            let (least, greatest) = from.range(None).unwrap();
            let included = to.contains(least, None) && to.contains(greatest, None);
            assert_eq!(forward_admitted(from, to, None), included, "{from} {to}");
            let built = forwarding(vec![from], vec![pass(&churn(to), vec![Parameter(0)])]);
            if included {
                assert!(built.is_ok(), "{from} {to}");
            } else {
                assert_eq!(
                    built,
                    Err(BoundedCallRefusal::ForwardNarrows {
                        position: 0,
                        from,
                        to
                    })
                );
            }
        }
    }
    // Nothing but an integer, and no type whose width is not recorded.
    for other in [
        ScalarType::Bool,
        ScalarType::Isize,
        ScalarType::Usize,
        ScalarType::F32,
        ScalarType::F64,
    ] {
        assert!(!forward_admitted(other, other, None), "{other}");
    }
}

/// The composed call is the function with its callee's steps in place, at every
/// count and epoch.
#[test]
fn a_forwarded_call_runs_as_its_inlined_steps() {
    let ty = ScalarType::U8;
    let own = |step| {
        vec![
            Event(Acquire(1)),
            step,
            Loop {
                parameter: 0,
                body: vec![Acquire(3), Release(3)],
            },
            Event(Release(1)),
        ]
    };
    let composed = Arc::new(
        forwarding(
            vec![ty, ty],
            own(pass(&churn(ScalarType::I32), vec![Parameter(1)])),
        )
        .unwrap(),
    );
    let inlined = Arc::new(
        forwarding(
            vec![ty, ty],
            own(Loop {
                parameter: 1,
                body: vec![Acquire(2), Release(2)],
            }),
        )
        .unwrap(),
    );
    assert_eq!(composed.sites(), inlined.sites());
    for arguments in [[0, 0], [1, 0], [0, 1], [2, 128], [255, 255]] {
        for epoch in [0, 7] {
            let call =
                |function| BoundedCall::new(function, arguments.to_vec(), epoch).expect("admitted");
            let (composed, inlined) = (call(composed.clone()), call(inlined.clone()));
            assert_eq!(composed.trace(), inlined.trace(), "{arguments:?} {epoch}");
            assert_eq!(composed.event_count(), inlined.event_count());
            assert_eq!(composed.epochs(), inlined.epochs());
        }
    }
}

#[test]
fn a_three_hop_forwarding_chain_runs_as_its_inlined_steps() {
    let helper = churn(ScalarType::I32);
    let middle = Arc::new(
        BoundedFunction::new(
            "z_middle",
            vec![ScalarType::U16],
            Some("Failure".to_owned()),
            vec![
                Event(Acquire(3)),
                pass(&helper, vec![Parameter(0)]),
                Event(Release(3)),
            ],
            None,
        )
        .unwrap(),
    );
    let outer = Arc::new(
        BoundedFunction::new(
            "a_outer",
            vec![ScalarType::U8],
            Some("Failure".to_owned()),
            vec![
                Event(Acquire(4)),
                pass(&middle, vec![Parameter(0)]),
                Event(Release(4)),
            ],
            None,
        )
        .unwrap(),
    );
    let inlined = Arc::new(
        BoundedFunction::new(
            "a_outer",
            vec![ScalarType::U8],
            Some("Failure".to_owned()),
            vec![
                Event(Acquire(4)),
                Event(Acquire(3)),
                Loop {
                    parameter: 0,
                    body: vec![Acquire(2), Release(2)],
                },
                Event(Release(3)),
                Event(Release(4)),
            ],
            None,
        )
        .unwrap(),
    );
    assert_eq!(outer.sites(), inlined.sites());
    for argument in [0, 1, 3, 255] {
        for epoch in [0, 5] {
            let composed = BoundedCall::new(outer.clone(), vec![argument], epoch).unwrap();
            let flat = BoundedCall::new(inlined.clone(), vec![argument], epoch).unwrap();
            assert_eq!(composed.trace(), flat.trace(), "{argument} {epoch}");
            assert_eq!(composed.event_count(), flat.event_count());
            assert_eq!(composed.epochs(), flat.epochs());
        }
    }
}

#[test]
fn a_forwarding_function_that_could_not_run_is_not_built() {
    let ty = ScalarType::U8;
    let helper = churn(ty);
    let refused = |steps| forwarding(vec![ty], steps).unwrap_err();
    assert_eq!(
        refused(vec![pass(&helper, vec![Parameter(1)])]),
        BoundedCallRefusal::UnknownParameter(1)
    );
    assert_eq!(
        refused(vec![pass(&helper, vec![Parameter(0), Value(1)])]),
        BoundedCallRefusal::ArgumentCount {
            expected: 1,
            actual: 2
        }
    );
    assert_eq!(
        refused(vec![pass(&helper, vec![Value(256)])]),
        BoundedCallRefusal::ArgumentOutOfRange {
            position: 0,
            value: 256,
            ty
        }
    );
    // One identity at two sites, the callee's own among them.
    let twice = || pass(&helper, vec![Parameter(0)]);
    assert_eq!(
        refused(vec![twice(), twice()]),
        BoundedCallRefusal::DuplicateIdentity(2)
    );
    assert_eq!(
        refused(vec![Event(Acquire(2)), Event(Release(2)), twice()]),
        BoundedCallRefusal::DuplicateIdentity(2)
    );
    // The callee raises an error this function does not have.
    for error in [None, Some("Other".to_owned())] {
        assert_eq!(
            BoundedFunction::new("forward", vec![ty], error, vec![twice()], None),
            Err(BoundedCallRefusal::ErrorMismatch)
        );
    }
}

// --- `isize` and `usize` at a recorded width. ------------------------------

use crate::scalar_types::{PointerWidth, c_target_assertions};

fn target(pointer_width: PointerWidth) -> RecordedTarget {
    RecordedTarget {
        pointer_width,
        triple: "a recorded triple".into(),
        compiler: "a recorded compiler".into(),
    }
}

/// An empty loop, so that a count at the maximum publishes no event.
fn empty(ty: ScalarType, target: &RecordedTarget) -> Arc<BoundedFunction> {
    let steps = vec![Loop {
        parameter: 0,
        body: Vec::new(),
    }];
    Arc::new(BoundedFunction::new("helper", vec![ty], None, steps, Some(target)).unwrap())
}

#[test]
fn a_target_width_argument_is_admitted_exactly_in_the_recorded_range() {
    for width in [PointerWidth::W32, PointerWidth::W64] {
        let target = target(width);
        for ty in [ScalarType::Isize, ScalarType::Usize] {
            let (minimum, maximum) = ty.range(Some(&target)).unwrap();
            for (value, admitted) in [
                (minimum - 1, false),
                (minimum, true),
                (0, true),
                (maximum, true),
                (maximum + 1, false),
            ] {
                assert_eq!(argument_admitted(ty, value, Some(&target)), admitted);
                let call = BoundedCall::new(empty(ty, &target), vec![value], 0);
                assert_eq!(call.is_ok(), admitted, "{ty} {width:?} {value}");
            }
        }
    }
}

#[test]
fn a_function_keeps_the_target_only_when_a_parameter_depends_on_it() {
    let w32 = target(PointerWidth::W32);
    assert_eq!(empty(ScalarType::Usize, &w32).target(), Some(&w32));
    assert_eq!(empty(ScalarType::U32, &w32).target(), None);
    // A record gives no other type a width.
    assert_eq!(
        BoundedFunction::new(
            "helper",
            vec![ScalarType::Bool],
            None,
            Vec::new(),
            Some(&w32)
        ),
        Err(BoundedCallRefusal::ParameterType(ScalarType::Bool))
    );
}

/// A graph emitted with no target of its own still asserts its callee's width.
#[test]
fn an_emitted_target_width_loop_brings_its_own_width_assertion() {
    for (ty, c) in [
        (ScalarType::Isize, "ptrdiff_t"),
        (ScalarType::Usize, "size_t"),
    ] {
        for width in [PointerWidth::W32, PointerWidth::W64] {
            let target = target(width);
            let call = BoundedCall::new(empty(ty, &target), vec![3], 0).unwrap();
            let program = SourceProgram::new(
                "main",
                Vec::new(),
                ["Failure".to_owned()],
                vec![SourceOp::BoundedCall(call), SourceOp::Return(0)],
            )
            .unwrap();
            let cfg = lower_cleanup_cfg(&program).unwrap();
            let emitted = crate::emit_c11(&cfg).unwrap();
            let assertions = c_target_assertions(&target);
            assert_eq!(emitted.matches(&assertions).count(), 1, "{emitted}");
            assert_eq!(emitted.matches("#include <stddef.h>").count(), 1);
            assert!(
                emitted.contains(&format!(
                    "    for ({c} q_i_0 = 0; q_i_0 < q_arg_0; q_i_0++) {{\n"
                )),
                "{emitted}"
            );
            // The same assertion given by the caller is not written twice.
            assert_eq!(
                crate::emit_c11_for_target(&cfg, None, Some(&target)).unwrap(),
                emitted
            );
        }
    }
}

// --- The lowering and the graph that carry a call. ------------------------

use crate::cfg::{BasicBlock, CfgError, CfgTerminator, ErrorAbi, TypedCfg, interpret_cfg};
use crate::cleanup_lowering::{
    LoweringError, SourceOp, SourceProgram, interpret_source, lower_cleanup_cfg,
};

fn acquire(resource: ResourceId) -> SourceOp {
    SourceOp::Acquire {
        resource,
        succeeds: true,
        error: "Failure".to_owned(),
    }
}

fn program(operations: Vec<SourceOp>) -> Result<SourceProgram, LoweringError> {
    SourceProgram::new("main", vec![1], ["Failure".to_owned()], operations)
}

fn call(argument: i128) -> SourceOp {
    SourceOp::BoundedCall(BoundedCall::new(churn(ScalarType::U8), vec![argument], 0).unwrap())
}

#[test]
fn a_call_is_observed_in_place_and_its_failure_edge_releases_the_callers_resources() {
    let program = program(vec![
        acquire(1),
        call(2),
        SourceOp::Drop(1),
        SourceOp::Return(0),
    ])
    .unwrap();
    let observation = interpret_source(&program).unwrap();
    assert_eq!(
        observation.trace,
        [
            TraceEvent::Acquire(1),
            TraceEvent::Acquire(2),
            TraceEvent::Release(2),
            TraceEvent::Acquire(2 + ITERATION_IDENTITY_STRIDE),
            TraceEvent::Release(2 + ITERATION_IDENTITY_STRIDE),
            TraceEvent::Release(1),
        ]
    );
    let cfg = lower_cleanup_cfg(&program).unwrap();
    assert_eq!(interpret_cfg(&cfg).unwrap(), observation);
    let failure = cfg
        .blocks()
        .find_map(|block| match block.terminator() {
            CfgTerminator::BoundedCall { failure, .. } => *failure,
            _ => None,
        })
        .expect("a callee that acquires has a cleanup edge");
    let cleanup = cfg.block(failure).unwrap();
    assert!(cleanup.is_cleanup());
    assert_eq!(
        cleanup.instructions(),
        [crate::cfg::CfgInstruction::Release(1)]
    );
}

#[test]
fn a_shared_identity_and_a_call_after_a_transfer_are_refused() {
    let shared = BoundedFunction::new(
        "helper",
        vec![ScalarType::U8],
        Some("Failure".to_owned()),
        vec![Loop {
            parameter: 0,
            body: vec![Acquire(1), Release(1)],
        }],
        None,
    )
    .unwrap();
    let shared = BoundedCall::new(Arc::new(shared), vec![1], 0).unwrap();
    assert_eq!(
        program(vec![
            acquire(1),
            SourceOp::BoundedCall(shared.clone()),
            SourceOp::Drop(1),
            SourceOp::Return(0),
        ]),
        Err(LoweringError::CalleeIdentityShared(1))
    );
    assert_eq!(
        program(vec![
            acquire(1),
            SourceOp::TransferToResult(1),
            call(1),
            SourceOp::Return(0),
        ]),
        Err(LoweringError::FallibleOperationAfterTransfer)
    );
    // The graph refuses the same sharing, and an acquiring callee without its
    // cleanup edge, on its own.
    let graph = |call: BoundedCall, resources| {
        TypedCfg::new(
            "main".to_owned(),
            0,
            resources,
            ErrorAbi::new(["Failure".to_owned()]).unwrap(),
            [
                BasicBlock::new(
                    0,
                    false,
                    Vec::new(),
                    CfgTerminator::BoundedCall {
                        call,
                        success: 1,
                        failure: None,
                    },
                ),
                BasicBlock::new(1, false, Vec::new(), CfgTerminator::ReturnOk(0)),
            ],
        )
    };
    assert_eq!(
        graph(shared.clone(), vec![1]),
        Err(CfgError::DuplicateResource(1))
    );
    assert_eq!(
        graph(shared, Vec::new()),
        Err(CfgError::BoundedCallErrorEdge)
    );
}

// --- Identities (card `LOOP-CALL-TRACE-IDENTITY`). -------------------------

fn call_at(
    steps: Vec<BoundedStep>,
    count: i128,
    epoch: u64,
) -> Result<BoundedCall, BoundedCallRefusal> {
    let function = function(ScalarType::U32, steps).unwrap();
    BoundedCall::new(Arc::new(function), vec![count], epoch)
}

fn bounded(site: ResourceId) -> BoundedStep {
    Loop {
        parameter: 0,
        body: vec![Acquire(site), Release(site)],
    }
}

fn acquired(call: &BoundedCall) -> Vec<ResourceId> {
    call.trace()
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::Acquire(identity) => Some(identity),
            _ => None,
        })
        .collect()
}

#[test]
fn chained_calls_never_acquire_one_identity_twice() {
    let steps = || vec![Event(Acquire(5)), bounded(2), Event(Release(5)), bounded(3)];
    let mut epoch = 0;
    let mut identities = Vec::new();
    for count in [2, 0, 1, 7] {
        let call = call_at(steps(), count, epoch).unwrap();
        // The outer acquisition uses one epoch even when no iteration runs.
        assert_eq!(call.epochs(), epoch..epoch + count.max(1) as u64);
        identities.extend(acquired(&call));
        epoch = call.epochs().end;
    }
    assert_eq!(identities.len(), 4 + 2 * 10);
    let distinct = identities.iter().collect::<BTreeSet<_>>();
    assert_eq!(distinct.len(), identities.len());
    // The run's first iteration keeps the literals.
    assert_eq!(identities[..2], [5, 2]);
}

#[test]
fn a_call_past_the_last_epoch_is_refused_and_not_wrapped() {
    let last = IDENTITY_EPOCHS - 3;
    let call = call_at(vec![bounded(2)], 3, last).unwrap();
    assert_eq!(call.epochs(), last..IDENTITY_EPOCHS);
    assert_eq!(
        acquired(&call).last(),
        Some(&((IDENTITY_EPOCHS - 1) * ITERATION_IDENTITY_STRIDE + 2))
    );
    let exhausted = Err(BoundedCallRefusal::Identity(
        IdentityRefusal::EpochsExhausted(2),
    ));
    assert_eq!(call_at(vec![bounded(2)], 3, last + 1), exhausted);
    assert_eq!(call_at(vec![bounded(2)], 1, u64::MAX), exhausted);
    // Nothing is acquired, so no epoch is needed.
    assert!(call_at(vec![bounded(2)], 0, IDENTITY_EPOCHS).is_ok());
}

#[test]
fn a_wide_literal_or_a_collision_inside_one_call_is_refused() {
    let wide = ITERATION_IDENTITY_STRIDE + 2;
    assert_eq!(
        acquired(&call_at(vec![bounded(wide)], 1, 0).unwrap()),
        [wide]
    );
    assert_eq!(
        call_at(vec![bounded(wide)], 2, 0),
        Err(BoundedCallRefusal::Identity(
            IdentityRefusal::NoFreshIdentity(wide)
        ))
    );
    // The literal of iteration 1, written outside the loop of the same call.
    let steps = || vec![Event(Acquire(wide)), Event(Release(wide)), bounded(2)];
    assert!(call_at(steps(), 1, 0).is_ok());
    assert_eq!(
        call_at(steps(), 2, 0),
        Err(BoundedCallRefusal::IdentityCollision(wide))
    );
}

/// The program and the graph each refuse, on their own, a caller literal the
/// call computes and two calls that use one epoch.
#[test]
fn the_program_and_the_graph_refuse_a_shared_computed_identity() {
    let computed = 2 + ITERATION_IDENTITY_STRIDE;
    let at = |count, epoch| call_at(vec![bounded(2)], count, epoch).unwrap();
    let lowered = |resources: Vec<ResourceId>, calls: &[BoundedCall]| {
        let mut operations = resources
            .iter()
            .flat_map(|resource| [acquire(*resource), SourceOp::Drop(*resource)])
            .collect::<Vec<_>>();
        operations.extend(calls.iter().cloned().map(SourceOp::BoundedCall));
        operations.push(SourceOp::Return(0));
        SourceProgram::new("main", resources, ["Failure".to_owned()], operations).map(drop)
    };
    let graph = |resources: Vec<ResourceId>, calls: &[BoundedCall]| {
        let last = calls.len();
        let blocks = calls
            .iter()
            .enumerate()
            .map(|(index, call)| {
                let terminator = CfgTerminator::BoundedCall {
                    call: call.clone(),
                    success: index + 1,
                    failure: Some(last + 1),
                };
                BasicBlock::new(index, false, Vec::new(), terminator)
            })
            .chain([
                BasicBlock::new(last, false, Vec::new(), CfgTerminator::ReturnOk(0)),
                BasicBlock::new(last + 1, true, Vec::new(), CfgTerminator::ReturnError(1)),
            ])
            .collect::<Vec<_>>();
        let abi = ErrorAbi::new(["Failure".to_owned()]).unwrap();
        TypedCfg::new("main".to_owned(), 0, resources, abi, blocks).map(drop)
    };
    assert_eq!(lowered(vec![computed], &[at(1, 0)]), Ok(()));
    assert_eq!(graph(vec![computed], &[at(1, 0)]), Ok(()));
    assert_eq!(
        lowered(vec![computed], &[at(2, 0)]),
        Err(LoweringError::CalleeIdentityShared(computed))
    );
    assert_eq!(
        graph(vec![computed], &[at(2, 0)]),
        Err(CfgError::DuplicateResource(computed))
    );
    assert_eq!(lowered(Vec::new(), &[at(2, 0), at(2, 2)]), Ok(()));
    assert_eq!(graph(Vec::new(), &[at(2, 0), at(2, 2)]), Ok(()));
    assert_eq!(
        lowered(Vec::new(), &[at(2, 0), at(2, 1)]),
        Err(LoweringError::CallEpochReused(1))
    );
    assert_eq!(
        graph(Vec::new(), &[at(2, 0), at(2, 1)]),
        Err(CfgError::CallEpochReused(1))
    );
}

/// A callee that acquires outside its loops only keeps its literals and its
/// text, until a later call needs other identities.
#[test]
fn a_callee_without_an_acquiring_loop_is_emitted_with_its_literals() {
    let steps = || {
        vec![
            Event(Acquire(5)),
            Loop {
                parameter: 0,
                body: Vec::new(),
            },
            Event(Release(5)),
        ]
    };
    let emitted = |calls: Vec<BoundedCall>| {
        let mut operations = calls
            .into_iter()
            .map(SourceOp::BoundedCall)
            .collect::<Vec<_>>();
        operations.push(SourceOp::Return(0));
        let program =
            SourceProgram::new("main", Vec::new(), ["Failure".to_owned()], operations).unwrap();
        crate::emit_c11(&lower_cleanup_cfg(&program).unwrap()).unwrap()
    };
    let once = emitted(vec![call_at(steps(), 3, 0).unwrap()]);
    // The text before card `LOOP-CALL-TRACE-IDENTITY`, byte for byte.
    let definition = "static enum qcore_error_tag qcore_fn_helper(uint32_t q_arg_0)\n\
        {\n\
        \x20   void *q_res_5 = NULL;\n\
        \x20   (void)q_arg_0;\n\
        \x20   if (!q_acquire(&q_res_5, true, UINT64_C(5))) {\n\
        \x20       goto q_failed;\n\
        \x20   }\n\
        \x20   for (uint32_t q_i_1 = 0; q_i_1 < q_arg_0; q_i_1++) {\n\
        \x20   }\n\
        \x20   q_release(&q_res_5, UINT64_C(5));\n\
        \x20   return QERR_NONE;\n\
        q_failed:\n\
        \x20   if (q_res_5 != NULL) {\n\
        \x20       q_release(&q_res_5, UINT64_C(5));\n\
        \x20   }\n\
        \x20   return QERR_FAILURE;\n\
        }\n";
    assert!(once.contains(definition), "{once}");
    let call = "    if (qcore_fn_helper(((uint32_t)(UINT64_C(3)))) == QERR_NONE) {\n";
    assert!(once.contains(call), "{once}");
    assert!(
        !once.contains("q_epoch") && !once.contains("q_id_"),
        "{once}"
    );
    let twice = emitted(vec![
        call_at(steps(), 3, 0).unwrap(),
        call_at(steps(), 3, 1).unwrap(),
    ]);
    assert!(twice.contains("qcore_fn_helper(uint64_t q_epoch, uint32_t q_arg_0)"));
    assert!(twice.contains("qcore_fn_helper(UINT64_C(1), "), "{twice}");
}

/// Card `LOOP-SUMMARY-ARM-EMISSION`: a `BoundedStep::Branch` validates both
/// arms, emits both arms in C, and counts only the taken arm's events, epochs
/// and trace.
#[test]
fn a_branch_step_counts_only_the_arm_that_runs() {
    let cond = |taken: bool| {
        if taken {
            BranchCondition::compare(1, CompareOp::Less, 2)
        } else {
            BranchCondition::compare(2, CompareOp::Less, 1)
        }
    };
    // Untaken arm has a loop that would exceed MAX_CALL_EVENTS at u32::MAX,
    // while the taken arm is empty: admitted, 0 events, 0 epochs consumed.
    let untaken_heavy = Arc::new(
        BoundedFunction::new(
            "helper",
            vec![ScalarType::U32],
            Some("Failure".to_owned()),
            vec![Branch {
                condition: cond(false),
                then_arm: vec![bounded(2)],
                else_arm: Vec::new(),
            }],
            None,
        )
        .unwrap(),
    );
    let call = BoundedCall::new(untaken_heavy.clone(), vec![i128::from(u32::MAX)], 0).unwrap();
    assert_eq!(call.event_count(), 0);
    assert_eq!(call.epochs(), 0..0);
    assert!(call.trace().is_empty());

    // Taken arm counts its own events, epochs and trace.
    let both_arms = Arc::new(
        BoundedFunction::new(
            "helper",
            vec![ScalarType::U8, ScalarType::U16],
            Some("Failure".to_owned()),
            vec![Branch {
                condition: cond(true),
                then_arm: vec![Loop {
                    parameter: 0,
                    body: vec![Acquire(2), Release(2)],
                }],
                else_arm: vec![Loop {
                    parameter: 1,
                    body: vec![Acquire(3), Release(3)],
                }],
            }],
            None,
        )
        .unwrap(),
    );
    let call = BoundedCall::new(both_arms.clone(), vec![3, 100], 5).unwrap();
    assert_eq!(call.event_count(), 6);
    assert_eq!(call.epochs(), 5..8);
    assert_eq!(
        call.trace(),
        vec![
            TraceEvent::Acquire(2 + 5 * ITERATION_IDENTITY_STRIDE),
            TraceEvent::Release(2 + 5 * ITERATION_IDENTITY_STRIDE),
            TraceEvent::Acquire(2 + 6 * ITERATION_IDENTITY_STRIDE),
            TraceEvent::Release(2 + 6 * ITERATION_IDENTITY_STRIDE),
            TraceEvent::Acquire(2 + 7 * ITERATION_IDENTITY_STRIDE),
            TraceEvent::Release(2 + 7 * ITERATION_IDENTITY_STRIDE),
        ]
    );

    // Emitted C contains the branch condition and both arms' loops.
    let program = SourceProgram::new(
        "main",
        Vec::new(),
        ["Failure".to_owned()],
        vec![SourceOp::BoundedCall(call), SourceOp::Return(0)],
    )
    .unwrap();
    let c = crate::emit_c11(&lower_cleanup_cfg(&program).unwrap()).unwrap();
    assert!(c.contains("if (INT32_C(1) < INT32_C(2)) {"), "{c}");
    assert!(c.contains("} else {"), "{c}");
    assert!(c.contains("q_res_2") && c.contains("q_res_3"), "{c}");

    // Both arms releasing an outer resource is admitted.
    let releases_outer = BoundedFunction::new(
        "helper",
        vec![ScalarType::U8],
        Some("Failure".to_owned()),
        vec![
            Event(Acquire(1)),
            Branch {
                condition: cond(true),
                then_arm: vec![bounded(2), Event(Release(1))],
                else_arm: vec![Event(Release(1))],
            },
        ],
        None,
    );
    assert!(releases_outer.is_ok());

    // Refusals: disagreeing live sets, duplicate identity across arms,
    // releasing an outer resource inside a loop in an arm, and no bounded loop.
    assert_eq!(
        BoundedFunction::new(
            "helper",
            vec![ScalarType::U8],
            Some("Failure".to_owned()),
            vec![
                Event(Acquire(1)),
                Branch {
                    condition: cond(true),
                    then_arm: vec![bounded(2), Event(Release(1))],
                    else_arm: Vec::new(),
                },
            ],
            None,
        ),
        Err(BoundedCallRefusal::BranchArmsDisagree)
    );
    assert_eq!(
        BoundedFunction::new(
            "helper",
            vec![ScalarType::U8],
            Some("Failure".to_owned()),
            vec![Branch {
                condition: cond(true),
                then_arm: vec![bounded(2)],
                else_arm: vec![bounded(2)],
            }],
            None,
        ),
        Err(BoundedCallRefusal::DuplicateIdentity(2))
    );
    assert_eq!(
        BoundedFunction::new(
            "helper",
            vec![ScalarType::U8],
            Some("Failure".to_owned()),
            vec![
                Event(Acquire(1)),
                Branch {
                    condition: cond(true),
                    then_arm: vec![Loop {
                        parameter: 0,
                        body: vec![Release(1)],
                    }],
                    else_arm: Vec::new(),
                },
                Event(Release(1)),
            ],
            None,
        ),
        Err(BoundedCallRefusal::BodyReleasesOuter(1))
    );
    assert_eq!(
        BoundedFunction::new(
            "helper",
            vec![ScalarType::U8],
            None,
            vec![Branch {
                condition: cond(true),
                then_arm: Vec::new(),
                else_arm: Vec::new(),
            }],
            None,
        ),
        Err(BoundedCallRefusal::NoBoundedLoop)
    );
}
