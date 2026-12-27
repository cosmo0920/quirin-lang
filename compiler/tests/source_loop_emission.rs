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

//! Card `LOOP-SUMMARY-EMISSION` (review row R06): an argument-passing call
//! reaches a parameter-bounded summarized loop, the sequential emitter writes
//! it as a C loop, and native runs over several counts are compared with the
//! reference trace and with the summary the check admitted.
//!
//! The decision and the counter are bound to `QCore.SourceLoopEmission` by
//! `crates/qcore-core/tests/vectors/source_loop_emission.vectors.json`. The
//! native runs are observations of the emitted C, not a refinement proof.
//!
//! Card `LOOP-SUMMARY-ITERATION-IDENTITY` adds the exact loop whose body
//! acquires: each iteration has its own identity, the loop is its unrolled twin,
//! and the decision is bound to `QCore.SourceLoopIteration` by
//! `crates/qcore-core/tests/vectors/source_loop_iteration.vectors.json`.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[path = "../../tests/support/sequential_observation.rs"]
mod sequential_observation;
#[cfg(target_os = "windows")]
#[path = "../../tests/support/windows_c.rs"]
mod windows_c;

use qcore_compiler::{CheckedSourceModule, CompileOptions, CompiledModule, SourceFile, TraceEvent};
use qcore_core::bounded_call::{MAX_CALL_EVENTS, argument_admitted, iterations};
use qcore_core::iteration_identity::{ITERATION_IDENTITY_STRIDE, iteration_identity};
use qcore_core::scalar_types::{PointerWidth, RecordedTarget, ScalarType, c_target_assertions};

fn compile(source: &str) -> Result<CompiledModule, Vec<qcore_compiler::FileDiagnostic>> {
    compile_for(source, None)
}

fn target(pointer_width: PointerWidth) -> RecordedTarget {
    RecordedTarget {
        pointer_width,
        triple: "a recorded triple".into(),
        compiler: "a recorded compiler".into(),
    }
}

/// The host's width and the one it does not have.
const HOST_AND_OTHER: (PointerWidth, PointerWidth) = if cfg!(target_pointer_width = "64") {
    (PointerWidth::W64, PointerWidth::W32)
} else {
    (PointerWidth::W32, PointerWidth::W64)
};

fn compile_for(
    source: &str,
    target: Option<&RecordedTarget>,
) -> Result<CompiledModule, Vec<qcore_compiler::FileDiagnostic>> {
    qcore_compiler::compile_files_for_target(
        &[SourceFile::new("loop_emission.qr", source)],
        &CompileOptions {
            entry: None,
            extern_contracts: None,
            native_libraries: None,
            native_library_headers: None,
        },
        target,
    )
}

fn refusal(source: &str) -> (String, String) {
    let diagnostics = compile(source)
        .map(|module| module.execution_profile)
        .expect_err("this program must be refused");
    let first = diagnostics.first().expect("a refusal names a diagnostic");
    (first.code.clone(), first.message.clone())
}

const CHURN: &str = "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n        drop y;\n    }\n";

/// `helper` with `parameters` and `body`, and an entry whose body is `calls`.
fn program(parameters: &str, body: &str, calls: &str) -> String {
    format!(
        "error Failure {{ Failed; }}\n\nfn helper({parameters}) -> unit {{\n{body}    return;\n}}\n\nfn main() -> i32 {{\n{calls}    return 0;\n}}\n"
    )
}

/// The churning helper, called once as `helper(argument);`.
fn churn(ty: &str, argument: &str) -> String {
    program(
        &format!("n: {ty}"),
        CHURN,
        &format!("    helper({argument});\n"),
    )
}

/// Compile C as emitted, warnings as errors, and run it sanitized.
fn run(source: &str) -> std::process::Output {
    #[cfg(target_os = "windows")]
    return windows_c::run(source, None, &[]);

    #[cfg(not(target_os = "windows"))]
    {
        use std::process::Command;
        let directory = std::env::temp_dir().join(format!(
            "qcore-loop-emission-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let generated = directory.join("generated.c");
        let binary = directory.join("generated");
        std::fs::write(&generated, source).unwrap();
        let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "cc".to_owned());
        let compiled = Command::new(&compiler)
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic",
                "-g",
                "-O0",
                "-fsanitize=address,undefined",
                "-fno-sanitize-recover=all",
                "-fno-omit-frame-pointer",
            ])
            .arg(&generated)
            .arg("-o")
            .arg(&binary)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "the C compiler rejected the emitted loop:\n{}\n{source}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let run = Command::new(&binary)
            .env(
                "ASAN_OPTIONS",
                if cfg!(target_os = "macos") {
                    "detect_leaks=0:halt_on_error=1"
                } else {
                    "detect_leaks=1:halt_on_error=1"
                },
            )
            .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&directory);
        run
    }
}

