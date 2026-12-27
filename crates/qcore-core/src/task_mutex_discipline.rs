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

//! The discipline under which every order of a task-mutex path is admitted
//! (card `TASK-MUTEX-CONCURRENT-EMISSION-REACH`).
//!
//! [`check_discipline`] reads one path of `source.task-mutex.v1`, task by
//! task, and enumerates no order. Its Lean twin is
//! `QCore.TaskMutexDiscipline.disciplined`, and
//! `QCore.TaskMutexAdmission.everyOrderOfADisciplinedPathIsAdmitted` proves
//! that a path it admits is admitted by every part of
//! [`crate::task_mutex_share::check_task_mutex_share`] in every interleaving,
//! happens-before included, for a path of any size. A path that passes also
//! has no reachable point at which every task waits
//! (`aDisciplinedPathIsNeverStuck`).
//!
//! The premises, each a [`DisciplineRule`] when it fails:
//!
//! * a child performs critical sections, one after the other, over
//!   generations its creation declared shares of, and then completes;
//! * a guarded reach is of the Buffer of the guard's own generation, and a
//!   write is inside an opened invariant;
//! * inside its own section the creator does nothing else but reach Buffers
//!   that no generation protects;
//! * the creator joins every child before it releases what the child shares,
//!   and releases everything;
//! * no guard is taken twice, and every task that acts was created.
//!
//! The gate is sufficient and not necessary: nested sections in one order, for
//! example, are refused here and admitted by an enumeration. That one admitted
//! order is not enough is `QCore.TaskMutexAdmission.oneAdmittedOrderIsNotEnough`.
use std::collections::BTreeSet;
use std::fmt;

use crate::mutex_invariant::{GuardId, InvariantId, InvariantWitness, MutexId};
use crate::scoped_tasks::ROOT_TASK;
use crate::task_mutex_share::{
    BufferAccess, BufferId, ComposedEvent, ComposedScope, ComposedTask, MutexShare,
};

const ROOT: ComposedTask = ROOT_TASK as ComposedTask;

/// The premise a path fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DisciplineRule {
    /// A second section under one guard identity.
    GuardReused { guard: GuardId },
    /// The task acts and the creator never creates it.
    TaskNotCreated,
    /// The child's creation declared no share of this generation.
    UndeclaredGeneration { mutex: MutexId },
    /// A section over a generation that is not live.
    GenerationNotLive { mutex: MutexId },
    /// A section, a creation, a join or a release inside a section.
    NestedInSection { guard: GuardId },
    /// A reach under a guard, or a use of one, that the task is not inside.
    NotTheOpenSection { guard: GuardId },
    /// A child's reach with no guard.
    ReachOutsideGuard { buffer: BufferId },
    /// The guard's generation protects another Buffer.
    GuardOfAnotherGeneration { buffer: BufferId, guard: GuardId },
    /// A write while the invariant is closed.
    WriteWhileClosed { guard: GuardId },
    /// An invariant opened twice, closed while closed, closed with another
    /// generation's invariant, or closed as unwritten after a write.
    InvariantProtocol { guard: GuardId },
    /// A section left while its invariant is open.
    OpenAtUnlock { guard: GuardId },
    /// A child performs an event that only the creator may.
    ChildEvent,
    /// The child does not complete, or acts after its completion.
    Completion,
    /// The path ends inside a section.
    SectionNotLeft { guard: GuardId },
    /// A Buffer, generation, scope or task identity is used twice.
    IdentityReused,
    /// The scope is not the innermost open one.
    ScopeOrder { scope: ComposedScope },
    /// A child of the scope is not joined at its exit.
    ExitBeforeJoin { scope: ComposedScope },
    /// The creator does not hold the Buffer.
    NoCustody { buffer: BufferId },
    /// The Buffer is protected: it is reached under its guard only, protected
    /// once, and dropped after its generation.
    BufferProtected { buffer: BufferId },
    /// One creation declares two shares of one Buffer.
    DuplicateShare { buffer: BufferId },
    /// A declared share names no live generation over its Buffer.
    ShareNotLive { share: MutexShare },
    /// The join names no unjoined child.
    NoSuchChild { child: ComposedTask },
    /// The generation is released while a child that shares it is not joined.
    ReleaseBeforeJoin { mutex: MutexId },
    /// The creator performs a child's completion.
    CreatorCompletes,
    /// A child, Buffer, generation or scope is left at the end.
    Unreleased,
}

