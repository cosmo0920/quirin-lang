// SPDX-License-Identifier: Apache-2.0

//! LuaJIT single-threaded VM and signal-safety parallel contracts.

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const MODULE_QV: &str = include_str!("../contracts/luajit/luajit_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/luajit/luajit_parallel.qv",
    source: MODULE_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct LuajitParallelProvider;

impl ParallelProviderPlugin for LuajitParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-luajit",
            namespace: "luajit",
            platform: ParallelTargetPlatform::CrossPlatform,
            description: "LuaJIT single-threaded VM and signal-safety parallel contracts",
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
        let p = LuajitParallelProvider;
        assert_eq!(p.descriptor().crate_name, "quirin-parallel-provider-luajit");
        assert_eq!(p.modules().len(), 1);
        assert!(
            p.modules()[0]
                .source
                .contains("requires parallel_contract_v1;")
        );
    }
}
