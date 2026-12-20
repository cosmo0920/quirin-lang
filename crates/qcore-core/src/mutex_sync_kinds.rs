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

//! Card CONF-13 (`CONF-MUTEX-SYNC-KINDS`): why each synchronization kind
//! `CheckedMutexInvariantV1` refuses stays refused, and which source
//! spellings reach those refusals.
//!
//! Every [`UnsupportedSynchronization`] kind is still a represented refusal
//! at `Q622`; nothing here admits anything. What this module adds is the
//! **ground** of each refusal ([`refusal_ground`]), stated once so spec §L16,
//! the Lean model and the checker cannot drift apart, and the **source
//! forms** ([`SourceRefusalForm`]) that `source.mutex.guard.v1` lowers to a
//! represented refusal: the unranked nested section (card `CT33-RANKS`) and,
//! new here, `wait MUTEX with GUARD;`, a condition-variable wait.
//!
//! Both tables are bound to `QCore.MutexSyncKinds` (`refusalGround`,
//! `formKind`) by `tests/vectors/mutex_sync_kinds.vectors.json`. The model
//! facts the grounds rest on are proved there: a represented refusal refuses
//! the whole trace, and a `Lock` of a held generation is refused rather than
//! parked — the model has no blocking state, so deadlock freedom is out of
//! its scope rather than proved.

use crate::mutex_invariant::UnsupportedSynchronization;

/// Why a kind is refused rather than approximated (`QCore.MutexSyncKinds.Ground`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RefusalGround {
    /// The construct blocks until another task acts. The model has no
    /// blocking state, and the construct's only checkable reading
    /// (release, then acquire under a fresh guard) needs a parent/child
    /// interleaving the mutex C backend does not render.
    BlockingWait,
    /// The construct's result is a run-time outcome. The source lowering
    /// produces one linear trace and the model has no branch, so the outcome
    /// the trace does not record would go unchecked.
    OutcomeBranch,
    /// Several guards would hold one generation. A generation has one holder
    /// and parks one full share.
    SharedHolders,
    /// The construct re-enters a generation its own task holds, and a `Lock`
    /// of a held generation is refused (`Q600`).
    ReentrantHolder,
    /// Nesting without a declared lock order; admitted only under the
    /// `CT33-RANKS` discipline.
    UndeclaredOrder,
    /// A rank that is not a module-level constant the discipline can compare.
    UndecidableRank,
    /// Authority held by a completed, unjoined task: the mutex model has no
    /// completion capsule (`MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`).
    CapsuleAuthority,
}

/// The ground of each represented refusal (`QCore.MutexSyncKinds.refusalGround`).
pub fn refusal_ground(kind: UnsupportedSynchronization) -> RefusalGround {
    use UnsupportedSynchronization as K;
    match kind {
        K::ConditionVariable => RefusalGround::BlockingWait,
        K::TryLock | K::TimedLock => RefusalGround::OutcomeBranch,
        K::ReaderWriterLock | K::UpgradeableGuard => RefusalGround::SharedHolders,
        K::NestedProtectingMutex => RefusalGround::UndeclaredOrder,
        K::RecursiveAcquisition => RefusalGround::ReentrantHolder,
        K::LockRankDeclaration => RefusalGround::UndecidableRank,
        K::CompletionCapsuleComposition => RefusalGround::CapsuleAuthority,
    }
}

/// A `source.mutex.guard.v1` form that lowers to a represented refusal
/// (`QCore.MutexSyncKinds.SourceForm`). The frontend pushes
/// [`SourceRefusalForm::kind`] as the `UnsupportedConstruct` event's construct,
/// so this table is the one place the source-to-kind choice is made.
///
/// The C11 and POSIX primitive spellings (`cnd_wait`, `mtx_trylock`,
/// `pthread_rwlock_rdlock`, …) are deliberately **not** source forms. A
/// statement naming one refuses at name resolution (`Q013`) before lowering,
/// which is fail-closed; making them reach this table would need them
/// reserved, and constraint 14's census rejects them, the libc contract corpus
/// (`providers/quirin-provider-libc/contracts/libc/pthread_sync.qv`) declaring
/// them as `extern fn` names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceRefusalForm {
    /// `with lock M as G { … }` inside another section, in a module that
    /// declares no lock rank (card `CT33-RANKS`).
    UnrankedNestedSection,
    /// `wait MUTEX with GUARD;`: release the held section, block, reacquire —
    /// a condition-variable wait (card CONF-13). `wait MUTEX;` alone is the
    /// profile's waiter registration and is not this form.
    WaitWithGuard,
}

impl SourceRefusalForm {
    /// The represented refusal this form lowers to
    /// (`QCore.MutexSyncKinds.formKind`).
    pub fn kind(self) -> UnsupportedSynchronization {
        match self {
            Self::UnrankedNestedSection => UnsupportedSynchronization::NestedProtectingMutex,
            Self::WaitWithGuard => UnsupportedSynchronization::ConditionVariable,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/mutex_sync_kinds.rs"]
mod tests;
