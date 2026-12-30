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

//! Card `MUTEX-TRYLOCK-OUTCOME-BRANCH` (Row R03): two-outcome branching
//! discipline for conditional mutex acquisition (`TryLock` and `TimedLock`).
//!
//! Unbranched [`crate::mutex_invariant::UnsupportedSynchronization::TryLock`]
//! and [`crate::mutex_invariant::UnsupportedSynchronization::TimedLock`] keep
//! their fail-closed `Q622` refusal (`RefusalGround::OutcomeBranch`), because
//! a single linear trace leaves the untaken runtime outcome unchecked.
//!
//! This module models the two-outcome branching discipline:
//!
//! - **Acquired outcome** ([`TryLockOutcome::Acquired`]): lowers to
//!   [`MutexInvariantEvent::Lock`], minting `guard`, granting exclusive access
//!   over the mutex's protected footprints, and establishing the release-to-lock
//!   happens-before edge.
//! - **Busy outcome** ([`TryLockOutcome::Busy`]): lowers to
//!   [`MutexInvariantEvent::TryLockBusy`], checking that `task` is live, the
//!   `mutex` generation is live, and `task` does not already hold `mutex`
//!   (re-entrant deadlock refusal). It has **no effect** on mutex ownership,
//!   mints no guard, grants no exclusive access, and creates **no
//!   happens-before edge**.
//!
//! A [`TryLockBranchProgram`] certifies if and only if **both** outcome traces
//! certify under `CheckedMutexInvariantV1`. Attempting to read or write the
//! protected payload, or to unlock the unminted guard, on the busy branch is
//! refused fail-closed.
//!
//! The pure precondition table [`trylock_outcome_admitted`] is bound to
//! `QCore.MutexTryLockBranch.trylockOutcomeAdmitted` by
//! `crates/qcore-core/tests/vectors/mutex_trylock_branch.vectors.json`.

use std::collections::BTreeMap;

use crate::concurrency::{LockRank, MutexId, SharedResourceId, TaskId};
use crate::mutex_invariant::{
    CertificateRecheckError, GuardId, MutexInvariantCertificate, MutexInvariantDiagnostic,
    MutexInvariantEvent, MutexInvariantProgram, ShareGrant, TryLockKind,
    check_mutex_invariant_program, recheck_mutex_invariant_certificate,
};

/// The two runtime outcomes of a `TryLock` or `TimedLock` attempt
/// (`QCore.MutexTryLockBranch.TryLockOutcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TryLockOutcome {
    /// The mutex was acquired and its guard was minted.
    Acquired,
    /// The mutex was busy (or timed out); no guard was minted and no
    /// happens-before edge was created.
    Busy,
}

/// The pure precondition decision table for a single conditional acquisition
/// step (`QCore.MutexTryLockBranch.trylockOutcomeAdmitted`).
///
/// Bound to Lean by `tests/vectors/mutex_trylock_branch.vectors.json`.
pub const fn trylock_outcome_admitted(
    outcome: TryLockOutcome,
    task_live: bool,
    mutex_live: bool,
    mutex_destroyed: bool,
    held_by_self: bool,
    held_by_other: bool,
    guard_fresh: bool,
) -> bool {
    match outcome {
        TryLockOutcome::Acquired => {
            task_live
                && mutex_live
                && !mutex_destroyed
                && !held_by_self
                && !held_by_other
                && guard_fresh
        }
        TryLockOutcome::Busy => task_live && mutex_live && !mutex_destroyed && !held_by_self,
    }
}

/// The conditional acquisition point that splits execution into two checked
/// outcome traces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TryLockBranchPoint {
    pub task: TaskId,
    pub mutex: MutexId,
    /// Guard identity minted on the [`TryLockOutcome::Acquired`] branch.
    /// Never minted on [`TryLockOutcome::Busy`].
    pub guard: GuardId,
    pub kind: TryLockKind,
}

/// A mutex trace program with one two-outcome `TryLock` / `TimedLock` branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TryLockBranchProgram {
    pub initial_shares: Vec<ShareGrant>,
    pub initial_custody: BTreeMap<SharedResourceId, TaskId>,
    pub lock_ranks: BTreeMap<MutexId, LockRank>,
    pub prefix: Vec<MutexInvariantEvent>,
    pub branch: TryLockBranchPoint,
    pub acquired_branch: Vec<MutexInvariantEvent>,
    pub busy_branch: Vec<MutexInvariantEvent>,
}

