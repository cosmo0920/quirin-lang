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

//! Card `W48-QR-VALUE-STATEMENT-EXPRESSIONS`: nested expressions (parentheses,
//! unary `-`, chained `+`/`-`/`*`/`/`/`%` with standard precedence, comparisons,
//! and `as T` conversions) in the shared value-statement reader/checker/emitter
//! across the extern, buffer, and task routes.

use std::collections::BTreeMap;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};

fn compile_extern(source: &str) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files_for_target(
        &[SourceFile::new("app.qr", source)],
        &CompileOptions {
            entry: None,
            extern_contracts: Some(BTreeMap::from([(
                "contract.qc".to_owned(),
                EXTERN_CONTRACTS.to_owned(),
            )])),
            native_libraries: None,
            native_library_headers: None,
        },
        Some(&host_target()),
    )
}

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

fn compile_with_target(
    files: &[SourceFile],
    target: Option<&RecordedTarget>,
) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    compile_files_for_target(files, &CompileOptions::default(), target)
}

#[cfg(unix)]
fn build_and_run_c(
    tag: &str,
    c_source: &str,
    extra_c: Option<&str>,
    pthread: bool,
) -> (i32, String) {
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("qcore_vse_{}_{}_{}", std::process::id(), tag, id));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let main_c = dir.join("main.c");
    std::fs::write(&main_c, c_source).expect("write main.c");
    let bin = dir.join("prog");
    let mut cmd = Command::new("cc");
    cmd.args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-O2"])
        .arg(&main_c);
    if let Some(extra) = extra_c {
        let extra_path = dir.join("stubs.c");
        std::fs::write(&extra_path, extra).expect("write stubs.c");
        cmd.arg(&extra_path);
    }
    if pthread {
        cmd.arg("-lpthread");
    }
    cmd.arg("-o").arg(&bin);
    let compile = cmd.output().expect("invoke cc");
    assert!(
        compile.status.success(),
        "cc failed for {tag}:\n{}\n--- C ---\n{c_source}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let run = Command::new(&bin).output().expect("run binary");
    let _ = std::fs::remove_dir_all(&dir);
    let mut combined = String::from_utf8_lossy(&run.stdout).into_owned();
    if combined.is_empty() {
        combined = String::from_utf8_lossy(&run.stderr).into_owned();
    }
    (run.status.code().unwrap_or(-1), combined)
}

// ---------------------------------------------------------------------------
// 1. Extern route (composed with std.io / std.fmt for native observation)
// ---------------------------------------------------------------------------

const EXTERN_CONTRACTS: &str = r#"module contract;

extern fn q_in_i32() -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn q_in_f64() -> f64
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};
"#;

#[test]
fn extern_nested_expressions_precedence_and_native_execution() {
    let source = r#"#import std.extern;
#import std.fmt;
#import std.io;

extern fn q_in_i32() -> i32;

fn main() -> unit effects { io, throws<ArithmeticError> } {
    let a = q_in_i32() succeeds 2;
    let b = q_in_i32() succeeds 4;
    let c = q_in_i32() succeeds 3;
    let d = q_in_i32() succeeds 2;
    let dyn_x = q_in_i32();
    let paren = (a + b) * c;
    let prec = a + b * c;
    let neg = -(a + b);
    let wide = (a + b) as i64;
    let cmp = (a + b) == (c * d);
    let folded_mix = (1 + 2) * a;
    let dyn_mix = (1 + 2) * (dyn_x + 1);
    let cast_chain = a as i64 + 1;
    print dec paren;
    print dec prec;
    print dec neg;
    print dec wide;
    print dec cmp;
    print dec folded_mix;
    print dec cast_chain;
    return;
}
"#;
    let module = compile_extern(source).expect("extern nested expressions");
    let c = module.c_source.as_deref().expect("emitted C");
    // Constant subexpression (1 + 2) calls the non-try helper; runtime ops call try helpers.
    assert!(
        c.contains("q_scalar_add_i32("),
        "expected folded helper:\n{c}"
    );
    assert!(
        c.contains("q_scalar_try_add_i32(") && c.contains("q_scalar_try_mul_i32("),
        "expected try helpers:\n{c}"
    );
    #[cfg(unix)]
    {
        let stubs = r#"
#include <stdint.h>
static int idx = 0;
static const int32_t vals[5] = { 2, 4, 3, 2, 5 };
int32_t q_in_i32(void) { return vals[idx++]; }
"#;
        let (code, stdout) = build_and_run_c("extern_nested", c, Some(stubs), false);
        assert_eq!(code, 0);
        // a=2, b=4, c=3, d=2
        // (2+4)*3 = 18, 2+4*3 = 14, -(2+4) = -6, (2+4) as i64 = 6,
        // (2+4) == (3*2) -> true, (1+2)*2 = 6, 2 as i64 + 1 = 3
        assert_eq!(stdout, "18\n14\n-6\n6\ntrue\n6\n3\n");
    }
}

