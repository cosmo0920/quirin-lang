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

//! Card `W48-QR-RECORD-THROWS-RESULT`: throwing functions (`effects {
//! throws<ArithmeticError> }`) returning scalar records (including nested
//! scalar records) on `source.scalar-calls.v1`, emitted through a struct
//! out-parameter in C and bound in `Result::Ok { value: r }` and `?`
//! propagation.

use qcore_compiler::scalar_types::{ArithmeticError, PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};

const HEADER: &str = "#import std.fmt;\n#import std.io;\n#import std.logger;\n";
const THROWS: &str = "throws<ArithmeticError>";

fn host_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple: "x86_64-unknown-linux-gnu".into(),
        compiler: "the host C compiler".into(),
    }
}

fn compile_for(source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files_for_target(
        &[SourceFile::new("record_throws_result.qr", source)],
        &CompileOptions::default(),
        Some(&host_target()),
    )
}

fn admitted(source: &str) -> CompiledModule {
    let m = compile_for(source).unwrap_or_else(|e| panic!("refused: {e:?}\n{source}"));
    assert_eq!(m.execution_profile, SourceExecutionProfile::ScalarCallsV1);
    m
}

fn refused_with(source: &str, code: &str, needle: &str) {
    let errors = compile_for(source).expect_err(source);
    assert!(
        errors
            .iter()
            .any(|d| d.code == code && d.message.contains(needle)),
        "expected {code} containing `{needle}` for\n{source}\n{errors:?}"
    );
}

fn lines(m: &CompiledModule) -> Vec<String> {
    m.extern_observation.clone().unwrap_or_default()
}

fn outcome(m: &CompiledModule) -> Result<i32, (String, u32)> {
    match &m.reference_observation.as_ref().expect("an entry").outcome {
        qcore_compiler::ExecutionOutcome::Ok { value, .. } => Ok(*value),
        qcore_compiler::ExecutionOutcome::Error { name, tag } => Err((name.clone(), *tag)),
    }
}

fn raised(error: ArithmeticError) -> Result<i32, (String, u32)> {
    Err((error.to_string(), u32::from(error.tag())))
}

#[test]
fn scalar_record_throws_ok_and_err_paths_evaluate_and_emit_struct_out_param() {
    let source = format!(
        "{HEADER}\
type Pair {{ quot: i32, rem: i32 }}\n\
fn divmod(a: i32, b: i32) -> Pair effects {{ {THROWS} }} {{\n\
    let q = a / b;\n\
    let r = a % b;\n\
    return Pair {{ quot: q, rem: r }};\n\
}}\n\
fn show(a: i32, b: i32) -> unit effects {{ io }} {{\n\
    match divmod(a, b) {{\n\
        Result::Ok {{ value: p }} => {{\n\
            let q = p.quot;\n\
            let r = p.rem;\n\
            print dec q;\n\
            print dec r;\n\
            return;\n\
        }}\n\
        Result::Err {{ error: e }} => {{\n\
            match e {{\n\
                ArithmeticError::Overflow => {{ log warn dec 1; return; }}\n\
                ArithmeticError::DivisionByZero => {{ log error dec 2; return; }}\n\
                ArithmeticError::OutOfRange => {{ log warn dec 3; return; }}\n\
            }}\n\
        }}\n\
    }}\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    show(17, 5);\n\
    show(10, 0);\n\
    show(-2147483648, -1);\n\
    return;\n\
}}\n"
    );
    let m = admitted(&source);
    assert_eq!(outcome(&m), Ok(0));
    assert_eq!(
        lines(&m),
        vec!["out: 3", "out: 2", "err: [ERROR] 2", "err: [WARN] 1"]
    );
    let c = m.c_source.as_deref().expect("emitted C");
    assert!(
        c.contains("struct qcore_record_Pair *q_result"),
        "expected struct out-parameter in emitted C:\n{c}"
    );
}

