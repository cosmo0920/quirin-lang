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

//! Card `W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION`: a record type
//! declaration is read or refused on every route.
//!
//! The probe: an admitted module of each route above `source.buffer.v1`, with
//! an unused `type QprobeUnread { … }` appended (a scalar-only record and one
//! holding `bytes`). At base `482b74789` six routes admitted both unread —
//! `source.extern-call.v1`, `source.std-io-extern.v1`, the socket-and-event
//! `source.socket.v1` entry, `source.event.v1`, the bridge `source.string.v1`
//! entry and `source.resource-calls.v1`. Each now refuses at its own code
//! (`SourceRoute::records`). Every other route already read the declaration
//! (it parses and checks each one) or refused it, and keeps its outcome byte
//! for byte; every route below the buffer route is never reached by a record
//! module, because that route selects every module declaring one.
use std::collections::BTreeMap;
use std::path::Path;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};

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

/// `checked_mutex_guards.rs`'s admitted mutex module.
const GUARDED: &str = "#import std.concurrency; fn main() -> unit {\n\
     thread scope s {\n\
     let buf = protected 4;\n\
     let m = mutex guards buf;\n\
     with lock m as g { open g; write buf with g; close g; read buf with g; }\n\
     }\n\
     }\n";

/// `epoch_tasks_source.rs`'s composed module (`HEAD`, `PLAN`, `TASKS`).
const EPOCH_TASKS: &str = r#"#import std.concurrency;
concurrency checked;
fn worker(buffer: own<Buffer> use one) -> own<Buffer> { return move buffer; }
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch {
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope worker {
            move;
            peak 1024;
            effort 10;
            credit 4096 effort 100;
            retained 64;
            join(drop);
        }
    }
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
/// The same module without its epoch plan: the scoped-task route.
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

const SCALAR_RECORD: &str = "type QprobeUnread { tag: i32 }";
const BYTES_RECORD: &str = "type QprobeUnread { tag: i32, buf: bytes }";

/// One probe row: a module (a tracked file, or inline text), its contract
/// selection, and its profile with no record appended.
struct Row {
    path: &'static str,
    inline: Option<&'static str>,
    contract: Option<&'static str>,
    profile: SourceExecutionProfile,
}

const fn file(path: &'static str, profile: SourceExecutionProfile) -> Row {
    Row {
        path,
        inline: None,
        contract: None,
        profile,
    }
}

impl Row {
    fn base(&self) -> String {
        match self.inline {
            Some(text) => text.to_owned(),
            None => std::fs::read_to_string(repository().join(self.path)).unwrap(),
        }
    }

    fn compile(&self, record: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
        self.compile_on(&self.base(), record)
    }

