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

#[test]
fn each_source_form_lowers_to_its_kind() {
    assert_eq!(
        SourceRefusalForm::UnrankedNestedSection.kind(),
        UnsupportedSynchronization::NestedProtectingMutex
    );
    assert_eq!(
        SourceRefusalForm::WaitWithGuard.kind(),
        UnsupportedSynchronization::ConditionVariable
    );
}

/// Every kind, with or without a source form, is refused by the unedited checker at `Q622`
/// whatever trace surrounds it — the Rust counterpart of
/// `QCore.MutexSyncKinds.an_unsupported_construct_refuses_the_whole_trace`.
#[test]
fn every_kind_is_refused_at_q622_by_the_checker() {
    use crate::mutex_invariant::{
        MutexInvariantDiagnostic, MutexInvariantEvent, MutexInvariantProgram,
        check_mutex_invariant_program,
    };
    use UnsupportedSynchronization as K;
    for kind in [
        K::ConditionVariable,
        K::TryLock,
        K::TimedLock,
        K::ReaderWriterLock,
        K::UpgradeableGuard,
        K::NestedProtectingMutex,
        K::RecursiveAcquisition,
        K::LockRankDeclaration,
        K::CompletionCapsuleComposition,
    ] {
        let _ = refusal_ground(kind);
        let program = MutexInvariantProgram {
            initial_shares: Vec::new(),
            initial_custody: Default::default(),
            events: vec![MutexInvariantEvent::UnsupportedConstruct {
                task: 0,
                construct: kind,
            }],
            lock_ranks: Default::default(),
        };
        let diagnostics = check_mutex_invariant_program(&program).unwrap_err();
        assert!(
            diagnostics.iter().any(|d| matches!(
                d,
                MutexInvariantDiagnostic::UnsupportedSynchronizationConstruct { construct, .. }
                    if *construct == kind
            ) && d.code() == "Q622"),
            "{kind:?}: {diagnostics:?}"
        );
    }
}
