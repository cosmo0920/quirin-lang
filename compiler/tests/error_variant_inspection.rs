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

//! Card `W48-QR-ERROR-VARIANT-INSPECTION`: exhaustive variant inspection on a
//! caught `ArithmeticError` binding (`match e { ArithmeticError::Overflow => …
//! ArithmeticError::DivisionByZero => … ArithmeticError::OutOfRange => … }`)
//! on `source.scalar-calls.v1`.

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
        &[SourceFile::new("error_variant_inspection.qr", source)],
        &CompileOptions::default(),
        Some(&host_target()),
    )
}

fn admitted(source: &str) -> CompiledModule {
    let m = compile_for(source).unwrap_or_else(|e| panic!("refused: {e:?}\n{source}"));
    assert_eq!(m.execution_profile, SourceExecutionProfile::ScalarCallsV1);
    m
}

fn refused(source: &str, needle: &str) {
    let e = compile_for(source).expect_err(source);
    assert!(
        e.iter().any(|d| d.message.contains(needle)),
        "expected `{needle}` for\n{source}\n{e:?}"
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

/// Shared helper functions that can raise each of the 3 `ArithmeticError`
/// variants dynamically.
fn helpers() -> String {
    format!(
        "fn add_u8(a: u8, b: u8) -> u8 effects {{ {THROWS} }} {{ return a + b; }}\n\
         fn div_i32(a: i32, b: i32) -> i32 effects {{ {THROWS} }} {{ return a / b; }}\n\
         fn narrow_u8(a: i32) -> u8 effects {{ {THROWS} }} {{ return a as u8; }}\n"
    )
}

#[test]
fn closed_evaluator_dispatches_all_three_variants_terminating_and_continuing() {
    let h = helpers();

    // 1. Terminating arms in arbitrary order: Overflow -> 101, DivisionByZero -> 102, OutOfRange -> 103.
    let terminating = format!(
        "{HEADER}{h}\
        fn classify_add(a: u8, b: u8) -> i32 {{\
            match add_u8(a, b) {{\
                Result::Ok {{ value: v }} => {{ return 0; }}\
                Result::Err {{ error: e }} => {{\
                    match e {{\
                        ArithmeticError::OutOfRange => {{ return 103; }}\
                        ArithmeticError::Overflow => {{ return 101; }}\
                        ArithmeticError::DivisionByZero => {{ return 102; }}\
                    }}\
                }}\
            }}\
        }}\
        fn classify_div(a: i32, b: i32) -> i32 {{\
            match div_i32(a, b) {{\
                Result::Ok {{ value: v }} => {{ return 0; }}\
                Result::Err {{ error: e }} => {{\
                    match e {{\
                        ArithmeticError::DivisionByZero => {{ return 102; }}\
                        ArithmeticError::Overflow => {{ return 101; }}\
                        ArithmeticError::OutOfRange => {{ return 103; }}\
                    }}\
                }}\
            }}\
        }}\
        fn classify_narrow(a: i32) -> i32 {{\
            match narrow_u8(a) {{\
                Result::Ok {{ value: v }} => {{ return 0; }}\
                Result::Err {{ error: e }} => {{\
                    match e {{\
                        ArithmeticError::Overflow => {{ return 101; }}\
                        ArithmeticError::OutOfRange => {{ return 103; }}\
                        ArithmeticError::DivisionByZero => {{ return 102; }}\
                    }}\
                }}\
            }}\
        }}\
        fn main() -> unit effects {{ io }} {{\
            let r1 = classify_add(200, 200);\
            let r2 = classify_div(10, 0);\
            let r3 = classify_div(-2147483648, -1);\
            let r4 = classify_narrow(300);\
            let r5 = classify_narrow(42);\
            print dec r1;\
            print dec r2;\
            print dec r3;\
            print dec r4;\
            print dec r5;\
            return;\
        }}"
    );
    let m = admitted(&terminating);
    assert_eq!(outcome(&m), Ok(0));
    assert_eq!(
        lines(&m),
        vec!["out: 101", "out: 102", "out: 101", "out: 103", "out: 0"]
    );

    // 2. Continuing arms: each arm mutates an outer record and falls through to
    // the continuation after `match e`.
    let continuing = format!(
        "{HEADER}type Code {{ tag: i32 }}\n{h}\
        fn handle_div(a: i32, b: i32) -> i32 effects {{ mut, io }} {{\
            let c = Code {{ tag: 0 }};\
            match div_i32(a, b) {{\
                Result::Ok {{ value: v }} => {{\
                    c.tag = v;\
                }}\
                Result::Err {{ error: e }} => {{\
                    match e {{\
                        ArithmeticError::Overflow => {{\
                            let k = 11;\
                            c.tag = k;\
                        }}\
                        ArithmeticError::DivisionByZero => {{\
                            let k = 22;\
                            c.tag = k;\
                        }}\
                        ArithmeticError::OutOfRange => {{\
                            let k = 33;\
                            c.tag = k;\
                        }}\
                    }}\
                    let recorded = c.tag;\
                    log warn dec recorded;\
                }}\
            }}\
            return c.tag;\
        }}\
        fn main() -> unit effects {{ mut, io }} {{\
            let r1 = handle_div(-2147483648, -1);\
            let r2 = handle_div(9, 0);\
            let r3 = handle_div(12, 3);\
            print dec r1;\
            print dec r2;\
            print dec r3;\
            return;\
        }}"
    );
    let m = admitted(&continuing);
    assert_eq!(outcome(&m), Ok(0));
    assert_eq!(
        lines(&m),
        vec![
            "err: [WARN] 11",
            "err: [WARN] 22",
            "out: 11",
            "out: 22",
            "out: 4"
        ]
    );

    // 3. Re-raising inside one arm (`DivisionByZero`) while recovering in the
    // other two (`Overflow` and `OutOfRange`).
    let reraise_one = format!(
        "{HEADER}{h}\
        fn recover_except_divzero(a: i32, b: i32) -> i32 effects {{ io, {THROWS} }} {{\
            match div_i32(a, b) {{\
                Result::Ok {{ value: v }} => {{ return v; }}\
                Result::Err {{ error: e }} => {{\
                    match e {{\
                        ArithmeticError::Overflow => {{ log warn dec 1; return 999; }}\
                        ArithmeticError::DivisionByZero => {{ log error dec 2; raise e; }}\
                        ArithmeticError::OutOfRange => {{ log warn dec 3; return 888; }}\
                    }}\
                }}\
            }}\
        }}\
        fn main() -> i32 effects {{ io, {THROWS} }} {{\
            let ok_ov = recover_except_divzero(-2147483648, -1)?;\
            print dec ok_ov;\
            let fail_dz = recover_except_divzero(10, 0)?;\
            print dec fail_dz;\
            return 0;\
        }}"
    );
    let m = admitted(&reraise_one);
    assert_eq!(outcome(&m), raised(ArithmeticError::DivisionByZero));
    assert_eq!(
        lines(&m),
        vec!["err: [WARN] 1", "out: 999", "err: [ERROR] 2"]
    );
}

#[test]
fn fail_closed_negative_controls_reject_invalid_error_matches() {
    let h = helpers();
    for (source, needle) in [
        // Missing OutOfRange (non-exhaustive).
        (
            format!(
                "{HEADER}{h}fn main() -> unit {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ ArithmeticError::Overflow => {{ return; }} ArithmeticError::DivisionByZero => {{ return; }} }} }} }} }}"
            ),
            "non-exhaustive",
        ),
        // Empty match arms (non-exhaustive).
        (
            format!(
                "{HEADER}{h}fn main() -> unit {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ }} }} }} }}"
            ),
            "non-exhaustive",
        ),
        // Duplicate Overflow arm (with all 3 present).
        (
            format!(
                "{HEADER}{h}fn main() -> unit {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ ArithmeticError::Overflow => {{ return; }} ArithmeticError::Overflow => {{ return; }} ArithmeticError::DivisionByZero => {{ return; }} ArithmeticError::OutOfRange => {{ return; }} }} }} }} }}"
            ),
            "duplicate",
        ),
        // Duplicate Overflow arm replacing OutOfRange.
        (
            format!(
                "{HEADER}{h}fn main() -> unit {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ ArithmeticError::Overflow => {{ return; }} ArithmeticError::Overflow => {{ return; }} ArithmeticError::DivisionByZero => {{ return; }} }} }} }} }}"
            ),
            "duplicate",
        ),
        // Unknown variant name.
        (
            format!(
                "{HEADER}{h}fn main() -> unit {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ ArithmeticError::Overflow => {{ return; }} ArithmeticError::DivisionByZero => {{ return; }} ArithmeticError::Underflow => {{ return; }} }} }} }} }}"
            ),
            "unknown `ArithmeticError` variant",
        ),
        // Wrong type prefix in arm.
        (
            format!(
                "{HEADER}{h}fn main() -> unit {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ OtherError::Overflow => {{ return; }} ArithmeticError::DivisionByZero => {{ return; }} ArithmeticError::OutOfRange => {{ return; }} }} }} }} }}"
            ),
            "must name `ArithmeticError::Overflow`",
        ),
        // Matching on a non-error scalar local binding.
        (
            format!(
                "{HEADER}{h}fn main() -> unit {{ let x: i32 = 1; match x {{ ArithmeticError::Overflow => {{ return; }} ArithmeticError::DivisionByZero => {{ return; }} ArithmeticError::OutOfRange => {{ return; }} }} }}"
            ),
            "requires a caught `ArithmeticError` binding",
        ),
        // Matching on a non-error scalar parameter inside a Result::Err arm.
        (
            format!(
                "{HEADER}{h}fn f(x: u8) -> u8 {{ match add_u8(x, x) {{ Result::Ok {{ value: v }} => {{ return v; }} Result::Err {{ error: e }} => {{ match x {{ ArithmeticError::Overflow => {{ return 1; }} ArithmeticError::DivisionByZero => {{ return 2; }} ArithmeticError::OutOfRange => {{ return 3; }} }} }} }} }}\nfn main() -> unit {{ let r = f(200); return; }}"
            ),
            "requires a caught `ArithmeticError` binding",
        ),
        // Arm-local `let` binding escaping a continuing `match e`.
        (
            format!(
                "{HEADER}{h}fn main() -> unit effects {{ io }} {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ ArithmeticError::Overflow => {{ let leaked: i32 = 1; }} ArithmeticError::DivisionByZero => {{ }} ArithmeticError::OutOfRange => {{ }} }} print dec leaked; return; }} }} }}"
            ),
            "unknown name `leaked`",
        ),
        // Unreachable continuation after a `match e` whose arms all terminate.
        (
            format!(
                "{HEADER}{h}fn main() -> unit effects {{ io }} {{ match add_u8(200, 200) {{ Result::Ok {{ value: v }} => {{ return; }} Result::Err {{ error: e }} => {{ match e {{ ArithmeticError::Overflow => {{ return; }} ArithmeticError::DivisionByZero => {{ return; }} ArithmeticError::OutOfRange => {{ return; }} }} print dec 1; return; }} }} }}"
            ),
            "unreachable",
        ),
        // Fallthrough arm in `match e` without a following terminator.
        (
            format!(
                "{HEADER}{h}fn f(a: u8, b: u8) -> u8 {{ match add_u8(a, b) {{ Result::Ok {{ value: v }} => {{ return v; }} Result::Err {{ error: e }} => {{ match e {{ ArithmeticError::Overflow => {{ return 1; }} ArithmeticError::DivisionByZero => {{ }} ArithmeticError::OutOfRange => {{ return 3; }} }} }} }} }}\nfn main() -> unit {{ let r = f(200, 200); return; }}"
            ),
            "falls through without a following terminator",
        ),
    ] {
        refused(&source, needle);
    }
}

#[test]
fn core_ir_checker_enforces_exhaustiveness_duplicates_and_scope_fail_closed() {
    use qcore_core::scalar_calls::{
        self as sc, Arm, Block, End, ErrorArm, Expr, Function, Match, MatchError, Pattern, Program,
        Raise, Statement, Type,
    };
    use std::collections::BTreeSet;

    let raising = Function {
        declared_io: Some(false),
        throws: true,
        float_effects: BTreeSet::new(),
        declares_mut: false,
        parameters: vec![],
        result: Type::I32,
        body: Block {
            statements: vec![],
            end: End::Raise(Raise::Variant(ArithmeticError::Overflow)),
        },
    };
    let wrap = |err_body: Block| Program {
        functions: vec![
            Function {
                declared_io: Some(false),
                throws: false,
                float_effects: BTreeSet::new(),
                declares_mut: false,
                parameters: vec![],
                result: Type::I32,
                body: Block {
                    statements: vec![],
                    end: End::Match(Box::new(Match {
                        call: Expr::Call(1, vec![]),
                        arms: vec![
                            Arm {
                                pattern: Pattern::Ok(0),
                                body: Block {
                                    statements: vec![],
                                    end: End::Return(Some(Expr::Local(0))),
                                },
                            },
                            Arm {
                                pattern: Pattern::Err(0),
                                body: err_body,
                            },
                        ],
                    })),
                },
            },
            raising.clone(),
        ],
        records: vec![],
    };

    // 1. Missing variant refused by core checker.
    let missing = wrap(Block {
        statements: vec![],
        end: End::MatchError(Box::new(MatchError {
            error: 0,
            arms: vec![
                ErrorArm {
                    variant: ArithmeticError::Overflow,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(1))),
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::DivisionByZero,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(2))),
                    },
                },
            ],
        })),
    });
    let err = sc::check(missing).expect_err("non-exhaustive MatchError must refuse");
    assert!(err.message.contains("non-exhaustive"), "{err:?}");

    // 2. Duplicate variant refused by core checker.
    let dup = wrap(Block {
        statements: vec![],
        end: End::MatchError(Box::new(MatchError {
            error: 0,
            arms: vec![
                ErrorArm {
                    variant: ArithmeticError::Overflow,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(1))),
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::Overflow,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(2))),
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::DivisionByZero,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(3))),
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::OutOfRange,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(4))),
                    },
                },
            ],
        })),
    });
    let err = sc::check(dup).expect_err("duplicate variant in MatchError must refuse");
    assert!(err.message.contains("duplicate"), "{err:?}");

    // 3. Unbound error slot refused by core checker.
    let unbound_slot = wrap(Block {
        statements: vec![],
        end: End::MatchError(Box::new(MatchError {
            error: 99,
            arms: vec![
                ErrorArm {
                    variant: ArithmeticError::Overflow,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(1))),
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::DivisionByZero,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(2))),
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::OutOfRange,
                    body: Block {
                        statements: vec![],
                        end: End::Return(Some(Expr::Literal(3))),
                    },
                },
            ],
        })),
    });
    let err = sc::check(unbound_slot).expect_err("unbound error slot must refuse");
    assert!(err.message.contains("unbound error"), "{err:?}");

    // 4. Arm-local `let` slot cannot escape `Statement::MatchError`.
    let escaping_let = wrap(Block {
        statements: vec![Statement::MatchError(Box::new(MatchError {
            error: 0,
            arms: vec![
                ErrorArm {
                    variant: ArithmeticError::Overflow,
                    body: Block {
                        statements: vec![Statement::Let(Some(Type::I32), Expr::Literal(7))],
                        end: End::Continue,
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::DivisionByZero,
                    body: Block {
                        statements: vec![],
                        end: End::Continue,
                    },
                },
                ErrorArm {
                    variant: ArithmeticError::OutOfRange,
                    body: Block {
                        statements: vec![],
                        end: End::Continue,
                    },
                },
            ],
        }))],
        end: End::Return(Some(Expr::Local(1))),
    });
    let err = sc::check(escaping_let).expect_err("arm-local let must not escape MatchError");
    assert!(err.message.contains("unbound local"), "{err:?}");
}

