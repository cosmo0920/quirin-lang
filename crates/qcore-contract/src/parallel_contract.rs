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

//! Parallel-race contract loader (`c.parallel.race.v1`): parses and validates
//! `requires parallel_contract_v1;` declarations carrying `quant #parallel …;`
//! clauses.
//!
//! Supported forms (every `#PARAM` must name a formal parameter of the
//! enclosing `extern fn`):
//!
//! - `quant #parallel for #ARG;` — `#ARG` crosses a thread boundary.
//! - `quant #parallel spawn #ENTRY(#ARG);` or
//!   `quant #parallel spawn #ENTRY(#ARG) -> #TID;` — thread creation wrapper.
//! - `quant #parallel join #TID;` — thread join barrier on `#TID`.
//! - `quant #parallel lock #LOCK;` / `quant #parallel unlock #LOCK;` — mutex
//!   acquire / release operations.
//! - `quant #parallel guarded_by #ARG.FIELD, #ARG.LOCK;` — concurrent accesses
//!   to `#ARG.FIELD` must hold `#ARG.LOCK` in `must_held`.
//! - `quant #parallel immutable #ARG.FIELD;` — `#ARG.FIELD` is read-only after
//!   parallel publication.
//! - `quant #parallel thread_confined #ARG;` — `#ARG` is exclusively owned by
//!   the spawned worker until a checked join.
//!
//! Contracts are trusted assumptions, never verified facts. Fail-closed: any
//! malformed `quant #parallel` clause or unknown parameter rejects the load.

use std::collections::{BTreeMap, BTreeSet};

use qcore_frontend::frontend::{DeclarationKind, SourceContractClauseKind, parse_source_program};
use qcore_schemas::contract::{PlatformScope, ResourceContracts};
use serde::{Deserialize, Serialize};

use crate::contract_loader::platform_scope_of;
use crate::provider_location::{LocatedProvider, ProviderOrigin, ProviderSearch, two_meanings};

/// Selector clause marking a parallel-race contract declaration.
pub const PARALLEL_CONTRACT_V1_SELECTOR: &str = "parallel_contract_v1";

/// Module import that automatically enables the parallel-race checker in
/// `quirin-audit` (`#import std.contract.parallel;`).
pub const STD_CONTRACT_PARALLEL_IMPORT: &str = "std.contract.parallel";

/// Built-in POSIX pthread & signal-safety parallel contracts
/// (`providers/quirin-parallel-provider-libc/contracts/libc/pthread_parallel.qv`).
pub const BUILTIN_PTHREAD_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-libc/contracts/libc/pthread_parallel.qv"
);

/// Built-in Fluent Bit worker & lock parallel-race contracts
/// (`providers/quirin-parallel-provider-fluent-bit/contracts/fluent_bit/worker_parallel.qv`).
pub const BUILTIN_FLUENT_BIT_WORKER_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-fluent-bit/contracts/fluent_bit/worker_parallel.qv"
);

/// Built-in Windows Win32 parallelism contracts
/// (`providers/quirin-parallel-provider-windows/contracts/windows/win32_parallel.qv`).
pub const BUILTIN_WINDOWS_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-windows/contracts/windows/win32_parallel.qv"
);

/// Built-in c-ares parallel-race contracts
/// (`providers/quirin-parallel-provider-cares/contracts/cares/*.qv`).
pub const BUILTIN_CARES_ALLOC_SIGNAL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/alloc_signal.qv"
);
pub const BUILTIN_CARES_CHANNEL_CALLBACKS_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/channel_callbacks.qv"
);
pub const BUILTIN_CARES_CHANNEL_LIFECYCLE_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/channel_lifecycle_parallel.qv"
);
pub const BUILTIN_CARES_DNS_RECORD_SIGNAL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/dns_record_signal.qv"
);
pub const BUILTIN_CARES_DSA_STR_SIGNAL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/dsa_str_signal.qv"
);
pub const BUILTIN_CARES_EVENT_BACKENDS_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/event_backends.qv"
);
pub const BUILTIN_CARES_EVENT_THREAD_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/event_thread.qv"
);
pub const BUILTIN_CARES_HOSTS_SYSCONFIG_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/hosts_sysconfig_parallel.qv"
);
pub const BUILTIN_CARES_SOCKET_HOOKS_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/socket_hooks.qv"
);
pub const BUILTIN_CARES_THREADS_LOCKS_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-cares/contracts/cares/threads_locks.qv"
);

/// Built-in flb_libco, nghttp2, and zstd parallel-race contracts.
pub const BUILTIN_FLB_LIBCO_CORO_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-flb-libco/contracts/flb_libco/coro_parallel.qv"
);
pub const BUILTIN_NGHTTP2_SESSION_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-nghttp2/contracts/nghttp2/session_parallel.qv"
);
pub const BUILTIN_ZSTD_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-zstd/contracts/zstd/zstd_parallel.qv"
);
pub const BUILTIN_WAMR_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-wamr/contracts/wamr/wamr_parallel.qv"
);
pub const BUILTIN_SQLITE_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-sqlite/contracts/sqlite/sqlite_parallel.qv"
);
pub const BUILTIN_LUAJIT_PARALLEL_QV: &str = include_str!(
    "../../../providers/quirin-parallel-provider-luajit/contracts/luajit/luajit_parallel.qv"
);