#[test]
fn nested_record_throws_and_chained_try_propagation_evaluate() {
    let source = format!(
        "{HEADER}\
type Inner {{ sum: i32, small: u8 }}\n\
type Outer {{ inner: Inner, ok: bool, tag: i64 }}\n\
fn make_inner(a: i32, b: i32) -> Inner effects {{ {THROWS} }} {{\n\
    let s = a + b;\n\
    let u = s as u8;\n\
    return Inner {{ sum: s, small: u }};\n\
}}\n\
fn make_outer(a: i32, b: i32) -> Outer effects {{ {THROWS} }} {{\n\
    let inner = make_inner(a, b)?;\n\
    let doubled = (inner.sum as i64) * 2;\n\
    return Outer {{ inner: inner, ok: true, tag: doubled }};\n\
}}\n\
fn forward_outer(a: i32, b: i32) -> Outer effects {{ {THROWS} }} {{\n\
    return make_outer(a, b)?;\n\
}}\n\
fn extract_sum(a: i32, b: i32) -> i32 effects {{ {THROWS} }} {{\n\
    return forward_outer(a, b)?.inner.sum;\n\
}}\n\
fn run_case(a: i32, b: i32) -> unit effects {{ io }} {{\n\
    match forward_outer(a, b) {{\n\
        Result::Ok {{ value: o }} => {{\n\
            let sum = o.inner.sum;\n\
            let small = o.inner.small;\n\
            let ok = o.ok;\n\
            let tag = o.tag;\n\
            print dec sum;\n\
            print dec small;\n\
            print dec ok;\n\
            print dec tag;\n\
            return;\n\
        }}\n\
        Result::Err {{ error: e }} => {{\n\
            match e {{\n\
                ArithmeticError::Overflow => {{ log warn dec 11; return; }}\n\
                ArithmeticError::DivisionByZero => {{ log warn dec 12; return; }}\n\
                ArithmeticError::OutOfRange => {{ log warn dec 13; return; }}\n\
            }}\n\
        }}\n\
    }}\n\
}}\n\
fn main() -> unit effects {{ io, {THROWS} }} {{\n\
    run_case(20, 22);\n\
    run_case(200, 100);\n\
    run_case(2147483647, 1);\n\
    let direct = extract_sum(10, 5)?;\n\
    print dec direct;\n\
    return;\n\
}}\n"
    );
    let m = admitted(&source);
    assert_eq!(outcome(&m), Ok(0));
    assert_eq!(
        lines(&m),
        vec![
            "out: 42",
            "out: 42",
            "out: true",
            "out: 84",
            "err: [WARN] 13",
            "err: [WARN] 11",
            "out: 15",
        ]
    );
}

#[test]
fn continuing_match_arm_mutates_bound_record_and_entry_propagates_record_error() {
    let continuing = format!(
        "{HEADER}\
type Pair {{ x: i32, y: i32 }}\n\
fn checked_pair(a: i32, b: i32) -> Pair effects {{ {THROWS} }} {{\n\
    return Pair {{ x: a + b, y: a / b }};\n\
}}\n\
fn compute(a: i32, b: i32) -> i32 effects {{ mut, io }} {{\n\
    let acc = Pair {{ x: 0, y: 0 }};\n\
    match checked_pair(a, b) {{\n\
        Result::Ok {{ value: p }} => {{\n\
            p.x = p.x + 1;\n\
            acc.x = p.x;\n\
            acc.y = p.y;\n\
        }}\n\
        Result::Err {{ error: e }} => {{\n\
            acc.x = -1;\n\
            log warn dec 99;\n\
        }}\n\
    }}\n\
    return acc.x + acc.y;\n\
}}\n\
fn main() -> unit effects {{ mut, io }} {{\n\
    let r1 = compute(10, 2);\n\
    let r2 = compute(10, 0);\n\
    print dec r1;\n\
    print dec r2;\n\
    return;\n\
}}\n"
    );
    let m = admitted(&continuing);
    assert_eq!(outcome(&m), Ok(0));
    assert_eq!(lines(&m), vec!["err: [WARN] 99", "out: 18", "out: -1"]);

    // Propagating an error from a record-returning helper out of `main`.
    let propagating = format!(
        "{HEADER}\
type Pair {{ x: i32, y: i32 }}\n\
fn checked_pair(a: i32, b: i32) -> Pair effects {{ {THROWS} }} {{\n\
    return Pair {{ x: a + b, y: a / b }};\n\
}}\n\
fn main() -> unit effects {{ io, {THROWS} }} {{\n\
    let ok = checked_pair(6, 2)?;\n\
    let ok_x = ok.x;\n\
    print dec ok_x;\n\
    let bad = checked_pair(6, 0)?;\n\
    let bad_x = bad.x;\n\
    print dec bad_x;\n\
    return;\n\
}}\n"
    );
    let m = admitted(&propagating);
    assert_eq!(outcome(&m), raised(ArithmeticError::DivisionByZero));
    assert_eq!(lines(&m), vec!["out: 8"]);
}

