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

//! Conformance suite for card `ACQUIRE-NOMINAL-TYPE-UNPUBLISHED`.
//!
//! Legacy `qcore_acquire` establishes custody over a numeric `ResourceId`
//! without publishing a nominal payload. Explicit `own<T>` annotations on
//! `qcore_acquire` must refuse fail-closed at `OrdinaryTypes` (`Q020`) across
//! every lowering context (top-level sequential, `source.region.v1`, and
//! `source.loop-summary.v1`) because the annotation cannot supply its own
//! nominal evidence. Nominal owned types are established only by a checked
//! operation or callee declaration publishing `T`.

use qcore_core::scoped_tasks::TaskOutcome;
use qcore_core::task_execution::{TaskExecutionScript, execute_task_module};
use qcore_core::{ExecutionOutcome, TraceEvent};
use qcore_frontend::frontend::SemanticPass;
use qcore_frontend::lexer::lex;
use qcore_frontend::source_annotation::{
    ExecutableLocalType, LocalTypeAnnotation, check_local_annotation, local_binding_head,
};
use qcore_verification::driver::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_with_registry,
};
use qcore_verifier_host::VerifierRegistry;

fn compile(source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files_with_registry(
        &[SourceFile::new("acquire_nominal.qcore", source)],
        &CompileOptions::default(),
        &VerifierRegistry::default(),
    )
}

fn refusal(source: &str) -> FileDiagnostic {
    compile(source)
        .expect_err("explicit nominal annotation on unpublished acquisition must refuse")
        .remove(0)
}

// =================================================== Negative fail-closed controls

#[test]
fn top_level_legacy_acquire_refuses_explicit_owned_nominal_annotations() {
    for nominal in ["File", "Buffer", "bytes", "Socket"] {
        let source = format!(
            "error Failure {{ Failed; }} fn main() -> i32 {{ let r: own<{nominal}> = qcore_acquire(1, true, Failure); drop r; return 0; }}"
        );
        let diagnostic = refusal(&source);
        assert_eq!(diagnostic.code, "Q020", "{diagnostic:?}");
        assert_eq!(diagnostic.pass, SemanticPass::OrdinaryTypes);
        assert!(
            diagnostic
                .message
                .contains("does not publish a nominal owned type"),
            "expected unpublished-nominal message, got: {}",
            diagnostic.message
        );
    }
}

#[test]
fn error_region_legacy_acquire_refuses_explicit_owned_nominal_annotation() {
    let source = "\
error Failure { Failed; }
fn main() -> i32 {
    error region R {
        let r: own<File> = qcore_acquire(1, true, Failure);
        qcore_check(false, Failure);
    } catch (Failure) quant open R as pack {
        discharge pack;
    }
    return 0;
}
";
    let diagnostic = refusal(source);
    assert_eq!(diagnostic.code, "Q020", "{diagnostic:?}");
    assert_eq!(diagnostic.pass, SemanticPass::OrdinaryTypes);
    assert!(
        diagnostic
            .message
            .contains("does not publish a nominal owned type"),
        "expected unpublished-nominal message, got: {}",
        diagnostic.message
    );
}

