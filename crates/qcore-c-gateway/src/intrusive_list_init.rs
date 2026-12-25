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

//! Card U10 (`INTRUSIVE-LIST-HEAD-INIT`): `mk_list_init(&obj->head)`
//! self-initialising embedded `struct mk_list` head with zero custody transfer.
//!
//! The decision table [`decide_list_head_init`], [`decision_verdict`], and
//! [`DECISION_VECTORS`] mirror `QCore.IntrusiveListHeadInit`
//! (`proof/QCore/IntrusiveListHeadInit.lean`).

/// Lifecycle state of the containing object `obj` in `&obj->head`,
/// mirroring `QCore.IntrusiveListHeadInit.ObjState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ObjState {
    Live,
    Released,
    Unknown,
}

/// Abstract occupancy state of the embedded `struct mk_list` head prior to
/// `mk_list_init(&obj->head)`, mirroring `QCore.IntrusiveListHeadInit.HeadState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeadState {
    Uninit,
    Empty,
    NonEmpty,
    Unknown,
}

/// Abstract target passed to `mk_list_init(...)`, mirroring
/// `QCore.IntrusiveListHeadInit.ListHeadTarget`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListHeadTarget {
    EmbeddedMember {
        obj_state: ObjState,
        head_state: HeadState,
    },
    LocalHead,
    ArbitraryPtr,
}

/// Gateway decision for a `mk_list_init` call site, mirroring
/// `QCore.IntrusiveListHeadInit.InitDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InitDecision {
    /// Admitted in-place self-initialization with zero custody transfer;
    /// establishes `HeadState::Empty` and leaves the heap ledger unchanged.
    AdmitSelfInit,
    /// Re-initializing a non-empty list head orphans linked elements (`Unsafe`).
    RefuseUnsafeOrphanLeak,
    /// Initializing an embedded head of a released object is use-after-release (`Unsafe`).
    RefuseUnsafeUseAfterRelease,
    /// Fail-closed refusal for unknown object/head state or arbitrary pointer (`Unknown`).
    RefuseUnknown,
}

/// Join-ordered verdict (`Safe < Unknown < Unsafe`), mirroring
/// `QCore.IntrusiveListHeadInit.Verdict`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    Safe,
    Unknown,
    Unsafe,
}

/// Fail-closed decision table mirroring
/// `QCore.IntrusiveListHeadInit.decideListHeadInit`.
pub const fn decide_list_head_init(target: ListHeadTarget) -> InitDecision {
    match target {
        ListHeadTarget::LocalHead => InitDecision::AdmitSelfInit,
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::Uninit | HeadState::Empty,
        } => InitDecision::AdmitSelfInit,
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::NonEmpty,
        } => InitDecision::RefuseUnsafeOrphanLeak,
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::Unknown,
        } => InitDecision::RefuseUnknown,
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Released,
            head_state: _,
        } => InitDecision::RefuseUnsafeUseAfterRelease,
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Unknown,
            head_state: _,
        } => InitDecision::RefuseUnknown,
        ListHeadTarget::ArbitraryPtr => InitDecision::RefuseUnknown,
    }
}

/// Verdict corresponding to a single [`InitDecision`], mirroring
/// `QCore.IntrusiveListHeadInit.decisionVerdict`.
pub const fn decision_verdict(decision: InitDecision) -> Verdict {
    match decision {
        InitDecision::AdmitSelfInit => Verdict::Safe,
        InitDecision::RefuseUnsafeOrphanLeak | InitDecision::RefuseUnsafeUseAfterRelease => {
            Verdict::Unsafe
        }
        InitDecision::RefuseUnknown => Verdict::Unknown,
    }
}

/// Small-step checker state tracking heap obligations (`live_heap_sites`),
/// head occupancy, refusal, and safety violation, mirroring
/// `QCore.IntrusiveListHeadInit.State`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitCheckState {
    pub live_heap_sites: Vec<u64>,
    pub head_state: HeadState,
    pub refused: bool,
    pub violated: bool,
}

impl InitCheckState {
    /// Create a clean initial state with the given tracked live heap sites and
    /// initial head occupancy.
    pub fn new(live_heap_sites: Vec<u64>, head_state: HeadState) -> Self {
        Self {
            live_heap_sites,
            head_state,
            refused: false,
            violated: false,
        }
    }

    /// Apply one `mk_list_init(target)` transition. Never modifies
    /// `live_heap_sites` (zero custody transfer).
    pub fn apply(&mut self, target: ListHeadTarget) -> InitDecision {
        let decision = decide_list_head_init(target);
        match decision {
            InitDecision::AdmitSelfInit => {
                self.head_state = HeadState::Empty;
            }
            InitDecision::RefuseUnsafeOrphanLeak | InitDecision::RefuseUnsafeUseAfterRelease => {
                self.violated = true;
            }
            InitDecision::RefuseUnknown => {
                self.refused = true;
            }
        }
        decision
    }

    /// State verdict following join order `Safe < Unknown < Unsafe`.
    pub const fn verdict(&self) -> Verdict {
        if self.violated {
            Verdict::Unsafe
        } else if self.refused {
            Verdict::Unknown
        } else {
            Verdict::Safe
        }
    }
}

