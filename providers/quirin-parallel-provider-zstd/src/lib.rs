// SPDX-License-Identifier: Apache-2.0

//! zstd thread-pool and signal-safety parallel contracts.

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const MODULE_QV: &str = include_str!("../contracts/zstd/zstd_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/zstd/zstd_parallel.qv",
    source: MODULE_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct ZstdParallelProvider;

impl ParallelProviderPlugin for ZstdParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-zstd",
            namespace: "zstd",
            platform: ParallelTargetPlatform::CrossPlatform,
            description: "zstd thread-pool and signal-safety parallel contracts",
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
        let p = ZstdParallelProvider;
        assert_eq!(p.descriptor().crate_name, "quirin-parallel-provider-zstd");
        assert_eq!(p.modules().len(), 1);
        assert!(
            p.modules()[0]
                .source
                .contains("requires parallel_contract_v1;")
        );
    }
}
