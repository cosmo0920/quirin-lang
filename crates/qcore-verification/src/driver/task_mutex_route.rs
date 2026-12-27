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

//! `source.task-mutex.v1` (card `MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE`): the
//! task route's `own<Buffer>` shared with spawned workers under a checked
//! mutex, lowered by [`qcore_frontend::source_task_mutex`], published with one
//! rechecked certificate per CFG path and schedule, and rendered by
//! [`qcore_core::task_mutex_c_emit`].
use qcore_core::task_mutex_c_emit::emit_task_mutex_c11;
use qcore_core::task_mutex_interleaving::{InterleavingRefusal, emit_task_mutex_disciplined_c11};
use qcore_frontend::frontend::{ExecutableResultType, SourceModuleMode};
use qcore_frontend::source_task_mutex::{CheckedTaskMutexModule, lower_source_task_mutex};

use super::source_routes::RouteInput;
use super::{
    CheckedSourceModule, CompileOptions, CompiledModule, CustodyPayloadProfile, FileDiagnostic,
    SourceExecutionProfile, SourceFile, SourceResultProfile, compile_files, compile_mutex_source,
    map_diagnostic, plain_diagnostic, select_entry,
};

pub(super) fn compile_task_mutex_source(
    input: &RouteInput<'_>,
) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    // The selector found some function that lowers as an entry. A module with
    // no entry, or whose requested entry is another function, is outside this
    // route's shape: the mutex route answers it, as it did before this route.
    let outside = || {
        compile_mutex_source(
            input.parsed,
            input.typed,
            input.mode,
            input.options,
            input.ranges,
            input.target,
        )
    };
    if input.mode != SourceModuleMode::Executable {
        return outside();
    }
    let entry = select_entry(input.typed, input.options).map_err(|error| vec![error])?;
    let Ok(lowered) = lower_source_task_mutex(input.parsed, &entry) else {
        return outside();
    };
    let certificates = lowered
        .check()
        .map_err(|refusal| vec![map_diagnostic(refusal, input.ranges)])?;
    let checked = CheckedTaskMutexModule {
        lowered,
        certificates,
        concurrent: None,
    };
    // Nothing is published that was not rechecked from the same paths.
    checked.recheck().map_err(|error| {
        vec![plain_diagnostic(
            "Q600",
            format!("a task-mutex path certificate failed its recheck: {error:?}"),
        )]
    })?;
    if !cfg!(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows"
    )) {
        return Err(vec![plain_diagnostic(
            "Q500",
            "native task-mutex emission requires a Linux, macOS or Windows threads target",
        )]);
    }
    let refused = |detail: String| {
        vec![plain_diagnostic(
            "Q600",
            format!("the task-mutex backend refused this module: {detail}"),
        )]
    };
    let program = checked
        .program()
        .ok_or_else(|| refused("it has no normal path".to_owned()))?;
    let c_source = emit_task_mutex_c11(&program).map_err(|error| refused(format!("{error:?}")))?;
    let result = if checked.lowered.result.is_some() {
        ExecutableResultType::I32
    } else {
        ExecutableResultType::Unit
    };
    Ok(CompiledModule {
        source_bundle: None,
        extension_warnings: Vec::new(),
        execution_profile: SourceExecutionProfile::TaskMutexShareV1,
        declaration_count: input.typed.declarations.len(),
        mode: input.mode,
        result_profile: SourceResultProfile {
            scalar_results: std::collections::BTreeMap::from([(entry.clone(), result)]),
            owned_buffer_results: std::collections::BTreeSet::new(),
            custody_payloads: CustodyPayloadProfile::TypedTaskBuffers,
        },
        checked: CheckedSourceModule::TaskMutexShare(Box::new(checked)),
        entry: Some(entry),
        c_source: Some(c_source),
        source_map: Vec::new(),
        // This route's reference execution is
        // `task_mutex_c_emit::interpret_task_mutex` over the published paths;
        // this field models the sequential cleanup observation.
        reference_observation: None,
        extern_observation: None,
    })
}

impl CompiledModule {
    /// This module with the program whose tasks run together in place of the
    /// serial one, and its coverage published beside the certificates
    /// (`CheckedTaskMutexModule::concurrent`).
    ///
    /// Refused, with the reason, for a module of any other route and for one
    /// with a path that the task-mutex discipline
    /// ([`qcore_core::task_mutex_discipline`]) does not admit. A refusal
    /// returns no module, so no caller is left with the serial program it did
    /// not ask for.
    pub fn with_concurrent_tasks(mut self) -> Result<Self, Vec<FileDiagnostic>> {
        let refused = |detail: String| {
            vec![plain_diagnostic(
                "Q600",
                format!("the concurrent task program is refused: {detail}"),
            )]
        };
        let CheckedSourceModule::TaskMutexShare(checked) = &mut self.checked else {
            return Err(refused(format!(
                "only source.task-mutex.v1 has one, and this module is checked as {:?}",
                self.execution_profile
            )));
        };
        let program = checked
            .program()
            .ok_or_else(|| refused("the module has no normal path".to_owned()))?;
        let emission = emit_task_mutex_disciplined_c11(&program).map_err(|refusal| {
            refused(match refusal {
                InterleavingRefusal::Undisciplined { outcome, refusal } => {
                    format!("{outcome} breaks the task-mutex discipline ({refusal})")
                }
                other => format!("{other:?}"),
            })
        })?;
        checked.concurrent = Some(emission.coverage);
        self.c_source = Some(emission.c_source);
        Ok(self)
    }
}

/// [`super::compile_files`] with the concurrent task program selected; see
/// [`CompiledModule::with_concurrent_tasks`].
pub fn compile_files_with_concurrent_tasks(
    files: &[SourceFile],
    options: &CompileOptions,
) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files(files, options)?.with_concurrent_tasks()
}
