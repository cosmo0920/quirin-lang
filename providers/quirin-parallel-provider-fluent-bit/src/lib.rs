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

//! Fluent Bit parallel-race provider (`flb_worker_create`, `flb_tp_thread_*`,
//! `flb_lock_*`, Monkey worker callbacks, and Fluent Bit signal-safety rules).

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const FLUENT_BIT_WORKER_PARALLEL_QV: &str =
    include_str!("../contracts/fluent_bit/worker_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/fluent_bit/worker_parallel.qv",
    source: FLUENT_BIT_WORKER_PARALLEL_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct FluentBitParallelProvider;

impl ParallelProviderPlugin for FluentBitParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-fluent-bit",
            namespace: "fluent_bit",
            platform: ParallelTargetPlatform::CrossPlatform,
            description: "Fluent Bit worker, thread-pool, lock, and callback parallel contracts",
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
    fn exposes_fluent_bit_parallel_module() {
        let p = FluentBitParallelProvider;
        assert_eq!(
            p.descriptor().crate_name,
            "quirin-parallel-provider-fluent-bit"
        );
        assert!(
            p.contract_sources()
                .contains_key("parallel/fluent_bit/worker_parallel.qv")
        );
    }
}