fn native(source: &str) -> qcore_compiler::ExecutionObservation {
    let run = run(&sequential_observation::instrument(source));
    assert!(
        run.status.success(),
        "the emitted loop failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8(run.stdout).unwrap();
    let abi = qcore_compiler::ErrorAbi::new(["Failure".to_owned()]).unwrap();
    sequential_observation::parse(&stdout, &abi)
        .unwrap_or_else(|error| panic!("malformed native observation: {error:?}"))
}

fn acquisitions(trace: &[TraceEvent]) -> u64 {
    trace
        .iter()
        .filter(|event| matches!(event, TraceEvent::Acquire(_)))
        .count() as u64
}

/// The allocations the checked summary of `name` covers.
fn summary_total(module: &CompiledModule, name: &str) -> u64 {
    let CheckedSourceModule::Sequential(checked) = &module.checked else {
        panic!("the summarized loop is the sequential route's construct");
    };
    let symbol = checked.source.globals[name];
    checked.functions[&symbol]
        .summary
        .flow
        .total()
        .get("allocations")
}

// --- The decision, bound to Lean. -----------------------------------------

#[test]
fn the_argument_and_the_count_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_loop_emission.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceLoopEmission");
    let mut harness = file.harness();
    let arguments = harness.assert_table(
        "argument_admitted",
        |row| {
            let ty = match (row.bool("signed"), row.nat("bits")) {
                (true, 8) => ScalarType::I8,
                (true, 16) => ScalarType::I16,
                (true, 32) => ScalarType::I32,
                (true, 64) => ScalarType::I64,
                (false, 8) => ScalarType::U8,
                (false, 16) => ScalarType::U16,
                (false, 32) => ScalarType::U32,
                (false, 64) => ScalarType::U64,
                other => panic!("no fixed-width type {other:?}"),
            };
            argument_admitted(ty, row.int("value"), None)
        },
        |row| row.expected_bool(),
    );
    assert_eq!(arguments.len(), 38);
    let target_arguments = harness.assert_table(
        "target_argument_admitted",
        |row| {
            let ty = if row.bool("signed") {
                ScalarType::Isize
            } else {
                ScalarType::Usize
            };
            let recorded = row.ctor("target");
            let target = match recorded.ctor {
                "none" => None,
                "some" => Some(target(match recorded.arg_str(0, &row.id) {
                    "w32" => PointerWidth::W32,
                    "w64" => PointerWidth::W64,
                    other => panic!("no recorded width `{other}`"),
                })),
                other => panic!("no option `{other}`"),
            };
            argument_admitted(ty, row.int("value"), target.as_ref())
        },
        |row| row.expected_bool(),
    );
    assert_eq!(target_arguments.len(), 20);
    let counts = harness.assert_table(
        "iterations",
        |row| iterations(row.int("argument")),
        |row| row.expected_nat(),
    );
    assert_eq!(counts.len(), 10);
    harness.finish();
}

// --- Native observations. -------------------------------------------------

/// Zero, one, a middle count and the maximum of three types, and a negative
/// argument: the native trace is the reference trace, its length is the count,
/// and the checked summary covers it.
#[test]
fn the_native_loop_runs_the_argument_and_the_summary_covers_it() {
    for (ty, argument, count) in [
        ("u8", "0", 0_u64),
        ("u8", "1", 1),
        ("u8", "128", 128),
        ("u8", "255", 255),
        ("i8", "-128", 0),
        ("i8", "-5", 0),
        ("i8", "127", 127),
        ("u16", "65535", 65_535),
        ("i32", "1000", 1000),
        ("u64", "3", 3),
    ] {
        let module = compile(&churn(ty, argument))
            .unwrap_or_else(|error| panic!("{ty} {argument}: {error:?}"));
        let reference = module.reference_observation.as_ref().unwrap();
        assert_eq!(acquisitions(&reference.trace), count, "{ty} {argument}");
        let observed = native(module.c_source.as_deref().unwrap());
        assert!(
            observed == *reference,
            "{ty} {argument}: the native run ({} events) is not the reference ({} events)",
            observed.trace.len(),
            reference.trace.len()
        );
        let covered = summary_total(&module, "helper");
        assert!(count <= covered, "{ty} {argument}: {count} > {covered}");
        assert_eq!(
            summary_total(&module, "main"),
            covered,
            "the caller is charged the maximum, not the argument"
        );
    }
}

