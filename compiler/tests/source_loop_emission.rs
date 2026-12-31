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
//!
//! Card `LOOP-CALL-TRACE-IDENTITY` gives a parameter-bounded loop's iterations,
//! and the calls that run it, their own identities, computed by the emitted C.
//!
//! Card `LOOP-SUMMARY-PARAMETER-FORWARDING` passes the count through a second
//! call: a function's own parameter is an argument when the callee's parameter
//! holds every value of it. The rule and the composed count are bound to
//! `QCore.SourceLoopEmission` by the same vectors as the argument.
//!
//! Card `LOOP-SUMMARY-IN-ARM` lowers a summarized loop inside a branch arm. The
//! joins and the conditions are bound to `QCore.SourceLoopArm` by
//! `crates/qcore-core/tests/vectors/source_loop_arm.vectors.json`.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[path = "../../tests/support/sequential_observation.rs"]
mod sequential_observation;
#[cfg(target_os = "windows")]
#[path = "../../tests/support/windows_c.rs"]
mod windows_c;

use qcore_compiler::{CheckedSourceModule, CompileOptions, CompiledModule, SourceFile, TraceEvent};
use qcore_core::bounded_call::{MAX_CALL_EVENTS, argument_admitted, forward_admitted, iterations};
use qcore_core::iteration_identity::{
    ITERATION_IDENTITY_STRIDE, IdentityRefusal, call_identity, identity_epochs, iteration_identity,
};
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
        // Two threads can read the same clock value, so a counter keeps the
        // directories of one process apart.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "qcore-loop-emission-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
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

fn scalar(name: &str) -> ScalarType {
    ScalarType::parse(name).unwrap_or_else(|| panic!("no scalar type `{name}`"))
}

/// `helper(n: TO)` that churns, and `forward(m: FROM)` that passes `m` to it.
fn chain(from: &str, to: &str) -> String {
    format!(
        "error Failure {{ Failed; }}\n\nfn helper(n: {to}) -> unit {{\n{CHURN}    return;\n}}\n\nfn forward(m: {from}) -> unit {{\n    helper(m);\n    return;\n}}\n"
    )
}

fn library(from: &str, to: &str) -> String {
    format!("module library;\n\n{}", chain(from, to))
}

/// The chain, run by an entry that calls `forward(argument);`.
fn forwarding(from: &str, to: &str, argument: &str) -> String {
    format!(
        "{}\nfn main() -> i32 {{\n    forward({argument});\n    return 0;\n}}\n",
        chain(from, to)
    )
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
    // The rule, and the route's own decision: a library whose function forwards
    // its parameter is admitted exactly where the rule holds.
    for (table, rows) in [("forward_admitted", 67), ("target_forward_admitted", 108)] {
        let forwards = harness.assert_table(
            table,
            |row| {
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
                let (from, to) = (row.ctor("source").ctor, row.ctor("destination").ctor);
                let rule = forward_admitted(scalar(from), scalar(to), target.as_ref());
                let source = library(from, to);
                let route = compile_for(&source, target.as_ref()).is_ok();
                assert_eq!(rule, route, "{}: {source}", row.id);
                rule
            },
            |row| row.expected_bool(),
        );
        assert_eq!(forwards.len(), rows);
    }
    // The composed count: the acquisitions of the reference trace, or -1.
    let composed = harness.assert_table(
        "forwarded_count",
        |row| {
            let source = forwarding(
                row.ctor("source").ctor,
                row.ctor("destination").ctor,
                &row.int("argument").to_string(),
            );
            compile(&source).map_or(-1, |module| {
                i128::from(acquisitions(&module.reference_observation.unwrap().trace))
            })
        },
        |row| row.expected_int(),
    );
    assert_eq!(composed.len(), 24);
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
        "{}\nstatic volatile uint8_t q_counts[] = {{{values}}};\n\nint main(void)\n{{\n    uint64_t q_next = UINT64_C(0);\n    (void)&q_emitted_main;\n    for (int i = 0; i < {}; i++) {{\n        if (qcore_fn_helper(q_next, q_counts[i]) != QERR_NONE) {{\n            return 1;\n        }}\n        q_next += q_counts[i];\n        puts(\"end\");\n    }}\n    return 0;\n}}\n",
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
    // Each call continues where the last stopped: no identity comes back.
    let mut epoch = 0;
    let mut expected = Vec::new();
    for count in counts {
        for _ in 0..count {
            let identity = identity(2, epoch);
            expected.extend([format!("A {identity}"), format!("R {identity}")]);
            epoch += 1;
        }
        expected.push("end".to_owned());
    }
    assert_eq!(stdout.lines().collect::<Vec<_>>(), expected);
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
            A(identity(4, 1)),
            R(identity(4, 1)),
            R(5),
            // The first call used two epochs, so the second starts at the third.
            A(identity(5, 2)),
            R(identity(5, 2)),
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
            "A 1".to_owned(),
            "A 5".to_owned(),
            "A 2".to_owned(),
            "A 3".to_owned(),
            "R 3".to_owned(),
            "R 2".to_owned(),
            // The cleanup releases the identity this iteration acquired.
            format!("A {}", identity(2, 1)),
            format!("R {}", identity(2, 1)),
            "R 5".to_owned(),
            "R 1".to_owned(),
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
    let epochs = harness.assert_table(
        "call_epochs_end",
        |row| match identity_epochs(row.nat("site"), row.nat("epoch"), row.nat("count")) {
            Ok(epochs) => i128::from(epochs.end),
            Err(IdentityRefusal::NoFreshIdentity(_)) => -1,
            Err(IdentityRefusal::EpochsExhausted(_)) => -2,
        },
        |row| row.expected_int(),
    );
    assert_eq!(epochs.len(), 18);
    let identities = harness.assert_table(
        "call_identity_value",
        |row| {
            call_identity(row.nat("site"), row.nat("epoch"), row.nat("iteration"))
                .map_or(-1, i128::from)
        },
        |row| row.expected_int(),
    );
    assert_eq!(identities.len(), 9);
    let calls = harness.assert_table(
        "two_calls_admitted",
        |row| {
            compile(&two_calls(
                row.nat("outer"),
                row.nat("beside"),
                row.nat("first"),
                row.nat("second"),
            ))
            .is_ok()
        },
        |row| row.expected_bool(),
    );
    assert_eq!(calls.len(), 18);
    // Both bodies bind `y`: the names of two loops do not meet.
    let loops = harness.assert_table(
        "two_loops_admitted",
        |row| {
            let churn = |site: &str, count: &str| {
                let body = format!("{}    drop y;\n", take("y", row.nat(site)));
                exact(row.nat(count), &body)
            };
            let first = churn("first_site", "first_count");
            compile(&entry(&format!(
                "{first}{}",
                churn("second_site", "second_count")
            )))
            .is_ok()
        },
        |row| row.expected_bool(),
    );
    assert_eq!(loops.len(), 8);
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

/// Card `LOOP-SUMMARY-LOOP-SCOPE`: a body binding is its own loop's, so two
/// loops may bind one name, exact or parameter-bounded. One body may not bind it
/// twice, and one identity in two loops is still refused.
#[test]
fn two_loops_may_bind_one_name() {
    let churn = |site: u64| format!("{}    drop y;\n", take("y", site));
    for count in [1, 2] {
        let looped = compile(&entry(&format!(
            "{}{}",
            exact(count, &churn(2)),
            exact(count, &churn(3))
        )))
        .unwrap_or_else(|error| panic!("{count}: {error:?}"));
        let reference = looped.reference_observation.as_ref().unwrap();
        assert_eq!(acquisitions(&reference.trace), 2 * count);
        assert_eq!(&native(looped.c_source.as_deref().unwrap()), reference);
        let (code, _) = refusal(&entry(&format!(
            "{}{}",
            exact(count, &churn(2)),
            exact(count, &churn(2))
        )));
        assert_eq!(code, if count == 1 { "Q202" } else { "Q099" });
    }
    let bounded = CHURN.replace("qcore_acquire(2,", "qcore_acquire(3,");
    let module = compile(&program(
        "n: u8",
        &format!("{CHURN}{bounded}"),
        "    helper(2);\n",
    ))
    .unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    assert_eq!(acquisitions(&reference.trace), 4);
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
    let (code, _) = refusal(&entry(&exact(1, &format!("{}{}", churn(2), churn(3)))));
    assert_eq!(code, "Q012");
}

#[test]
fn a_literal_with_no_second_identity_runs_once_only() {
    let churn = format!("{}    drop y;\n", take("y", ITERATION_IDENTITY_STRIDE));
    compile(&entry(&exact(1, &churn))).unwrap();
    let (code, message) = refusal(&entry(&exact(2, &churn)));
    assert_eq!(code, "Q099");
    assert!(message.contains("no fresh identity"), "{message}");
}

// --- Identities of a run-time count. --------------------------------------

/// A helper that acquires `beside` once and 2 in its loop, called twice by an
/// entry that acquires `outer`.
fn two_calls(outer: u64, beside: u64, first: u64, second: u64) -> String {
    program(
        "n: u8",
        &format!("{}    drop a;\n{CHURN}", take("a", beside)),
        &format!(
            "{}    helper({first});\n    helper({second});\n    drop x;\n",
            take("x", outer)
        ),
    )
}

/// Two calls of one function in one run, at zero, one, a middle count and the
/// type's maximum: the native trace is the reference, and allocation `k` of the
/// run has identity `2 + k * 2^32`, computed here on its own.
#[test]
fn two_calls_never_repeat_an_identity_and_run_natively() {
    for (ty, first, second, counts) in [
        ("u8", "0", "0", 0_u64),
        ("u8", "0", "1", 1),
        ("u8", "1", "1", 2),
        ("u8", "128", "3", 131),
        ("u8", "255", "255", 510),
        ("i8", "-128", "127", 127),
        ("i64", "2", "2", 4),
    ] {
        let source = program(
            &format!("n: {ty}"),
            CHURN,
            &format!("    helper({first});\n    helper({second});\n"),
        );
        let module = compile(&source).unwrap();
        let expected = (0..counts)
            .flat_map(|k| {
                let identity = 2 + k * (1 << 32);
                [TraceEvent::Acquire(identity), TraceEvent::Release(identity)]
            })
            .collect::<Vec<_>>();
        let reference = module.reference_observation.as_ref().unwrap();
        assert!(reference.trace == expected, "{ty} {first} {second}");
        let observed = native(module.c_source.as_deref().unwrap());
        assert!(observed == *reference, "{ty} {first} {second}");
    }
}

/// Two functions that write one literal, and a callee whose own exact loop
/// writes wide literals, called twice.
#[test]
fn calls_of_different_functions_never_repeat_an_identity() {
    let helper =
        |name: &str, body: &str| format!("fn {name}(n: u8) -> unit {{\n{body}    return;\n}}\n\n");
    let nested = format!(
        "{}{CHURN}",
        exact(2, &format!("{}    drop w;\n", take("w", 7)))
    );
    let source = format!(
        "error Failure {{ Failed; }}\n\n{}{}fn main() -> i32 {{\n    left(2);\n    right(1);\n    left(1);\n    right(3);\n    return 0;\n}}\n",
        helper("left", CHURN),
        helper("right", &nested)
    );
    let module = compile(&source).unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    let mut acquired = reference
        .trace
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Acquire(identity) => Some(*identity),
            _ => None,
        })
        .collect::<Vec<_>>();
    // Epochs: left 0..2, right 2..4, left 4..5, right 5..8.
    let expected = [
        (2, 0),
        (2, 1),
        (7, 2),
        (7, 3),
        (2, 2),
        (2, 4),
        (7, 5),
        (7, 6),
        (2, 5),
        (2, 6),
        (2, 7),
    ]
    .map(|(site, epoch)| identity(site, epoch));
    assert_eq!(acquired, expected);
    acquired.sort_unstable();
    acquired.dedup();
    assert_eq!(acquired.len(), expected.len());
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
}