impl TryLockBranchProgram {
    /// Lower one outcome into a linear `CheckedMutexInvariantV1` trace.
    pub fn lower_outcome(&self, outcome: TryLockOutcome) -> MutexInvariantProgram {
        let mut events = self.prefix.clone();
        match outcome {
            TryLockOutcome::Acquired => {
                events.push(MutexInvariantEvent::Lock {
                    task: self.branch.task,
                    mutex: self.branch.mutex,
                    guard: self.branch.guard,
                });
                events.extend(self.acquired_branch.iter().cloned());
            }
            TryLockOutcome::Busy => {
                events.push(MutexInvariantEvent::TryLockBusy {
                    task: self.branch.task,
                    mutex: self.branch.mutex,
                    kind: self.branch.kind,
                });
                events.extend(self.busy_branch.iter().cloned());
            }
        }
        MutexInvariantProgram {
            initial_shares: self.initial_shares.clone(),
            initial_custody: self.initial_custody.clone(),
            events,
            lock_ranks: self.lock_ranks.clone(),
        }
    }
}

/// Certificate issued only when **both** outcomes of a [`TryLockBranchProgram`]
/// certify under `CheckedMutexInvariantV1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TryLockBranchCertificate {
    pub kind: TryLockKind,
    pub acquired: MutexInvariantCertificate,
    pub busy: MutexInvariantCertificate,
}

/// Refusal diagnostics collected from one or both outcome traces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TryLockBranchRefusal {
    pub acquired_diagnostics: Vec<MutexInvariantDiagnostic>,
    pub busy_diagnostics: Vec<MutexInvariantDiagnostic>,
}

/// Recheck failure for a [`TryLockBranchCertificate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TryLockBranchRecheckError {
    pub kind_mismatch: bool,
    pub acquired_errors: Vec<CertificateRecheckError>,
    pub busy_errors: Vec<CertificateRecheckError>,
}

/// Check a two-outcome `TryLock` / `TimedLock` branch program.
///
/// Fail-closed: both the acquired trace and the busy trace are checked
/// independently against the shared prefix; any diagnostic on either outcome
/// refuses the whole program.
pub fn check_trylock_branch_program(
    program: &TryLockBranchProgram,
) -> Result<TryLockBranchCertificate, TryLockBranchRefusal> {
    let acquired_res =
        check_mutex_invariant_program(&program.lower_outcome(TryLockOutcome::Acquired));
    let busy_res = check_mutex_invariant_program(&program.lower_outcome(TryLockOutcome::Busy));

    match (acquired_res, busy_res) {
        (Ok(acquired), Ok(busy)) => Ok(TryLockBranchCertificate {
            kind: program.branch.kind,
            acquired,
            busy,
        }),
        (acquired_res, busy_res) => Err(TryLockBranchRefusal {
            acquired_diagnostics: acquired_res.err().unwrap_or_default(),
            busy_diagnostics: busy_res.err().unwrap_or_default(),
        }),
    }
}

/// Independently recheck a [`TryLockBranchCertificate`] against its program.
pub fn recheck_trylock_branch_certificate(
    program: &TryLockBranchProgram,
    certificate: &TryLockBranchCertificate,
) -> Result<(), TryLockBranchRecheckError> {
    let kind_mismatch = certificate.kind != program.branch.kind;
    let acquired_errors = recheck_mutex_invariant_certificate(
        &program.lower_outcome(TryLockOutcome::Acquired),
        &certificate.acquired,
    )
    .err()
    .unwrap_or_default();
    let busy_errors = recheck_mutex_invariant_certificate(
        &program.lower_outcome(TryLockOutcome::Busy),
        &certificate.busy,
    )
    .err()
    .unwrap_or_default();

    if !kind_mismatch && acquired_errors.is_empty() && busy_errors.is_empty() {
        Ok(())
    } else {
        Err(TryLockBranchRecheckError {
            kind_mismatch,
            acquired_errors,
            busy_errors,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/mutex_trylock_branch.rs"]
mod tests;