#[test]
fn extern_nested_expressions_runtime_error_order() {
    let source = r#"#import std.extern;
#import std.io;

extern fn q_in_i32() -> i32;

fn main() -> unit effects { io, throws<ArithmeticError> } {
    let a = q_in_i32();
    let b = q_in_i32();
    let c = q_in_i32();
    let d = q_in_i32();
    let z = (a + b) * (c / d);
    return;
}
"#;
    let module = compile_extern(source).expect("admitted");
    #[cfg_attr(not(unix), allow(unused_variables))]
    let c = module.c_source.as_deref().expect("emitted C");

    #[cfg(unix)]
    {
        // Left subexpression (INT32_MAX + 1) overflows BEFORE right (1 / 0) divides by zero.
        // ArithmeticError::Overflow tag = 1 => exit 81.
        let stubs_overflow = r#"
#include <stdint.h>
static int idx = 0;
static const int32_t vals[4] = { 2147483647, 1, 1, 0 };
int32_t q_in_i32(void) { return vals[idx++]; }
"#;
        let (code, _) = build_and_run_c("extern_err_overflow", c, Some(stubs_overflow), false);
        assert_eq!(code, 81, "expected Overflow (81) before DivisionByZero");

        // Left subexpression succeeds (1 + 2 = 3), right subexpression (1 / 0) raises DivisionByZero.
        // ArithmeticError::DivisionByZero tag = 2 => exit 82.
        let stubs_div0 = r#"
#include <stdint.h>
static int idx = 0;
static const int32_t vals[4] = { 1, 2, 1, 0 };
int32_t q_in_i32(void) { return vals[idx++]; }
"#;
        let (code, _) = build_and_run_c("extern_err_div0", c, Some(stubs_div0), false);
        assert_eq!(code, 82, "expected DivisionByZero (82)");
    }
}

#[test]
fn extern_nested_expressions_fail_closed_refusals() {
    // 1. Missing throws<ArithmeticError> on runtime nested expression.
    let no_throws = r#"#import std.extern;
extern fn q_in_i32() -> i32;
fn main() -> unit effects { io } {
    let a = q_in_i32();
    let b = q_in_i32();
    let z = (a + b) * 2;
    return;
}
"#;
    let err = compile_extern(no_throws).expect_err("missing throws<ArithmeticError> must refuse");
    assert!(
        err.iter()
            .any(|d| d.message.contains("throws<ArithmeticError>")),
        "{err:?}"
    );

    // 2. Static overflow in constant subexpression refused even with throws<ArithmeticError>.
    let static_ovf = r#"#import std.extern;
extern fn q_in_i32() -> i32;
fn main() -> unit effects { io, throws<ArithmeticError> } {
    let a = q_in_i32();
    let z = (2147483647 + 1) * a;
    return;
}
"#;
    let err = compile_extern(static_ovf).expect_err("static overflow in subexpression must refuse");
    assert!(
        err.iter().any(|d| d.message.contains("Overflow")),
        "{err:?}"
    );

    // 3. Mixed types across nested subexpressions refused.
    let mixed = r#"#import std.extern;
extern fn q_in_i32() -> i32;
fn main() -> unit effects { io, throws<ArithmeticError> } {
    let a = q_in_i32();
    let b = a as i64;
    let z = (a + 1) + b;
    return;
}
"#;
    let err = compile_extern(mixed).expect_err("mixed types must refuse");
    assert!(
        err.iter()
            .any(|d| d.message.contains("no implicit conversion")),
        "{err:?}"
    );

    // 4. Float comparison without partial_eq refused; admitted with partial_eq.
    let float_no_eff = r#"#import std.extern;
extern fn q_in_f64() -> f64;
fn main() -> unit effects { io } {
    let x = q_in_f64();
    let y = q_in_f64();
    let eq = (x + 1.0) == (y * 2.0);
    return;
}
"#;
    let err = compile_extern(float_no_eff).expect_err("float == without partial_eq must refuse");
    assert!(
        err.iter().any(|d| d.message.contains("partial_eq")),
        "{err:?}"
    );

    let float_with_eff = float_no_eff.replace(
        "fn main() -> unit effects { io } {",
        "fn main() -> unit effects { io, partial_eq } {",
    );
    compile_extern(&float_with_eff).expect("float == with partial_eq admitted");
}