#[test]
fn summarized_loop_legacy_acquire_refuses_explicit_owned_nominal_annotation() {
    let source = "\
error Failure { Failed; }
fn main() -> i32 {
    [| #summarize |]
    for i in 0..2 {
        let r: own<File> = qcore_acquire(1, true, Failure);
        drop r;
    }
    return 0;
}
";
    let diagnostic = refusal(source);
    assert_eq!(diagnostic.code, "Q020", "{diagnostic:?}");
    assert_eq!(diagnostic.pass, SemanticPass::OrdinaryTypes);
    assert!(
        diagnostic
            .message
            .contains("does not publish a nominal owned type"),
        "expected unpublished-nominal message, got: {}",
        diagnostic.message
    );
}

#[test]
fn annotation_checker_refuses_unpublished_and_mismatched_nominals() {
    let head =
        local_binding_head(&lex("let r: own<File> = qcore_acquire(1, true, Failure);").unwrap())
            .expect("head parses");
    assert_eq!(
        head.annotation,
        Some(LocalTypeAnnotation::Owned("File".to_owned()))
    );
    assert!(!head.has_usage_annotation);

    // Unpublished nominal (legacy qcore_acquire) refuses fail-closed.
    let unpublished = check_local_annotation(
        head.annotation.as_ref(),
        &ExecutableLocalType::Owned { nominal: None },
    )
    .expect_err("unpublished nominal must refuse explicit own<File>");
    assert!(unpublished.contains("does not publish a nominal owned type"));

    // Checked nominal operation publishing a different nominal refuses fail-closed.
    check_local_annotation(
        head.annotation.as_ref(),
        &ExecutableLocalType::Owned {
            nominal: Some("Buffer".to_owned()),
        },
    )
    .expect_err("mismatched published nominal must refuse explicit own<File>");
}

#[test]
fn local_usage_annotation_on_acquire_keeps_usage_pass_refusal() {
    let source = "\
error Failure { Failed; }
fn main() -> i32 {
    let r: own<File> use one = qcore_acquire(1, true, Failure);
    drop r;
    return 0;
}
";
    let diagnostic = refusal(source);
    assert_eq!(diagnostic.code, "Q100", "{diagnostic:?}");
    assert_eq!(diagnostic.pass, SemanticPass::Usage);
}

// =================================================== Positive controls

#[test]
fn annotation_checker_admits_matching_checked_nominal_payload() {
    let head =
        local_binding_head(&lex("let buf: own<Buffer> = make();").unwrap()).expect("head parses");
    check_local_annotation(
        head.annotation.as_ref(),
        &ExecutableLocalType::Owned {
            nominal: Some("Buffer".to_owned()),
        },
    )
    .expect("checked nominal payload matching explicit own<Buffer> must be admitted");
}

#[test]
fn untyped_legacy_acquire_remains_admitted_in_top_level_and_summarized_loop() {
    let top_level = compile(
        "error Failure { Failed; } fn main() -> i32 { let r = qcore_acquire(1, true, Failure); drop r; return 0; }",
    )
    .expect("omitted annotation on top-level qcore_acquire must compile");
    assert_eq!(
        top_level.execution_profile,
        SourceExecutionProfile::SequentialCleanupV1
    );
    let observation = top_level.reference_observation.unwrap();
    assert_eq!(
        observation.outcome,
        ExecutionOutcome::Ok {
            value: 0,
            payload: Vec::new(),
        }
    );
    assert_eq!(
        observation.trace,
        vec![TraceEvent::Acquire(1), TraceEvent::Release(1)]
    );

    let looped = compile(
        "\
error Failure { Failed; }
fn main() -> i32 {
    [| #summarize |]
    for i in 0..2 {
        let r = qcore_acquire(1, true, Failure);
        drop r;
    }
    return 0;
}
",
    )
    .expect("omitted annotation on summarized-loop qcore_acquire must compile");
    assert_eq!(
        looped.execution_profile,
        SourceExecutionProfile::SequentialCleanupV1
    );
}

#[test]
fn checked_nominal_callee_declaration_publishes_own_buffer_and_executes() {
    // Positive control: nominal `own<Buffer>` is published by a checked callee
    // declaration (`fn worker(v: i32) -> own<Buffer>`) backed by the checked
    // `qcore_buffer_new` operation, never invented by a local annotation on an
    // untyped legacy acquisition.
    let source = "\
#import std.concurrency;
concurrency checked;
fn worker(v: i32) -> own<Buffer> effects { alloc, throws<AllocError> } {
    let b = qcore_buffer_new(v)?;
    return move b;
}
fn main() -> i32 effects { throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    let v = 42;
    thread scope s {
        let h = spawn s worker(copy v)?;
        let b = join move h?;
        let value = qcore_buffer_read(b);
        drop b;
        return value;
    }
}
";
    let result = compile(source);
    if !cfg!(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows"
    )) {
        assert!(result.is_err());
        return;
    }
    let module = result.expect("checked nominal callee declaration must compile");
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::ScopedOwnedTasksV1
    );
    let observed = execute_task_module(
        module.checked.as_scoped_tasks().unwrap(),
        &TaskExecutionScript::default(),
    )
    .expect("checked task module executes");
    assert_eq!(observed.root_outcome, TaskOutcome::I32(42));
}
