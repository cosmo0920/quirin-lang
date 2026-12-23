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

//! POSIX libc parallel-race provider (`pthread_create`, `pthread_join`,
//! `pthread_mutex_lock`/`unlock`, `signal`/`sigaction`, and `signal-safety(7)`).

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const PTHREAD_PARALLEL_QV: &str = include_str!("../contracts/libc/pthread_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/libc/pthread_parallel.qv",
    source: PTHREAD_PARALLEL_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct LibcParallelProvider;

impl ParallelProviderPlugin for LibcParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-libc",
            namespace: "libc",
            platform: ParallelTargetPlatform::Posix,
            description: "POSIX pthread, mutex, and async-signal-safety parallel contracts",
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
    fn exposes_pthread_parallel_module() {
        let p = LibcParallelProvider;
        assert_eq!(p.descriptor().crate_name, "quirin-parallel-provider-libc");
        assert!(
            p.contract_sources()
                .contains_key("parallel/libc/pthread_parallel.qv")
        );
    }
}