/// One parsed, parameter-validated `quant #parallel` clause.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParallelClause {
    /// `quant #parallel for #ARG;`
    SharedRoot { param: String, param_index: usize },
    /// `quant #parallel spawn #ENTRY(#ARG) [-> #TID];`
    Spawn {
        entry_param: String,
        entry_index: usize,
        arg_param: String,
        arg_index: usize,
        thread_id_param: Option<String>,
        thread_id_index: Option<usize>,
    },
    /// `quant #parallel register_worker #ENTRY(#ARG) [-> #ret.FIELD];` — registers
    /// a worker entry in a thread pool without starting it yet (starts at
    /// `start_worker`). Optional `-> #ret.FIELD` binds the thread ID to `FIELD`
    /// of the returned worker handle so a subsequent `join` on `handle->FIELD`
    /// discharges the worker.
    RegisterWorker {
        entry_param: String,
        entry_index: usize,
        arg_param: String,
        arg_index: usize,
        #[serde(default)]
        return_tid_field: Option<String>,
    },
    /// `quant #parallel start_worker #POOL;` — starts previously registered
    /// workers in `#POOL`, establishing the happens-before spawn boundary.
    StartWorker { param: String, param_index: usize },
    /// `quant #parallel callback_register FIELD, #FUNC;` — registers `#FUNC`
    /// as a target for indirect member callback dispatches on `FIELD`.
    CallbackRegister {
        field: String,
        func_param: String,
        func_index: usize,
    },
    /// `quant #parallel descriptor_workers STRUCT_TYPE, COUNT_FIELD, CALLBACK_FIELD;` —
    /// declares that a static `struct STRUCT_TYPE` initializer with
    /// `.COUNT_FIELD = N` (`N >= 2`) spawns `.CALLBACK_FIELD` as a concurrent
    /// multi-instance worker.
    DescriptorWorkers {
        struct_type: String,
        count_field: String,
        callback_field: String,
    },
    /// `quant #parallel descriptor_concurrent STRUCT_TYPE, CALLBACK_FIELD;` —
    /// declares that a static `struct STRUCT_TYPE` initializer registers
    /// `.CALLBACK_FIELD` as a concurrently invoked pipeline/worker callback.
    DescriptorConcurrent {
        struct_type: String,
        callback_field: String,
    },
    /// `quant #parallel descriptor_flagged_worker STRUCT_TYPE, FLAGS_FIELD, FLAG_NAME, CALLBACK_FIELD;` —
    /// declares that a static `struct STRUCT_TYPE` initializer whose `.FLAGS_FIELD`
    /// expression includes `FLAG_NAME` runs `.CALLBACK_FIELD` on a dedicated worker thread.
    DescriptorFlaggedWorker {
        struct_type: String,
        flags_field: String,
        flag_name: String,
        callback_field: String,
    },
    /// `quant #parallel signal_register #SIG, #HANDLER;` — registers `#HANDLER`
    /// as an asynchronous POSIX signal handler for `#SIG`.
    SignalRegister {
        sig_param: String,
        sig_index: usize,
        handler_param: String,
        handler_index: usize,
    },
    /// `quant #parallel async_signal_unsafe;` — function acquires non-reentrant
    /// locks or global state and must not be reached from a signal handler.
    AsyncSignalUnsafe,
    /// `quant #parallel async_signal_safe;` — function is POSIX async-signal-safe.
    AsyncSignalSafe,
    /// `quant #parallel single_threaded;` — function is contracted to run only
    /// in a single-threaded / pre-worker environment.
    SingleThreaded,
    /// `quant #parallel multi_threaded;` — function is contracted to run
    /// concurrently in a multi-threaded environment.
    MultiThreaded,
    /// `quant #parallel join #TID;`
    Join { param: String, param_index: usize },
    /// `quant #parallel lock #LOCK;`
    Lock { param: String, param_index: usize },
    /// `quant #parallel unlock #LOCK;`
    Unlock { param: String, param_index: usize },
    /// `quant #parallel static_mutex #ID;` — returns a canonical static mutex
    /// handle uniquely identified by compile-time constant `#ID`.
    StaticMutex { param: String, param_index: usize },
    /// `quant #parallel guarded_by #ARG.FIELD, #LOCK_ARG.LOCK_FIELD;`
    GuardedBy {
        param: String,
        param_index: usize,
        field: String,
        lock_param: String,
        lock_param_index: usize,
        lock_field: String,
    },
    /// `quant #parallel immutable #ARG.FIELD;`
    Immutable {
        param: String,
        param_index: usize,
        field: String,
    },
    /// `quant #parallel immutable_member [PARENT.]FIELD;` — declares a struct
    /// member (optionally qualified by its immediate parent member name, e.g.
    /// `ins.log_level`) as read-only after parallel publication.
    ImmutableMember {
        parent: Option<String>,
        field: String,
    },
    /// `quant #parallel parallel_initialized [PARENT.]FIELD by INIT_FN;` —
    /// declares a per-object member initialized once in `INIT_FN` before
    /// concurrent request/task dispatch and read-only everywhere else.
    ParallelInitialized {
        parent: Option<String>,
        field: String,
        init_fn: String,
    },
    /// `quant #parallel read_only #PARAM;` — callee reads through `#PARAM`
    /// without mutating the pointee.
    ReadOnly { param: String, param_index: usize },
    /// `quant #parallel thread_confined #ARG;`
    ThreadConfined { param: String, param_index: usize },
    /// `quant #parallel channel_send #CH;` — directional happens-before send
    /// on channel/pipe `#CH` (orders prior writes before post-receive accesses).
    ChannelSend { param: String, param_index: usize },
    /// `quant #parallel channel_recv #CH;` — directional happens-before receive
    /// on channel/pipe `#CH`.
    ChannelRecv { param: String, param_index: usize },
    /// `quant #parallel channel_create #R, #W;` or
    /// `quant #parallel channel_create #R, #W, #EV;` — binds read/write/event
    /// handles into one canonical channel identity.
    ChannelCreate {
        r_param: String,
        r_index: usize,
        w_param: String,
        w_index: usize,
        #[serde(default)]
        event_param: Option<String>,
        #[serde(default)]
        event_index: Option<usize>,
    },
    /// `quant #parallel event_wait #LOOP;` — waits on event loop `#LOOP`.
    EventWait { param: String, param_index: usize },
}

/// Validated parallel-race contract for one `extern fn`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParallelFunctionContract {
    pub function: String,
    pub source_file: String,
    pub params: Vec<String>,
    pub clauses: Vec<ParallelClause>,
}

/// A `[[quant #platform ...]]`-scoped `quant #parallel` declaration held apart
/// from the default table until [`ParallelContractTable::specialize_for_target`]
/// selects a target (card **BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE**).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformScopedParallelContract {
    pub scope: PlatformScope,
    pub contract: ParallelFunctionContract,
}

/// Collection of validated parallel-race contracts keyed by C function name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParallelContractTable {
    pub functions: BTreeMap<String, ParallelFunctionContract>,
    /// Platform-scoped declarations (`[[quant #platform ...]]`), never in
    /// force until [`Self::specialize_for_target`] selects a matching target.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platform_functions: BTreeMap<String, Vec<PlatformScopedParallelContract>>,
    /// The target triple active on a target-specialized clone, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_target: Option<String>,
    /// True when any loaded contract file carried `#import std.contract.parallel;`.
    #[serde(default)]
    pub enabled_by_import: bool,
}

impl ParallelContractTable {
    /// Sentinel target triple representing an unknown target, under which no
    /// function with a `[[quant #platform ...]]` declaration has a contract.
    pub const UNKNOWN_TARGET: &'static str = ResourceContracts::UNKNOWN_TARGET;

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    /// Every platform-scoped declaration, keyed by function name.
    #[must_use]
    pub fn platform_functions(&self) -> &BTreeMap<String, Vec<PlatformScopedParallelContract>> {
        &self.platform_functions
    }

    /// The target triple active on a target-specialized clone, if any.
    #[must_use]
    pub fn active_target(&self) -> Option<&str> {
        self.active_target.as_deref()
    }

    /// Produce a target-specialized table for `triple` with the same
    /// fail-closed rule as [`ResourceContracts::specialize_for_target`]
    /// (card **BOUNDS-VIEW-IGNORES-PLATFORM-SCOPE**).
    #[must_use]
    pub fn specialize_for_target(&self, triple: &str) -> Self {
        let mut copy = self.clone();
        if self.active_target.as_deref() == Some(triple) {
            return copy;
        }
        copy.active_target = Some(triple.to_owned());
        let decidable = self.active_target.is_none() && triple != Self::UNKNOWN_TARGET;
        for (name, variants) in &self.platform_functions {
            let matching: Vec<&PlatformScopedParallelContract> = variants
                .iter()
                .filter(|variant| variant.scope.matches_target_triple(triple))
                .collect();
            match matching.as_slice() {
                [only] if decidable => {
                    copy.functions.insert(name.clone(), only.contract.clone());
                }
                [] if decidable => {}
                // Fail-closed: no single declaration is known to apply.
                _ => {
                    copy.functions.remove(name);
                }
            }
        }
        copy
    }