/// One binary, its counts read from volatile storage: the emitted function is a
/// loop over its parameter and not an unrolling of the source's argument.
#[test]
fn one_emitted_function_runs_every_count_it_is_given() {
    let module = compile(&churn("u8", "7")).unwrap();
    let emitted = module.c_source.as_deref().unwrap();
    assert_eq!(emitted.matches("q_acquire(&q_res_2,").count(), 1);
    let entry = "int main(void)";
    assert_eq!(emitted.matches(entry).count(), 1);
    let counts = [0_usize, 1, 2, 127, 128, 254, 255];
    let values = counts.map(|count| count.to_string()).join(", ");
    let harness = format!(
        "{}\nstatic volatile uint8_t q_counts[] = {{{values}}};\n\nint main(void)\n{{\n    (void)&q_emitted_main;\n    for (int i = 0; i < {}; i++) {{\n        if (qcore_fn_helper(q_counts[i]) != QERR_NONE) {{\n            return 1;\n        }}\n        puts(\"end\");\n    }}\n    return 0;\n}}\n",
        sequential_observation::instrument(
            &emitted.replace(entry, "static int q_emitted_main(void)")
        ),
        counts.len()
    );
    let run = run(&harness);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8(run.stdout).unwrap();
    let observed = stdout.lines().fold(vec![0_usize], |mut counts, line| {
        match line {
            "end" => counts.push(0),
            "A 2" => *counts.last_mut().unwrap() += 1,
            other => assert_eq!(other, "R 2"),
        }
        counts
    });
    let expected = counts.iter().copied().chain([0]).collect::<Vec<usize>>();
    assert_eq!(observed, expected);
}

/// The counter at `i32`'s maximum, where C's increment past it would be
/// undefined: 2147483647 iterations of an empty body end, under UBSan. Wider
/// maxima are not run; `emitted_loop_never_overflows` states them in the model.
#[cfg(not(target_os = "windows"))]
#[test]
fn the_counter_reaches_the_i32_maximum_and_stops() {
    let module = compile(&program(
        "n: i32",
        "    [| #summarize |]\n    for i in 0..n { }\n",
        "    let x = qcore_acquire(1, true, Failure);\n    helper(2147483647);\n    drop x;\n",
    ))
    .unwrap();
    let c = module.c_source.as_deref().unwrap();
    assert!(
        c.contains("for (int32_t q_i_0 = 0; q_i_0 < q_arg_0; q_i_0++) {"),
        "{c}"
    );
    assert_eq!(
        Some(&native(c)),
        module.reference_observation.as_ref(),
        "the caller goes on after the loop"
    );
    // The control: with `<=` the same program overflows its counter.
    let inclusive = run(&c.replace("q_i_0 < q_arg_0", "q_i_0 <= q_arg_0"));
    assert!(!inclusive.status.success());
    let report = String::from_utf8_lossy(&inclusive.stderr).into_owned();
    assert!(report.contains("signed integer overflow"), "{report}");
}

#[test]
fn calls_run_in_place_with_several_parameters_and_loops() {
    let source = program(
        "n: u8, m: i16",
        "    let a = qcore_acquire(5, true, Failure);\n    [| #summarize |]\n    for i in 0..m {\n        let y = qcore_acquire(2, true, Failure);\n        let z = qcore_acquire(3, true, Failure);\n        drop y;\n        drop z;\n    }\n    [| #summarize |]\n    for i in 0..n {\n        let w = qcore_acquire(4, true, Failure);\n        drop w;\n    }\n    drop a;\n",
        "    let x = qcore_acquire(1, true, Failure);\n    helper(2, 1);\n    helper(0, -3);\n    drop x;\n",
    );
    let module = compile(&source).unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    use TraceEvent::{Acquire as A, Release as R};
    assert_eq!(
        reference.trace,
        [
            A(1),
            A(5),
            A(2),
            A(3),
            R(2),
            R(3),
            A(4),
            R(4),
            A(4),
            R(4),
            R(5),
            A(5),
            R(5),
            R(1)
        ]
    );
    let c = module.c_source.as_deref().unwrap();
    assert_eq!(
        c.matches("static enum qcore_error_tag qcore_fn_helper(")
            .count(),
        1,
        "one definition serves both calls"
    );
    assert_eq!(&native(c), reference);
}