/// Exhaustive 14-entry decision table pinned against
/// `QCore.IntrusiveListHeadInit.decisionVectors`.
pub const DECISION_VECTORS: &[(ListHeadTarget, InitDecision, Verdict)] = &[
    (
        ListHeadTarget::LocalHead,
        InitDecision::AdmitSelfInit,
        Verdict::Safe,
    ),
    (
        ListHeadTarget::ArbitraryPtr,
        InitDecision::RefuseUnknown,
        Verdict::Unknown,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::Uninit,
        },
        InitDecision::AdmitSelfInit,
        Verdict::Safe,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::Empty,
        },
        InitDecision::AdmitSelfInit,
        Verdict::Safe,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::NonEmpty,
        },
        InitDecision::RefuseUnsafeOrphanLeak,
        Verdict::Unsafe,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::Unknown,
        },
        InitDecision::RefuseUnknown,
        Verdict::Unknown,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Released,
            head_state: HeadState::Uninit,
        },
        InitDecision::RefuseUnsafeUseAfterRelease,
        Verdict::Unsafe,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Released,
            head_state: HeadState::Empty,
        },
        InitDecision::RefuseUnsafeUseAfterRelease,
        Verdict::Unsafe,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Released,
            head_state: HeadState::NonEmpty,
        },
        InitDecision::RefuseUnsafeUseAfterRelease,
        Verdict::Unsafe,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Released,
            head_state: HeadState::Unknown,
        },
        InitDecision::RefuseUnsafeUseAfterRelease,
        Verdict::Unsafe,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Unknown,
            head_state: HeadState::Uninit,
        },
        InitDecision::RefuseUnknown,
        Verdict::Unknown,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Unknown,
            head_state: HeadState::Empty,
        },
        InitDecision::RefuseUnknown,
        Verdict::Unknown,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Unknown,
            head_state: HeadState::NonEmpty,
        },
        InitDecision::RefuseUnknown,
        Verdict::Unknown,
    ),
    (
        ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Unknown,
            head_state: HeadState::Unknown,
        },
        InitDecision::RefuseUnknown,
        Verdict::Unknown,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_vectors_match_lean_proof() {
        assert_eq!(DECISION_VECTORS.len(), 14);
        for &(target, expected_decision, expected_verdict) in DECISION_VECTORS {
            let decision = decide_list_head_init(target);
            assert_eq!(
                decision, expected_decision,
                "decision mismatch for {target:?}"
            );
            assert_eq!(
                decision_verdict(decision),
                expected_verdict,
                "verdict mismatch for {target:?}"
            );
        }
    }

    #[test]
    fn local_and_live_uninit_or_empty_admit_with_zero_custody_transfer() {
        let initial_sites = vec![10, 20, 30];
        for target in [
            ListHeadTarget::LocalHead,
            ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Live,
                head_state: HeadState::Uninit,
            },
            ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Live,
                head_state: HeadState::Empty,
            },
        ] {
            let mut state = InitCheckState::new(initial_sites.clone(), HeadState::Uninit);
            let decision = state.apply(target);
            assert_eq!(decision, InitDecision::AdmitSelfInit);
            assert_eq!(state.verdict(), Verdict::Safe);
            assert_eq!(state.head_state, HeadState::Empty);
            assert_eq!(state.live_heap_sites, initial_sites);
        }
    }

    #[test]
    fn live_nonempty_reinit_is_unsafe_orphan_leak() {
        let initial_sites = vec![1, 2];
        let mut state = InitCheckState::new(initial_sites.clone(), HeadState::NonEmpty);
        let decision = state.apply(ListHeadTarget::EmbeddedMember {
            obj_state: ObjState::Live,
            head_state: HeadState::NonEmpty,
        });
        assert_eq!(decision, InitDecision::RefuseUnsafeOrphanLeak);
        assert_eq!(state.verdict(), Verdict::Unsafe);
        assert_eq!(state.live_heap_sites, initial_sites);

        // Monotonicity: subsequent valid init cannot clear the safety violation.
        state.apply(ListHeadTarget::LocalHead);
        assert_eq!(state.verdict(), Verdict::Unsafe);
    }

    #[test]
    fn released_object_is_always_unsafe_use_after_release() {
        for head_state in [
            HeadState::Uninit,
            HeadState::Empty,
            HeadState::NonEmpty,
            HeadState::Unknown,
        ] {
            let mut state = InitCheckState::new(vec![7], head_state);
            let decision = state.apply(ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Released,
                head_state,
            });
            assert_eq!(decision, InitDecision::RefuseUnsafeUseAfterRelease);
            assert_eq!(state.verdict(), Verdict::Unsafe);
            assert_eq!(state.live_heap_sites, vec![7]);
        }
    }

    #[test]
    fn unknown_and_arbitrary_targets_refuse_fail_closed_and_never_become_safe() {
        let fail_closed_targets = [
            ListHeadTarget::ArbitraryPtr,
            ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Live,
                head_state: HeadState::Unknown,
            },
            ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Unknown,
                head_state: HeadState::Uninit,
            },
            ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Unknown,
                head_state: HeadState::Empty,
            },
            ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Unknown,
                head_state: HeadState::NonEmpty,
            },
            ListHeadTarget::EmbeddedMember {
                obj_state: ObjState::Unknown,
                head_state: HeadState::Unknown,
            },
        ];

        for target in fail_closed_targets {
            let mut state = InitCheckState::new(vec![42], HeadState::Uninit);
            let decision = state.apply(target);
            assert_eq!(decision, InitDecision::RefuseUnknown);
            assert_eq!(state.verdict(), Verdict::Unknown);
            assert_ne!(state.verdict(), Verdict::Safe);
            assert_eq!(state.live_heap_sites, vec![42]);

            // Continuation with a safe init must never downgrade Unknown -> Safe.
            state.apply(ListHeadTarget::LocalHead);
            assert_eq!(state.verdict(), Verdict::Unknown);
            assert_ne!(state.verdict(), Verdict::Safe);
        }
    }
}