#[test]
fn fail_closed_negative_controls_refuse() {
    // 1. Return type mismatch in a throwing function returning a record.
    refused_with(
        &format!(
            "{HEADER}\
type P {{ x: i32 }}\n\
type Q {{ x: i32 }}\n\
fn make() -> P effects {{ {THROWS} }} {{\n\
    return Q {{ x: 1 }};\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    let v = 1;\n\
    print dec v;\n\
    return;\n\
}}\n"
        ),
        "Q020",
        "return type mismatch",
    );

    // 2. Type mismatch using the record bound in `Result::Ok`.
    refused_with(
        &format!(
            "{HEADER}\
type P {{ x: i32 }}\n\
type Q {{ x: i32 }}\n\
fn make(a: i32) -> P effects {{ {THROWS} }} {{\n\
    return P {{ x: a + 1 }};\n\
}}\n\
fn take_q(q: Q) -> i32 {{\n\
    return q.x;\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    match make(1) {{\n\
        Result::Ok {{ value: p }} => {{\n\
            let v = take_q(p);\n\
            print dec v;\n\
            return;\n\
        }}\n\
        Result::Err {{ error: e }} => {{ return; }}\n\
    }}\n\
}}\n"
        ),
        "Q020",
        "expected Q expression, found P",
    );

    // 3. Owned-field record (`bytes`) in a throwing function still refuses.
    refused_with(
        &format!(
            "{HEADER}\
type Owned {{ buf: bytes }}\n\
fn make() -> Owned effects {{ {THROWS} }} {{\n\
    return Owned {{ buf: 1 }};\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    let v = 1;\n\
    print dec v;\n\
    return;\n\
}}\n"
        ),
        "Q020",
        "W48-QR-OWNED-RECORD-ACROSS-CALL",
    );

    // 4. Unhandled `ArithmeticError` when calling a throwing record function.
    refused_with(
        &format!(
            "{HEADER}\
type P {{ x: i32 }}\n\
fn make(a: i32) -> P effects {{ {THROWS} }} {{\n\
    return P {{ x: a + 1 }};\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    let p = make(1);\n\
    let x = p.x;\n\
    print dec x;\n\
    return;\n\
}}\n"
        ),
        "Q020",
        "may raise `ArithmeticError` is unhandled",
    );

    // 5. Using `?` on a throwing record function without `throws<ArithmeticError>` on caller.
    refused_with(
        &format!(
            "{HEADER}\
type P {{ x: i32 }}\n\
fn make(a: i32) -> P effects {{ {THROWS} }} {{\n\
    return P {{ x: a + 1 }};\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    let p = make(1)?;\n\
    let x = p.x;\n\
    print dec x;\n\
    return;\n\
}}\n"
        ),
        "Q020",
        "does not permit `throws<ArithmeticError>`",
    );

    // 6. Matching a non-throwing record function still refuses.
    refused_with(
        &format!(
            "{HEADER}\
type P {{ x: i32 }}\n\
fn make(a: i32) -> P {{\n\
    return P {{ x: a }};\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    match make(1) {{\n\
        Result::Ok {{ value: p }} => {{ let x = p.x; print dec x; return; }}\n\
        Result::Err {{ error: e }} => {{ return; }}\n\
    }}\n\
}}\n"
        ),
        "Q020",
        "declares no `throws<ArithmeticError>`",
    );

    // 7. Executable entry returning a record (even when throwing) still refuses.
    refused_with(
        &format!(
            "{HEADER}\
type P {{ x: i32 }}\n\
fn helper() -> i32 {{ return 1; }}\n\
fn main() -> P effects {{ {THROWS} }} {{\n\
    return P {{ x: helper() }};\n\
}}\n"
        ),
        "Q020",
        "an executable entry returns i32 or unit",
    );
}