/// An allocator that refuses inside the loop: the callee releases what it
/// holds, the caller releases what it holds, and the error is the source's.
#[test]
fn an_allocation_refused_in_an_iteration_cleans_up_both_functions() {
    let source = program(
        "n: u8",
        "    let a = qcore_acquire(5, true, Failure);\n    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n        let z = qcore_acquire(3, true, Failure);\n        drop z;\n        drop y;\n    }\n    drop a;\n",
        "    let x = qcore_acquire(1, true, Failure);\n    helper(9);\n    drop x;\n",
    );
    let module = compile(&source).unwrap();
    let c = module.c_source.as_deref().unwrap();
    assert_eq!(c.matches("malloc(1)").count(), 1);
    // x, a, then y and z of the first iteration succeed; y of the second
    // succeeds and its z, the sixth allocation, is refused.
    let refused = c.replace("malloc(1)", "(q_attempts++ < 5 ? malloc(1) : NULL)");
    let marker = "static bool q_acquire(";
    assert_eq!(refused.matches(marker).count(), 1);
    let refused = refused.replace(marker, &format!("static int q_attempts;\n\n{marker}"));
    let run = run(&sequential_observation::instrument(&refused));
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8(run.stdout).unwrap();
    let events = stdout
        .lines()
        .filter(|line| line.starts_with("A ") || line.starts_with("R "))
        .collect::<Vec<_>>();
    assert_eq!(
        events,
        [
            "A 1", "A 5", "A 2", "A 3", "R 3", "R 2", "A 2", "R 2", "R 5", "R 1"
        ],
        "{stdout}"
    );
    assert_eq!(stdout.lines().last(), Some("ERR 1"), "{stdout}");
}

// --- `isize` and `usize` at the recorded width. ---------------------------

/// Native runs at the host's width only, at small counts. No run is made at a
/// width the host does not have, or at either type's maximum.
#[test]
fn a_target_width_loop_runs_at_the_hosts_width() {
    let host = target(HOST_AND_OTHER.0);
    for (ty, argument, count) in [
        ("usize", "0", 0_u64),
        ("usize", "1", 1),
        ("usize", "1000", 1000),
        ("isize", "-5", 0),
        ("isize", "0", 0),
        ("isize", "1", 1),
        ("isize", "1000", 1000),
    ] {
        let module = compile_for(&churn(ty, argument), Some(&host))
            .unwrap_or_else(|error| panic!("{ty} {argument}: {error:?}"));
        let reference = module.reference_observation.as_ref().unwrap();
        assert_eq!(acquisitions(&reference.trace), count, "{ty} {argument}");
        assert_eq!(
            &native(module.c_source.as_deref().unwrap()),
            reference,
            "{ty} {argument}"
        );
        let covered = summary_total(&module, "helper");
        assert!(count <= covered);
        assert_eq!(summary_total(&module, "main"), covered);
        assert_eq!(module.target_assumption(), Some(&host));
    }
}

/// The emitted C states the recorded width, so a C compiler for another one
/// refuses to build it. This is what the 32-bit result rests on here: the text
/// and the refusal, not a run.
#[test]
fn the_emitted_loop_asserts_the_recorded_width() {
    for (ty, c_type) in [("isize", "ptrdiff_t"), ("usize", "size_t")] {
        for width in [PointerWidth::W32, PointerWidth::W64] {
            let target = target(width);
            let module = compile_for(&churn(ty, "3"), Some(&target)).unwrap();
            let c = module.c_source.as_deref().unwrap();
            assert_eq!(c.matches(&c_target_assertions(&target)).count(), 1, "{c}");
            assert!(
                c.contains(&format!(
                    "for ({c_type} q_i_0 = 0; q_i_0 < q_arg_0; q_i_0++) {{"
                )),
                "{c}"
            );
        }
    }
    // A module that only declares such a parameter is held to it as well.
    let declared = "fn helper(n: usize) -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n";
    let w32 = target(PointerWidth::W32);
    let module = compile_for(declared, Some(&w32)).unwrap();
    assert_eq!(module.target_assumption(), Some(&w32));
    let c = module.c_source.as_deref().unwrap();
    assert_eq!(c.matches(&c_target_assertions(&w32)).count(), 1, "{c}");
    // A program naming neither type is the same program under a record.
    let source = churn("u8", "3");
    let with = compile_for(&source, Some(&target(PointerWidth::W32))).unwrap();
    assert_eq!(with.c_source, compile(&source).unwrap().c_source);
    assert_eq!(with.target_assumption(), None);
}

