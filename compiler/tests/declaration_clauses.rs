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

//! Regression tests for conformance card
//! `SOURCE-DECLARATION-CLAUSES-WITHOUT-A-READER` (row R07):
//!
//! - `effects { ... }` rows with invalid or unknown tokens (`effects { 7 7 }`,
//!   `effects { banana }`, missing commas, trailing commas, duplicates,
//!   malformed `throws<...>`) are refused fail-closed on every compiler route.
//! - Unread `extern fn` `contract { ... }` clause expressions with stray or
//!   malformed tokens (`requires 7 size > 0;`, `ensures normal 7 live == 1;`,
//!   etc.) are refused fail-closed on routes that do not hand them to a loader.
//! - Valid effect declarations and valid extern contracts continue to compile
//!   cleanly, and routes that already validate `effects { ... }` retain their
//!   existing diagnostic codes.

use std::collections::BTreeMap;
use std::path::Path;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files, compile_files_for_target,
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

fn compile(source: &str) -> Result<(), Vec<String>> {
    let path = if source.trim_start().starts_with("module contract;") {
        "unit.qv"
    } else {
        "unit.qr"
    };
    compile_files(
        &[SourceFile {
            path: path.to_owned(),
            source: source.to_owned(),
        }],
        &CompileOptions::default(),
    )
    .map(|_| ())
    .map_err(|diags| {
        diags
            .into_iter()
            .map(|d| format!("{}: {}", d.code, d.message))
            .collect()
    })
}

/// Replaces `fn NAME`'s existing `effects { ... }` clause, or inserts one
/// immediately before its body `{`, with `effects { replacement }`.
fn with_effects(source: &str, name: &str, replacement: &str) -> String {
    let head = format!("fn {name}(");
    let start = source
        .match_indices(&head)
        .map(|(i, _)| i)
        .find(|&i| i == 0 || !source[..i].ends_with("extern "))
        .unwrap_or_else(|| panic!("no `{head}` in source"));
    let bytes = source.as_bytes();
    let mut i = start + head.len();
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let before = source[..i].trim_end();
            if let Some(prefix) = before.strip_suffix("effects") {
                let mut close = i + 1;
                while close < bytes.len() && bytes[close] != b'}' {
                    close += 1;
                }
                return format!(
                    "{prefix}effects {{ {replacement} }}{}",
                    &source[close + 1..]
                );
            }
            return format!(
                "{}effects {{ {replacement} }} {}",
                &source[..i],
                &source[i..]
            );
        }
        i += 1;
    }
    panic!("no body brace for `{head}`");
}

const GUARDED: &str = "#import std.concurrency; fn main() -> unit {\n\
     thread scope s {\n\
     let buf = protected 4;\n\
     let m = mutex guards buf;\n\
     with lock m as g { open g; write buf with g; close g; read buf with g; }\n\
     }\n\
     }\n";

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

struct RouteRow {
    path: &'static str,
    inline: Option<&'static str>,
    contract: Option<&'static str>,
    function: &'static str,
    profile: SourceExecutionProfile,
}

const fn file_row(path: &'static str, profile: SourceExecutionProfile) -> RouteRow {
    RouteRow {
        path,
        inline: None,
        contract: None,
        function: "main",
        profile,
    }
}