#[test]
fn an_identity_a_call_cannot_have_is_refused_by_name() {
    let named = |source: &str, code: &str, text: &str| {
        let (found, message) = refusal(source);
        assert_eq!(found, code, "{message}");
        assert!(message.contains(text), "{message}");
    };
    // The entry writes an identity a call computes, before or after it.
    let third = identity(2, 2);
    named(&two_calls(third, 3, 3, 0), "Q202", &third.to_string());
    let after = |literal| {
        program(
            "n: u8",
            CHURN,
            &format!("    helper(3);\n{}    drop x;\n", take("x", literal)),
        )
    };
    named(&after(third), "Q202", &third.to_string());
    // The literal of an iteration that does not run is free.
    let free = compile(&after(identity(2, 3))).unwrap();
    assert_eq!(
        Some(&native(free.c_source.as_deref().unwrap())),
        free.reference_observation.as_ref()
    );
    // The callee writes one of its own loop's.
    named(&two_calls(1, third, 3, 0), "Q099", "two acquisitions");
    // A literal of 2^32 or more runs at most once, as in an exact loop.
    let wide = CHURN.replace("qcore_acquire(2,", "qcore_acquire(4294967296,");
    let wide = |calls: &str| program("n: u8", &wide, calls);
    compile(&wide("    helper(1);\n")).unwrap();
    named(&wide("    helper(2);\n"), "Q099", "no fresh identity");
    // The largest literal spends the last epoch, so a second call has none.
    named(
        &two_calls(1, u64::MAX, 0, 0),
        "Q099",
        "refused rather than wrapped",
    );
}

// --- A count forwarded through a second call. -----------------------------

/// Two functions and an entry: `helper`, then `forward`, then `main`.
fn two_functions(helper: (&str, &str), forward: (&str, &str), calls: &str) -> String {
    let ((n, inner), (m, outer)) = (helper, forward);
    format!(
        "error Failure {{ Failed; }}\n\nfn helper({n}) -> unit {{\n{inner}    return;\n}}\n\nfn forward({m}) -> unit {{\n{outer}    return;\n}}\n\nfn main() -> i32 {{\n{calls}    return 0;\n}}\n"
    )
}

/// The argument given to the first call is the count of the second's loop, at
/// zero, one, a middle count and the maxima, through equal and wider types: the
/// native trace is the reference, the reference is the direct call's, and the
/// summary covers it.
#[test]
fn a_forwarded_count_runs_natively_through_both_calls() {
    for (from, to, argument, count) in [
        ("u8", "u8", "0", 0_u64),
        ("u8", "u8", "1", 1),
        ("u8", "u8", "128", 128),
        ("u8", "u8", "255", 255),
        ("i8", "i8", "-128", 0),
        ("i8", "i8", "127", 127),
        ("u16", "u16", "65535", 65_535),
        ("i32", "i32", "1000", 1000),
        ("u8", "u16", "255", 255),
        ("u8", "i16", "255", 255),
        ("i8", "i64", "-1", 0),
        ("i8", "i64", "127", 127),
        ("u16", "i32", "65535", 65_535),
        ("u32", "u64", "3", 3),
    ] {
        let name = format!("{from} to {to}, {argument}");
        let module = compile(&forwarding(from, to, argument))
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        let reference = module.reference_observation.as_ref().unwrap();
        let expected = (0..count)
            .flat_map(|k| {
                let identity = 2 + k * (1 << 32);
                [TraceEvent::Acquire(identity), TraceEvent::Release(identity)]
            })
            .collect::<Vec<_>>();
        assert!(reference.trace == expected, "{name}");
        let direct = compile(&churn(to, argument)).unwrap();
        assert!(direct.reference_observation.as_ref() == Some(reference));
        let observed = native(module.c_source.as_deref().unwrap());
        assert!(observed == *reference, "{name}");
        let covered = summary_total(&module, "helper");
        assert!(count <= covered);
        for caller in ["forward", "main"] {
            assert_eq!(summary_total(&module, caller), covered, "{name}: {caller}");
        }
    }
}

