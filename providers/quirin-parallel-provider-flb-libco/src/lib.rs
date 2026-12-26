// SPDX-License-Identifier: Apache-2.0

//! flb_libco per-CPU-architecture coroutine switching and signal-safety parallel contracts.

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const MODULE_QV: &str = include_str!("../contracts/flb_libco/coro_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/flb_libco/coro_parallel.qv",
    source: MODULE_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct FlbLibcoParallelProvider;

impl ParallelProviderPlugin for FlbLibcoParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-flb-libco",
            namespace: "flb_libco",
            platform: ParallelTargetPlatform::CrossPlatform,
            description: "flb_libco per-CPU-architecture coroutine switching and signal-safety parallel contracts",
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
    fn exposes_parallel_module() {
        let p = FlbLibcoParallelProvider;
        assert_eq!(
            p.descriptor().crate_name,
            "quirin-parallel-provider-flb-libco"
        );
        assert_eq!(p.modules().len(), 1);
        assert!(
            p.modules()[0]
                .source
                .contains("requires parallel_contract_v1;")
        );
    }
}