#[cfg(not(target_os = "windows"))]
#[test]
fn the_host_compiler_refuses_the_width_it_does_not_have() {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let builds = |width| {
        let module = compile_for(&churn("usize", "3"), Some(&target(width))).unwrap();
        let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "cc".to_owned());
        let mut child = Command::new(compiler)
            .args(["-std=c11", "-fsyntax-only", "-x", "c", "-"])
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(module.c_source.unwrap().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    let (host, other) = HOST_AND_OTHER;
    let (built, report) = builds(host);
    assert!(built, "{report}");
    let (built, report) = builds(other);
    assert!(!built);
    // GCC quotes the message as a C string, `target\'s`; Clang does not.
    assert!(
        report
            .replace("\\'", "'")
            .contains("usize is the recorded target's"),
        "{report}"
    );
}

#[test]
fn a_target_width_argument_is_checked_at_the_recorded_width() {
    // An empty body publishes no event, so only the range decides. The entry's
    // own acquisition keeps the module on the sequential route.
    let empty = |ty: &str, argument: &str| {
        program(
            &format!("n: {ty}"),
            "    [| #summarize |]\n    for i in 0..n { }\n",
            &format!(
                "    let x = qcore_acquire(1, true, Failure);\n    helper({argument});\n    drop x;\n"
            ),
        )
    };
    for (ty, argument, at32, at64) in [
        ("isize", "2147483647", true, true),
        ("isize", "2147483648", false, true),
        ("isize", "-2147483648", true, true),
        ("isize", "-2147483649", false, true),
        ("isize", "9223372036854775808", false, false),
        ("usize", "4294967295", true, true),
        ("usize", "4294967296", false, true),
        ("usize", "18446744073709551616", false, false),
        ("usize", "-1", false, false),
    ] {
        let source = empty(ty, argument);
        for (width, admitted) in [(PointerWidth::W32, at32), (PointerWidth::W64, at64)] {
            match compile_for(&source, Some(&target(width))) {
                Ok(_) => assert!(admitted, "{ty} {argument} {width:?}"),
                Err(refused) => {
                    assert!(!admitted, "{ty} {argument} {width:?}: {refused:?}");
                    assert_eq!(refused[0].code, "Q020");
                    assert!(refused[0].message.contains("cannot hold"), "{refused:?}");
                }
            }
        }
        assert_eq!(refusal(&source).0, "Q098", "{ty} with no recorded target");
    }
}

#[test]
fn a_recorded_target_keeps_the_other_refusals_of_a_call() {
    let host = target(HOST_AND_OTHER.0);
    let code = |source: &str, target| {
        compile_for(source, target)
            .map(|module| module.execution_profile)
            .unwrap_err()
            .remove(0)
            .code
    };
    // A constant is an `i32` and is not converted to `isize`.
    let constant = program("n: isize", CHURN, "    let k = 3;\n    helper(k);\n");
    assert_eq!(code(&constant, Some(&host)), "Q020");
    let leak = "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n    }\n";
    for argument in ["0", "1"] {
        let source = program("n: usize", leak, &format!("    helper({argument});\n"));
        assert_eq!(code(&source, Some(&host)), "Q200");
    }
    // `isize` beside a fixed-width bound: admitted with the record, and with
    // none the call keeps the refusal it had.
    let beside = program("n: u8, m: isize", CHURN, "    helper(2, -1);\n");
    let module = compile_for(&beside, Some(&host)).unwrap();
    assert_eq!(
        Some(&native(module.c_source.as_deref().unwrap())),
        module.reference_observation.as_ref()
    );
    assert_eq!(code(&beside, None), "Q500");
}

// --- The argument's refusals. ---------------------------------------------

#[test]
fn an_argument_the_parameter_cannot_hold_is_refused() {
    for (ty, argument) in [
        ("u8", "256"),
        ("u8", "-1"),
        ("i8", "128"),
        ("i8", "-129"),
        ("u16", "65536"),
        ("i16", "32768"),
        ("i32", "2147483648"),
        ("u32", "4294967296"),
        ("i64", "9223372036854775808"),
        ("u64", "18446744073709551616"),
        ("u64", "-1"),
    ] {
        let (code, message) = refusal(&churn(ty, argument));
        assert_eq!(code, "Q020", "{ty} {argument}: {message}");
        assert!(message.contains("cannot hold"), "{message}");
    }
}

#[test]
fn a_constant_is_an_i32_and_is_never_converted() {
    let calls = "    let k = 3;\n    helper(k);\n";
    let module = compile(&program("n: i32", CHURN, calls)).unwrap();
    assert_eq!(
        acquisitions(&module.reference_observation.unwrap().trace),
        3
    );
    let (code, message) = refusal(&program("n: u8", CHURN, calls));
    assert_eq!(code, "Q020");
    assert!(message.contains("no argument is converted"), "{message}");
}

#[test]
fn the_wrong_number_of_arguments_is_refused() {
    assert_eq!(refusal(&churn("u8", "1, 2")).0, "Q020");
    assert_eq!(
        refusal(&program("n: u8, m: u8", CHURN, "    helper(1);\n")).0,
        "Q020"
    );
    assert_eq!(refusal(&churn("u8", "")).0, "Q020");
}

#[test]
fn a_reference_trace_too_long_to_publish_is_refused() {
    let at = MAX_CALL_EVENTS / 2;
    let (code, message) = refusal(&churn("u32", &(at + 1).to_string()));
    assert_eq!(code, "Q098");
    assert!(message.contains("rather than truncated"), "{message}");
    // The bound is on the caller's whole observation, not on each call.
    let two = program(
        "n: u32",
        CHURN,
        &format!("    helper({at});\n    helper(1);\n"),
    );
    assert_eq!(refusal(&two).0, "Q098");
}

// --- What stays refused. --------------------------------------------------

#[test]
fn a_nonzero_net_maximum_is_still_refused_when_it_is_called() {
    let leak = "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n    }\n";
    assert_eq!(
        refusal(&program("n: u8", leak, "    helper(1);\n")).0,
        "Q200"
    );
    assert_eq!(
        refusal(&program("n: u8", leak, "    helper(0);\n")).0,
        "Q200"
    );
}

#[test]
fn every_other_argument_passing_call_keeps_its_refusal() {
    let present = |source: &str, why: &str| {
        let (code, message) = refusal(source);
        assert_eq!(code, "Q500", "{why}: {message}");
    };
    // A callee without a parameter-bounded loop.
    present(
        &program(
            "n: u8",
            "    let y = qcore_acquire(2, true, Failure);\n    drop y;\n",
            "    helper(1);\n",
        ),
        "no summarized loop",
    );
    present(
        &program(
            "n: u8",
            "    [| #summarize |]\n    for i in 0..1 {\n        let y = qcore_acquire(2, true, Failure);\n        drop y;\n    }\n",
            "    helper(1);\n",
        ),
        "an exact loop only",
    );
    // A callee with a statement the emitted form does not have.
    present(
        &program(
            "n: u8",
            &format!("    qcore_check(true, Failure);\n{CHURN}"),
            "    helper(1);\n",
        ),
        "a check in the callee",
    );
    present(
        &program("n: u8, b: bool", CHURN, "    helper(1, 1);\n"),
        "a parameter that is not an integer",
    );
    present(
        &program(
            "n: u8",
            &format!("{CHURN}    helper(1);\n"),
            "    helper(1);\n",
        ),
        "a callee that calls",
    );
    // A call on one path only, and arguments that are not values.
    present(
        &program(
            "n: u8",
            CHURN,
            "    if (1 < 2) {\n        helper(1);\n    } else { }\n",
        ),
        "a call in an arm",
    );
    present(
        &program(
            "n: u8",
            CHURN,
            "    let x = qcore_acquire(1, true, Failure);\n    helper(x);\n    drop x;\n",
        ),
        "a resource",
    );
    present(&churn("u8", "1 + 1"), "an expression");
    // A caller's own parameter is a value the caller does not know.
    present(
        &format!(
            "module library;\n\nerror Failure {{ Failed; }}\n\nfn helper(n: u8) -> unit {{\n{CHURN}    return;\n}}\n\nfn outer(m: u8) -> unit {{\n    helper(m);\n    return;\n}}\n"
        ),
        "a forwarded parameter",
    );
    present(
        &format!(
            "error Failure {{ Failed; }}\n\nfn helper(n: u8) -> i32 {{\n{CHURN}    return 0;\n}}\n\nfn main() -> i32 {{\n    helper(1);\n    return 0;\n}}\n"
        ),
        "a callee with a result",
    );
}

#[test]
fn an_unrecorded_target_width_and_a_shared_identity_are_refused() {
    assert_eq!(refusal(&churn("usize", "1")).0, "Q098");
    let (code, message) = refusal(&program(
        "n: u8",
        CHURN,
        "    let x = qcore_acquire(2, true, Failure);\n    helper(1);\n    drop x;\n",
    ));
    assert_eq!(code, "Q202", "{message}");
}

/// A caller that is not the entry is erased, so it must observe nothing.
#[test]
fn an_intermediate_caller_that_acquires_is_not_erased() {
    let through = |argument: &str| {
        format!(
            "error Failure {{ Failed; }}\n\nfn helper(n: u8) -> unit {{\n{CHURN}    return;\n}}\n\nfn middle() -> unit {{\n    helper({argument});\n    return;\n}}\n\nfn main() -> i32 {{\n    middle();\n    return 0;\n}}\n"
        )
    };
    for argument in ["0", "1"] {
        let (code, message) = refusal(&through(argument));
        assert_eq!(code, "Q200", "helper({argument}): {message}");
    }
}

// --- Exact loops whose body acquires. -------------------------------------

/// An entry whose body is `body`.
fn entry(body: &str) -> String {
    format!("error Failure {{ Failed; }}\n\nfn main() -> i32 {{\n{body}    return 0;\n}}\n")
}

fn exact(count: u64, body: &str) -> String {
    format!("    [| #summarize |]\n    for i in 0..{count} {{\n{body}    }}\n")
}

/// `let NAME = qcore_acquire(ID, true, Failure);`
fn take(name: &str, identity: u64) -> String {
    format!("    let {name} = qcore_acquire({identity}, true, Failure);\n")
}

fn identity(site: u64, iteration: u64) -> u64 {
    iteration_identity(site, iteration).unwrap()
}

#[test]
fn the_iteration_identity_and_the_exact_loop_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_loop_iteration.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceLoopIteration");
    let mut harness = file.harness();
    let identities = harness.assert_table(
        "identity_value",
        |row| iteration_identity(row.nat("site"), row.nat("iteration")).map_or(-1, i128::from),
        |row| row.expected_int(),
    );
    assert_eq!(identities.len(), 9);
    let loops = harness.assert_table(
        "exact_loop_admitted",
        |row| {
            let statements = row.str_list("body");
            let body = statements
                .iter()
                .map(|statement| match *statement {
                    "acquireFirst" => take("y", 2),
                    "dropFirst" => "    drop y;\n".to_owned(),
                    "acquireSecond" => take("z", 3),
                    "dropSecond" => "    drop z;\n".to_owned(),
                    "dropOuter" => "    drop x;\n".to_owned(),
                    other => panic!("no statement {other}"),
                })
                .collect::<String>();
            let after = if statements.contains(&"dropOuter") {
                ""
            } else {
                "    drop x;\n"
            };
            compile(&entry(&format!(
                "{}{}{after}",
                take("x", 1),
                exact(row.nat("count"), &body)
            )))
            .is_ok()
        },
        |row| row.expected_bool(),
    );
    assert_eq!(loops.len(), 36);
    harness.finish();
}

