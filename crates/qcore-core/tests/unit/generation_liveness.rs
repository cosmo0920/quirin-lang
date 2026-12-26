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
use LivenessFact as F;

fn lent_and_joined() -> Vec<F> {
    vec![
        F::Create { generation: 1 },
        F::Spawn { child: 1 },
        F::Lend {
            borrower: 1,
            generation: 1,
        },
        F::Access {
            task: 1,
            generation: 1,
        },
        F::Join { child: 1 },
        F::Return {
            borrower: 1,
            generation: 1,
        },
        F::Destroy {
            task: 0,
            generation: 1,
        },
    ]
}

#[test]
fn the_lowering_splits_one_authority_and_keeps_every_use() {
    let program = lower_facts(&lent_and_joined()).unwrap();
    assert_eq!(program.initial_custody, BTreeMap::from([(1, 0)]));
    assert_eq!(
        program
            .permissions
            .iter()
            .map(|permission| (permission.task, permission.share))
            .collect::<Vec<_>>(),
        [(0, FULL_ACCESS / 2), (1, FULL_ACCESS / 2)]
    );
    // Everything but the creation is an event: the lend and the return are the
    // root's own reads.
    assert_eq!(program.events.len(), lent_and_joined().len() - 1);
    let certificate = check_facts(&lent_and_joined()).unwrap();
    assert_eq!(certificate.destroyed_resources, [1]);
    assert_eq!(certificate.completed_tasks, [1]);
}

#[test]
fn an_identity_the_checker_cannot_name_is_refused_not_truncated() {
    // Truncated to 32 bits this generation would be generation 1.
    let wide = (1u64 << 32) + 1;
    assert_eq!(
        check_facts(&[
            F::Create { generation: wide },
            F::Destroy {
                task: 0,
                generation: wide
            }
        ]),
        Err(LivenessRefusal::IdentityOutOfRange)
    );
    // More holders than read shares: no share is left to be positive.
    let mut crowded = vec![F::Create { generation: 1 }];
    for child in 1..=u64::from(FULL_ACCESS) {
        crowded.push(F::Spawn { child });
        crowded.push(F::Lend {
            borrower: child,
            generation: 1,
        });
    }
    assert_eq!(
        lower_facts(&crowded),
        Err(LivenessRefusal::IdentityOutOfRange)
    );
}

#[test]
fn a_trace_event_outside_the_alphabet_refuses_the_trace_at_its_position() {
    let allocated = ObservedEvent::Allocated {
        task: 0,
        buffer: 1,
        payload: 7,
    };
    for outside in [
        ObservedEvent::Written {
            task: 0,
            buffer: 1,
            value: 2,
        },
        ObservedEvent::JoinFailed { child: 1 },
        ObservedEvent::Allocated {
            task: 1,
            buffer: 2,
            payload: 7,
        },
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::Buffer(1),
        },
        ObservedEvent::Completed {
            task: 1,
            outcome: ObservedOutcome::ErrorWithBuffer {
                tag: "E".into(),
                buffer: 1,
            },
        },
    ] {
        assert_eq!(
            facts_of_trace(&[allocated.clone(), outside.clone()]),
            Err(ShapeBoundary::ObservedEvent(1)),
            "{outside:?}"
        );
    }
    assert_eq!(
        facts_of_trace(&[
            allocated,
            ObservedEvent::AllocationFailed { task: 0 },
            ObservedEvent::CreationFailed { worker: 0 },
            ObservedEvent::Completed {
                task: 0,
                outcome: ObservedOutcome::I32(1)
            },
        ]),
        Ok(vec![F::Create { generation: 1 }])
    );
}
