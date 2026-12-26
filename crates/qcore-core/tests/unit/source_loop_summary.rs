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
use crate::resource_accounting::check_loop_summary;
use crate::resource_flow::Quantity;
use crate::scalar_types::PointerWidth;

fn target(pointer_width: PointerWidth) -> RecordedTarget {
    RecordedTarget {
        pointer_width,
        triple: "a recorded triple".into(),
        compiler: "a recorded compiler".into(),
    }
}

fn acquire() -> Flow {
    Flow::acquire(
        Quantity::single("resources", 1),
        Quantity::single("allocations", 1),
    )
}

fn release() -> Flow {
    Flow::release(Quantity::single("resources", 1), Quantity::zero())
}

fn balanced() -> Flow {
    acquire().then(&release()).unwrap()
}

#[test]
fn a_count_establishes_exact_evidence_and_nothing_else() {
    assert_eq!(
        summary_evidence(SummaryBound::Count(1), None),
        Ok(LoopBoundEvidence::Exact(1))
    );
    assert_eq!(
        summary_evidence(SummaryBound::Count(i128::from(MAX_EXACT_COUNT)), None),
        Ok(LoopBoundEvidence::Exact(MAX_EXACT_COUNT))
    );
    assert_eq!(
        summary_evidence(SummaryBound::Count(0), None),
        Err(SummaryBoundRefusal::Zero)
    );
    assert_eq!(
        summary_evidence(SummaryBound::Count(-3), None),
        Err(SummaryBoundRefusal::Negative { value: -3 })
    );
    assert_eq!(
        summary_evidence(SummaryBound::Count(i128::from(MAX_EXACT_COUNT) + 1), None),
        Err(SummaryBoundRefusal::TooLarge {
            value: i128::from(MAX_EXACT_COUNT) + 1
        })
    );
}

#[test]
fn a_parameter_establishes_its_types_maximum_and_never_an_exact_count() {
    for (ty, maximum) in [
        (ScalarType::U8, 255),
        (ScalarType::I8, 127),
        (ScalarType::U16, 65_535),
        (ScalarType::I32, 2_147_483_647),
        (ScalarType::U64, u64::MAX),
        (ScalarType::I64, 9_223_372_036_854_775_807),
    ] {
        assert_eq!(
            summary_evidence(SummaryBound::Parameter(ty), None),
            Ok(LoopBoundEvidence::AtMost(maximum)),
            "{ty}"
        );
    }
    for ty in [ScalarType::Bool, ScalarType::F32, ScalarType::F64] {
        assert_eq!(
            summary_evidence(SummaryBound::Parameter(ty), None),
            Err(SummaryBoundRefusal::NotAnInteger { ty })
        );
    }
    for ty in [ScalarType::Isize, ScalarType::Usize] {
        assert_eq!(
            summary_evidence(SummaryBound::Parameter(ty), None),
            Err(SummaryBoundRefusal::TargetWidth { ty })
        );
    }
}

#[test]
fn the_same_nonzero_net_body_is_summarized_exactly_and_refused_at_a_maximum() {
    for body in [acquire(), release()] {
        let exact = summarize_source_loop(&body, SummaryBound::Count(3), None).unwrap();
        assert_eq!(exact.evidence, LoopBoundEvidence::Exact(3));
        assert_eq!(exact.summary, body.repeat_exact(3).unwrap());
        check_loop_summary(&exact).unwrap();
        assert_eq!(
            summarize_source_loop(&body, SummaryBound::Parameter(ScalarType::U8), None),
            Err(SourceLoopSummaryRefusal::Model(
                LoopSummaryError::NonExactCustody
            ))
        );
    }
}

#[test]
fn a_zero_net_body_at_a_maximum_keeps_one_iterations_peak_and_scales_its_total() {
    let body = balanced();
    let summary =
        summarize_source_loop(&body, SummaryBound::Parameter(ScalarType::U8), None).unwrap();
    assert_eq!(summary.evidence, LoopBoundEvidence::AtMost(255));
    assert!(summary.summary.net().is_zero());
    assert_eq!(summary.summary.peak().get("resources"), 1);
    assert_eq!(summary.summary.total().get("allocations"), 255);
    check_loop_summary(&summary).unwrap();
    // Every count the parameter can take is covered by the summary.
    for actual in [0_u64, 1, 17, 255] {
        let run = body.repeat_exact(actual).unwrap();
        assert!(run.net().is_zero());
        assert!(run.total().get("allocations") <= summary.summary.total().get("allocations"));
        assert!(run.peak().get("resources") <= summary.summary.peak().get("resources"));
    }
}

#[test]
fn a_maximum_whose_total_overflows_is_refused_by_the_model_not_wrapped() {
    let twice = balanced().then(&balanced()).unwrap();
    assert!(matches!(
        summarize_source_loop(&twice, SummaryBound::Parameter(ScalarType::U64), None),
        Err(SourceLoopSummaryRefusal::Model(
            LoopSummaryError::Arithmetic(_)
        ))
    ));
}

#[test]
fn a_bound_refusal_is_reported_before_the_body_is_looked_at() {
    assert_eq!(
        summarize_source_loop(&acquire(), SummaryBound::Count(0), None),
        Err(SourceLoopSummaryRefusal::Bound(SummaryBoundRefusal::Zero))
    );
}

#[test]
fn a_target_width_parameter_takes_the_recorded_targets_maximum() {
    let (w32, w64) = (target(PointerWidth::W32), target(PointerWidth::W64));
    for (ty, at32, at64) in [
        (ScalarType::Isize, 2_147_483_647, 9_223_372_036_854_775_807),
        (ScalarType::Usize, 4_294_967_295, u64::MAX),
    ] {
        let evidence = |target| summary_evidence(SummaryBound::Parameter(ty), target);
        assert_eq!(evidence(Some(&w32)), Ok(LoopBoundEvidence::AtMost(at32)));
        assert_eq!(evidence(Some(&w64)), Ok(LoopBoundEvidence::AtMost(at64)));
        assert_eq!(evidence(None), Err(SummaryBoundRefusal::TargetWidth { ty }));
        // A recorded width admits no nonzero-net body.
        for target in [&w32, &w64] {
            assert_eq!(
                summarize_source_loop(&acquire(), SummaryBound::Parameter(ty), Some(target)),
                Err(SourceLoopSummaryRefusal::Model(
                    LoopSummaryError::NonExactCustody
                ))
            );
        }
    }
    // A record moves no other type.
    for ty in [
        ScalarType::Bool,
        ScalarType::F64,
        ScalarType::I32,
        ScalarType::U64,
    ] {
        let bound = SummaryBound::Parameter(ty);
        assert_eq!(
            summary_evidence(bound, Some(&w32)),
            summary_evidence(bound, None)
        );
    }
    assert_eq!(
        summary_evidence(SummaryBound::Parameter(ScalarType::Bool), Some(&w32)),
        Err(SummaryBoundRefusal::NotAnInteger {
            ty: ScalarType::Bool
        })
    );
}