/// Why the discipline does not hold: the premise, and the event that fails it,
/// or no event when the path's end does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisciplineRefusal {
    pub event: Option<usize>,
    pub task: ComposedTask,
    pub rule: DisciplineRule,
}

impl fmt::Display for DisciplineRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "task {}, ", self.task)?;
        match self.event {
            Some(event) => write!(f, "event {event}")?,
            None => f.write_str("at its end")?,
        }
        write!(f, ": {:?}", self.rule)
    }
}

/// A live generation. Lean twin: `Gen`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Generation {
    mutex: MutexId,
    buffer: BufferId,
    invariant: InvariantId,
}

/// The one critical section a task is inside. Lean twin: `Sect`.
#[derive(Clone, Copy, Debug)]
struct Section {
    guard: GuardId,
    mutex: MutexId,
    opened: bool,
    wrote: bool,
}

/// Whether an event belongs to a critical section.
const fn sectional(event: &ComposedEvent) -> bool {
    matches!(
        event,
        ComposedEvent::Lock { .. }
            | ComposedEvent::OpenInvariant { .. }
            | ComposedEvent::CloseInvariant { .. }
            | ComposedEvent::Unlock { .. }
            | ComposedEvent::Access { guard: Some(_), .. }
    )
}

/// One event of a critical section, by a task that may lock `generations`.
/// `missing` names a generation outside them. Lean twin: `sectionStep`.
fn section_step(
    generations: &[Generation],
    missing: fn(MutexId) -> DisciplineRule,
    section: Option<Section>,
    event: &ComposedEvent,
) -> Result<Option<Section>, DisciplineRule> {
    if let ComposedEvent::Lock { mutex, guard, .. } = event {
        return match section {
            Some(outer) => Err(DisciplineRule::NestedInSection { guard: outer.guard }),
            None if generations.iter().any(|own| own.mutex == *mutex) => Ok(Some(Section {
                guard: *guard,
                mutex: *mutex,
                opened: false,
                wrote: false,
            })),
            None => Err(missing(*mutex)),
        };
    }
    let named = match event {
        ComposedEvent::OpenInvariant { guard, .. }
        | ComposedEvent::CloseInvariant { guard, .. }
        | ComposedEvent::Unlock { guard, .. }
        | ComposedEvent::Access {
            guard: Some(guard), ..
        } => *guard,
        _ => return Err(DisciplineRule::ChildEvent),
    };
    let Some(mut section) = section.filter(|section| section.guard == named) else {
        return Err(DisciplineRule::NotTheOpenSection { guard: named });
    };
    let protocol = Err(DisciplineRule::InvariantProtocol { guard: named });
    match event {
        ComposedEvent::OpenInvariant { .. } => {
            if section.opened {
                return protocol;
            }
            section.opened = true;
        }
        ComposedEvent::CloseInvariant { witness, .. } => {
            let restored = match witness {
                InvariantWitness::Declared { invariant } => generations
                    .iter()
                    .any(|own| own.mutex == section.mutex && own.invariant == *invariant),
                InvariantWitness::NoWriteOccurred => !section.wrote,
            };
            if !section.opened || !restored {
                return protocol;
            }
            section.opened = false;
            section.wrote = false;
        }
        ComposedEvent::Access { buffer, access, .. } => {
            if !generations
                .iter()
                .any(|own| own.mutex == section.mutex && own.buffer == *buffer)
            {
                return Err(DisciplineRule::GuardOfAnotherGeneration {
                    buffer: *buffer,
                    guard: named,
                });
            }
            if *access == BufferAccess::Write {
                if !section.opened {
                    return Err(DisciplineRule::WriteWhileClosed { guard: named });
                }
                section.wrote = true;
            }
        }
        _ => {
            if section.opened {
                return Err(DisciplineRule::OpenAtUnlock { guard: named });
            }
            return Ok(None);
        }
    }
    Ok(Some(section))
}

type Body<'a> = Vec<(usize, &'a ComposedEvent)>;

/// One task's own events, with their positions. Lean twin: `bodyOf`.
fn body_of(path: &[ComposedEvent], task: ComposedTask) -> Body<'_> {
    path.iter()
        .enumerate()
        .filter(|(_, event)| event.actor() == task)
        .collect()
}

