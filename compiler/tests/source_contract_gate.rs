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

//! Card `CONF-Q020-Q021-SPLIT`: an inline `contract { … }` block on a source
//! function refuses at `Q021` on every route, the empty block included.
//!
//! The probe: an admitted module of each route, with a block inserted on one
//! of its source functions. At base `243d6bb1b` (the card report's table) the
//! outcome split by route: the sequential route and `source.scalar-calls.v1`
//! admitted `contract { }` and refused clauses at `Q021`; the scoped-task
//! routes refused every block at `Q020`; `source.resource-calls.v1` refused
//! `contract { }` at `Q020` and clauses at `Q021`; the flat-epoch profile
//! refused at `Q600`; `source.quant-variant.v1` failed to parse the header
//! (`Q020`); and `source.ffi.v1`, `source.bitfield-concurrency.v1`,
//! `source.socket.v1`, `source.event.v1`, `source.string.v1`, `source.rc.v1`,
//! `source.buffer.v1`, `source.http.v1` and `source.std-io.v1` admitted both
//! forms unread. Every row now refuses both forms at `Q021`, with the same
//! messages, and every control is admitted on its route as before.
use std::collections::BTreeMap;
use std::path::Path;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files, compile_files_for_target,
};
use qcore_frontend::source_contract_gate::{CLAUSE_MESSAGE, EMPTY_BLOCK_MESSAGE};

fn repository() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
}

fn host_target() -> RecordedTarget {
    let (compiler, triple) =
        qcore_c_gateway::ffi_layout::running_compiler().expect("Clang is required for the FFI row");
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple,
        compiler,
    }
}

/// Insert `block` between the header of `fn NAME` and its body.
fn with_contract(source: &str, name: &str, block: &str) -> String {
    let head = format!("fn {name}(");
    let start = source
        .match_indices(&head)
        .map(|(i, _)| i)
        .find(|&i| i == 0 || !source[..i].ends_with("extern "))
        .unwrap_or_else(|| panic!("no `{head}`"));
    let bytes = source.as_bytes();
    let mut i = start + head.len();
    loop {
        if bytes[i] == b'{' {
            if source[..i].trim_end().ends_with("effects") {
                while bytes[i] != b'}' {
                    i += 1;
                }
            } else {
                break;
            }
        }
        i += 1;
    }
    format!("{}{block} {}", &source[..i], &source[i..])
}

/// `checked_mutex_guards.rs`'s admitted mutex module.
const GUARDED: &str = "#import std.concurrency; fn main() -> unit {\n\
     thread scope s {\n\
     let buf = protected 4;\n\
     let m = mutex guards buf;\n\
     with lock m as g { open g; write buf with g; close g; read buf with g; }\n\
     }\n\
     }\n";

/// `unread_record_declarations.rs`'s scoped-task module.
const TASKS_ONLY: &str = r#"#import std.concurrency;
concurrency checked;
fn worker(buffer: own<Buffer> use one) -> own<Buffer> { return move buffer; }
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let buffer = qcore_buffer_new(42)?;
    thread scope s {
        match spawn s worker(move buffer) {
            Result::Ok { value: handle } => {
                let returned = join move handle?;
                let value = qcore_buffer_read(returned);
                drop returned;
                return value;
            }
            Result::Err { error: failure } => {
                let value = qcore_buffer_read(buffer);
                drop buffer;
                return value;
            }
        }
    }
}
"#;

/// One probe row: a module, its contract selection, the source function the
/// block is written on, and the profile its control is admitted on.
struct Row {
    path: &'static str,
    inline: Option<&'static str>,
    contract: Option<&'static str>,
    function: &'static str,
    profile: SourceExecutionProfile,
}

const fn file(path: &'static str, profile: SourceExecutionProfile) -> Row {
    Row {
        path,
        inline: None,
        contract: None,
        function: "main",
        profile,
    }
}