/// The loop is the program that writes each iteration's identities by hand:
/// one observation, one C text, and one native run of it.
#[test]
fn an_exact_acquiring_loop_is_its_unrolled_twin_and_runs() {
    let body = format!("{}{}    drop y;\n    drop z;\n", take("y", 2), take("z", 3));
    for count in [2_u64, 3, 40] {
        let looped = compile(&entry(&format!(
            "{}{}    drop x;\n",
            take("x", 1),
            exact(count, &body)
        )))
        .unwrap_or_else(|error| panic!("{count}: {error:?}"));
        let unrolled = (0..count)
            .map(|k| {
                format!(
                    "{}{}    drop y{k};\n    drop z{k};\n",
                    take(&format!("y{k}"), identity(2, k)),
                    take(&format!("z{k}"), identity(3, k))
                )
            })
            .collect::<String>();
        let twin = compile(&entry(&format!("{}{unrolled}    drop x;\n", take("x", 1)))).unwrap();
        let reference = looped.reference_observation.as_ref().unwrap();
        assert_eq!(acquisitions(&reference.trace), 2 * count + 1);
        assert_eq!(Some(reference), twin.reference_observation.as_ref());
        assert_eq!(looped.c_source, twin.c_source);
        assert_eq!(&native(looped.c_source.as_deref().unwrap()), reference);
    }
}