    /// Merge another validated table into `self`, refusing conflicting
    /// duplicate declarations or overlapping platform scopes fail-closed.
    pub fn extend(&mut self, other: Self) -> Result<(), String> {
        if self.active_target != other.active_target {
            return Err(format!(
                "parallel-contract-target-mismatch: cannot merge tables specialized for {:?} and {:?}",
                self.active_target, other.active_target
            ));
        }
        self.enabled_by_import |= other.enabled_by_import;
        for (name, contract) in other.functions {
            if let Some(existing) = self.functions.get(&name)
                && existing.clauses != contract.clauses
            {
                return Err(format!(
                    "parallel-contract-conflict: `{name}` declared with different clauses in `{}` and `{}`",
                    existing.source_file, contract.source_file
                ));
            }
            self.functions.insert(name, contract);
        }
        for (name, variants) in other.platform_functions {
            let dst = self.platform_functions.entry(name.clone()).or_default();
            for variant in variants {
                if let Some(existing) = dst.iter().find(|e| e.scope.overlaps(&variant.scope)) {
                    if existing.scope.canonical() == variant.scope.canonical()
                        && existing.contract.clauses == variant.contract.clauses
                    {
                        continue;
                    }
                    return Err(format!(
                        "parallel-contract-conflict: `{name}` has overlapping `[[quant #platform ...]]` scopes `{}` ({}) and `{}` ({})",
                        existing.scope.label(),
                        existing.contract.source_file,
                        variant.scope.label(),
                        variant.contract.source_file
                    ));
                }
                dst.push(variant);
            }
        }
        Ok(())
    }

    /// Return all `descriptor_workers` rules `(struct_type, count_field, callback_field)`
    /// registered across loaded parallel providers.
    #[must_use]
    pub fn descriptor_workers_rules(&self) -> Vec<(&str, &str, &str)> {
        let mut out = Vec::new();
        for contract in self.functions.values() {
            for clause in &contract.clauses {
                if let ParallelClause::DescriptorWorkers {
                    struct_type,
                    count_field,
                    callback_field,
                } = clause
                {
                    out.push((
                        struct_type.as_str(),
                        count_field.as_str(),
                        callback_field.as_str(),
                    ));
                }
            }
        }
        out
    }

    /// Return all `descriptor_concurrent` rules `(struct_type, callback_field)`
    /// registered across loaded parallel providers.
    #[must_use]
    pub fn descriptor_concurrent_rules(&self) -> Vec<(&str, &str)> {
        let mut out = Vec::new();
        for contract in self.functions.values() {
            for clause in &contract.clauses {
                if let ParallelClause::DescriptorConcurrent {
                    struct_type,
                    callback_field,
                } = clause
                {
                    out.push((struct_type.as_str(), callback_field.as_str()));
                }
            }
        }
        out
    }

    /// Return all `descriptor_flagged_worker` rules
    /// `(struct_type, flags_field, flag_name, callback_field)` registered across
    /// loaded parallel providers.
    #[must_use]
    pub fn descriptor_flagged_worker_rules(&self) -> Vec<(&str, &str, &str, &str)> {
        let mut out = Vec::new();
        for contract in self.functions.values() {
            for clause in &contract.clauses {
                if let ParallelClause::DescriptorFlaggedWorker {
                    struct_type,
                    flags_field,
                    flag_name,
                    callback_field,
                } = clause
                {
                    out.push((
                        struct_type.as_str(),
                        flags_field.as_str(),
                        flag_name.as_str(),
                        callback_field.as_str(),
                    ));
                }
            }
        }
        out
    }

    /// Return the spawn role for `function`, if declared.
    #[must_use]
    pub fn spawn_of(&self, function: &str) -> Option<(usize, usize, Option<usize>)> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::Spawn {
                entry_index,
                arg_index,
                thread_id_index,
                ..
            } = c
            {
                Some((*entry_index, *arg_index, *thread_id_index))
            } else {
                None
            }
        })
    }

    /// Return the deferred worker-registration role
    /// `(entry_index, arg_index, return_tid_field)` for `function`, if declared.
    #[must_use]
    pub fn register_worker_of(&self, function: &str) -> Option<(usize, usize, Option<&str>)> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::RegisterWorker {
                entry_index,
                arg_index,
                return_tid_field,
                ..
            } = c
            {
                Some((*entry_index, *arg_index, return_tid_field.as_deref()))
            } else {
                None
            }
        })
    }

    /// Return true if `function` declares `quant #parallel start_worker #POOL;`.
    #[must_use]
    pub fn is_start_worker(&self, function: &str) -> bool {
        self.functions.get(function).is_some_and(|f| {
            f.clauses
                .iter()
                .any(|c| matches!(c, ParallelClause::StartWorker { .. }))
        })
    }

    /// Return `(field, func_index)` if `function` declares
    /// `quant #parallel callback_register FIELD, #FUNC;`.
    #[must_use]
    pub fn callback_register_of(&self, function: &str) -> Option<(&str, usize)> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::CallbackRegister {
                field, func_index, ..
            } = c
            {
                Some((field.as_str(), *func_index))
            } else {
                None
            }
        })
    }

    /// Return `(sig_index, handler_index)` if `function` declares
    /// `quant #parallel signal_register #SIG, #HANDLER;`.
    #[must_use]
    pub fn signal_register_of(&self, function: &str) -> Option<(usize, usize)> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::SignalRegister {
                sig_index,
                handler_index,
                ..
            } = c
            {
                Some((*sig_index, *handler_index))
            } else {
                None
            }
        })
    }

    /// Return true if `function` declares `quant #parallel async_signal_unsafe;`.
    #[must_use]
    pub fn is_async_signal_unsafe(&self, function: &str) -> bool {
        self.functions.get(function).is_some_and(|f| {
            f.clauses
                .iter()
                .any(|c| matches!(c, ParallelClause::AsyncSignalUnsafe))
        })
    }

    /// Return true if `function` declares `quant #parallel async_signal_safe;`.
    #[must_use]
    pub fn is_async_signal_safe(&self, function: &str) -> bool {
        self.functions.get(function).is_some_and(|f| {
            f.clauses
                .iter()
                .any(|c| matches!(c, ParallelClause::AsyncSignalSafe))
        })
    }

    /// Return true if `function` declares `quant #parallel single_threaded;`
    /// (and does not also declare `multi_threaded`).
    #[must_use]
    pub fn is_single_threaded(&self, function: &str) -> bool {
        self.functions.get(function).is_some_and(|f| {
            f.clauses
                .iter()
                .any(|c| matches!(c, ParallelClause::SingleThreaded))
                && !f
                    .clauses
                    .iter()
                    .any(|c| matches!(c, ParallelClause::MultiThreaded))
        })
    }

    /// Return true if `function` declares `quant #parallel multi_threaded;`.
    #[must_use]
    pub fn is_multi_threaded(&self, function: &str) -> bool {
        self.functions.get(function).is_some_and(|f| {
            f.clauses
                .iter()
                .any(|c| matches!(c, ParallelClause::MultiThreaded))
        })
    }

    /// Return the join thread-id parameter index for `function`, if declared.
    #[must_use]
    pub fn join_of(&self, function: &str) -> Option<usize> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::Join { param_index, .. } = c {
                Some(*param_index)
            } else {
                None
            }
        })
    }

    /// Return all `(parent_member, field)` pairs declared via `immutable_member`.
    #[must_use]
    pub fn immutable_members(&self) -> BTreeSet<(Option<String>, String)> {
        let mut out = BTreeSet::new();
        for contract in self.functions.values() {
            for clause in &contract.clauses {
                if let ParallelClause::ImmutableMember { parent, field } = clause {
                    out.insert((parent.clone(), field.clone()));
                }
            }
        }
        out
    }

    /// Return all `(parent_member, field, init_fn)` triples declared via
    /// `parallel_initialized`.
    #[must_use]
    pub fn parallel_initialized_members(&self) -> BTreeSet<(Option<String>, String, String)> {
        let mut out = BTreeSet::new();
        for contract in self.functions.values() {
            for clause in &contract.clauses {
                if let ParallelClause::ParallelInitialized {
                    parent,
                    field,
                    init_fn,
                } = clause
                {
                    out.insert((parent.clone(), field.clone(), init_fn.clone()));
                }
            }
        }
        out
    }

    /// Return `true` if `function` declares `quant #parallel read_only #PARAM;`
    /// at parameter index `arg_index`.
    #[must_use]
    pub fn is_read_only_param(&self, function: &str, arg_index: usize) -> bool {
        self.functions.get(function).is_some_and(|c| {
            c.clauses.iter().any(|cl| {
                matches!(
                    cl,
                    ParallelClause::ReadOnly { param_index, .. } if *param_index == arg_index
                )
            })
        })
    }

    /// Return the mutex parameter index for a declared `lock` function.
    #[must_use]
    pub fn lock_of(&self, function: &str) -> Option<usize> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::Lock { param_index, .. } = c {
                Some(*param_index)
            } else {
                None
            }
        })
    }

    /// Return the mutex parameter index for a declared `unlock` function.
    #[must_use]
    pub fn unlock_of(&self, function: &str) -> Option<usize> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::Unlock { param_index, .. } = c {
                Some(*param_index)
            } else {
                None
            }
        })
    }

    /// Return the static-mutex ID parameter index for a declared `static_mutex` allocator.
    #[must_use]
    pub fn static_mutex_of(&self, function: &str) -> Option<usize> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::StaticMutex { param_index, .. } = c {
                Some(*param_index)
            } else {
                None
            }
        })
    }

    /// Return the channel parameter index for a declared `channel_send` function.
    #[must_use]
    pub fn channel_send_of(&self, function: &str) -> Option<usize> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::ChannelSend { param_index, .. } = c {
                Some(*param_index)
            } else {
                None
            }
        })
    }

    /// Return the channel parameter index for a declared `channel_recv` function.
    #[must_use]
    pub fn channel_recv_of(&self, function: &str) -> Option<usize> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::ChannelRecv { param_index, .. } = c {
                Some(*param_index)
            } else {
                None
            }
        })
    }

    /// Return `(r_index, w_index, event_index)` for a declared `channel_create` function.
    #[must_use]
    pub fn channel_create_of(&self, function: &str) -> Option<(usize, usize, Option<usize>)> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::ChannelCreate {
                r_index,
                w_index,
                event_index,
                ..
            } = c
            {
                Some((*r_index, *w_index, *event_index))
            } else {
                None
            }
        })
    }

    /// Return the loop parameter index for a declared `event_wait` function.
    #[must_use]
    pub fn event_wait_of(&self, function: &str) -> Option<usize> {
        self.functions.get(function)?.clauses.iter().find_map(|c| {
            if let ParallelClause::EventWait { param_index, .. } = c {
                Some(*param_index)
            } else {
                None
            }
        })
    }
}

