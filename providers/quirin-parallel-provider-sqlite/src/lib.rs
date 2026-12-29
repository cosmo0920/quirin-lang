// SPDX-License-Identifier: Apache-2.0

//! SQLite mutex parallel contracts.

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const MODULE_QV: &str = include_str!("../contracts/sqlite/sqlite_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/sqlite/sqlite_parallel.qv",
    source: MODULE_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct SqliteParallelProvider;

impl ParallelProviderPlugin for SqliteParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-sqlite",
            namespace: "sqlite",
            platform: ParallelTargetPlatform::CrossPlatform,
            description: "SQLite mutex parallel contracts",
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
        let p = SqliteParallelProvider;
        assert_eq!(p.descriptor().crate_name, "quirin-parallel-provider-sqlite");
        assert_eq!(p.modules().len(), 1);
        assert!(
            p.modules()[0]
                .source
                .contains("requires parallel_contract_v1;")
        );
    }
}