/// The largest exact count, checked and observed but not compiled as C.
#[test]
fn the_largest_exact_count_acquires_a_fresh_identity_every_time() {
    let module = compile(&entry(&exact(
        4096,
        &format!("{}    drop y;\n", take("y", 2)),
    )))
    .unwrap();
    let trace = module.reference_observation.unwrap().trace;
    let expected = (0..4096)
        .flat_map(|k| {
            [
                TraceEvent::Acquire(identity(2, k)),
                TraceEvent::Release(identity(2, k)),
            ]
        })
        .collect::<Vec<_>>();
    assert!(trace == expected);
}

/// An allocator that refuses in the second iteration: only what that iteration
/// and the entry hold is released, under their own identities.
#[test]
fn an_allocation_refused_in_an_exact_iteration_releases_that_iteration() {
    let body = format!("{}{}    drop z;\n    drop y;\n", take("y", 2), take("z", 3));
    let module = compile(&entry(&format!(
        "{}{}    drop x;\n",
        take("x", 1),
        exact(3, &body)
    )))
    .unwrap();
    let c = module.c_source.as_deref().unwrap();
    let marker = "static bool q_acquire(";
    assert_eq!(c.matches("malloc(1)").count(), 1);
    assert_eq!(c.matches(marker).count(), 1);
    let refused = c
        .replace("malloc(1)", "(q_attempts++ < 4 ? malloc(1) : NULL)")
        .replace(marker, &format!("static int q_attempts;\n\n{marker}"));
    let run = run(&sequential_observation::instrument(&refused));
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8(run.stdout).unwrap();
    let events = stdout
        .lines()
        .filter(|line| line.starts_with("A ") || line.starts_with("R "))
        .collect::<Vec<_>>();
    let second = identity(2, 1);
    assert_eq!(
        events,
        [
            "A 1".to_owned(),
            "A 2".to_owned(),
            "A 3".to_owned(),
            "R 3".to_owned(),
            "R 2".to_owned(),
            format!("A {second}"),
            format!("R {second}"),
            "R 1".to_owned(),
        ],
        "{stdout}"
    );
    assert_eq!(stdout.lines().last(), Some("ERR 1"), "{stdout}");
}