#[cfg(unix)]
mod native {
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    pub const BUILDS: &[(&str, &[&str])] = &[
        (
            "O0-asan-ubsan",
            &[
                "-O0",
                "-fsanitize=address,undefined",
                "-fno-sanitize-recover=all",
            ],
        ),
        (
            "O2-ubsan",
            &[
                "-O2",
                "-fsanitize=undefined,integer",
                "-fno-sanitize-recover=all",
            ],
        ),
        ("O2", &["-O2"]),
    ];

    pub struct Built {
        dir: std::path::PathBuf,
        pub binary: std::path::PathBuf,
    }
    impl Drop for Built {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    pub fn build(source: &str, flags: &[&str]) -> Result<Built, String> {
        let dir = std::env::temp_dir().join(format!(
            "qcore-w48-rtr-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("main.c"), source).unwrap();
        let compiler = std::env::var("QCORE_CLANG").unwrap_or("clang".into());
        let out = Command::new(compiler)
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
            .args(flags)
            .arg(dir.join("main.c"))
            .arg("-o")
            .arg(dir.join("main"))
            .output()
            .expect("Clang is required for this native check");
        let binary = dir.join("main");
        let built = Built { dir, binary };
        if out.status.success() {
            Ok(built)
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    }
}

/// Native Clang execution under ASan/UBSan and `-O2`: verifies that throwing
/// functions returning scalar records and nested scalar records match the
/// closed reference evaluator on both `Ok` and `Err` (overflow, div-by-zero,
/// out-of-range) paths, including chained `?` propagation and `match` record
/// slots.
#[cfg(unix)]
#[test]
fn native_record_throws_result_matches_closed_evaluator() {
    use native::*;
    use std::process::Command;

    let programs = [
        // 1. Flat scalar record: Ok + DivisionByZero + Overflow, exit 0.
        (
            format!(
                "{HEADER}\
type Pair {{ quot: i32, rem: i32 }}\n\
fn divmod(a: i32, b: i32) -> Pair effects {{ {THROWS} }} {{\n\
    return Pair {{ quot: a / b, rem: a % b }};\n\
}}\n\
fn run(a: i32, b: i32) -> unit effects {{ io }} {{\n\
    match divmod(a, b) {{\n\
        Result::Ok {{ value: p }} => {{\n\
            let q = p.quot;\n\
            let r = p.rem;\n\
            print dec q;\n\
            print dec r;\n\
            return;\n\
        }}\n\
        Result::Err {{ error: e }} => {{\n\
            match e {{\n\
                ArithmeticError::Overflow => {{ log warn dec 1; return; }}\n\
                ArithmeticError::DivisionByZero => {{ log error dec 2; return; }}\n\
                ArithmeticError::OutOfRange => {{ log warn dec 3; return; }}\n\
            }}\n\
        }}\n\
    }}\n\
}}\n\
fn main() -> unit effects {{ io }} {{\n\
    run(23, 4);\n\
    run(9, 0);\n\
    run(-2147483648, -1);\n\
    return;\n\
}}\n"
            ),
            0,
        ),
        // 2. Nested scalar record (with bool, u8, i64) + chained `?`, exit 0.
        (
            format!(
                "{HEADER}\
type Inner {{ sum: i32, small: u8 }}\n\
type Outer {{ inner: Inner, ok: bool, wide: i64 }}\n\
fn make_inner(a: i32, b: i32) -> Inner effects {{ {THROWS} }} {{\n\
    let s = a + b;\n\
    let u = s as u8;\n\
    return Inner {{ sum: s, small: u }};\n\
}}\n\
fn make_outer(a: i32, b: i32) -> Outer effects {{ {THROWS} }} {{\n\
    let inner = make_inner(a, b)?;\n\
    let w = (inner.sum as i64) * 10;\n\
    return Outer {{ inner: inner, ok: true, wide: w }};\n\
}}\n\
fn probe(a: i32, b: i32) -> unit effects {{ mut, io }} {{\n\
    let summary = Inner {{ sum: 0, small: 0 }};\n\
    match make_outer(a, b) {{\n\
        Result::Ok {{ value: o }} => {{\n\
            o.inner.sum = o.inner.sum + 1;\n\
            summary.sum = o.inner.sum;\n\
            let ok = o.ok;\n\
            let wide = o.wide;\n\
            print dec ok;\n\
            print dec wide;\n\
        }}\n\
        Result::Err {{ error: e }} => {{\n\
            summary.sum = -1;\n\
            match e {{\n\
                ArithmeticError::Overflow => {{ log warn dec 10; }}\n\
                ArithmeticError::DivisionByZero => {{ log warn dec 20; }}\n\
                ArithmeticError::OutOfRange => {{ log warn dec 30; }}\n\
            }}\n\
        }}\n\
    }}\n\
    let total = summary.sum;\n\
    print dec total;\n\
    return;\n\
}}\n\
fn main() -> unit effects {{ mut, io }} {{\n\
    probe(12, 8);\n\
    probe(200, 100);\n\
    probe(2147483647, 1);\n\
    return;\n\
}}\n"
            ),
            0,
        ),
        // 3. Propagated Overflow from a nested record-returning callee -> exit 81 (80 + 1).
        (
            format!(
                "{HEADER}\
type Pair {{ x: i32, y: i32 }}\n\
type Wrap {{ p: Pair, z: i32 }}\n\
fn add_pair(a: i32, b: i32) -> Pair effects {{ {THROWS} }} {{\n\
    return Pair {{ x: a + b, y: a - b }};\n\
}}\n\
fn wrap(a: i32, b: i32) -> Wrap effects {{ {THROWS} }} {{\n\
    let p = add_pair(a, b)?;\n\
    return Wrap {{ p: p, z: p.x }};\n\
}}\n\
fn main() -> unit effects {{ io, {THROWS} }} {{\n\
    let w1 = wrap(3, 4)?;\n\
    let x1 = w1.p.x;\n\
    let z1 = w1.z;\n\
    print dec x1;\n\
    print dec z1;\n\
    let w2 = wrap(2147483647, 1)?;\n\
    let z2 = w2.z;\n\
    print dec z2;\n\
    return;\n\
}}\n"
            ),
            81,
        ),
        // 4. Propagated DivisionByZero via direct field access on `?` -> exit 82 (80 + 2).
        (
            format!(
                "{HEADER}\
type Pair {{ q: i32, r: i32 }}\n\
fn divmod(a: i32, b: i32) -> Pair effects {{ {THROWS} }} {{\n\
    return Pair {{ q: a / b, r: a % b }};\n\
}}\n\
fn main() -> unit effects {{ io, {THROWS} }} {{\n\
    let q = divmod(10, 0)?.q;\n\
    print dec q;\n\
    return;\n\
}}\n"
            ),
            82,
        ),
    ];

    for (source, status) in &programs {
        let m = admitted(source);
        let reference = lines(&m);
        match outcome(&m) {
            Ok(_) => assert_eq!(*status, 0, "{source}"),
            Err((_, tag)) => assert_eq!(*status, 80 + tag as i32, "{source}"),
        }
        let project = |stream: &str| {
            reference
                .iter()
                .filter_map(|line| line.strip_prefix(&format!("{stream}: ")))
                .map(|line| format!("{line}\n"))
                .collect::<String>()
        };
        let c = m.c_source.unwrap();
        for (label, flags) in BUILDS {
            let built = build(&c, flags).unwrap_or_else(|e| panic!("{label}: {e}\n{c}"));
            let out = Command::new(&built.binary).output().unwrap();
            assert_eq!(out.status.code(), Some(*status), "{label}\n{source}");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                project("out"),
                "{label}"
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stderr),
                project("err"),
                "{label}"
            );
        }
    }
}
