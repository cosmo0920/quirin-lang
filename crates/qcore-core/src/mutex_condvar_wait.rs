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

//! Card `MUTEX-CONDVAR-WAIT-ADMISSION` (Row R03): two-phase atomic
//! release-then-fresh-acquire discipline for condition-variable waits
//! (`wait MUTEX with GUARD;`).
//!
//! Unlowered [`crate::mutex_invariant::UnsupportedSynchronization::ConditionVariable`]
//! on `source.mutex.guard.v1` keeps its fail-closed `Q622` refusal
//! (`RefusalGround::BlockingWait`).
//!
//! This module models the sound checkable reading proved in
//! `QCore.MutexSyncKinds.a_wait_read_as_release_then_acquire_needs_a_closed_guard`
//! and formalized in `QCore.MutexCondvarWait`:
//!
//! 1. **Phase 1 (Release)**: requires `task` to be live, the target `mutex`
//!    generation to be live (not destroyed and present), and `old_guard` to be
//!    an active, closed, borrow-free guard held by `task` on `mutex`. Releases
//!    `old_guard`, retiring every guard-scoped fact and borrow of the pre-wait
//!    section.
//! 2. **Phase 2 (Fresh Acquire)**: acquires `mutex` under `new_guard`, which
//!    must be a guard identity never previously minted (including
//!    `new_guard != old_guard`). Subsequent accesses to the protected payload
//!    are permitted **only** through `new_guard`; any stale use of `old_guard`
//!    or pre-wait facts is refused fail-closed.
//!
//! The pure precondition table [`condvar_wait_admitted`] is bound to
//! `QCore.MutexCondvarWait.condvarWaitAdmitted` by
//! `crates/qcore-core/tests/vectors/mutex_condvar_wait.vectors.json`.

use std::collections::BTreeMap;

use crate::concurrency::{LockRank, MutexId, SharedResourceId, TaskId};
use crate::mutex_invariant::{
    CertificateRecheckError, GuardId, MutexInvariantCertificate, MutexInvariantDiagnostic,
    MutexInvariantEvent, MutexInvariantProgram, ShareGrant, check_mutex_invariant_program,
    recheck_mutex_invariant_certificate,
};

/// Pure precondition decision table for a single two-phase condition-variable
/// wait (`QCore.MutexCondvarWait.condvarWaitAdmitted`).
///
/// Bound to Lean by `tests/vectors/mutex_condvar_wait.vectors.json`.
#[allow(clippy::too_many_arguments)]
pub const fn condvar_wait_admitted(
    task_live: bool,
    mutex_live: bool,
    mutex_destroyed: bool,
    old_guard_live: bool,
    old_guard_held_by_task: bool,
    old_guard_on_target_mutex: bool,
    old_guard_closed: bool,
    old_guard_borrow_free: bool,
    new_guard_fresh: bool,
) -> bool {
    task_live
        && mutex_live
        && !mutex_destroyed
        && old_guard_live
        && old_guard_held_by_task
        && old_guard_on_target_mutex
        && old_guard_closed
        && old_guard_borrow_free
        && new_guard_fresh
}

/// The condition-variable wait point that releases `old_guard` and reacquires
/// `mutex` under a fresh `new_guard`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CondvarWaitPoint {
    pub task: TaskId,
    pub mutex: MutexId,
    /// Active, closed, borrow-free guard released by Phase 1.
    pub old_guard: GuardId,
    /// Never-previously-minted guard acquired by Phase 2.
    pub new_guard: GuardId,
}

/// A mutex trace program containing a lowered condition-variable wait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CondvarWaitProgram {
    pub initial_shares: Vec<ShareGrant>,
    pub initial_custody: BTreeMap<SharedResourceId, TaskId>,
    pub lock_ranks: BTreeMap<MutexId, LockRank>,
    pub prefix: Vec<MutexInvariantEvent>,
    pub wait: CondvarWaitPoint,
    pub post: Vec<MutexInvariantEvent>,
}

impl CondvarWaitProgram {
    /// Lower this wait program into a `CheckedMutexInvariantV1` trace using
    /// [`MutexInvariantEvent::CondvarWait`].
    pub fn lower(&self) -> MutexInvariantProgram {
        let mut events = Vec::with_capacity(self.prefix.len() + 1 + self.post.len());
        events.extend(self.prefix.iter().cloned());
        events.push(MutexInvariantEvent::CondvarWait {
            task: self.wait.task,
            mutex: self.wait.mutex,
            old_guard: self.wait.old_guard,
            new_guard: self.wait.new_guard,
        });
        events.extend(self.post.iter().cloned());
        MutexInvariantProgram {
            initial_shares: self.initial_shares.clone(),
            initial_custody: self.initial_custody.clone(),
            events,
            lock_ranks: self.lock_ranks.clone(),
        }
    }
}

/// Certificate issued when a [`CondvarWaitProgram`] certifies under
/// `CheckedMutexInvariantV1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CondvarWaitCertificate {
    pub wait: CondvarWaitPoint,
    pub certificate: MutexInvariantCertificate,
}

/// Refusal diagnostics for a [`CondvarWaitProgram`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CondvarWaitRefusal {
    pub diagnostics: Vec<MutexInvariantDiagnostic>,
}

/// Recheck failure for a [`CondvarWaitCertificate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CondvarWaitRecheckError {
    pub wait_mismatch: bool,
    pub errors: Vec<CertificateRecheckError>,
}

/// Check a condition-variable wait program under the two-phase atomic
/// release-then-fresh-acquire discipline.
pub fn check_condvar_wait_program(
    program: &CondvarWaitProgram,
) -> Result<CondvarWaitCertificate, CondvarWaitRefusal> {
    match check_mutex_invariant_program(&program.lower()) {
        Ok(certificate) => Ok(CondvarWaitCertificate {
            wait: program.wait,
            certificate,
        }),
        Err(diagnostics) => Err(CondvarWaitRefusal { diagnostics }),
    }
}

/// Independently recheck a [`CondvarWaitCertificate`] against its program.
pub fn recheck_condvar_wait_certificate(
    program: &CondvarWaitProgram,
    certificate: &CondvarWaitCertificate,
) -> Result<(), CondvarWaitRecheckError> {
    let wait_mismatch = certificate.wait != program.wait;
    let errors = recheck_mutex_invariant_certificate(&program.lower(), &certificate.certificate)
        .err()
        .unwrap_or_default();

    if !wait_mismatch && errors.is_empty() {
        Ok(())
    } else {
        Err(CondvarWaitRecheckError {
            wait_mismatch,
            errors,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/mutex_condvar_wait.rs"]
mod tests;
