// SPDX-License-Identifier: Apache-2.0

//! c-ares parallel-race provider (`ares_thread_*`, `ares_event_thread*`,
//! channel locks, async callbacks, and async-signal-safety rules).

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const CARES_ALLOC_SIGNAL_QV: &str = include_str!("../contracts/cares/alloc_signal.qv");
pub const CARES_CHANNEL_CALLBACKS_QV: &str =
    include_str!("../contracts/cares/channel_callbacks.qv");
pub const CARES_CHANNEL_LIFECYCLE_PARALLEL_QV: &str =
    include_str!("../contracts/cares/channel_lifecycle_parallel.qv");
pub const CARES_DNS_RECORD_SIGNAL_QV: &str =
    include_str!("../contracts/cares/dns_record_signal.qv");
pub const CARES_DSA_STR_SIGNAL_QV: &str = include_str!("../contracts/cares/dsa_str_signal.qv");
pub const CARES_EVENT_BACKENDS_QV: &str = include_str!("../contracts/cares/event_backends.qv");
pub const CARES_EVENT_THREAD_QV: &str = include_str!("../contracts/cares/event_thread.qv");
pub const CARES_HOSTS_SYSCONFIG_PARALLEL_QV: &str =
    include_str!("../contracts/cares/hosts_sysconfig_parallel.qv");
pub const CARES_SOCKET_HOOKS_QV: &str = include_str!("../contracts/cares/socket_hooks.qv");
pub const CARES_THREADS_LOCKS_QV: &str = include_str!("../contracts/cares/threads_locks.qv");

pub const MODULES: &[ParallelContractModule] = &[
    ParallelContractModule {
        logical_path: "parallel/cares/alloc_signal.qv",
        source: CARES_ALLOC_SIGNAL_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/channel_callbacks.qv",
        source: CARES_CHANNEL_CALLBACKS_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/channel_lifecycle_parallel.qv",
        source: CARES_CHANNEL_LIFECYCLE_PARALLEL_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/dns_record_signal.qv",
        source: CARES_DNS_RECORD_SIGNAL_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/dsa_str_signal.qv",
        source: CARES_DSA_STR_SIGNAL_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/event_backends.qv",
        source: CARES_EVENT_BACKENDS_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/event_thread.qv",
        source: CARES_EVENT_THREAD_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/hosts_sysconfig_parallel.qv",
        source: CARES_HOSTS_SYSCONFIG_PARALLEL_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/socket_hooks.qv",
        source: CARES_SOCKET_HOOKS_QV,
    },
    ParallelContractModule {
        logical_path: "parallel/cares/threads_locks.qv",
        source: CARES_THREADS_LOCKS_QV,
    },
];

#[derive(Clone, Copy, Debug, Default)]
pub struct CaresParallelProvider;

impl ParallelProviderPlugin for CaresParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-cares",
            namespace: "cares",
            platform: ParallelTargetPlatform::CrossPlatform,
            description: "c-ares event-thread, lock, callback, and signal-safety parallel contracts",
        }
    }

    fn modules(&self) -> &'static [ParallelContractModule] {
        MODULES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_cares_parallel_modules() {
        let p = CaresParallelProvider;
        assert_eq!(p.descriptor().crate_name, "quirin-parallel-provider-cares");
        assert_eq!(p.modules().len(), 10);
        for m in p.modules() {
            assert!(
                m.source.contains("requires parallel_contract_v1;"),
                "missing parallel_contract_v1 in {}",
                m.logical_path
            );
        }
    }
}
