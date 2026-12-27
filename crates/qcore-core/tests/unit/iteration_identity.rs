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
use crate::cfg::interpret_cfg;
use crate::cleanup_lowering::{
    LoweringError, SourceOp, SourceProgram, interpret_source, lower_cleanup_cfg,
};
use crate::ownership::{Footprint, OwnershipError, OwnershipOp, check_ownership};
use crate::source_loop_summary::MAX_EXACT_COUNT;
use std::collections::BTreeSet;

const ERROR: &str = "Failure";

fn acquire(resource: ResourceId) -> SourceOp {
    SourceOp::Acquire {
        resource,
        succeeds: true,
        error: ERROR.into(),
    }
}

/// `count` iterations of `let y = acquire(2); drop y;`, without the release
/// of iteration `leaks`.
fn unrolled(count: u64, leaks: Option<u64>) -> Result<SourceProgram, LoweringError> {
    let mut resources = Vec::new();
    let mut operations = Vec::new();
    for iteration in 0..count {
        let resource = iteration_identity(2, iteration).unwrap();
        resources.push(resource);
        operations.push(acquire(resource));
        if leaks != Some(iteration) {
            operations.push(SourceOp::Drop(resource));
        }
    }
    operations.push(SourceOp::Return(0));
    SourceProgram::new("main", resources, [ERROR.to_owned()], operations)
}

#[test]
fn every_admitted_iteration_of_every_site_has_its_own_identity() {
    let last = MAX_EXACT_COUNT - 1;
    let sites = [0, 1, 2, ITERATION_IDENTITY_STRIDE - 1];
    let identities = sites
        .iter()
        .flat_map(|site| (0..=last).map(|k| iteration_identity(*site, k).unwrap()))
        .collect::<BTreeSet<_>>();
    assert_eq!(identities.len() as u64, 4 * MAX_EXACT_COUNT);
}

#[test]
fn an_identity_is_refused_rather_than_wrapped() {
    assert_eq!(iteration_identity(ITERATION_IDENTITY_STRIDE, 1), None);
    assert_eq!(iteration_identity(u64::MAX, 1), None);
    assert_eq!(iteration_identity(u64::MAX, 0), Some(u64::MAX));
    assert_eq!(iteration_identity(0, ITERATION_IDENTITY_STRIDE), None);
}

#[test]
fn the_interpreter_and_the_graph_observe_every_iteration() {
    let program = unrolled(3, None).unwrap();
    let observed = interpret_source(&program).unwrap();
    assert_eq!(observed.trace.len(), 6);
    assert_eq!(
        interpret_cfg(&lower_cleanup_cfg(&program).unwrap()).unwrap(),
        observed
    );
}

/// A leak on one iteration only, whichever it is, names that iteration's
/// identity.
#[test]
fn a_leak_on_any_one_iteration_is_refused_by_its_own_identity() {
    for iteration in 0..3 {
        assert_eq!(
            unrolled(3, Some(iteration)),
            Err(LoweringError::LiveResourcesAtNormalReturn(vec![
                iteration_identity(2, iteration).unwrap()
            ]))
        );
    }
}

/// The duplicate gates stay. Fresh identities do not excuse one name bound
/// twice, and fresh names do not excuse one identity: the ownership model
/// refuses it while it is live and the lowering refuses it ever after.
#[test]
fn a_name_or_an_identity_used_twice_is_still_refused() {
    let acquire_as = |owner: &str, id| OwnershipOp::Acquire {
        id,
        owner: owner.into(),
        resource_type: "Resource".into(),
        footprint: Footprint::single("resources", 1),
    };
    let release = |owner: &str| OwnershipOp::Drop(owner.into());
    let second = iteration_identity(2, 1).unwrap();
    let iterations = |names: [&str; 2]| {
        check_ownership(&[
            acquire_as(names[0], 2),
            release(names[0]),
            acquire_as(names[1], second),
            release(names[1]),
        ])
    };
    iterations(["y#0", "y#1"]).unwrap();
    assert_eq!(
        iterations(["y", "y"]).unwrap_err(),
        OwnershipError::BindingAlreadyExists("y".into())
    );
    assert_eq!(
        check_ownership(&[acquire_as("y#0", 2), acquire_as("y#1", 2)]).unwrap_err(),
        OwnershipError::DuplicateResourceId(2)
    );
    let reacquired = |resources| {
        SourceProgram::new(
            "main",
            resources,
            [ERROR.to_owned()],
            vec![
                acquire(2),
                SourceOp::Drop(2),
                acquire(2),
                SourceOp::Drop(2),
                SourceOp::Return(0),
            ],
        )
    };
    assert_eq!(
        reacquired(vec![2, 2]),
        Err(LoweringError::DuplicateResource(2))
    );
    assert_eq!(
        reacquired(vec![2]),
        Err(LoweringError::ResourceAlreadyOwned(2))
    );
}

/// Whatever [`identity_epochs`] admits has identities, inside those epochs, at
/// the first and the last iteration; the largest `u32` count is admitted and
/// the largest `i64` and `u64` counts are not.
#[test]
fn admitted_epochs_hold_every_identity_of_the_call() {
    for (site, epoch, count, admitted) in [
        (2, 0, u64::from(u32::MAX), true),
        (2, 1, u64::from(u32::MAX), true),
        (2, 2, u64::from(u32::MAX), false),
        (ITERATION_IDENTITY_STRIDE - 1, 0, IDENTITY_EPOCHS, true),
        (2, 0, IDENTITY_EPOCHS + 1, false),
        (2, 0, i64::MAX as u64, false),
        (2, 0, u64::MAX, false),
        (2, u64::MAX, u64::MAX, false),
        (u64::MAX, 0, 1, true),
        (u64::MAX, 1, 1, false),
        (ITERATION_IDENTITY_STRIDE, 0, 2, false),
    ] {
        let epochs = identity_epochs(site, epoch, count);
        assert_eq!(epochs.is_ok(), admitted, "{site} {epoch} {count}");
        let Ok(epochs) = epochs else { continue };
        assert_eq!(epochs.end - epochs.start, count);
        for (iteration, at) in [(0, epochs.start), (count - 1, epochs.end - 1)] {
            let identity = call_identity(site, epoch, iteration).unwrap();
            assert_eq!(identity / ITERATION_IDENTITY_STRIDE, at);
            assert_eq!(
                identity % ITERATION_IDENTITY_STRIDE,
                site % ITERATION_IDENTITY_STRIDE
            );
        }
    }
    assert_eq!(identity_epochs(u64::MAX, 7, 0), Ok(7..7));
    assert_eq!(call_identity(2, IDENTITY_EPOCHS, 0), None);
}