// ---------------------------------------------------------------------------
// 2. Buffer route (folded check-time constants + native execution)
// ---------------------------------------------------------------------------

#[test]
fn buffer_nested_expressions_and_native_execution() {
    let source = r#"#import std.buffer;
#import std.fmt;
#import std.io;

fn main() -> unit effects { io, alloc } {
    let buf = bytes(4);
    let a = 2;
    let b = 4;
    let c = 3;
    let d = 2;
    let paren = (a + b) * c;
    let prec = a + b * c;
    let neg = -(a + b);
    let wide = (a + b) as i64;
    let cmp = (a + b) == (c * d);
    let cast_add = a as i64 + 10;
    print dec paren;
    print dec prec;
    print dec neg;
    print dec wide;
    print dec cmp;
    print dec cast_add;
    drop buf;
    return;
}
"#;
    let module = compile_with_target(
        &[SourceFile::new("buffer_nested.qr", source)],
        Some(&host_target()),
    )
    .expect("buffer nested expressions");
    assert_eq!(
        module.execution_profile,
        SourceExecutionProfile::StandardBufferV1
    );
    #[cfg_attr(not(unix), allow(unused_variables))]
    let c = module.c_source.as_deref().expect("emitted C");
    #[cfg(unix)]
    {
        let (code, stdout) = build_and_run_c("buffer_nested", c, None, false);
        assert_eq!(code, 0);
        assert_eq!(stdout, "18\n14\n-6\n6\ntrue\n12\n");
    }
}