/// A child's whole sequence: sections over `generations`, then its completion.
/// Lean twin: `childOk`.
fn child_ok(
    task: ComposedTask,
    generations: &[Generation],
    body: &Body<'_>,
) -> Result<(), DisciplineRefusal> {
    let mut section: Option<Section> = None;
    for (at, (index, event)) in body.iter().enumerate() {
        let refuse = |rule| DisciplineRefusal {
            event: Some(*index),
            task,
            rule,
        };
        match event {
            ComposedEvent::Complete { .. } => {
                if let Some(Section { guard, .. }) = section {
                    return Err(refuse(DisciplineRule::SectionNotLeft { guard }));
                }
                return match body.get(at + 1) {
                    None => Ok(()),
                    Some((after, _)) => Err(DisciplineRefusal {
                        event: Some(*after),
                        task,
                        rule: DisciplineRule::Completion,
                    }),
                };
            }
            ComposedEvent::Access {
                buffer,
                guard: None,
                ..
            } => {
                return Err(refuse(DisciplineRule::ReachOutsideGuard {
                    buffer: *buffer,
                }));
            }
            _ => {
                section = section_step(
                    generations,
                    |mutex| DisciplineRule::UndeclaredGeneration { mutex },
                    section,
                    event,
                )
                .map_err(refuse)?;
            }
        }
    }
    Err(DisciplineRefusal {
        event: None,
        task,
        rule: DisciplineRule::Completion,
    })
}

/// What the creator has done so far. Lean twin: `Creator`.
#[derive(Debug, Default)]
struct Creator {
    acquired: BTreeSet<BufferId>,
    custody: BTreeSet<BufferId>,
    minted: BTreeSet<MutexId>,
    generations: Vec<Generation>,
    entered: BTreeSet<ComposedScope>,
    /// Open scopes, innermost last.
    scopes: Vec<ComposedScope>,
    spawned: BTreeSet<ComposedTask>,
    /// Children not joined, with their scopes and declared shares.
    live: Vec<(ComposedTask, ComposedScope, Vec<MutexShare>)>,
}

impl Creator {
    fn unprotected(&self, buffer: BufferId) -> Result<(), DisciplineRule> {
        if !self.custody.contains(&buffer) {
            return Err(DisciplineRule::NoCustody { buffer });
        }
        if self.generations.iter().any(|own| own.buffer == buffer) {
            return Err(DisciplineRule::BufferProtected { buffer });
        }
        Ok(())
    }

    fn innermost(&self, scope: ComposedScope) -> Result<(), DisciplineRule> {
        if self.scopes.last() == Some(&scope) {
            Ok(())
        } else {
            Err(DisciplineRule::ScopeOrder { scope })
        }
    }

    /// One event that is not a critical section's. Lean twin: `creatorStep`.
    fn step(
        &mut self,
        path: &[ComposedEvent],
        index: usize,
        event: &ComposedEvent,
    ) -> Result<(), DisciplineRefusal> {
        let fresh = |new: bool| {
            if new {
                Ok(())
            } else {
                Err(DisciplineRule::IdentityReused)
            }
        };
        let outcome = match event {
            ComposedEvent::Acquire { buffer } => {
                self.custody.insert(*buffer);
                fresh(self.acquired.insert(*buffer))
            }
            ComposedEvent::EnterScope { scope, .. } => {
                self.scopes.push(*scope);
                fresh(self.entered.insert(*scope))
            }
            ComposedEvent::ExitScope { scope, .. } => self.innermost(*scope).and_then(|()| {
                if self.live.iter().any(|(_, own, _)| own == scope) {
                    return Err(DisciplineRule::ExitBeforeJoin { scope: *scope });
                }
                self.scopes.pop();
                Ok(())
            }),
            ComposedEvent::Protect {
                mutex,
                buffer,
                invariant,
                ..
            } => self.unprotected(*buffer).and_then(|()| {
                self.generations.push(Generation {
                    mutex: *mutex,
                    buffer: *buffer,
                    invariant: *invariant,
                });
                fresh(self.minted.insert(*mutex))
            }),
            ComposedEvent::Spawn {
                scope,
                child,
                shares,
                ..
            } => {
                let generations = self.admit_child(*scope, *child, shares);
                match generations {
                    Ok(generations) => {
                        child_ok(*child, &generations, &body_of(path, *child))?;
                        self.live.push((*child, *scope, shares.clone()));
                        Ok(())
                    }
                    Err(rule) => Err(rule),
                }
            }
            ComposedEvent::Access { buffer, .. } => self.unprotected(*buffer),
            ComposedEvent::Join { child, .. } => {
                let before = self.live.len();
                self.live.retain(|(own, _, _)| own != child);
                if self.live.len() == before {
                    Err(DisciplineRule::NoSuchChild { child: *child })
                } else {
                    Ok(())
                }
            }
            ComposedEvent::Unprotect { mutex, .. } => {
                if !self.generations.iter().any(|own| own.mutex == *mutex) {
                    Err(DisciplineRule::GenerationNotLive { mutex: *mutex })
                } else if self
                    .live
                    .iter()
                    .any(|(_, _, shares)| shares.iter().any(|share| share.mutex == *mutex))
                {
                    Err(DisciplineRule::ReleaseBeforeJoin { mutex: *mutex })
                } else {
                    self.generations.retain(|own| own.mutex != *mutex);
                    Ok(())
                }
            }
            ComposedEvent::Drop { buffer, .. } => self.unprotected(*buffer).map(|()| {
                self.custody.remove(buffer);
            }),
            ComposedEvent::Complete { .. } => Err(DisciplineRule::CreatorCompletes),
            // `section_step` answered every event of a section.
            ComposedEvent::Lock { guard, .. }
            | ComposedEvent::OpenInvariant { guard, .. }
            | ComposedEvent::CloseInvariant { guard, .. }
            | ComposedEvent::Unlock { guard, .. } => {
                Err(DisciplineRule::NotTheOpenSection { guard: *guard })
            }
        };
        outcome.map_err(|rule| DisciplineRefusal {
            event: Some(index),
            task: ROOT,
            rule,
        })
    }