impl RouteRow {
    fn base(&self) -> String {
        let text = match self.inline {
            Some(text) => text.to_owned(),
            None => std::fs::read_to_string(repository().join(self.path)).unwrap(),
        };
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

fn route_rows() -> Vec<RouteRow> {
    use SourceExecutionProfile as P;
    vec![
        RouteRow {
            path: "compiler/tests/fixtures/quant_variant/delayed.qr",
            inline: None,
            contract: Some("compiler/tests/fixtures/quant_variant/take.qv"),
            function: "run",
            profile: P::QuantVariantV1,
        },
        file_row(
            "compiler/tests/fixtures/usable_records/survey/ffi_construct.qr",
            P::FfiV1,
        ),
        file_row(
            "compiler/tests/fixtures/bitfield_concurrency/addressable.qr",
            P::BitfieldConcurrencyV1,
        ),
        file_row(
            "compiler/tests/fixtures/ct/CT35/case.qr",
            P::FlatEpochBoundV1,
        ),
        RouteRow {
            path: "guarded.qr",
            inline: Some(GUARDED),
            contract: None,
            function: "main",
            profile: P::CheckedMutexGuardsV1,
        },
        file_row("examples/threads/two_workers.qr", P::ComposedStdIoTasksV1),
        RouteRow {
            path: "tasks_only.qr",
            inline: Some(TASKS_ONLY),
            contract: None,
            function: "main",
            profile: P::ScopedOwnedTasksV1,
        },
        RouteRow {
            path: "tasks_only.qr",
            inline: Some(TASKS_ONLY),
            contract: None,
            function: "worker",
            profile: P::ScopedOwnedTasksV1,
        },
        file_row(
            "examples/unsafe-linkage/unchecked_calls.qr",
            P::ComposedStdIoExternV1,
        ),
        RouteRow {
            path: "compiler/tests/fixtures/usable_records/survey/extern_move.qr",
            inline: None,
            contract: Some("compiler/tests/fixtures/usable_records/survey/survey_scale.qv"),
            function: "main",
            profile: P::ExternCallsV1,
        },
        file_row("examples/events/socket_server.qr", P::StandardSocketV1),
        file_row("examples/events/self_pipe.qr", P::EventV1),
        file_row("examples/strings/computed_length.qr", P::StandardStringV1),
        file_row(
            "compiler/tests/fixtures/resource_helpers/round_trip.qr",
            P::ResourceCallsV1,
        ),
        file_row("examples/scalar/calls.qr", P::ScalarCallsV1),
        file_row("examples/rc/shared_counter.qr", P::StandardRcV1),
        file_row("examples/records/point.qr", P::StandardBufferV1),
        file_row("examples/http/exchange.qr", P::StandardHttpV1),
        file_row("examples/stdio/severities.qr", P::StandardIoV1),
        file_row("examples/cycle12.qr", P::SequentialCleanupV1),
    ]
}

#[test]
fn sequential_route_refuses_invalid_and_unknown_effects() {
    for source in [
        "fn main() -> i32 effects { 7 7 } { return 0; }",
        "fn main() -> i32 effects { banana } { return 0; }",
        "fn main() -> i32 effects { alloc mut } { return 0; }",
        "fn main() -> i32 effects { io, } { return 0; }",
        "fn main() -> i32 effects { , } { return 0; }",
        "fn main() -> i32 effects { throws } { return 0; }",
        "fn main() -> i32 effects { throws<> } { return 0; }",
        "fn main() -> i32 effects { throws<7> } { return 0; }",
        "fn main() -> i32 effects { io, io } { return 0; }",
        "fn main() -> i32 effects { throws<E>, throws<E> } { return 0; }",
        "extern fn f() -> unit effects { banana };\nfn main() -> i32 { return 0; }",
        "extern fn f() -> unit effects { io, io };\nfn main() -> i32 { return 0; }",
        "module contract;\nextern fn f() -> unit effects { banana };",
    ] {
        let errors = compile(source).expect_err(&format!("must refuse: {source}"));
        assert!(
            errors.iter().any(|e| e.starts_with("Q020:")),
            "expected Q020 for `{source}`, got {errors:?}"
        );
    }
}

#[test]
fn every_route_refuses_invalid_and_unknown_effects_while_controls_compile() {
    for row in route_rows() {
        let base = row.base();
        let control = row.compile(base.clone()).unwrap_or_else(|e| {
            panic!("control {} failed to compile: {e:?}", row.path);
        });
        assert_eq!(control.execution_profile, row.profile, "{}", row.path);

        for bad in ["7 7", "banana"] {
            let mutated = with_effects(&base, row.function, bad);
            let errors = row.compile(mutated).expect_err(&format!(
                "{} ({:?}) must refuse `effects {{ {bad} }}`",
                row.path, row.profile
            ));
            assert!(
                !errors.is_empty(),
                "{} ({:?}) returned no diagnostics for `effects {{ {bad} }}`",
                row.path,
                row.profile
            );
        }
    }
}

#[test]
fn routes_that_already_read_effects_keep_their_diagnostic_codes() {
    for (route, source, expected_code) in [
        (
            "std-io",
            "#import std.io;\n#import std.fmt;\nfn main() -> unit effects { banana } { print dec 1; return; }",
            "Q030:",
        ),
        (
            "buffer",
            "type Pair { a: i32, b: i32 }\nfn main() -> i32 effects { banana } { let p = Pair { a: 1, b: 2 }; return p.a; }",
            "Q051:",
        ),
        (
            "string",
            "#import std.string;\nfn main() -> unit effects { banana } { let s = \"hi\"; return; }",
            "Q068:",
        ),
    ] {
        let errors = compile(source).expect_err(&format!("route `{route}` must refuse"));
        assert!(
            errors.iter().any(|e| e.starts_with(expected_code)),
            "route `{route}` expected `{expected_code}`, got {errors:?}"
        );
    }
}

#[test]
fn unread_extern_contract_clauses_refuse_stray_tokens() {
    for source in [
        "extern fn f(size: i32) -> i32 contract { requires 7 size > 0; };\nfn main() -> i32 { return 0; }",
        "extern fn f() -> unit contract { requires 7 7; };\nfn main() -> i32 { return 0; }",
        "extern fn f() -> unit contract { ensures normal 7 live == 1; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires size > 0 7; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires foo(1 2); };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires size + ; };\nfn main() -> i32 { return 0; }",
        "module contract;\nextern fn f(size: i32) -> i32 contract { requires 7 size > 0; };",
        // The qualifier after `where` and the set operators are read whole, and
        // only where they belong.
        "extern fn f(size: i32) -> i32 contract { requires size > 0 where quant #scope [stable]; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires size > 0 where quant #scope [[stable]] 7; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires size > 0 where quant [[stable]]; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires size > [0, 3]; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { ensures normal live == 1 otherwise 7; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires foo(size otherwise); };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { ensures normal live == 1 when #size: ; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { requires #size: rec.n == 1; };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { ensures normal result_set(-1 |); };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { ensures normal result_set([1, 2, 3]); };\nfn main() -> i32 { return 0; }",
        "extern fn f(size: i32) -> i32 contract { ensures normal result_set(-1 0); };\nfn main() -> i32 { return 0; }",
    ] {
        let errors = compile(source).expect_err(&format!("must refuse: {source}"));
        assert!(
            errors.iter().any(|e| e.starts_with("Q020:")),
            "expected Q020 for `{source}`, got {errors:?}"
        );
    }
}

#[test]
fn valid_effect_declarations_and_extern_contracts_still_compile() {
    for source in [
        "fn main() -> i32 effects {} { return 0; }",
        "fn main() -> i32 effects { io } { return 0; }",
        "fn main() -> i32 effects { alloc, mut } { return 0; }",
        "fn main() -> i32 effects { unsafe } { return 0; }",
        "extern fn f() -> unit effects { atomic };\nfn main() -> i32 { return 0; }",
        "fn main() -> unit effects { partial_eq, partial_ord } { let a = 1.0; return; }",
        "error E { Fail; }\nfn main() -> i32 effects { throws<E> } { return 0; }",
        "extern fn f(a: i32) -> i32 effects { io, throws<E> } contract { requires a > 0; ensures normal a == 1; };\nfn main() -> i32 { return 0; }",
        "module contract;\nextern fn f(size: usize) -> i32 contract { requires size > 0; ensures normal live == 1; };",
        "module contract;\nextern fn f(size: usize) -> i32 contract { requires size > 0 where quant #scope [[stable]]; };",
        "extern fn f(size: i32) -> i32 contract { ensures normal result_set((-1 | [0, 3]) & [2, 9] ^ 3); };\nfn main() -> i32 { return 0; }",
        "extern fn f(p: ptr<mut, u8>) -> i32 contract { ensures normal live == 1 otherwise; };\nfn main() -> i32 { return 0; }",
        "extern fn f(p: ptr<mut, u8>, r: i32) -> i32 contract { ensures normal live == 1 when #p: rec.fd == #r; };\nfn main() -> i32 { return 0; }",
        "extern fn f(p: ptr<mut, u8>) -> i32 contract { ensures normal written_set(p[0], [1, MAX]) when #result == 0; };\nfn main() -> i32 { return 0; }",
        "#import std.io;\n#import std.fmt;\nfn main() -> unit effects { io } { print dec 1; return; }",
    ] {
        compile(source).unwrap_or_else(|errors| panic!("must compile `{source}`: {errors:?}"));
    }
}