/// Load and validate all `parallel_contract_v1` declarations from a map of
/// `file_name -> .qv source`. Declarations without `requires parallel_contract_v1;`
/// and without `quant #parallel` clauses are skipped cleanly; any declaration
/// carrying `quant #parallel` without `requires parallel_contract_v1;` is
/// rejected fail-closed.
pub fn load_parallel_contracts(
    sources: &BTreeMap<String, String>,
) -> Result<ParallelContractTable, String> {
    let mut table = ParallelContractTable::default();

    for (file, source) in sources {
        crate::contract_inclusion::reject_unresolved_inclusion(file, source)?;
        // Fast skip for files that mention neither the selector, `#parallel`,
        // nor `#import std.contract.parallel;`.
        if !source.contains(PARALLEL_CONTRACT_V1_SELECTOR)
            && !source.contains("#parallel")
            && !source.contains(STD_CONTRACT_PARALLEL_IMPORT)
        {
            continue;
        }
        let program = parse_source_program(source)
            .map_err(|err| format!("{file}: failed to parse parallel contract: {err:?}"))?;

        let file_imports_parallel = program
            .imports()
            .iter()
            .any(|imp| imp.value == STD_CONTRACT_PARALLEL_IMPORT);
        table.enabled_by_import |= file_imports_parallel;

        for decl in &program.declarations {
            let func = &decl.value;
            if func.kind != DeclarationKind::ExternFunction {
                continue;
            }
            let Some(contract) = &func.function_contract else {
                continue;
            };
            let has_selector = contract.clauses.iter().any(|clause| {
                clause.value.kind == SourceContractClauseKind::Requires
                    && clause.value.expression_source.trim() == PARALLEL_CONTRACT_V1_SELECTOR
            });
            let has_resource_selector = contract.clauses.iter().any(|clause| {
                clause.value.kind == SourceContractClauseKind::Requires
                    && clause.value.expression_source.trim() == "resource_contract_v1"
            });
            let parallel_clauses: Vec<&str> = contract
                .clauses
                .iter()
                .filter(|clause| clause.value.kind == SourceContractClauseKind::QuantParallel)
                .map(|clause| clause.value.expression_source.as_str())
                .collect();

            if !has_selector && parallel_clauses.is_empty() {
                continue;
            }
            let signal_safety_only = !parallel_clauses.is_empty()
                && parallel_clauses.iter().all(|c| {
                    let t = c.trim();
                    if let Some(rest) = t.strip_prefix("#parallel").map(str::trim)
                        && let Some(inner) =
                            rest.strip_prefix('{').and_then(|s| s.strip_suffix('}'))
                    {
                        let items: Vec<&str> = inner
                            .split(';')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect();
                        !items.is_empty()
                            && items.iter().all(|item| {
                                matches!(*item, "async_signal_unsafe" | "async_signal_safe")
                            })
                    } else {
                        t == "#parallel async_signal_unsafe" || t == "#parallel async_signal_safe"
                    }
                });
            if !has_selector && !(has_resource_selector && signal_safety_only) {
                return Err(format!(
                    "{file}: `{}` uses `quant #parallel` without `requires {PARALLEL_CONTRACT_V1_SELECTOR};`",
                    func.name
                ));
            }
            if parallel_clauses.is_empty() {
                return Err(format!(
                    "{file}: `{}` declares `requires {PARALLEL_CONTRACT_V1_SELECTOR};` with no `quant #parallel` clauses",
                    func.name
                ));
            }

            let params: Vec<String> = func
                .parameters
                .iter()
                .map(|p| p.name.value.clone())
                .collect();
            let param_index = |name: &str| -> Result<usize, String> {
                params
                    .iter()
                    .position(|p| p == name)
                    .ok_or_else(|| {
                        format!(
                            "{file}: `{}` references unknown parameter `#{name}` in `quant #parallel` (parameters: {})",
                            func.name,
                            params.join(", ")
                        )
                    })
            };

            let mut parsed_clauses = Vec::with_capacity(parallel_clauses.len());
            let mut seen = BTreeSet::new();
            for raw in parallel_clauses {
                let items = parse_parallel_clause_or_block(raw, &param_index)
                    .map_err(|msg| format!("{file}: `{}`: {msg}", func.name))?;
                for parsed in items {
                    if !seen.insert(parsed.clone()) {
                        return Err(format!(
                            "{file}: `{}`: duplicate `quant #parallel` clause `{raw}`",
                            func.name
                        ));
                    }
                    parsed_clauses.push(parsed);
                }
            }

            let entry = ParallelFunctionContract {
                function: func.name.clone(),
                source_file: file.clone(),
                params,
                clauses: parsed_clauses,
            };
            let scope = platform_scope_of(func);
            let mut single = ParallelContractTable::default();
            if scope.is_unrestricted() {
                single.functions.insert(entry.function.clone(), entry);
            } else {
                single.platform_functions.insert(
                    entry.function.clone(),
                    vec![PlatformScopedParallelContract {
                        scope,
                        contract: entry,
                    }],
                );
            }
            table.extend(single)?;
        }
    }

    Ok(table)
}

