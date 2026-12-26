// SPDX-License-Identifier: Apache-2.0

//! nghttp2 HTTP/2 callback registration and signal-safety parallel contracts.

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const MODULE_QV: &str = include_str!("../contracts/nghttp2/session_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/nghttp2/session_parallel.qv",
    source: MODULE_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct Nghttp2ParallelProvider;

impl ParallelProviderPlugin for Nghttp2ParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-nghttp2",
            namespace: "nghttp2",
            platform: ParallelTargetPlatform::CrossPlatform,
            description: "nghttp2 HTTP/2 callback registration and signal-safety parallel contracts",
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
        let p = Nghttp2ParallelProvider;
        assert_eq!(
            p.descriptor().crate_name,
            "quirin-parallel-provider-nghttp2"
        );
        assert_eq!(p.modules().len(), 1);
        assert!(
            p.modules()[0]
                .source
                .contains("requires parallel_contract_v1;")
        );
    }
}