    fn compile_on(&self, base: &str, record: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
        let source = format!("{}\n{record}\n", base.trim_end());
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

const EXTERN_MOVE: Row = Row {
    path: "compiler/tests/fixtures/usable_records/survey/extern_move.qr",
    inline: None,
    contract: Some("compiler/tests/fixtures/usable_records/survey/survey_scale.qv"),
    profile: SourceExecutionProfile::ExternCallsV1,
};

/// The six routes that admitted a record declaration unread, each with the
/// code it now refuses at.
fn refusing_rows() -> Vec<(Row, &'static str, &'static str)> {
    vec![
        (
            // The survey cell, with its own record removed (below).
            EXTERN_MOVE,
            "source.extern-call.v1",
            "Q026",
        ),
        (
            file(
                "examples/unsafe-linkage/unchecked_calls.qr",
                SourceExecutionProfile::ComposedStdIoExternV1,
            ),
            "source.std-io-extern.v1",
            "Q043",
        ),
        (
            file(
                "examples/events/socket_server.qr",
                SourceExecutionProfile::StandardSocketV1,
            ),
            "source.socket.v1",
            "Q080",
        ),
        (
            file(
                "examples/events/self_pipe.qr",
                SourceExecutionProfile::EventV1,
            ),
            "source.event.v1",
            "Q058",
        ),
        (
            file(
                "examples/strings/computed_length.qr",
                SourceExecutionProfile::StandardStringV1,
            ),
            "source.string.v1",
            "Q068",
        ),
        (
            file(
                "compiler/tests/fixtures/resource_helpers/round_trip.qr",
                SourceExecutionProfile::ResourceCallsV1,
            ),
            "source.resource-calls.v1",
            "Q020",
        ),
    ]
}

/// The survey cell without its record declaration: the extern module the
/// refusal rows append to.
fn extern_move_without_record() -> String {
    EXTERN_MOVE
        .base()
        .lines()
        .filter(|line| !line.starts_with("type F "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn each_route_that_read_no_record_refuses_one_at_its_own_code() {
    for (row, route, code) in refusing_rows() {
        let base = if row.path == EXTERN_MOVE.path {
            extern_move_without_record()
        } else {
            row.base()
        };
        let control = row
            .compile_on(&base, "")
            .unwrap_or_else(|e| panic!("{}: the control is admitted: {e:?}", row.path));
        assert_eq!(control.execution_profile, row.profile, "{}", row.path);
        for record in [SCALAR_RECORD, BYTES_RECORD] {
            let e = row
                .compile_on(&base, record)
                .expect_err(&format!("{} [{record}]", row.path));
            assert_eq!(e.len(), 1, "{e:?}");
            assert_eq!(e[0].code, code, "{} [{record}]: {e:?}", row.path);
            assert!(
                e[0].message
                    .contains(&format!("`{route}` models no record type"))
                    && e[0].message.contains("`QprobeUnread`")
                    && e[0]
                        .message
                        .contains("W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION"),
                "{e:?}"
            );
        }
    }
}

/// The survey cell that found the gap (`extern_move.qr`) is refused on the
/// extern route, naming its record `F`.
#[test]
fn the_survey_cell_is_refused_naming_its_record() {
    let e = EXTERN_MOVE.compile("").expect_err("extern_move.qr");
    assert_eq!(e.len(), 1, "{e:?}");
    assert_eq!(e[0].code, "Q026");
    assert!(
        e[0].message
            .contains("`source.extern-call.v1` models no record type; the record `F`"),
        "{e:?}"
    );
}

/// Two record declarations: one refusal each.
#[test]
fn every_unread_declaration_is_named() {
    let row = file(
        "examples/events/self_pipe.qr",
        SourceExecutionProfile::EventV1,
    );
    let e = row
        .compile("type QprobeA { tag: i32 }\ntype QprobeB { tag: u8 }")
        .expect_err("two records");
    assert_eq!(e.len(), 2, "{e:?}");
    assert!(e.iter().all(|d| d.code == "Q058"), "{e:?}");
    assert!(e[0].message.contains("`QprobeA`") && e[1].message.contains("`QprobeB`"));
}

/// The routes whose lowering reads every record declaration admit an unused
/// scalar record exactly as before, on the same profile.
#[test]
fn the_routes_that_read_records_are_unmoved() {
    for row in [
        file(
            "examples/threads/two_workers.qr",
            SourceExecutionProfile::ComposedStdIoTasksV1,
        ),
        Row {
            path: "tasks_only.qr",
            inline: Some(TASKS_ONLY),
            contract: None,
            profile: SourceExecutionProfile::ScopedOwnedTasksV1,
        },
        file(
            "examples/scalar/record_calls.qr",
            SourceExecutionProfile::ScalarCallsV1,
        ),
        file(
            "examples/scalar/calls.qr",
            SourceExecutionProfile::ScalarCallsV1,
        ),
        file(
            "examples/rc/shared_counter.qr",
            SourceExecutionProfile::StandardRcV1,
        ),
        file(
            "examples/records/point.qr",
            SourceExecutionProfile::StandardBufferV1,
        ),
        file(
            "examples/stdio/renderings.qr",
            SourceExecutionProfile::StandardBufferV1,
        ),
    ] {
        let module = row
            .compile(SCALAR_RECORD)
            .unwrap_or_else(|e| panic!("{}: {e:?}", row.path));
        assert_eq!(module.execution_profile, row.profile, "{}", row.path);
    }
}

/// The routes that refused a record declaration before this card keep that
/// refusal byte for byte: the post-lowering check reads admitted modules only.
#[test]
fn the_routes_that_refused_records_keep_their_refusal() {
    for (row, code, text) in [
        (
            Row {
                path: "compiler/tests/fixtures/quant_variant/delayed.qr",
                inline: None,
                contract: Some("compiler/tests/fixtures/quant_variant/take.qv"),
                profile: SourceExecutionProfile::QuantVariantV1,
            },
            "Q020",
            "unsupported declaration in quant variant library",
        ),
        (
            file(
                "compiler/tests/fixtures/usable_records/survey/ffi_construct.qr",
                SourceExecutionProfile::FfiV1,
            ),
            "Q026",
            "`QprobeUnread` is a declaration `source.ffi.v1` does not model",
        ),
        (
            file(
                "compiler/tests/fixtures/bitfield_concurrency/addressable.qr",
                SourceExecutionProfile::BitfieldConcurrencyV1,
            ),
            "Q600",
            "every record on source.bitfield-concurrency.v1 requires an explicit layout",
        ),
        (
            file(
                "compiler/tests/fixtures/ct/CT35/case.qr",
                SourceExecutionProfile::FlatEpochBoundV1,
            ),
            "Q600",
            "source.epoch.bound.v1 admits one entry function only; `QprobeUnread`",
        ),
        (
            Row {
                path: "guarded.qr",
                inline: Some(GUARDED),
                contract: None,
                profile: SourceExecutionProfile::CheckedMutexGuardsV1,
            },
            "Q600",
            "source.mutex.guard.v1 admits one entry function and payload-free error declarations only",
        ),
        (
            Row {
                path: "epoch_tasks.qr",
                inline: Some(EPOCH_TASKS),
                contract: None,
                profile: SourceExecutionProfile::ComposedEpochTasksV1,
            },
            "Q500",
            "a record type in a composed epoch module is not admitted",
        ),
    ] {
        let control = row
            .compile("")
            .unwrap_or_else(|e| panic!("{}: the control is admitted: {e:?}", row.path));
        assert_eq!(control.execution_profile, row.profile, "{}", row.path);
        let e = row.compile(SCALAR_RECORD).expect_err(row.path);
        assert_eq!(e[0].code, code, "{}: {e:?}", row.path);
        assert!(e[0].message.contains(text), "{}: {e:?}", row.path);
        assert!(
            !e.iter().any(|d| d
                .message
                .contains("W48-QR-EXTERN-ROUTE-UNREAD-RECORD-DECLARATION")),
            "{e:?}"
        );
    }
}