/// The counter at `i32`'s maximum, reached through both calls.
#[cfg(not(target_os = "windows"))]
#[test]
fn a_forwarded_i32_maximum_runs_and_stops() {
    let module = compile(&two_functions(
        ("n: i32", "    [| #summarize |]\n    for i in 0..n { }\n"),
        ("m: i32", "    helper(m);\n"),
        "    let x = qcore_acquire(1, true, Failure);\n    forward(2147483647);\n    drop x;\n",
    ))
    .unwrap();
    let c = module.c_source.as_deref().unwrap();
    assert!(
        c.contains("    (void)qcore_fn_helper((int32_t)q_arg_0);\n"),
        "{c}"
    );
    assert_eq!(Some(&native(c)), module.reference_observation.as_ref());
}

/// One binary, its counts read from volatile storage: the intermediate function
/// is emitted once and hands on the count and the epoch it is given.
#[test]
fn one_emitted_intermediate_function_hands_on_every_count() {
    let module = compile(&forwarding("u8", "u16", "7")).unwrap();
    let emitted = module.c_source.as_deref().unwrap();
    for name in ["helper", "forward"] {
        let definition = format!("static enum qcore_error_tag qcore_fn_{name}(");
        assert_eq!(emitted.matches(&definition).count(), 1, "{emitted}");
    }
    assert!(
        emitted.contains("    if (qcore_fn_helper(q_epoch, (uint16_t)q_arg_0) != QERR_NONE) {\n"),
        "{emitted}"
    );
    let entry = "int main(void)";
    assert_eq!(emitted.matches(entry).count(), 1);
    let counts = [0_usize, 1, 128, 255];
    let values = counts.map(|count| count.to_string()).join(", ");
    let harness = format!(
        "{}\nstatic volatile uint8_t q_counts[] = {{{values}}};\n\nint main(void)\n{{\n    uint64_t q_next = UINT64_C(0);\n    (void)&q_emitted_main;\n    for (int i = 0; i < {}; i++) {{\n        if (qcore_fn_forward(q_next, q_counts[i]) != QERR_NONE) {{\n            return 1;\n        }}\n        q_next += q_counts[i];\n    }}\n    return 0;\n}}\n",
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
    let expected = (0..384)
        .flat_map(|epoch| {
            let identity = identity(2, epoch);
            [format!("A {identity}"), format!("R {identity}")]
        })
        .collect::<Vec<_>>();
    assert_eq!(stdout.lines().collect::<Vec<_>>(), expected);
}

/// An intermediate function with statements and a loop of its own, that passes
/// its parameters in another order, beside a literal and a constant, called
/// twice around a direct call of the same callee.
#[test]
fn a_forwarding_function_keeps_its_own_steps_in_place() {
    let second = CHURN
        .replace("0..n", "0..k")
        .replace("qcore_acquire(2,", "qcore_acquire(3,");
    let third = second.replace("0..k", "0..p").replace("(3,", "(4,");
    let own = CHURN
        .replace("0..n", "0..b")
        .replace("qcore_acquire(2,", "qcore_acquire(6,");
    let source = two_functions(
        ("n: u8, k: i16, p: i32", &format!("{CHURN}{second}{third}")),
        (
            "a: u8, b: u8",
            &format!(
                "{}    let one = 1;\n    helper(b, a, one);\n{own}    drop q;\n",
                take("q", 5)
            ),
        ),
        &format!(
            "{}    forward(2, 1);\n    helper(1, -1, 0);\n    forward(0, 0);\n    drop x;\n",
            take("x", 1)
        ),
    );
    let module = compile(&source).unwrap_or_else(|error| panic!("{error:?}"));
    let reference = module.reference_observation.as_ref().unwrap();
    let mut expected = vec![TraceEvent::Acquire(1), TraceEvent::Acquire(5)];
    let churned = |site, epoch| {
        let identity = identity(site, epoch);
        [TraceEvent::Acquire(identity), TraceEvent::Release(identity)]
    };
    // forward(2, 1) from epoch 0: helper(1, 2, 1), then its own loop once.
    for (site, epoch) in [(2, 0), (3, 0), (3, 1), (4, 0), (6, 0)] {
        expected.extend(churned(site, epoch));
    }
    expected.push(TraceEvent::Release(5));
    // It used two epochs: helper(1, -1, 0) has the third.
    expected.extend(churned(2, 2));
    // forward(0, 0) from the fourth runs the literal call argument's loop.
    expected.push(TraceEvent::Acquire(identity(5, 3)));
    expected.extend(churned(4, 3));
    expected.push(TraceEvent::Release(identity(5, 3)));
    expected.push(TraceEvent::Release(1));
    assert_eq!(reference.trace, expected);
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
}

/// A callee that acquires outside its loops only keeps its literals until a call
/// needs others; then its forwarding callers compute theirs with it.
#[test]
fn a_forwarding_caller_and_its_callee_compute_identities_together() {
    let helper = format!(
        "{}    drop a;\n    [| #summarize |]\n    for i in 0..n {{ }}\n",
        take("a", 2)
    );
    for (calls, computed) in [
        ("    forward(1);\n", false),
        ("    forward(1);\n    helper(1);\n", true),
        ("    helper(1);\n    forward(1);\n", true),
        ("    forward(1);\n    forward(1);\n", true),
    ] {
        let source = two_functions(("n: u8", &helper), ("m: u8", "    helper(m);\n"), calls);
        let module = compile(&source).unwrap();
        let c = module.c_source.as_deref().unwrap();
        for name in ["helper", "forward"] {
            assert_eq!(
                c.contains(&format!("qcore_fn_{name}(uint64_t q_epoch, ")),
                computed,
                "{calls}{c}"
            );
        }
        assert_eq!(
            Some(&native(c)),
            module.reference_observation.as_ref(),
            "{calls}"
        );
    }
}

/// An allocator that refuses inside the forwarded loop: each of the three
/// functions releases what it holds, and the error is the source's.
#[test]
fn an_allocation_refused_behind_a_forwarded_count_cleans_up_every_function() {
    let module = compile(&two_functions(
        ("n: u8", CHURN),
        (
            "m: u8",
            &format!("{}    helper(m);\n    drop q;\n", take("q", 5)),
        ),
        &format!("{}    forward(9);\n    drop x;\n", take("x", 1)),
    ))
    .unwrap();
    let c = module.c_source.as_deref().unwrap();
    let marker = "static bool q_acquire(";
    assert_eq!(c.matches("malloc(1)").count(), 1);
    assert_eq!(c.matches(marker).count(), 1);
    // x, q and the first iteration succeed; the second is refused.
    let refused = c
        .replace("malloc(1)", "(q_attempts++ < 3 ? malloc(1) : NULL)")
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
    assert_eq!(
        events,
        ["A 1", "A 5", "A 2", "R 2", "R 5", "R 1"],
        "{stdout}"
    );
    assert_eq!(stdout.lines().last(), Some("ERR 1"), "{stdout}");
}

/// `isize` and `usize` at the recorded width: what is wide enough depends on
/// it, native runs are at the host's, and the other width is emitted text.
#[test]
fn a_target_width_forward_is_decided_at_the_recorded_width() {
    let at =
        |from: &str, to: &str, width| compile_for(&forwarding(from, to, "3"), Some(&target(width)));
    let host = HOST_AND_OTHER.0;
    for (from, to) in [("usize", "usize"), ("u16", "isize"), ("usize", "u64")] {
        for width in [PointerWidth::W32, PointerWidth::W64] {
            let module = at(from, to, width).unwrap();
            let c = module.c_source.as_deref().unwrap();
            assert_eq!(c.matches(&c_target_assertions(&target(width))).count(), 1);
            if width == host {
                assert_eq!(Some(&native(c)), module.reference_observation.as_ref());
            }
        }
    }
    at("usize", "u32", PointerWidth::W32).unwrap();
    at("u32", "isize", PointerWidth::W64).unwrap();
    for (from, to, width) in [
        ("usize", "u32", PointerWidth::W64),
        ("u32", "isize", PointerWidth::W32),
        ("isize", "usize", PointerWidth::W64),
    ] {
        assert_eq!(at(from, to, width).unwrap_err()[0].code, "Q500");
    }
}

#[test]
fn a_forward_that_could_change_the_count_keeps_its_refusal() {
    // 3 fits every type: the types decide, not the value.
    for (from, to) in [
        ("u16", "u8"),
        ("i64", "i32"),
        ("i8", "u8"),
        ("i32", "u64"),
        ("u8", "i8"),
        ("u64", "i64"),
    ] {
        for source in [forwarding(from, to, "3"), library(from, to)] {
            let refused = compile(&source)
                .map(|module| module.execution_profile)
                .unwrap_err();
            assert_eq!(refused[0].code, "Q500", "{from} to {to}");
            assert!(
                refused[0]
                    .message
                    .contains(&format!("does not hold every `{from}`")),
                "{}",
                refused[0].message
            );
            // Reported at the call, not at the function.
            let line = source.lines().position(|line| line == "    helper(m);");
            assert_eq!(Some(refused[0].location.line - 1), line);
        }
    }
}

#[test]
fn a_three_hop_forwarding_chain_runs_natively_and_emits_callee_first() {
    // Names chosen so alphabetical order is caller-before-callee (`a_outer`
    // before `m_helper` before `z_middle`): C compilation requires callee-first
    // emission (`m_helper`, then `z_middle`, then `a_outer`).
    let three_hop = |outer_ty: &str, mid_ty: &str, inner_ty: &str, argument: &str| {
        format!(
            "error Failure {{ Failed; }}\n\n\
             fn a_outer(k: {outer_ty}) -> unit {{\n\
                 let a = qcore_acquire(4, true, Failure);\n\
                 z_middle(k);\n\
                 drop a;\n\
                 return;\n\
             }}\n\n\
             fn z_middle(m: {mid_ty}) -> unit {{\n\
                 let b = qcore_acquire(3, true, Failure);\n\
                 m_helper(m);\n\
                 drop b;\n\
                 return;\n\
             }}\n\n\
             fn m_helper(n: {inner_ty}) -> unit {{\n\
                 {CHURN}\
                 return;\n\
             }}\n\n\
             fn main() -> i32 {{\n\
                 let x = qcore_acquire(1, true, Failure);\n\
                 a_outer({argument});\n\
                 drop x;\n\
                 return 0;\n\
             }}\n"
        )
    };
    for (outer_ty, mid_ty, inner_ty, argument, count) in [
        ("u8", "u8", "u8", "0", 0_u64),
        ("u8", "u8", "u8", "1", 1),
        ("u8", "u8", "u8", "3", 3),
        ("u8", "u8", "u8", "255", 255),
        ("u8", "u16", "i32", "255", 255),
        ("i8", "i16", "i64", "-5", 0),
        ("i8", "i16", "i64", "127", 127),
    ] {
        let source = three_hop(outer_ty, mid_ty, inner_ty, argument);
        let module = compile(&source).unwrap_or_else(|error| {
            panic!("{outer_ty}->{mid_ty}->{inner_ty}({argument}): {error:?}")
        });
        let c = module.c_source.as_deref().unwrap();
        let helper_pos = c
            .find("static enum qcore_error_tag qcore_fn_m_helper(")
            .expect("m_helper emitted");
        let middle_pos = c
            .find("static enum qcore_error_tag qcore_fn_z_middle(")
            .expect("z_middle emitted");
        let outer_pos = c
            .find("static enum qcore_error_tag qcore_fn_a_outer(")
            .expect("a_outer emitted");
        assert!(
            helper_pos < middle_pos && middle_pos < outer_pos,
            "functions must be emitted callee-first:\n{c}"
        );
        let reference = module.reference_observation.as_ref().unwrap();
        // 3 fixed acquisitions (x, a, b) plus `count` loop iterations.
        assert_eq!(acquisitions(&reference.trace), 3 + count);
        let observed = native(c);
        assert_eq!(
            &observed, reference,
            "{outer_ty}->{mid_ty}->{inner_ty}({argument})"
        );
    }

    // A declared-only 3-hop chain in a library, with and without a loop in the
    // middle function, is also admitted.
    let longer = format!(
        "{}\nfn longer(k: u8) -> unit {{\n    forward(k);\n    return;\n}}\n",
        chain("u8", "u8")
    );
    compile(&format!("module library;\n\n{longer}")).unwrap();
    let looped = CHURN.replace("0..n", "0..m").replace("(2,", "(3,");
    compile(&format!(
        "module library;\n\nerror Failure {{ Failed; }}\n\nfn helper(n: u8) -> unit {{\n{CHURN}    return;\n}}\n\nfn forward(m: u8) -> unit {{\n{looped}    helper(m);\n    return;\n}}\n\nfn longer(k: u8) -> unit {{\n    forward(k);\n    return;\n}}\n"
    ))
    .unwrap();
}

#[test]
fn recursive_forwarding_chains_are_refused_by_name() {
    let assert_refused = |source: &str, why: &str| {
        let (code, message) = refusal(source);
        assert_eq!(code, "Q500", "{why}: {message}");
    };
    let looped = CHURN.replace("0..n", "0..m").replace("(2,", "(3,");
    // Direct self-recursion (called and declared-only).
    assert_refused(
        &program(
            "n: u8",
            &format!("{CHURN}    helper(n);\n"),
            "    helper(1);\n",
        ),
        "self-recursive call",
    );
    assert_refused(
        &format!(
            "module library;\n\nerror Failure {{ Failed; }}\n\nfn helper(n: u8) -> unit {{\n{CHURN}    helper(n);\n    return;\n}}\n"
        ),
        "self-recursive library declaration",
    );
    // Mutual 2-function recursion.
    assert_refused(
        &two_functions(
            ("n: u8", &format!("{CHURN}    forward(n);\n")),
            ("m: u8", &format!("{looped}    helper(m);\n")),
            "    forward(1);\n",
        ),
        "2-function mutual recursion",
    );
    // 3-function cycle: outer -> middle -> helper -> outer (called and declared-only).
    let cycle3 = format!(
        "error Failure {{ Failed; }}\n\n\
         fn helper(n: u8) -> unit {{\n{CHURN}    outer(n);\n    return;\n}}\n\n\
         fn middle(m: u8) -> unit {{\n    helper(m);\n    return;\n}}\n\n\
         fn outer(k: u8) -> unit {{\n    middle(k);\n    return;\n}}\n"
    );
    assert_refused(
        &format!("module library;\n\n{cycle3}"),
        "3-function cycle in library",
    );
    assert_refused(
        &format!("{cycle3}\nfn main() -> i32 {{\n    outer(1);\n    return 0;\n}}\n"),
        "3-function cycle called from main",
    );
}

#[test]
fn what_a_forwarding_call_does_not_admit_keeps_its_refusal() {
    let present = |source: &str, why: &str| {
        let (code, message) = refusal(source);
        assert_eq!(code, "Q500", "{why}: {message}");
    };
    let calls = "    forward(1);\n";
    let outer = |body: &str| two_functions(("n: u8", CHURN), ("m: u8", body), calls);
    compile(&outer("    helper(m);\n")).unwrap();
    // Recursion, of one function and of two.
    let looped = CHURN.replace("0..n", "0..m").replace("(2,", "(3,");
    present(
        &program(
            "n: u8",
            &format!("{CHURN}    helper(n);\n"),
            "    helper(1);\n",
        ),
        "a function that forwards to itself",
    );
    present(
        &two_functions(
            ("n: u8", &format!("{CHURN}    forward(n);\n")),
            ("m: u8", &format!("{looped}    helper(m);\n")),
            calls,
        ),
        "two functions that forward to each other",
    );
    // Shapes a forwarding function may not have.
    for (body, why) in [
        ("    helper(3);\n".to_owned(), "a literal alone"),
        (
            "    helper(3);\n    helper(m);\n".to_owned(),
            "a literal call beside it",
        ),
        (
            "    helper(m);\n    helper(m);\n".to_owned(),
            "one callee twice",
        ),
        ("    helper(m, m);\n".to_owned(), "a wrong count"),
        ("    helper(m + 1);\n".to_owned(), "an expression"),
        (
            "    if (1 < 2) {\n        helper(m);\n    } else { }\n".to_owned(),
            "a forward in an arm",
        ),
        (
            "    qcore_check(true, Failure);\n    helper(m);\n".to_owned(),
            "a check beside it",
        ),
        (
            format!("{}    helper(m);\n    drop q;\n", take("q", 2)),
            "a literal of the callee's",
        ),
        (
            format!("{}    helper(q);\n    drop q;\n", take("q", 5)),
            "a resource",
        ),
    ] {
        present(&outer(&body), why);
    }
    // An undeclared name never reaches the route: the frontend refuses it.
    assert_eq!(refusal(&outer("    helper(k);\n")).0, "Q013");
    // A local of the parameter's name is the local, not the parameter.
    for (local, end) in [
        (take("m", 5), "    drop m;\n"),
        ("    let m = 3;\n".to_owned(), ""),
    ] {
        let source = two_functions(
            ("n: i32", CHURN),
            ("m: i32", &format!("{local}    helper(m);\n{end}")),
            calls,
        );
        present(
            &source,
            &format!("a local of the parameter's name: {local}"),
        );
    }
    // A literal or a constant beside the forwarded parameter.
    let two = |body: &str| two_functions(("n: u8, k: u8", CHURN), ("m: u8", body), calls);
    compile(&two("    helper(m, 255);\n")).unwrap();
    present(&two("    helper(m, 256);\n"), "a literal out of range");
    present(
        &two("    let k = 3;\n    helper(m, k);\n"),
        "a constant of another type",
    );
    // A second error has no cleanup edge, in the caller as in the callee.
    let errors = outer(&format!(
        "{}    helper(m);\n    drop q;\n",
        take("q", 5).replace("Failure", "Other")
    ));
    present(
        &format!("error Other {{ Failed; }}\n\n{errors}"),
        "two errors",
    );
    // A callee whose own parameter does not bound a loop.
    present(
        &two_functions(
            (
                "n: u8",
                "    let y = qcore_acquire(2, true, Failure);\n    drop y;\n",
            ),
            ("m: u8", "    helper(m);\n"),
            calls,
        ),
        "no summarized loop",
    );
    // A result.
    present(
        &outer("    helper(m);\n").replace(
            "fn forward(m: u8) -> unit {\n    helper(m);\n    return;",
            "fn forward(m: u8) -> i32 {\n    helper(m);\n    return 0;",
        ),
        "a forwarding function with a result",
    );
}

/// The gates of a direct call hold for the composed one.
#[test]
fn a_forwarded_call_keeps_the_gates_of_a_direct_one() {
    let code = |source: &str| refusal(source).0;
    assert_eq!(code(&forwarding("u8", "u8", "256")), "Q020");
    assert_eq!(code(&forwarding("u8", "u16", "256")), "Q020");
    assert_eq!(code(&forwarding("u8", "u8", "1, 2")), "Q020");
    let at = MAX_CALL_EVENTS / 2;
    compile(&forwarding("u32", "u32", &at.to_string())).unwrap();
    assert_eq!(
        code(&forwarding("u32", "u32", &(at + 1).to_string())),
        "Q098"
    );
    // An identity the callee computes, written by the entry; the next is free.
    let calls = |literal| {
        two_functions(
            ("n: u8", CHURN),
            ("m: u8", "    helper(m);\n"),
            &format!("{}    forward(3);\n    drop x;\n", take("x", literal)),
        )
    };
    for literal in [2, identity(2, 2)] {
        assert_eq!(code(&calls(literal)), "Q202");
    }
    compile(&calls(identity(2, 3))).unwrap();
    // One the forwarding function writes, which its callee's loop computes.
    let own = |literal, count: u64| {
        two_functions(
            ("n: u8", CHURN),
            (
                "m: u8",
                &format!("{}    helper(m);\n    drop q;\n", take("q", literal)),
            ),
            &format!("    forward({count});\n"),
        )
    };
    assert_eq!(code(&own(identity(2, 2), 3)), "Q099");
    compile(&own(identity(2, 2), 2)).unwrap();
    // A nonzero-net callee stays refused at its own summary.
    let leak = "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n    }\n";
    assert_eq!(
        code(&two_functions(
            ("n: u8", leak),
            ("m: u8", "    helper(m);\n"),
            "    forward(0);\n"
        )),
        "Q200"
    );
}

// --- A loop inside a branch arm. ------------------------------------------

/// The statements of a vector row's body, with sites `first` and `first + 1`.
fn arm_body(statements: &[&str], first: u64) -> String {
    statements
        .iter()
        .map(|statement| match *statement {
            "acquireFirst" => take("y", first),
            "dropFirst" => "    drop y;\n".to_owned(),
            "acquireSecond" => take("z", first + 1),
            "dropSecond" => "    drop z;\n".to_owned(),
            "dropOuter" => "    drop x;\n".to_owned(),
            other => panic!("no statement {other}"),
        })
        .collect()
}

fn branch(condition: &str, then_arm: &str, else_arm: &str) -> String {
    format!("    if ({condition}) {{\n{then_arm}    }} else {{\n{else_arm}    }}\n")
}

fn churning(count: u64, site: u64) -> String {
    exact(count, &format!("{}    drop y;\n", take("y", site)))
}

/// `x`, then `body`, then `drop x;`.
fn holding(body: &str) -> String {
    entry(&format!("{}{body}    drop x;\n", take("x", 1)))
}

/// The program is admitted, and its native run is its reference trace, which is
/// the trace of `twin`, a program with neither a branch nor a loop.
fn runs_as(source: &str, twin: &str) {
    let module = compile(source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    let reference = module.reference_observation.as_ref().unwrap();
    let twin = compile(twin).unwrap();
    assert_eq!(
        Some(reference),
        twin.reference_observation.as_ref(),
        "{source}"
    );
    assert_eq!(
        &native(module.c_source.as_deref().unwrap()),
        reference,
        "{source}"
    );
}

/// A condition of the vectors as source, over leaves that hold.
fn condition(tree: decision_vectors::CtorValue<'_>, id: &str) -> String {
    let operand = |index| condition(tree.arg_ctor(index, id), id);
    match tree.ctor {
        "leaf" => "1 < 2".to_owned(),
        "not" => format!("!({})", operand(0)),
        "and" => format!("({}) && ({})", operand(0), operand(1)),
        "or" => format!("({}) || ({})", operand(0), operand(1)),
        other => panic!("no condition `{other}`"),
    }
}

#[test]
fn the_loops_of_two_arms_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/source_loop_arm.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.SourceLoopArm");
    let mut harness = file.harness();
    // A count of zero is an arm without a loop: `0..0` is refused (`Q098`).
    let arms = harness.assert_table(
        "arms_admitted",
        |row| {
            let arm = |site: &str, body: &str, count: &str| match row.nat(count) {
                0 => String::new(),
                count => exact(count, &arm_body(&row.str_list(body), row.nat(site))),
            };
            let branch = branch(
                "1 < 2",
                &arm("then_site", "then_body", "then_count"),
                &arm("else_site", "else_body", "else_count"),
            );
            let after = if row.bool("drop_after") {
                "    drop x;\n"
            } else {
                ""
            };
            compile(&entry(&format!("{}{branch}{after}", take("x", 1)))).is_ok()
        },
        |row| row.expected_bool(),
    );
    assert_eq!(arms.len(), 198);
    // The loop is in either arm, and the other is empty or absent.
    let maxima = harness.assert_table(
        "maximum_arm_admitted",
        |row| {
            let body = arm_body(&row.str_list("body"), 2);
            let bounded = format!("    [| #summarize |]\n    for i in 0..n {{\n{body}    }}\n");
            let decisions = [
                branch("1 < 2", &bounded, ""),
                branch("1 < 2", "", &bounded),
                format!("    if (1 < 2) {{\n{bounded}    }}\n"),
            ]
            .map(|branch| {
                let body = format!("{}{branch}    drop x;\n", take("x", 1));
                compile(&format!(
                    "module library;\n\n{}",
                    program("n: u8", &body, "")
                ))
                .is_ok()
            });
            assert!(decisions.iter().all(|other| *other == decisions[0]));
            decisions[0]
        },
        |row| row.expected_bool(),
    );
    assert_eq!(maxima.len(), 10);
    let copies = harness.assert_table(
        "copies_admitted",
        |row| {
            let arm = |acquires: &str, site| match row.bool(acquires) {
                true => churning(2, site),
                false => String::new(),
            };
            let source = entry(&branch(
                &condition(row.ctor("condition"), &row.id),
                &arm("then_acquires", 2),
                &arm("else_acquires", 3),
            ));
            let admitted = compile(&source);
            if let Err(refused) = &admitted {
                assert_eq!(refused[0].code, "Q097", "{}", row.id);
            }
            admitted.is_ok()
        },
        |row| row.expected_bool(),
    );
    assert_eq!(copies.len(), 56);
    harness.finish();
}

/// Admitted programs with a loop in an arm, each with either arm taken.
#[test]
fn a_loop_in_an_arm_runs_when_its_arm_is_taken() {
    let straight = |site: u64, count: u64| {
        (0..count)
            .map(|k| {
                format!(
                    "{}    drop y{site}_{k};\n",
                    take(&format!("y{site}_{k}"), identity(site, k))
                )
            })
            .collect::<String>()
    };
    let release = || exact(1, "    drop x;\n");
    for (taken, condition) in [(true, "1 < 2"), (false, "2 < 1")] {
        let one = |first: String, second: String| if taken { first } else { second };
        // One arm loops and the other does nothing: no iteration runs.
        runs_as(
            &holding(&branch(condition, &churning(3, 2), "")),
            &holding(&one(straight(2, 3), String::new())),
        );
        // Different counts and sites, and the same local name.
        runs_as(
            &holding(&branch(condition, &churning(3, 2), &churning(2, 4))),
            &holding(&one(straight(2, 3), straight(4, 2))),
        );
        // Both arms release the outer resource, one of them outside a loop.
        for other in [release(), "    drop x;\n".to_owned()] {
            runs_as(
                &entry(&format!(
                    "{}{}",
                    take("x", 1),
                    branch(
                        condition,
                        &format!("{}{}", churning(2, 2), release()),
                        &other
                    )
                )),
                &holding(&one(straight(2, 2), String::new())),
            );
        }
        // An arm of an arm, after an outer release and beside a loop.
        let inner = branch(condition, &churning(2, 4), &churning(3, 6));
        runs_as(
            &entry(&format!(
                "{}{}",
                take("x", 1),
                branch(
                    condition,
                    &format!("    drop x;\n{}{inner}", churning(2, 2)),
                    "    drop x;\n"
                )
            )),
            &entry(&format!(
                "{}    drop x;\n{}",
                take("x", 1),
                one(
                    format!("{}{}", straight(2, 2), straight(4, 2)),
                    String::new()
                )
            )),
        );
        // An `else if` chain.
        runs_as(
            &holding(&format!(
                "    if (2 < 1) {{\n{}    }} else if ({condition}) {{\n{}    }} else {{\n{}    }}\n",
                churning(2, 2),
                churning(2, 4),
                churning(2, 6)
            )),
            &holding(&one(straight(4, 2), straight(6, 2))),
        );
    }
}

/// Beside a call that runs a parameter-bounded loop, under `||`, and in a
/// function called without arguments.
#[test]
fn a_loop_in_an_arm_keeps_the_gates_around_it() {
    // The arm's identities and the call's are one run's.
    let beside = |site: u64| {
        program(
            "n: u8",
            CHURN,
            &format!(
                "{}    helper(2);\n",
                branch("1 < 2", &churning(2, site), "")
            ),
        )
    };
    let module = compile(&beside(7)).unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    assert_eq!(acquisitions(&reference.trace), 4);
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
    assert_eq!(refusal(&beside(2)).0, "Q202");
    // Under `||` a loop that acquires nothing may be written twice.
    let release = exact(1, "    drop x;\n");
    runs_as(
        &entry(&format!(
            "{}{}",
            take("x", 1),
            branch("2 < 1 || 1 < 2", &release, &release)
        )),
        &holding(""),
    );
    // A called function that acquires keeps its refusal, whichever arm runs.
    let called = |condition: &str| {
        format!(
            "error Failure {{ Failed; }}\n\nfn helper() -> unit {{\n{}    return;\n}}\n\nfn main() -> i32 {{\n    helper();\n    return 0;\n}}\n",
            branch(condition, &churning(2, 2), "")
        )
    };
    for condition in ["1 < 2", "2 < 1"] {
        assert_eq!(refusal(&called(condition)).0, "Q200", "{condition}");
    }
}

/// An arm that returns after its loop, and the statements after the branch,
/// which are lowered inside the arm that reaches them.
#[test]
fn a_loop_in_a_hoisted_continuation_runs() {
    let returns = |body: &str| format!("{body}    drop x;\n    return 7;\n");
    let program = |condition: &str, arm: &str, rest: &str| {
        entry(&format!(
            "{}    if ({condition}) {{\n{}    }}\n{rest}    drop x;\n",
            take("x", 1),
            returns(arm)
        ))
    };
    let trace = |source: &str| {
        let module = compile(source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
        let reference = module.reference_observation.unwrap();
        assert_eq!(native(module.c_source.as_deref().unwrap()), reference);
        reference.trace
    };
    use TraceEvent::{Acquire as A, Release as R};
    let second = identity(4, 1);
    let source = |condition| program(condition, &churning(1, 2), &churning(2, 4));
    assert_eq!(trace(&source("1 < 2")), [A(1), A(2), R(2), R(1)]);
    assert_eq!(
        trace(&source("2 < 1")),
        [A(1), A(4), R(4), A(second), R(second), R(1)]
    );
    // A branch in the continuation, with a loop in its own arm.
    let nested = branch("1 < 2", &churning(1, 4), "");
    assert_eq!(
        trace(&program("2 < 1", "", &nested)),
        [A(1), A(4), R(4), R(1)]
    );
    // The other gates hold there too.
    let code = |arm: &str, rest: &str| refusal(&program("1 < 2", arm, rest)).0;
    assert_eq!(code("", &exact(1, "    drop x;\n")), "Q046");
    let held = format!("{}{}    drop b;\n", take("b", 6), churning(1, 4));
    assert_eq!(code("", &held), "Q103");
    assert_eq!(code("", &exact(1, &take("y", 4))), "Q202");
    assert_eq!(code("", &exact(2, &take("y", 4))), "Q099");
    assert_eq!(code(&exact(1, &take("y", 4)), ""), "Q202");
    assert_eq!(code(&churning(1, 4), &churning(1, 4)), "Q202");
    // `&&` writes the arm that falls through, and so the continuation, twice.
    let twice = |condition: &str| program(condition, "", &churning(2, 4));
    assert_eq!(refusal(&twice("1 < 2 && 2 < 1")).0, "Q097");
    assert_eq!(trace(&twice("2 < 1 || 2 < 1")).len(), 6);
}

/// An allocator that refuses in the arm's second iteration: that iteration and
/// the entry release what they hold.
#[test]
fn an_allocation_refused_in_an_arm_releases_that_iteration() {
    let body = format!("{}{}    drop z;\n    drop y;\n", take("y", 2), take("z", 3));
    let module = compile(&holding(&branch("1 < 2", &exact(3, &body), ""))).unwrap();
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

#[test]
fn a_loop_that_leaks_or_releases_in_one_arm_is_refused() {
    let leak = |site| exact(1, &take("y", site));
    let release = || exact(1, "    drop x;\n");
    let both = |first: &str, second: &str| {
        let forward = refusal(&holding(&branch("1 < 2", first, second)));
        let backward = refusal(&holding(&branch("1 < 2", second, first)));
        assert_eq!(forward.0, backward.0);
        forward
    };
    // The conditional leak and the conditional double release, at the join.
    assert_eq!(both(&leak(2), "").0, "Q046");
    assert_eq!(both(&release(), "").0, "Q046");
    assert_eq!(both(&release(), &churning(2, 2)).0, "Q046");
    // Equal net changes over different resources.
    assert_eq!(both(&leak(2), &leak(3)).0, "Q046");
    let swap = exact(1, &format!("    drop x;\n{}", take("y", 2)));
    assert_eq!(both(&swap, "").0, "Q046");
    // An acquiring loop that repeats is refused where it stands.
    assert_eq!(both(&exact(2, &take("y", 2)), "").0, "Q099");
    let releases_too = format!("    drop x;\n{}    drop y;\n", take("y", 2));
    let (code, message) = both(&exact(2, &releases_too), "");
    assert_eq!(code, "Q099");
    assert!(message.contains("releases `x`"), "{message}");
    // A name bound in an arm's loop is not one after it, or after the join.
    for late in [
        branch("1 < 2", &format!("{}    drop y;\n", churning(1, 2)), ""),
        format!("{}    drop y;\n", branch("1 < 2", &churning(1, 2), "")),
    ] {
        assert_eq!(refusal(&holding(&late)).0, "Q013");
    }
    // One identity in two arms is one slot in the emitted C.
    assert_eq!(both(&churning(1, 2), &churning(1, 2)).0, "Q202");
    assert_eq!(both(&churning(2, 2), &churning(2, 2)).0, "Q099");
    // An acquisition outside a loop keeps its refusal.
    let bare = format!("{}    drop y;\n", take("y", 2));
    assert_eq!(both(&bare, "").0, "Q103");
    for beside in [
        format!("{bare}{}", churning(1, 4)),
        format!("{}{bare}", churning(1, 4)),
    ] {
        assert_eq!(both(&beside, "").0, "Q103");
    }
    // A copied arm acquires in a branch of its own too, in either arm of it.
    for inner in [
        branch("1 < 2", &churning(1, 4), ""),
        branch("1 < 2", "", &churning(1, 4)),
    ] {
        let copied = holding(&branch("1 < 2 && 2 < 1", "", &inner));
        assert_eq!(refusal(&copied).0, "Q097");
        compile(&holding(&branch("1 < 2 && 2 < 1", &inner, ""))).unwrap();
    }
    // The bound's own gates.
    for bound in ["0", "4097"] {
        let source = entry(&branch(
            "1 < 2",
            &format!("    [| #summarize |]\n    for i in 0..{bound} {{ }}\n"),
            "",
        ));
        assert_eq!(refusal(&source).0, "Q098", "{bound}");
    }
}

/// A parameter-bounded loop in an arm is checked and emitted (card
/// `LOOP-SUMMARY-ARM-EMISSION`): the function's flow is the maximum's summary,
/// joined with the other arm's, and a call runs the taken arm natively.
#[test]
fn a_maximum_in_an_arm_is_joined_and_emitted() {
    let library = |body: &str| {
        format!(
            "module library;\n\nerror Failure {{ Failed; }}\n\nfn helper(n: u8, m: u16) -> unit {{\n{body}    return;\n}}\n"
        )
    };
    let second = CHURN
        .replace("0..n", "0..m")
        .replace("qcore_acquire(2,", "qcore_acquire(3,");
    for (then_arm, else_arm, total) in [
        (CHURN, "", 255),
        ("", CHURN, 255),
        (CHURN, second.as_str(), 65_535),
        (CHURN, churning(300, 5).as_str(), 300),
    ] {
        let module = compile(&library(&branch("1 < 2", then_arm, else_arm))).unwrap();
        assert_eq!(summary_total(&module, "helper"), total);
    }
    let leak = CHURN.replace("        drop y;\n", "");
    assert_eq!(refusal(&library(&branch("1 < 2", &leak, ""))).0, "Q200");
    // Each of these shapes is now emitted and runs natively.
    for (body, expected_acquisitions) in [
        (branch("1 < 2", CHURN, ""), 3_u64),
        (format!("{second}{}", branch("1 < 2", CHURN, "")), 6),
        (format!("{}{second}", branch("1 < 2", CHURN, "")), 6),
    ] {
        let source = program("n: u8, m: u16", &body, "    helper(3, 3);\n");
        let module = compile(&source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
        let reference = module.reference_observation.as_ref().unwrap();
        assert_eq!(acquisitions(&reference.trace), expected_acquisitions);
        assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
    }
}

/// Card `LOOP-SUMMARY-ARM-EMISSION`: a function with a parameter-bounded loop
/// in either arm runs natively at 0, 1, a middle count and the type's maximum,
/// with either arm taken, matching the reference observation and covered by the
/// joined summary.
#[test]
fn a_parameter_bounded_loop_in_either_arm_runs_natively() {
    let second = CHURN.replace("qcore_acquire(2,", "qcore_acquire(3,");
    for (ty, counts, maximum) in [
        ("u8", [0_i128, 1, 5, 255], 255_u64),
        ("i8", [-3, 0, 1, 127], 127),
        ("u16", [0, 1, 17, 65_535], 65_535),
    ] {
        // Loop in `then` arm only, and loop in `else` arm only, with each
        // condition polarity (taken and untaken).
        for (in_then, condition, taken) in [
            (true, "1 < 2", true),
            (true, "2 < 1", false),
            (false, "2 < 1", true),
            (false, "1 < 2", false),
        ] {
            let body = if in_then {
                branch(condition, CHURN, "")
            } else {
                branch(condition, "", &second)
            };
            for count in counts {
                let source = program(
                    &format!("n: {ty}"),
                    &body,
                    &format!("    helper({count});\n"),
                );
                let module =
                    compile(&source).unwrap_or_else(|error| panic!("{ty} {count}: {error:?}"));
                let reference = module.reference_observation.as_ref().unwrap();
                let expected = if taken {
                    u64::try_from(count.max(0)).unwrap()
                } else {
                    0
                };
                assert_eq!(
                    acquisitions(&reference.trace),
                    expected,
                    "{ty} in_then={in_then} taken={taken} count={count}"
                );
                assert_eq!(
                    &native(module.c_source.as_deref().unwrap()),
                    reference,
                    "{ty} in_then={in_then} taken={taken} count={count}"
                );
                assert_eq!(summary_total(&module, "helper"), maximum);
                assert!(expected <= summary_total(&module, "main"));
            }
        }
    }
}

/// Different parameter-bounded loops in both arms, nested branches, `else if`
/// chains, hoisted continuations, forwarding, untaken-arm isolation and
/// allocator failure inside an arm's parameter-bounded loop.
#[test]
fn a_parameter_bounded_loop_in_an_arm_covers_shapes_and_cleanup() {
    let second = CHURN
        .replace("0..n", "0..m")
        .replace("qcore_acquire(2,", "qcore_acquire(3,");
    // Both arms have distinct parameter-bounded loops; only the taken arm runs.
    for (condition, expected) in [("1 < 2", 4_u64), ("2 < 1", 7)] {
        let source = program(
            "n: u8, m: u16",
            &branch(condition, CHURN, &second),
            "    helper(4, 7);\n",
        );
        let module = compile(&source).unwrap();
        let reference = module.reference_observation.as_ref().unwrap();
        assert_eq!(acquisitions(&reference.trace), expected, "{condition}");
        assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
        assert_eq!(summary_total(&module, "helper"), 65_535);
    }

    // Nested branch and `else if` chain inside the callee.
    let nested = format!(
        "    if (2 < 1) {{\n{}    }} else if (1 < 2) {{\n{}    }} else {{\n{}    }}\n",
        CHURN.replace("qcore_acquire(2,", "qcore_acquire(4,"),
        branch("1 < 2", CHURN, &second),
        CHURN.replace("qcore_acquire(2,", "qcore_acquire(5,"),
    );
    let module = compile(&program("n: u8, m: u16", &nested, "    helper(3, 9);\n")).unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    assert_eq!(acquisitions(&reference.trace), 3);
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);

    // Hoisted continuation inside the callee: an early `return;` in one arm
    // leaves the parameter-bounded loop in the other.
    for (condition, expected) in [("1 < 2", 1_u64), ("2 < 1", 4)] {
        let hoisted = format!(
            "{}    if ({condition}) {{\n        drop x;\n        return;\n    }}\n{}    drop x;\n",
            take("x", 1),
            CHURN,
        );
        let module = compile(&program("n: u8", &hoisted, "    helper(3);\n")).unwrap();
        let reference = module.reference_observation.as_ref().unwrap();
        assert_eq!(acquisitions(&reference.trace), expected, "{condition}");
        assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
    }

    // Forwarding to a callee whose parameter-bounded loop stands in an arm.
    let forwarded = two_functions(
        ("n: u16", &branch("1 < 2", CHURN, "")),
        ("m: u8", "    helper(m);\n"),
        "    forward(5);\n",
    );
    let module = compile(&forwarded).unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    assert_eq!(acquisitions(&reference.trace), 5);
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);

    // Untaken arm does not count toward MAX_CALL_EVENTS or consume epochs.
    let over = MAX_CALL_EVENTS / 2 + 1;
    let untaken = program(
        "n: u32",
        &branch("2 < 1", CHURN, ""),
        &format!("    helper({over});\n"),
    );
    let module = compile(&untaken).unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    assert_eq!(acquisitions(&reference.trace), 0);
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);

    // Allocator refusal during iteration 1 of a parameter-bounded loop in an
    // arm releases that iteration's resource and the outer resources.
    let two_in_loop = "    [| #summarize |]\n    for i in 0..n {\n        let y = qcore_acquire(2, true, Failure);\n        let z = qcore_acquire(3, true, Failure);\n        drop z;\n        drop y;\n    }\n";
    let body = format!(
        "{}{}    drop a;\n",
        take("a", 5),
        branch("1 < 2", two_in_loop, "")
    );
    let source = program(
        "n: u8",
        &body,
        "    let x = qcore_acquire(1, true, Failure);\n    helper(3);\n    drop x;\n",
    );
    let module = compile(&source).unwrap();
    let c = module.c_source.as_deref().unwrap();
    let marker = "static bool q_acquire(";
    assert_eq!(c.matches("malloc(1)").count(), 1);
    assert_eq!(c.matches(marker).count(), 1);
    let refused = c
        .replace("malloc(1)", "(q_attempts++ < 5 ? malloc(1) : NULL)")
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
    assert_eq!(
        events,
        [
            "A 1".to_owned(),
            "A 5".to_owned(),
            "A 2".to_owned(),
            "A 3".to_owned(),
            "R 3".to_owned(),
            "R 2".to_owned(),
            format!("A {}", identity(2, 1)),
            format!("R {}", identity(2, 1)),
            "R 5".to_owned(),
            "R 1".to_owned(),
        ],
        "{stdout}"
    );
    assert_eq!(stdout.lines().last(), Some("ERR 1"), "{stdout}");
}

/// A call that passes a count, a forwarded one included, is refused by name in
/// an arm and after a branch that returns.
#[test]
fn a_count_is_not_passed_inside_an_arm() {
    let why = "stands at the top level of a body";
    let refused = |source: String| {
        let (code, message) = refusal(&source);
        assert_eq!(code, "Q500", "{source}");
        assert!(message.contains(why), "{message}");
    };
    let forward =
        |body: &str| two_functions(("n: u8", CHURN), ("m: u8", body), "    forward(3);\n");
    refused(forward(&branch("1 < 2", "    helper(m);\n", "")));
    refused(forward(&branch("1 < 2", "", "    helper(m);\n")));
    refused(forward(
        "    if (2 < 1) {\n    return;\n    }\n    helper(m);\n",
    ));
    for body in ["    helper(3);\n", "    helper(0);\n"] {
        refused(program("n: u8", CHURN, &branch("1 < 2", body, "")));
    }
    // The call of a function that forwards.
    refused(two_functions(
        ("n: u8", CHURN),
        ("m: u8", "    helper(m);\n"),
        &branch("1 < 2", "    forward(3);\n", ""),
    ));
    // A forwarding function with a branch before its top-level forwarding call
    // is now admitted and runs natively (card `LOOP-SUMMARY-ARM-EMISSION`).
    let module = compile(&forward(&format!(
        "{}    helper(m);\n",
        branch("1 < 2", &churning(2, 5), "")
    )))
    .unwrap();
    let reference = module.reference_observation.as_ref().unwrap();
    assert_eq!(acquisitions(&reference.trace), 5);
    assert_eq!(&native(module.c_source.as_deref().unwrap()), reference);
}
