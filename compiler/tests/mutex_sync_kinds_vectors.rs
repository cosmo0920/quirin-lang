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

//! Card CONF-13: the refusal grounds and the source-form table of
//! `qcore_core::mutex_sync_kinds`, bound to their Lean twins in
//! `QCore.MutexSyncKinds` by the single-source decision vectors
//! `crates/qcore-core/tests/vectors/mutex_sync_kinds.vectors.json`. Both
//! tables are total over their input type, so the binding is exhaustive.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use qcore_core::UnsupportedSynchronization as K;
use qcore_core::mutex_sync_kinds::{RefusalGround, SourceRefusalForm, refusal_ground};

fn kind_from(name: &str) -> K {
    match name {
        "conditionVariable" => K::ConditionVariable,
        "tryLock" => K::TryLock,
        "timedLock" => K::TimedLock,
        "readerWriterLock" => K::ReaderWriterLock,
        "upgradeableGuard" => K::UpgradeableGuard,
        "nestedProtectingMutex" => K::NestedProtectingMutex,
        "recursiveAcquisition" => K::RecursiveAcquisition,
        "lockRankDeclaration" => K::LockRankDeclaration,
        "completionCapsuleComposition" => K::CompletionCapsuleComposition,
        other => panic!("unknown SyncKind `{other}`"),
    }
}

fn kind_name(kind: K) -> &'static str {
    match kind {
        K::ConditionVariable => "conditionVariable",
        K::TryLock => "tryLock",
        K::TimedLock => "timedLock",
        K::ReaderWriterLock => "readerWriterLock",
        K::UpgradeableGuard => "upgradeableGuard",
        K::NestedProtectingMutex => "nestedProtectingMutex",
        K::RecursiveAcquisition => "recursiveAcquisition",
        K::LockRankDeclaration => "lockRankDeclaration",
        K::CompletionCapsuleComposition => "completionCapsuleComposition",
    }
}

fn ground_name(ground: RefusalGround) -> &'static str {
    match ground {
        RefusalGround::BlockingWait => "blockingWait",
        RefusalGround::OutcomeBranch => "outcomeBranch",
        RefusalGround::SharedHolders => "sharedHolders",
        RefusalGround::ReentrantHolder => "reentrantHolder",
        RefusalGround::UndeclaredOrder => "undeclaredOrder",
        RefusalGround::UndecidableRank => "undecidableRank",
        RefusalGround::CapsuleAuthority => "capsuleAuthority",
    }
}

fn form_from(name: &str) -> SourceRefusalForm {
    match name {
        "unrankedNestedSection" => SourceRefusalForm::UnrankedNestedSection,
        "waitWithGuard" => SourceRefusalForm::WaitWithGuard,
        other => panic!("unknown SourceForm `{other}`"),
    }
}

#[test]
fn mutex_sync_kind_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/mutex_sync_kinds.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.MutexSyncKinds");
    let mut harness = file.harness();
    let grounds = harness.assert_table(
        "refusal_ground",
        |row| ground_name(refusal_ground(kind_from(row.str("kind")))).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(grounds.len(), 9, "every UnsupportedSynchronization kind");
    let forms = harness.assert_table(
        "form_kind",
        |row| kind_name(form_from(row.str("form")).kind()).to_owned(),
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(forms.len(), 2, "every source form");
    harness.finish();
}