fn strip_hash_ident(s: &str) -> Result<&str, String> {
    let trimmed = s.trim();
    let Some(ident) = trimmed.strip_prefix('#') else {
        return Err(format!("expected `#PARAM`, found `{trimmed}`"));
    };
    if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("invalid parameter identifier `{trimmed}`"));
    }
    Ok(ident)
}

fn parse_hash_member(s: &str) -> Result<(&str, &str), String> {
    let trimmed = s.trim();
    let Some((lhs, rhs)) = trimmed.split_once('.') else {
        return Err(format!("expected `#PARAM.FIELD`, found `{trimmed}`"));
    };
    let param = strip_hash_ident(lhs)?;
    let field = rhs.trim();
    if field.is_empty() || !field.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("invalid field identifier in `{trimmed}`"));
    }
    Ok((param, field))
}

fn parse_parallel_clause_or_block(
    raw: &str,
    param_index: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<Vec<ParallelClause>, String> {
    let rest = raw
        .trim()
        .strip_prefix("#parallel")
        .ok_or_else(|| format!("expected `#parallel ...`, found `{raw}`"))?
        .trim();
    if let Some(inner) = rest.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
        let mut out = Vec::new();
        for stmt in inner.split(';') {
            let trimmed = stmt.trim();
            if trimmed.is_empty() {
                continue;
            }
            let normalized = if trimmed.starts_with("#parallel") {
                trimmed.to_owned()
            } else {
                format!("#parallel {trimmed}")
            };
            out.push(parse_parallel_clause(&normalized, param_index)?);
        }
        if out.is_empty() {
            return Err("empty `quant #parallel { ... }` block".to_owned());
        }
        return Ok(out);
    }
    Ok(vec![parse_parallel_clause(raw, param_index)?])
}

