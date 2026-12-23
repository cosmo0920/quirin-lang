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

//! Windows parallelism provider (`CreateThread`, `WaitForSingleObject`,
//! `EnterCriticalSection`/`LeaveCriticalSection`, `AcquireSRWLockExclusive`/
//! `ReleaseSRWLockExclusive`, and `SetConsoleCtrlHandler`).

use quirin_parallel_provider_plugin::{
    ParallelContractModule, ParallelProviderDescriptor, ParallelProviderPlugin,
    ParallelTargetPlatform,
};

pub const WIN32_PARALLEL_QV: &str = include_str!("../contracts/windows/win32_parallel.qv");

pub const MODULES: &[ParallelContractModule] = &[ParallelContractModule {
    logical_path: "parallel/windows/win32_parallel.qv",
    source: WIN32_PARALLEL_QV,
}];

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsParallelProvider;

impl ParallelProviderPlugin for WindowsParallelProvider {
    fn descriptor(&self) -> ParallelProviderDescriptor {
        ParallelProviderDescriptor {
            crate_name: "quirin-parallel-provider-windows",
            namespace: "windows",
            platform: ParallelTargetPlatform::Windows,
            description: "Windows Win32 thread, lock, and console-handler parallel contracts",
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
    fn exposes_win32_parallel_module() {
        let p = WindowsParallelProvider;
        assert_eq!(
            p.descriptor().crate_name,
            "quirin-parallel-provider-windows"
        );
        assert_eq!(p.descriptor().platform, ParallelTargetPlatform::Windows);
        assert!(
            p.contract_sources()
                .contains_key("parallel/windows/win32_parallel.qv")
        );
    }
}