impl Row {
    fn base(&self) -> String {
        let text = match self.inline {
            Some(text) => text.to_owned(),
            None => std::fs::read_to_string(repository().join(self.path)).unwrap(),
        };
        // The extern survey cell declares a record its route refuses
        // (`unread_record_declarations.rs`); the control drops it.
        text.lines()
            .filter(|line| !line.starts_with("type F "))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn compile(&self, source: String) -> Result<CompiledModule, Vec<FileDiagnostic>> {
        let extern_contracts = self.contract.map(|path| {
            BTreeMap::from([(
                path.to_owned(),
                std::fs::read_to_string(repository().join(path)).unwrap(),
            )])
        });
        compile_files_for_target(
            &[SourceFile::new(
                repository().join(self.path).display().to_string(),
                source,
            )],
            &CompileOptions {
                extern_contracts,
                ..CompileOptions::default()
            },
            Some(&host_target()),
        )
    }
}

fn rows() -> Vec<Row> {
    use SourceExecutionProfile as P;
    vec![
        Row {
            path: "compiler/tests/fixtures/quant_variant/delayed.qr",
            inline: None,
            contract: Some("compiler/tests/fixtures/quant_variant/take.qv"),
            function: "run",
            profile: P::QuantVariantV1,
        },
        file(
            "compiler/tests/fixtures/usable_records/survey/ffi_construct.qr",
            P::FfiV1,
        ),
        file(
            "compiler/tests/fixtures/bitfield_concurrency/addressable.qr",
            P::BitfieldConcurrencyV1,
        ),
        file(
            "compiler/tests/fixtures/ct/CT35/case.qr",
            P::FlatEpochBoundV1,
        ),
        Row {
            path: "guarded.qr",
            inline: Some(GUARDED),
            contract: None,
            function: "main",
            profile: P::CheckedMutexGuardsV1,
        },
        file("examples/threads/two_workers.qr", P::ComposedStdIoTasksV1),
        Row {
            path: "tasks_only.qr",
            inline: Some(TASKS_ONLY),
            contract: None,
            function: "main",
            profile: P::ScopedOwnedTasksV1,
        },
        // V07's c05: the block on the spawned worker, not the entry.
        Row {
            path: "tasks_only.qr",
            inline: Some(TASKS_ONLY),
            contract: None,
            function: "worker",
            profile: P::ScopedOwnedTasksV1,
        },
        file(
            "examples/unsafe-linkage/unchecked_calls.qr",
            P::ComposedStdIoExternV1,
        ),
        Row {
            path: "compiler/tests/fixtures/usable_records/survey/extern_move.qr",
            inline: None,
            contract: Some("compiler/tests/fixtures/usable_records/survey/survey_scale.qv"),
            function: "main",
            profile: P::ExternCallsV1,
        },
        file("examples/events/socket_server.qr", P::StandardSocketV1),
        file("examples/events/self_pipe.qr", P::EventV1),
        file("examples/strings/computed_length.qr", P::StandardStringV1),
        file(
            "compiler/tests/fixtures/resource_helpers/round_trip.qr",
            P::ResourceCallsV1,
        ),
        file("examples/scalar/calls.qr", P::ScalarCallsV1),
        file("examples/rc/shared_counter.qr", P::StandardRcV1),
        file("examples/records/point.qr", P::StandardBufferV1),
        file("examples/http/exchange.qr", P::StandardHttpV1),
        file("examples/stdio/severities.qr", P::StandardIoV1),
        file("examples/cycle12.qr", P::SequentialCleanupV1),
    ]
}

const CLAUSES: &str = "contract { requires true; ensures normal true; }";

#[test]
fn every_route_refuses_every_source_contract_block_at_q021() {
    for row in rows() {
        let base = row.base();
        let control = row.compile(base.clone()).unwrap_or_else(|e| {
            panic!(
                "{} [{}]: the control is admitted: {e:?}",
                row.path, row.function
            )
        });
        assert_eq!(control.execution_profile, row.profile, "{}", row.path);
        let empty = row
            .compile(with_contract(&base, row.function, "contract { }"))
            .expect_err(row.path);
        assert_eq!(empty.len(), 1, "{} [{}]: {empty:?}", row.path, row.function);
        assert_eq!(empty[0].code, "Q021", "{}: {empty:?}", row.path);
        assert_eq!(empty[0].message, EMPTY_BLOCK_MESSAGE, "{}", row.path);
        let clauses = row
            .compile(with_contract(&base, row.function, CLAUSES))
            .expect_err(row.path);
        assert_eq!(
            clauses.len(),
            2,
            "{} [{}]: {clauses:?}",
            row.path,
            row.function
        );
        assert!(
            clauses
                .iter()
                .all(|d| d.code == "Q021" && d.message == CLAUSE_MESSAGE),
            "{}: {clauses:?}",
            row.path
        );
    }
}

/// The refusal names the block's own position: the clause for a clause, the
/// block for an empty block, in the file that spells it.
#[test]
fn the_refusal_points_at_the_block_in_its_own_file() {
    let errors = compile_files(
        &[
            SourceFile::new("main.qr", "fn main() -> i32 { return 0; }"),
            SourceFile::new("second.qr", "fn leaf() -> i32 contract { } { return 1; }"),
        ],
        &CompileOptions::default(),
    )
    .unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code, "Q021");
    assert_eq!(errors[0].location.path, "second.qr");
    assert_eq!(
        (errors[0].location.line, errors[0].location.column),
        (1, 18),
        "{errors:?}"
    );
}

/// An `extern fn`'s inline block is the extern routes' concern and keeps its
/// own code (`Q027` on `source.extern-call.v1`): the gate reads source
/// functions only.
#[test]
fn an_extern_declarations_block_keeps_its_own_code() {
    let row = Row {
        path: "compiler/tests/fixtures/usable_records/survey/extern_move.qr",
        inline: None,
        contract: Some("compiler/tests/fixtures/usable_records/survey/survey_scale.qv"),
        function: "main",
        profile: SourceExecutionProfile::ExternCallsV1,
    };
    let base = row.base();
    let marked = base.replacen(
        "factor: i32) -> i32;",
        "factor: i32) -> i32 contract { };",
        1,
    );
    assert_ne!(marked, base, "the probe spells an extern block");
    let errors = row.compile(marked).expect_err("an inline extern block");
    assert!(errors.iter().all(|d| d.code != "Q021"), "{errors:?}");
}