#[test]
fn buffer_nested_expressions_fail_closed_refusals() {
    // Static overflow inside nested subexpression on u8.
    let overflow = r#"#import std.buffer;
fn main() -> unit {
    let buf = bytes(4);
    let a = 1 as u8;
    let z = (200 + 100) * a;
    drop buf;
    return;
}
"#;
    let err = compile_with_target(
        &[SourceFile::new("buf_ovf.qr", overflow)],
        Some(&host_target()),
    )
    .expect_err("u8 subexpression overflow must refuse");
    assert!(
        err.iter().any(|d| d.message.contains("Overflow")),
        "{err:?}"
    );

    // Static division by zero inside nested subexpression.
    let div0 = r#"#import std.buffer;
fn main() -> unit {
    let buf = bytes(4);
    let a = 5;
    let z = (a + 1) / (a - 5);
    drop buf;
    return;
}
"#;
    let err = compile_with_target(
        &[SourceFile::new("buf_div0.qr", div0)],
        Some(&host_target()),
    )
    .expect_err("static division by zero must refuse");
    assert!(
        err.iter().any(|d| d.message.contains("DivisionByZero")),
        "{err:?}"
    );

    // Missing partial_ord on nested float comparison.
    let float_cmp = r#"#import std.buffer;
fn main() -> unit {
    let buf = bytes(4);
    let x = 1.5;
    let y = 2.0;
    let lt = (x + 0.5) < (y * 2.0);
    drop buf;
    return;
}
"#;
    let err = compile_with_target(
        &[SourceFile::new("buf_flt.qr", float_cmp)],
        Some(&host_target()),
    )
    .expect_err("float < without partial_ord must refuse");
    assert!(
        err.iter().any(|d| d.message.contains("partial_ord")),
        "{err:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Task route (runtime worker expressions, error propagation, native runs)
// ---------------------------------------------------------------------------

const TASK_HEADER: &str = "#import std.concurrency;\n#import std.fmt;\n#import std.io;\n#import std.logger;\nconcurrency checked;\n";
const TASK_ENTRY_EFFECTS: &str = "throws<SpawnError>, spawn, join, may_block";

#[test]
fn task_nested_expressions_and_native_execution() {
    let source = format!(
        r#"{TASK_HEADER}
fn compute(a: i32, b: i32, c: i32) -> i32 effects {{ throws<ArithmeticError> }} {{
    let paren = (a + b) * c;
    let prec = a + b * c;
    let neg = -(a + b);
    let wide = (a + b) as i64;
    let eq = (a + b) == (c * 2);
    let back = wide as i32;
    let sum = paren + prec + neg + back;
    return sum;
}}

fn main() -> i32 effects {{ {TASK_ENTRY_EFFECTS}, io, throws<ArithmeticError> }} {{
    let a = 2;
    let b = 4;
    let c = 3;
    thread scope s {{
        let h = spawn s compute(copy a, copy b, copy c)?;
        let r = join move h?;
        print dec r;
        return 0;
    }}
}}
"#
    );
    let module = compile_with_target(
        &[SourceFile::new("task_nested.qr", source)],
        Some(&host_target()),
    )
    .expect("task nested expressions");
    #[cfg_attr(not(unix), allow(unused_variables))]
    let c = module.c_source.as_deref().expect("emitted C");
    #[cfg(unix)]
    {
        let (code, stdout) = build_and_run_c("task_nested", c, None, true);
        assert_eq!(code, 0);
        // paren=18, prec=14, neg=-6, back=6 => 18 + 14 - 6 + 6 = 32
        assert_eq!(stdout, "32\n");
    }
}

#[test]
fn task_nested_expressions_error_order_and_refusals() {
    // 1. Runtime error order: (a + b) overflows before (c / d) divides by zero.
    let err_order = format!(
        r#"{TASK_HEADER}
fn eval_order(a: i32, b: i32, c: i32, d: i32) -> i32 effects {{ throws<ArithmeticError> }} {{
    let z = (a + b) * (c / d);
    return z;
}}

fn main() -> i32 effects {{ {TASK_ENTRY_EFFECTS}, throws<ArithmeticError> }} {{
    let a = 2147483647;
    let b = 1;
    let c = 1;
    let d = 0;
    thread scope s {{
        let h = spawn s eval_order(copy a, copy b, copy c, copy d)?;
        match join move h {{
            Result::Ok {{ value: r }} => {{
                return r;
            }}
            Result::Err {{ error: e }} => {{
                raise e;
            }}
        }}
    }}
}}
"#
    );
    let module = compile_with_target(
        &[SourceFile::new("task_err_order.qr", err_order)],
        Some(&host_target()),
    )
    .expect("task error order admitted");
    let tasks = module
        .checked
        .as_scoped_tasks()
        .expect("scoped task module");
    let out = qcore_core::prelude::concurrency::task_execution::render_task_observation(
        &qcore_core::prelude::concurrency::task_execution::execute_task_module(
            tasks,
            &qcore_core::prelude::concurrency::task_execution::TaskExecutionScript::default(),
        )
        .expect("reference task execution"),
    );
    // Worker raises ArithmeticError::Overflow before DivisionByZero;
    // creator re-raises it (trace names Overflow).
    assert!(
        out.contains("QCORE_TASK_RESULT 1 ERROR ArithmeticError::Overflow"),
        "expected Overflow in task trace, got stdout={out:?}"
    );
    assert!(
        out.contains("QCORE_TASK_RESULT 0 ERROR ArithmeticError::Overflow"),
        "expected root Overflow in task trace, got stdout={out:?}"
    );

    // 2. Missing throws<ArithmeticError> on worker with nested runtime arithmetic refused.
    let no_throws = format!(
        r#"{TASK_HEADER}
fn compute(a: i32, b: i32) -> i32 {{
    let z = (a + b) * 2;
    return z;
}}

fn main() -> i32 effects {{ {TASK_ENTRY_EFFECTS} }} {{
    let a = 2;
    let b = 3;
    thread scope s {{
        let h = spawn s compute(copy a, copy b)?;
        let r = join move h?;
        return r;
    }}
}}
"#
    );
    let err = compile_with_target(
        &[SourceFile::new("task_no_throws.qr", no_throws)],
        Some(&host_target()),
    )
    .expect_err("task nested runtime arithmetic without throws must refuse");
    assert!(
        err.iter()
            .any(|d| d.message.contains("throws<ArithmeticError>")),
        "{err:?}"
    );

    // 3. Mixed types in worker nested expression refused.
    let mixed = format!(
        r#"{TASK_HEADER}
fn compute(a: i32, b: i64) -> i32 effects {{ throws<ArithmeticError> }} {{
    let z = (a + 1) + b;
    return a;
}}

fn main() -> i32 effects {{ {TASK_ENTRY_EFFECTS}, throws<ArithmeticError> }} {{
    let a = 2;
    let b: i64 = 3;
    thread scope s {{
        let h = spawn s compute(copy a, copy b)?;
        let r = join move h?;
        return r;
    }}
}}
"#
    );
    let err = compile_with_target(
        &[SourceFile::new("task_mixed.qr", mixed)],
        Some(&host_target()),
    )
    .expect_err("task mixed types must refuse");
    assert!(
        err.iter()
            .any(|d| d.message.contains("no implicit conversion")),
        "{err:?}"
    );
}