fn parse_parallel_clause(
    raw: &str,
    param_index: &dyn Fn(&str) -> Result<usize, String>,
) -> Result<ParallelClause, String> {
    let rest = raw
        .trim()
        .strip_prefix("#parallel")
        .ok_or_else(|| format!("expected `#parallel ...`, found `{raw}`"))?
        .trim();

    if let Some(arg) = rest
        .strip_prefix("for")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::SharedRoot {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("thread_confined")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::ThreadConfined {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("join")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::Join {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("lock")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::Lock {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("unlock")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::Unlock {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("static_mutex")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::StaticMutex {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("channel_send")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::ChannelSend {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("channel_recv")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::ChannelRecv {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("channel_create")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let parts: Vec<&str> = arg.split(',').map(str::trim).collect();
        if parts.len() != 2 && parts.len() != 3 {
            return Err(format!(
                "expected `quant #parallel channel_create #R, #W [, #EV];`, found `{raw}`"
            ));
        }
        let r_param = strip_hash_ident(parts[0])?;
        let r_index = param_index(r_param)?;
        let w_param = strip_hash_ident(parts[1])?;
        let w_index = param_index(w_param)?;
        let (event_param, event_index) = if let Some(ev_raw) = parts.get(2) {
            let ev = strip_hash_ident(ev_raw)?;
            (Some(ev.to_owned()), Some(param_index(ev)?))
        } else {
            (None, None)
        };
        return Ok(ParallelClause::ChannelCreate {
            r_param: r_param.to_owned(),
            r_index,
            w_param: w_param.to_owned(),
            w_index,
            event_param,
            event_index,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("event_wait")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::EventWait {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("parallel_initialized")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let trimmed = arg.trim();
        let (target, init_fn) = trimmed.split_once(" by ").ok_or_else(|| {
            format!("expected `parallel_initialized [PARENT.]FIELD by INIT_FN`, found `{trimmed}`")
        })?;
        let target = target.trim();
        let init_fn = init_fn.trim();
        if !is_c_ident(init_fn) {
            return Err(format!(
                "expected `parallel_initialized [PARENT.]FIELD by INIT_FN`, found `{trimmed}`"
            ));
        }
        let (parent, field) = if let Some((p, f)) = target.split_once('.') {
            if !is_c_ident(p) || !is_c_ident(f) {
                return Err(format!(
                    "expected `parallel_initialized [PARENT.]FIELD by INIT_FN`, found `{trimmed}`"
                ));
            }
            (Some(p.to_owned()), f.to_owned())
        } else {
            if !is_c_ident(target) {
                return Err(format!(
                    "expected `parallel_initialized [PARENT.]FIELD by INIT_FN`, found `{trimmed}`"
                ));
            }
            (None, target.to_owned())
        };
        return Ok(ParallelClause::ParallelInitialized {
            parent,
            field,
            init_fn: init_fn.to_owned(),
        });
    }

    if let Some(arg) = rest
        .strip_prefix("read_only")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::ReadOnly {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("immutable_member")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let trimmed = arg.trim();
        let (parent, field) = if let Some((p, f)) = trimmed.split_once('.') {
            if !is_c_ident(p) || !is_c_ident(f) {
                return Err(format!(
                    "expected `immutable_member [PARENT.]FIELD`, found `{trimmed}`"
                ));
            }
            (Some(p.to_owned()), f.to_owned())
        } else {
            if !is_c_ident(trimmed) {
                return Err(format!(
                    "expected `immutable_member [PARENT.]FIELD`, found `{trimmed}`"
                ));
            }
            (None, trimmed.to_owned())
        };
        return Ok(ParallelClause::ImmutableMember { parent, field });
    }

    if let Some(arg) = rest
        .strip_prefix("immutable")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let (param, field) = parse_hash_member(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::Immutable {
            param: param.to_owned(),
            param_index: idx,
            field: field.to_owned(),
        });
    }

    if let Some(arg) = rest
        .strip_prefix("guarded_by")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((target, lock)) = arg.split_once(',') else {
            return Err(format!(
                "expected `quant #parallel guarded_by #ARG.FIELD, #ARG.LOCK;`, found `{raw}`"
            ));
        };
        let (param, field) = parse_hash_member(target)?;
        let (lock_param, lock_field) = parse_hash_member(lock)?;
        let idx = param_index(param)?;
        let lock_idx = param_index(lock_param)?;
        return Ok(ParallelClause::GuardedBy {
            param: param.to_owned(),
            param_index: idx,
            field: field.to_owned(),
            lock_param: lock_param.to_owned(),
            lock_param_index: lock_idx,
            lock_field: lock_field.to_owned(),
        });
    }

    if rest == "async_signal_unsafe" {
        return Ok(ParallelClause::AsyncSignalUnsafe);
    }

    if rest == "async_signal_safe" {
        return Ok(ParallelClause::AsyncSignalSafe);
    }

    if rest == "single_threaded" {
        return Ok(ParallelClause::SingleThreaded);
    }

    if rest == "multi_threaded" {
        return Ok(ParallelClause::MultiThreaded);
    }

    if let Some(arg) = rest
        .strip_prefix("descriptor_workers")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let parts: Vec<&str> = arg.split(',').map(str::trim).collect();
        if parts.len() != 3 || parts.iter().any(|p| !is_c_ident(p)) {
            return Err(format!(
                "expected `quant #parallel descriptor_workers STRUCT_TYPE, COUNT_FIELD, CALLBACK_FIELD;`, found `{raw}`"
            ));
        }
        return Ok(ParallelClause::DescriptorWorkers {
            struct_type: parts[0].to_owned(),
            count_field: parts[1].to_owned(),
            callback_field: parts[2].to_owned(),
        });
    }

    if let Some(arg) = rest
        .strip_prefix("descriptor_concurrent")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let parts: Vec<&str> = arg.split(',').map(str::trim).collect();
        if parts.len() != 2 || parts.iter().any(|p| !is_c_ident(p)) {
            return Err(format!(
                "expected `quant #parallel descriptor_concurrent STRUCT_TYPE, CALLBACK_FIELD;`, found `{raw}`"
            ));
        }
        return Ok(ParallelClause::DescriptorConcurrent {
            struct_type: parts[0].to_owned(),
            callback_field: parts[1].to_owned(),
        });
    }

    if let Some(arg) = rest
        .strip_prefix("descriptor_flagged_worker")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let parts: Vec<&str> = arg.split(',').map(str::trim).collect();
        if parts.len() != 4 || parts.iter().any(|p| !is_c_ident(p)) {
            return Err(format!(
                "expected `quant #parallel descriptor_flagged_worker STRUCT_TYPE, FLAGS_FIELD, FLAG_NAME, CALLBACK_FIELD;`, found `{raw}`"
            ));
        }
        return Ok(ParallelClause::DescriptorFlaggedWorker {
            struct_type: parts[0].to_owned(),
            flags_field: parts[1].to_owned(),
            flag_name: parts[2].to_owned(),
            callback_field: parts[3].to_owned(),
        });
    }

    if let Some(arg) = rest
        .strip_prefix("signal_register")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((sig_raw, handler_raw)) = arg.split_once(',') else {
            return Err(format!(
                "expected `quant #parallel signal_register #SIG, #HANDLER;`, found `{raw}`"
            ));
        };
        let sig_param = strip_hash_ident(sig_raw)?;
        let sig_index = param_index(sig_param)?;
        let handler_param = strip_hash_ident(handler_raw)?;
        let handler_index = param_index(handler_param)?;
        return Ok(ParallelClause::SignalRegister {
            sig_param: sig_param.to_owned(),
            sig_index,
            handler_param: handler_param.to_owned(),
            handler_index,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("callback_register")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let Some((field_raw, func_raw)) = arg.split_once(',') else {
            return Err(format!(
                "expected `quant #parallel callback_register FIELD, #FUNC;`, found `{raw}`"
            ));
        };
        let field = field_raw.trim();
        if field.is_empty() || !field.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("invalid callback field `{field}` in `{raw}`"));
        }
        let func_param = strip_hash_ident(func_raw)?;
        let func_index = param_index(func_param)?;
        return Ok(ParallelClause::CallbackRegister {
            field: field.to_owned(),
            func_param: func_param.to_owned(),
            func_index,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("start_worker")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let param = strip_hash_ident(arg)?;
        let idx = param_index(param)?;
        return Ok(ParallelClause::StartWorker {
            param: param.to_owned(),
            param_index: idx,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("register_worker")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let (call_part, tid_part) = match arg.split_once("->") {
            Some((lhs, rhs)) => (lhs.trim(), Some(rhs.trim())),
            None => (arg.trim(), None),
        };
        let Some((entry_raw, inside)) = call_part.split_once('(') else {
            return Err(format!(
                "expected `quant #parallel register_worker #ENTRY(#ARG) [-> #ret.FIELD];`, found `{raw}`"
            ));
        };
        let Some(arg_raw) = inside.strip_suffix(')') else {
            return Err(format!(
                "expected closing `)` in `quant #parallel register_worker`, found `{raw}`"
            ));
        };
        let entry_param = strip_hash_ident(entry_raw)?;
        let arg_param = strip_hash_ident(arg_raw)?;
        let entry_index = param_index(entry_param)?;
        let arg_index = param_index(arg_param)?;
        let return_tid_field = match tid_part {
            Some(tid_spec) => {
                let (ret_root, field) = parse_hash_member(tid_spec)?;
                if ret_root != "ret" {
                    return Err(format!(
                        "expected `-> #ret.FIELD` in `quant #parallel register_worker`, found `-> {tid_spec}`"
                    ));
                }
                Some(field.to_owned())
            }
            None => None,
        };
        return Ok(ParallelClause::RegisterWorker {
            entry_param: entry_param.to_owned(),
            entry_index,
            arg_param: arg_param.to_owned(),
            arg_index,
            return_tid_field,
        });
    }

    if let Some(arg) = rest
        .strip_prefix("spawn")
        .filter(|r| r.starts_with(char::is_whitespace))
    {
        let (call_part, tid_part) = match arg.split_once("->") {
            Some((lhs, rhs)) => (lhs.trim(), Some(rhs.trim())),
            None => (arg.trim(), None),
        };
        let Some((entry_raw, inside)) = call_part.split_once('(') else {
            return Err(format!(
                "expected `quant #parallel spawn #ENTRY(#ARG) [-> #TID];`, found `{raw}`"
            ));
        };
        let Some(arg_raw) = inside.strip_suffix(')') else {
            return Err(format!(
                "expected closing `)` in `quant #parallel spawn`, found `{raw}`"
            ));
        };
        let entry_param = strip_hash_ident(entry_raw)?;
        let arg_param = strip_hash_ident(arg_raw)?;
        let entry_index = param_index(entry_param)?;
        let arg_index = param_index(arg_param)?;
        let (thread_id_param, thread_id_index) = match tid_part {
            Some(tid) => {
                let p = strip_hash_ident(tid)?;
                (Some(p.to_owned()), Some(param_index(p)?))
            }
            None => (None, None),
        };
        return Ok(ParallelClause::Spawn {
            entry_param: entry_param.to_owned(),
            entry_index,
            arg_param: arg_param.to_owned(),
            arg_index,
            thread_id_param,
            thread_id_index,
        });
    }

    Err(format!(
        "unknown `quant #parallel` form `{raw}` (expected `for`, `spawn`, `join`, `lock`, `unlock`, `guarded_by`, `immutable`, or `thread_confined`)"
    ))
}

fn is_c_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Metadata for a built-in registered `quirin-parallel-provider-*` crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParallelProviderEntry {
    pub short_name: &'static str,
    pub crate_name: &'static str,
    pub logical_path: &'static str,
    pub source: &'static str,
}

impl ParallelProviderEntry {
    /// This provider as a report names it.
    #[must_use]
    pub fn located(&self) -> LocatedProvider {
        LocatedProvider {
            path: self.logical_path.into(),
            version: None,
            origin: ProviderOrigin::BuiltIn,
        }
    }
}

const REGISTERED_PARALLEL_PROVIDERS: &[ParallelProviderEntry] = &[
    ParallelProviderEntry {
        short_name: "libc",
        crate_name: "quirin-parallel-provider-libc",
        logical_path: "providers/quirin-parallel-provider-libc/contracts/libc/pthread_parallel.qv",
        source: BUILTIN_PTHREAD_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "fluent-bit",
        crate_name: "quirin-parallel-provider-fluent-bit",
        logical_path: "providers/quirin-parallel-provider-fluent-bit/contracts/fluent_bit/worker_parallel.qv",
        source: BUILTIN_FLUENT_BIT_WORKER_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "windows",
        crate_name: "quirin-parallel-provider-windows",
        logical_path: "providers/quirin-parallel-provider-windows/contracts/windows/win32_parallel.qv",
        source: BUILTIN_WINDOWS_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/alloc_signal.qv",
        source: BUILTIN_CARES_ALLOC_SIGNAL_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/channel_callbacks.qv",
        source: BUILTIN_CARES_CHANNEL_CALLBACKS_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/channel_lifecycle_parallel.qv",
        source: BUILTIN_CARES_CHANNEL_LIFECYCLE_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/dns_record_signal.qv",
        source: BUILTIN_CARES_DNS_RECORD_SIGNAL_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/dsa_str_signal.qv",
        source: BUILTIN_CARES_DSA_STR_SIGNAL_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/event_backends.qv",
        source: BUILTIN_CARES_EVENT_BACKENDS_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/event_thread.qv",
        source: BUILTIN_CARES_EVENT_THREAD_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/hosts_sysconfig_parallel.qv",
        source: BUILTIN_CARES_HOSTS_SYSCONFIG_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/socket_hooks.qv",
        source: BUILTIN_CARES_SOCKET_HOOKS_QV,
    },
    ParallelProviderEntry {
        short_name: "cares",
        crate_name: "quirin-parallel-provider-cares",
        logical_path: "providers/quirin-parallel-provider-cares/contracts/cares/threads_locks.qv",
        source: BUILTIN_CARES_THREADS_LOCKS_QV,
    },
    ParallelProviderEntry {
        short_name: "flb-libco",
        crate_name: "quirin-parallel-provider-flb-libco",
        logical_path: "providers/quirin-parallel-provider-flb-libco/contracts/flb_libco/coro_parallel.qv",
        source: BUILTIN_FLB_LIBCO_CORO_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "nghttp2",
        crate_name: "quirin-parallel-provider-nghttp2",
        logical_path: "providers/quirin-parallel-provider-nghttp2/contracts/nghttp2/session_parallel.qv",
        source: BUILTIN_NGHTTP2_SESSION_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "zstd",
        crate_name: "quirin-parallel-provider-zstd",
        logical_path: "providers/quirin-parallel-provider-zstd/contracts/zstd/zstd_parallel.qv",
        source: BUILTIN_ZSTD_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "wamr",
        crate_name: "quirin-parallel-provider-wamr",
        logical_path: "providers/quirin-parallel-provider-wamr/contracts/wamr/wamr_parallel.qv",
        source: BUILTIN_WAMR_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "sqlite",
        crate_name: "quirin-parallel-provider-sqlite",
        logical_path: "providers/quirin-parallel-provider-sqlite/contracts/sqlite/sqlite_parallel.qv",
        source: BUILTIN_SQLITE_PARALLEL_QV,
    },
    ParallelProviderEntry {
        short_name: "luajit",
        crate_name: "quirin-parallel-provider-luajit",
        logical_path: "providers/quirin-parallel-provider-luajit/contracts/luajit/luajit_parallel.qv",
        source: BUILTIN_LUAJIT_PARALLEL_QV,
    },
];

/// Return all built-in registered `quirin-parallel-provider-*` entries.
#[must_use]
pub fn registered_parallel_providers() -> &'static [ParallelProviderEntry] {
    REGISTERED_PARALLEL_PROVIDERS
}

fn collect_qv_files_recursive(
    dir: &std::path::Path,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|err| {
        format!(
            "parallel-provider: failed to read `{}`: {err}",
            dir.display()
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("parallel-provider: dir entry error: {err}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_qv_files_recursive(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("qv") {
            let src = std::fs::read_to_string(&path).map_err(|err| {
                format!(
                    "parallel-provider: failed to read `{}`: {err}",
                    path.display()
                )
            })?;
            out.insert(path.display().to_string(), src);
        }
    }
    Ok(())
}

/// Load parallel contracts from the selected `quirin-parallel-provider-*`
/// entries. Each selector may be:
/// - a built-in short name (`"libc"`, `"fluent-bit"`, `"windows"`),
/// - a built-in crate name (`"quirin-parallel-provider-libc"`, ...), or
/// - a filesystem path to a user-authored `quirin-parallel-provider-*` crate
///   directory (loading all `contracts/**/*.qv` inside it, or `*.qv` directly).
///
/// A name that is not built in is looked for in the directories of
/// `QUIRIN_PARALLEL_PROVIDERS`, then in Cargo's registry cache.
///
/// Fails closed on unknown provider names or unreadable crate directories.
pub fn load_parallel_providers(selectors: &[String]) -> Result<ParallelContractTable, String> {
    load_parallel_providers_from(selectors, &parallel_provider_search()).map(|(table, _)| table)
}

/// Crate-name prefix of the parallel contract providers.
const PARALLEL_PROVIDER_PREFIX: &str = "quirin-parallel-provider-";

/// The places the running process looks for a named parallel provider. There
/// is no default local root, so the audited project supplies none.
#[must_use]
pub fn parallel_provider_search() -> ProviderSearch {
    ProviderSearch::from_process("QUIRIN_PARALLEL_PROVIDERS")
}

/// Refuse the bare parallel provider name `name` when it is both `directory`
/// and a built-in or other known provider.
///
/// # Errors
///
/// It is both; the message spells both.
pub fn refuse_two_parallel_meanings(
    search: &ProviderSearch,
    name: &str,
    directory: &std::path::Path,
) -> Result<(), String> {
    let builtin = REGISTERED_PARALLEL_PROVIDERS
        .iter()
        .find(|entry| entry.short_name == name || entry.crate_name == name);
    match builtin {
        Some(entry) if directory.is_dir() => {
            let other = if entry.short_name == name {
                entry.crate_name
            } else {
                entry.short_name
            };
            Err(two_meanings(name, directory, other))
        }
        Some(_) => Ok(()),
        None => search.refuse_two_meanings(PARALLEL_PROVIDER_PREFIX, name.as_ref(), directory),
    }
}

/// [`load_parallel_providers`] over an explicit `search`, with the providers
/// it loaded.
pub fn load_parallel_providers_from(
    selectors: &[String],
    search: &ProviderSearch,
) -> Result<(ParallelContractTable, Vec<LocatedProvider>), String> {
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let mut used = Vec::new();
    for sel in selectors {
        refuse_two_parallel_meanings(search, sel, sel.as_ref())
            .map_err(|error| format!("parallel-provider: {error}"))?;
        if let Some(entry) = REGISTERED_PARALLEL_PROVIDERS
            .iter()
            .find(|e| e.short_name == sel || e.crate_name == sel)
        {
            sources.insert(entry.logical_path.to_owned(), entry.source.to_owned());
            used.push(entry.located());
            continue;
        }
        if let Some(provider) = search
            .locate(PARALLEL_PROVIDER_PREFIX, sel.as_ref())
            .map_err(|error| format!("parallel-provider: {error}"))?
        {
            let dir = provider.path.clone();
            used.push(provider);
            let contracts_dir = dir.join("contracts");
            let scan_root = if contracts_dir.is_dir() {
                contracts_dir.as_path()
            } else {
                dir.as_path()
            };
            let before = sources.len();
            collect_qv_files_recursive(scan_root, &mut sources)?;
            if sources.len() == before {
                return Err(format!(
                    "parallel-provider: no `.qv` contract files found in `{}`",
                    scan_root.display()
                ));
            }
            continue;
        }
        let known: Vec<&str> = REGISTERED_PARALLEL_PROVIDERS
            .iter()
            .map(|e| e.short_name)
            .collect();
        return Err(format!(
            "unknown parallel provider `{sel}` (known built-ins: {}; or pass a provider crate directory)",
            known.join(", ")
        ));
    }
    Ok((load_parallel_contracts(&sources)?, used))
}

/// The providers [`builtin_parallel_contracts`] loads, as a report names them.
#[must_use]
pub fn builtin_parallel_providers() -> Vec<LocatedProvider> {
    REGISTERED_PARALLEL_PROVIDERS
        .iter()
        .map(ParallelProviderEntry::located)
        .collect()
}

/// Load all built-in registered `quirin-parallel-provider-*` contracts.
pub fn builtin_parallel_contracts() -> Result<ParallelContractTable, String> {
    let sources: BTreeMap<String, String> = REGISTERED_PARALLEL_PROVIDERS
        .iter()
        .map(|e| (e.logical_path.to_owned(), e.source.to_owned()))
        .collect();
    load_parallel_contracts(&sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_parallel_clause_forms() {
        let src = r#"
module contract;

extern fn pthread_create(tid: ptr<mut, u8>, attr: ptr<const, u8>, start: fnptr, arg: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel spawn #start(#arg) -> #tid;
    quant #parallel for #arg;
};

extern fn pthread_join(tid: u64, retval: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel join #tid;
};

extern fn pthread_mutex_lock(m: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel lock #m;
};

extern fn pthread_mutex_unlock(m: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel unlock #m;
};

extern fn worker_entry(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
    quant #parallel immutable #ctx.config;
    quant #parallel thread_confined #ctx;
};
"#;
        let table = load_parallel_contracts(&BTreeMap::from([(
            "parallel.qv".to_owned(),
            src.to_owned(),
        )]))
        .expect("valid parallel contracts must parse");
        assert_eq!(table.spawn_of("pthread_create"), Some((2, 3, Some(0))));
        assert_eq!(table.join_of("pthread_join"), Some(0));
        assert_eq!(table.lock_of("pthread_mutex_lock"), Some(0));
        assert_eq!(table.unlock_of("pthread_mutex_unlock"), Some(0));
        assert_eq!(table.functions["worker_entry"].clauses.len(), 4);
    }

    #[test]
    fn rejects_unknown_parameter_fail_closed() {
        let src = r#"
module contract;
extern fn worker(ctx: ptr<mut, u8>) -> unit
contract {
    requires parallel_contract_v1;
    quant #parallel for #missing;
};
"#;
        let err = load_parallel_contracts(&BTreeMap::from([("bad.qv".to_owned(), src.to_owned())]))
            .unwrap_err();
        assert!(err.contains("unknown parameter `#missing`"), "{err}");
    }

    #[test]
    fn rejects_quant_parallel_without_selector_fail_closed() {
        let src = r#"
module contract;
extern fn worker(ctx: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    quant #parallel for #ctx;
};
"#;
        let err = load_parallel_contracts(&BTreeMap::from([("bad.qv".to_owned(), src.to_owned())]))
            .unwrap_err();
        assert!(err.contains("parallel_contract_v1"), "{err}");
    }

    #[test]
    fn builtin_pthread_and_fluent_bit_parallel_contracts_parse_cleanly() {
        let table = builtin_parallel_contracts().expect("builtin parallel contracts must parse");
        assert!(table.enabled_by_import);
        assert_eq!(table.spawn_of("pthread_create"), Some((2, 3, Some(0))));
        assert_eq!(table.join_of("pthread_join"), Some(0));
        assert_eq!(table.lock_of("pthread_mutex_lock"), Some(0));
        assert_eq!(table.unlock_of("pthread_mutex_unlock"), Some(0));
        assert_eq!(table.spawn_of("flb_worker_create"), Some((0, 1, Some(2))));
        assert_eq!(
            table.register_worker_of("flb_tp_thread_create"),
            Some((1, 2, Some("tid")))
        );
        assert!(table.is_start_worker("flb_tp_thread_start"));
        assert!(table.is_start_worker("flb_tp_thread_start_all"));
        assert_eq!(
            table.callback_register_of("mk_sched_worker_cb_add"),
            Some(("cb_func", 1))
        );
        assert_eq!(
            table.callback_register_of("mk_worker_callback"),
            Some(("cb_func", 1))
        );
        assert_eq!(
            table.spawn_of("mk_utils_worker_spawn"),
            Some((0, 1, Some(2)))
        );
        assert_eq!(table.lock_of("flb_lock_acquire"), Some(0));
        assert_eq!(table.unlock_of("flb_lock_release"), Some(0));
    }

    #[test]
    fn loads_selected_providers_and_parses_custom_descriptor_rules() {
        let libc_only = load_parallel_providers(&["libc".to_owned()]).unwrap();
        assert!(libc_only.functions.contains_key("pthread_create"));
        assert!(!libc_only.functions.contains_key("flb_worker_create"));
        assert!(libc_only.descriptor_workers_rules().is_empty());

        let with_fb =
            load_parallel_providers(&["libc".to_owned(), "fluent-bit".to_owned()]).unwrap();
        assert!(with_fb.descriptor_workers_rules().contains(&(
            "flb_output_plugin",
            "workers",
            "cb_flush"
        )));
        assert!(with_fb.descriptor_flagged_worker_rules().contains(&(
            "flb_input_plugin",
            "flags",
            "FLB_INPUT_THREADED",
            "cb_collect"
        )));

        let err = load_parallel_providers(&["nonexistent-provider".to_owned()]).unwrap_err();
        assert!(err.contains("unknown parallel provider"));
    }

    #[test]
    fn a_cached_parallel_provider_is_loaded_only_by_name() {
        let cache =
            std::env::temp_dir().join(format!("qcore-parallel-search-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        let provider = cache
            .join("index")
            .join("quirin-parallel-provider-demo-1.0.0");
        std::fs::create_dir_all(&provider).unwrap();
        std::fs::write(
            provider.join("demo.qv"),
            "module contract;\nextern fn demo_lock(m: ptr<mut, u8>) -> i32\ncontract {\n    requires parallel_contract_v1;\n    quant #parallel lock #m;\n};\n",
        )
        .unwrap();
        let search = ProviderSearch {
            registry_src: Some(cache.clone()),
            ..ProviderSearch::default()
        };
        let load = |name: &str| load_parallel_providers_from(&[name.to_owned()], &search);

        let (table, used) = load("libc").unwrap();
        assert!(!table.functions.contains_key("demo_lock"));
        assert_eq!(used[0].origin, ProviderOrigin::BuiltIn);
        let (table, used) = load("demo").unwrap();
        assert!(table.functions.contains_key("demo_lock"));
        assert_eq!(used[0].origin, ProviderOrigin::Registry);
        assert_eq!(used[0].version.as_deref(), Some("1.0.0"));
        assert!(load("absent").is_err());
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn parses_channel_and_event_wait_clauses_and_rejects_unknown_params() {
        let src = r#"
module contract;

extern fn my_ch_create(evl: ptr<mut, u8>, r_fd: ptr<mut, i32>, w_fd: ptr<mut, i32>, ev: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel channel_create #r_fd, #w_fd, #ev;
};

extern fn my_ch_send(fd: i32, buf: ptr<const, u8>, len: usize) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel channel_send #fd;
};

extern fn my_ch_recv(fd: i32, buf: ptr<mut, u8>, len: usize) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel channel_recv #fd;
};

extern fn my_ev_wait(evl: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel event_wait #evl;
};
"#;
        let table = load_parallel_contracts(&BTreeMap::from([("ch.qv".into(), src.into())]))
            .expect("channel parallel contracts must parse");
        assert_eq!(
            table.channel_create_of("my_ch_create"),
            Some((1, 2, Some(3)))
        );
        assert_eq!(table.channel_send_of("my_ch_send"), Some(0));
        assert_eq!(table.channel_recv_of("my_ch_recv"), Some(0));
        assert_eq!(table.event_wait_of("my_ev_wait"), Some(0));

        let bad_src = r#"
module contract;
extern fn bad_send(fd: i32) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel channel_send #missing;
};
"#;
        assert!(
            load_parallel_contracts(&BTreeMap::from([("bad.qv".into(), bad_src.into())])).is_err()
        );
    }
}