#[cfg(unix)]
mod native {
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    pub const BUILDS: [(&str, &[&str]); 3] = [
        (
            "O0-ubsan",
            &[
                "-O0",
                "-fsanitize=undefined,integer",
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
            "qcore-w48-evi-{}-{}",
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

/// Native Clang execution under `-O0-ubsan`, `-O2-ubsan`, and `-O2`: verifies
/// that each of the 3 `ArithmeticError` variants (`Overflow`, `DivisionByZero`,
/// `OutOfRange`) branches to its exact arm, including continuing arms and
/// re-raising in one arm while recovering in the others.
#[cfg(unix)]
#[test]
fn native_error_variant_inspection_matches_closed_evaluator() {
    use native::*;
    use std::process::Command;

    let h = helpers();
    let programs = [
        // Program 1: All 3 variants dispatched with terminating arms -> distinct outputs, exit 0.
        (
            format!(
                "{HEADER}{h}\
                fn tag_of_add(a: u8, b: u8) -> i32 {{\
                    match add_u8(a, b) {{\
                        Result::Ok {{ value: v }} => {{ return 0; }}\
                        Result::Err {{ error: e }} => {{\
                            match e {{\
                                ArithmeticError::Overflow => {{ return 10; }}\
                                ArithmeticError::DivisionByZero => {{ return 20; }}\
                                ArithmeticError::OutOfRange => {{ return 30; }}\
                            }}\
                        }}\
                    }}\
                }}\
                fn tag_of_div(a: i32, b: i32) -> i32 {{\
                    match div_i32(a, b) {{\
                        Result::Ok {{ value: v }} => {{ return 0; }}\
                        Result::Err {{ error: e }} => {{\
                            match e {{\
                                ArithmeticError::OutOfRange => {{ return 30; }}\
                                ArithmeticError::DivisionByZero => {{ return 20; }}\
                                ArithmeticError::Overflow => {{ return 10; }}\
                            }}\
                        }}\
                    }}\
                }}\
                fn tag_of_narrow(a: i32) -> i32 {{\
                    match narrow_u8(a) {{\
                        Result::Ok {{ value: v }} => {{ return 0; }}\
                        Result::Err {{ error: e }} => {{\
                            match e {{\
                                ArithmeticError::DivisionByZero => {{ return 20; }}\
                                ArithmeticError::OutOfRange => {{ return 30; }}\
                                ArithmeticError::Overflow => {{ return 10; }}\
                            }}\
                        }}\
                    }}\
                }}\
                fn main() -> unit effects {{ io }} {{\
                    let t1 = tag_of_add(250, 10);\
                    let t2 = tag_of_div(7, 0);\
                    let t3 = tag_of_narrow(-5);\
                    print dec t1;\
                    print dec t2;\
                    print dec t3;\
                    return;\
                }}"
            ),
            0,
        ),
        // Program 2: Continuing arms mutating a record and continuing after `match e`, exit 0.
        (
            format!(
                "{HEADER}type State {{ code: i32 }}\n{h}\
                fn run_narrow(a: i32) -> i32 effects {{ mut, io }} {{\
                    let s = State {{ code: 0 }};\
                    match narrow_u8(a) {{\
                        Result::Ok {{ value: v }} => {{ s.code = 1; }}\
                        Result::Err {{ error: e }} => {{\
                            match e {{\
                                ArithmeticError::Overflow => {{ s.code = 100; }}\
                                ArithmeticError::DivisionByZero => {{ s.code = 200; }}\
                                ArithmeticError::OutOfRange => {{ s.code = 300; }}\
                            }}\
                            let c = s.code;\
                            log warn dec c;\
                        }}\
                    }}\
                    return s.code;\
                }}\
                fn main() -> unit effects {{ mut, io }} {{\
                    let r1 = run_narrow(500);\
                    let r2 = run_narrow(12);\
                    print dec r1;\
                    print dec r2;\
                    return;\
                }}"
            ),
            0,
        ),
        // Program 3: Recover on Overflow, re-raise DivisionByZero (exit 82 = 80 + 2).
        (
            format!(
                "{HEADER}{h}\
                fn step(a: i32, b: i32) -> i32 effects {{ io, {THROWS} }} {{\
                    match div_i32(a, b) {{\
                        Result::Ok {{ value: v }} => {{ return v; }}\
                        Result::Err {{ error: e }} => {{\
                            match e {{\
                                ArithmeticError::Overflow => {{ log warn dec 1; return 77; }}\
                                ArithmeticError::DivisionByZero => {{ log error dec 2; flush; raise e; }}\
                                ArithmeticError::OutOfRange => {{ log warn dec 3; return 88; }}\
                            }}\
                        }}\
                    }}\
                }}\
                fn main() -> unit effects {{ io, {THROWS} }} {{\
                    let r1 = step(-2147483648, -1)?;\
                    print dec r1;\
                    let r2 = step(5, 0)?;\
                    print dec r2;\
                    return;\
                }}"
            ),
            82,
        ),
        // Program 4: Recover on Overflow & DivisionByZero, re-raise OutOfRange (exit 83 = 80 + 3).
        (
            format!(
                "{HEADER}{h}\
                fn step_narrow(a: i32) -> i32 effects {{ io, {THROWS} }} {{\
                    match narrow_u8(a) {{\
                        Result::Ok {{ value: v }} => {{ return 0; }}\
                        Result::Err {{ error: e }} => {{\
                            match e {{\
                                ArithmeticError::Overflow => {{ return 1; }}\
                                ArithmeticError::DivisionByZero => {{ return 2; }}\
                                ArithmeticError::OutOfRange => {{ log error dec 3; flush; raise e; }}\
                            }}\
                        }}\
                    }}\
                }}\
                fn main() -> unit effects {{ io, {THROWS} }} {{\
                    let r = step_narrow(-1)?;\
                    print dec r;\
                    return;\
                }}"
            ),
            83,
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