/// An exact loop in a called function: its iterations' identities are the
/// callee's, so the caller may not write one of them.
#[test]
fn an_exact_acquiring_loop_runs_inside_a_called_function() {
    let body = format!(
        "{}{CHURN}",
        exact(2, &format!("{}    drop w;\n", take("w", 7)))
    );
    let calls = |x: u64| format!("{}    helper(1);\n    drop x;\n", take("x", x));
    let module = compile(&program("n: u8", &body, &calls(1))).unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    use TraceEvent::{Acquire as A, Release as R};
    let second = identity(7, 1);
    assert_eq!(
        reference.trace,
        [A(1), A(7), R(7), A(second), R(second), A(2), R(2), R(1)]
    );
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
    assert_eq!(refusal(&program("n: u8", &body, &calls(second))).0, "Q202");
}

/// A body that is not the identity on custody keeps the `Q099` it had.
#[test]
fn an_exact_body_that_leaks_is_refused() {
    for (body, why) in [
        (take("y", 2), "a leak"),
        (
            format!("{}{}    drop z;\n", take("y", 2), take("z", 3)),
            "a leak beside a release",
        ),
        (
            format!("{}    drop y;\n    drop y;\n", take("y", 2)),
            "a second release",
        ),
    ] {
        let (code, message) = refusal(&entry(&exact(2, &body)));
        assert_eq!(code, "Q099", "{why}: {message}");
    }
    let (_, message) = refusal(&entry(&exact(2, &take("y", 2))));
    assert!(message.contains("custody state"), "{message}");
}

#[test]
fn a_duplicate_identity_is_refused_wherever_it_is_written() {
    let churn = |site: u64| format!("{}    drop y;\n", take("y", site));
    let outer = |site: u64| format!("{}    drop x;\n", take("x", site));
    let code = |body: String| refusal(&entry(&body)).0;
    // The literal the second iteration takes, written before the loop, and
    // after it, where the lowering's own gate refuses it.
    let second = identity(2, 1);
    let before = entry(&format!("{}{}", outer(second), exact(2, &churn(2))));
    let (at_loop, message) = refusal(&before);
    assert_eq!(at_loop, "Q099");
    assert!(message.contains(&second.to_string()), "{message}");
    assert_eq!(
        code(format!("{}{}", exact(2, &churn(2)), outer(second))),
        "Q202"
    );
    // One site in two loops, and one literal twice in one body.
    let again = format!("{}    drop w;\n", take("w", 2));
    assert_eq!(
        code(format!("{}{}", exact(2, &churn(2)), exact(2, &again))),
        "Q099"
    );
    assert_eq!(code(exact(2, &format!("{}{again}", churn(2)))), "Q099");
    // A body that runs once keeps the lowering's refusal.
    assert_eq!(code(exact(1, &format!("{}{again}", churn(2)))), "Q202");
    // The literal of an iteration that does not run is free.
    compile(&entry(&format!(
        "{}{}",
        outer(identity(2, 2)),
        exact(2, &churn(2))
    )))
    .unwrap();
}

/// `BindingAlreadyExists` is untouched: the names of two loops' bodies are
/// scoped by iteration and not by loop, so a second loop may not reuse one.
#[test]
fn a_binding_name_two_loops_share_is_refused_with_any_identities() {
    let churn = |name: &str, site: u64| format!("{}    drop {name};\n", take(name, site));
    for (count, expected) in [(1, "Q103"), (2, "Q099")] {
        let loops = |second: &str| {
            entry(&format!(
                "{}{}",
                exact(count, &churn("y", 2)),
                exact(count, &churn(second, 3))
            ))
        };
        compile(&loops("w")).unwrap();
        let (code, message) = refusal(&loops("y"));
        assert_eq!(code, expected, "{count}: {message}");
        assert!(message.contains("y#0"), "{count}: {message}");
    }
}

#[test]
fn a_literal_with_no_second_identity_runs_once_only() {
    let churn = format!("{}    drop y;\n", take("y", ITERATION_IDENTITY_STRIDE));
    compile(&entry(&exact(1, &churn))).unwrap();
    let (code, message) = refusal(&entry(&exact(2, &churn)));
    assert_eq!(code, "Q099");
    assert!(message.contains("no fresh identity"), "{message}");
}