    /// The generations a creation shares with its child. Lean twin: `envOf`.
    fn admit_child(
        &mut self,
        scope: ComposedScope,
        child: ComposedTask,
        shares: &[MutexShare],
    ) -> Result<Vec<Generation>, DisciplineRule> {
        if child == ROOT || !self.spawned.insert(child) {
            return Err(DisciplineRule::IdentityReused);
        }
        self.innermost(scope)?;
        let mut buffers = BTreeSet::new();
        for share in shares {
            if !buffers.insert(share.buffer) {
                return Err(DisciplineRule::DuplicateShare {
                    buffer: share.buffer,
                });
            }
        }
        shares
            .iter()
            .map(|share| {
                self.generations
                    .iter()
                    .find(|own| own.mutex == share.mutex && own.buffer == share.buffer)
                    .copied()
                    .ok_or(DisciplineRule::ShareNotLive { share: *share })
            })
            .collect()
    }
}

/// Whether every interleaving of `path` is admitted, decided from the path
/// alone. Lean twin: `disciplined`.
pub fn check_discipline(path: &[ComposedEvent]) -> Result<(), DisciplineRefusal> {
    let mut guards = BTreeSet::new();
    let mut created = BTreeSet::from([ROOT]);
    created.extend(path.iter().filter_map(|event| match event {
        ComposedEvent::Spawn { parent, child, .. } if *parent == ROOT => Some(*child),
        _ => None,
    }));
    for (index, event) in path.iter().enumerate() {
        let rule = match event {
            ComposedEvent::Lock { guard, .. } if !guards.insert(*guard) => {
                DisciplineRule::GuardReused { guard: *guard }
            }
            _ if !created.contains(&event.actor()) => DisciplineRule::TaskNotCreated,
            _ => continue,
        };
        return Err(DisciplineRefusal {
            event: Some(index),
            task: event.actor(),
            rule,
        });
    }
    let mut creator = Creator::default();
    let mut section: Option<Section> = None;
    for (index, event) in body_of(path, ROOT) {
        if sectional(event) {
            section = section_step(
                &creator.generations,
                |mutex| DisciplineRule::GenerationNotLive { mutex },
                section,
                event,
            )
            .map_err(|rule| DisciplineRefusal {
                event: Some(index),
                task: ROOT,
                rule,
            })?;
            continue;
        }
        if let Some(Section { guard, .. }) = section
            && !matches!(event, ComposedEvent::Access { .. })
        {
            return Err(DisciplineRefusal {
                event: Some(index),
                task: ROOT,
                rule: DisciplineRule::NestedInSection { guard },
            });
        }
        creator.step(path, index, event)?;
    }
    let left = if let Some(Section { guard, .. }) = section {
        DisciplineRule::SectionNotLeft { guard }
    } else if creator.custody.is_empty()
        && creator.generations.is_empty()
        && creator.scopes.is_empty()
        && creator.live.is_empty()
    {
        return Ok(());
    } else {
        DisciplineRule::Unreleased
    };
    Err(DisciplineRefusal {
        event: None,
        task: ROOT,
        rule: left,
    })
}

#[cfg(test)]
#[path = "../tests/unit/task_mutex_discipline.rs"]
mod tests;
