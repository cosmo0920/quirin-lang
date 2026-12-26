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

use BoundedEvent::{Acquire, Release};
use BoundedStep::{Event, Loop};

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
                    BoundedCall::new(churn(ty), vec![value]),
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
    for (argument, count) in [(-128, 0), (-1, 0), (0, 0), (1, 1), (64, 64), (127, 127)] {
        let call = BoundedCall::new(churn(ScalarType::I8), vec![argument]).unwrap();
        let expected = vec![[TraceEvent::Acquire(2), TraceEvent::Release(2)]; count].concat();
        assert_eq!(call.trace(), expected, "argument {argument}");
        assert_eq!(call.event_count(), 2 * count as u64);
    }
}

#[test]
fn a_trace_above_the_ceiling_is_refused_and_not_truncated() {
    let at = i128::from(MAX_CALL_EVENTS / 2);
    assert!(BoundedCall::new(churn(ScalarType::U32), vec![at]).is_ok());
    assert_eq!(
        BoundedCall::new(churn(ScalarType::U32), vec![at + 1]),
        Err(BoundedCallRefusal::TooManyEvents)
    );
    assert_eq!(
        BoundedCall::new(churn(ScalarType::U64), vec![i128::from(u64::MAX)]),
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
    let call = BoundedCall::new(Arc::new(empty), vec![i128::from(u64::MAX)]).unwrap();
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
        BoundedCall::new(churn(ty), Vec::new()),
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
        churn(ty).emit(Some("QERR_FAILURE"), &mut output);
        let expected = format!(
            "    for ({} q_i_0 = 0; q_i_0 < q_arg_0; q_i_0++) {{\n",
            c_type(ty)
        );
        assert!(output.contains(&expected), "{ty}:\n{output}");
        assert!(!output.contains("<="), "{output}");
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
                let call = BoundedCall::new(empty(ty, &target), vec![value]);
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
            let call = BoundedCall::new(empty(ty, &target), vec![3]).unwrap();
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
    SourceOp::BoundedCall(BoundedCall::new(churn(ScalarType::U8), vec![argument]).unwrap())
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
            TraceEvent::Acquire(2),
            TraceEvent::Release(2),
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
    let shared = BoundedCall::new(Arc::new(shared), vec![1]).unwrap();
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
