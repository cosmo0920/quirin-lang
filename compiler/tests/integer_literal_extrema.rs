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

//! Card `INTEGER-LITERAL-EXTREMA`: integer literals at the ends of their types,
//! from source to a native run.
//!
//! * Every emitter that writes an `i32` through `scalar_types::c_i32_constant` is
//!   compiled with `-Wall -Wextra -Werror -pedantic` and run at both extremes and
//!   one inside each. Before the card `INT32_C(-2147483648)` was refused by
//!   `-Wformat` wherever it was printed.
//! * Every integer type of a `source.extern-call.v1` argument, `bool` included, is
//!   run the same way: the callee prints what it received.
//! * The same programs are type-checked for a 32-bit and an LLP64 target.
//!
//! The comparison of the readers and renderers with Lean is
//! `r07_signed_literal_routes.rs`.
#[cfg(unix)]
#[path = "../../tests/support/task_mutex_native.rs"]
#[allow(dead_code)]
mod task_mutex_native;
#[cfg(unix)]
#[path = "../../tests/support/task_mutex_observation.rs"]
#[allow(dead_code)]
mod task_mutex_observation;

use std::collections::BTreeMap;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget, ScalarType, c_i32_constant};
use qcore_compiler::{
    CompileOptions, CompiledModule, SourceExecutionProfile, SourceFile, compile_files_for_target,
};
use qcore_core::resource_calls::{self, ReturnValue, Statement};
use qcore_core::std_buffer::BufferOperand;

const VALUES: [i32; 5] = [i32::MIN, i32::MIN + 1, -7, i32::MAX - 1, i32::MAX];
const INTEGERS: [ScalarType; 10] = [
    ScalarType::I8,
    ScalarType::I16,
    ScalarType::I32,
    ScalarType::I64,
    ScalarType::Isize,
    ScalarType::U8,
    ScalarType::U16,
    ScalarType::U32,
    ScalarType::U64,
    ScalarType::Usize,
];

fn target(pointer_width: PointerWidth) -> RecordedTarget {
    RecordedTarget {
        pointer_width,
        triple: "the test's target".into(),
        compiler: "the host C compiler".into(),
    }
}

fn host_width() -> PointerWidth {
    if cfg!(target_pointer_width = "64") {
        PointerWidth::W64
    } else {
        PointerWidth::W32
    }
}

fn contracts() -> String {
    let mut text = String::from("module contract;\n\n");
    for ty in INTEGERS.iter().chain(&[ScalarType::Bool]) {
        text.push_str(&format!(
            "extern fn q_take_{ty}(value: {ty}) -> unit\ncontract {{\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(value);\n    ensures normal resource_return_none();\n}};\n\n"
        ));
    }
    text
}

fn admitted(source: &str, profile: SourceExecutionProfile, width: PointerWidth) -> CompiledModule {
    let module = compile_files_for_target(
        &[SourceFile::new("literal_extrema.qr", source)],
        &CompileOptions {
            entry: None,
            extern_contracts: Some(BTreeMap::from([(
                "literal_extrema_contracts.qv".to_owned(),
                contracts(),
            )])),
            native_libraries: None,
            native_library_headers: None,
        },
        Some(&target(width)),
    )
    .unwrap_or_else(|errors| panic!("refused: {errors:?}\n{source}"));
    assert_eq!(module.execution_profile, profile, "{source}");
    module
}

/// One program per printing route: `V` is bound, printed by name and printed as
/// a literal; the reference is `V` on each line of standard output.
const PRINTING: [(SourceExecutionProfile, usize, &str); 5] = [
    (
        SourceExecutionProfile::StandardIoV1,
        2,
        "#import std.fmt;\n#import std.io;\nfn main() -> unit effects { io } {\n    let m = V;\n    print dec m;\n    print dec V;\n    return;\n}\n",
    ),
    (
        SourceExecutionProfile::StandardBufferV1,
        4,
        "#import std.buffer;\n#import std.fmt;\n#import std.io;\ntype R { f: i32 }\nfn main() -> unit effects { io, alloc, mut } {\n    let b = bytes(4);\n    let m = V;\n    let r = R { f: V };\n    let v = r.f;\n    let w = V as i64;\n    print dec m;\n    print dec v;\n    print dec w;\n    print dec V;\n    drop b;\n    return;\n}\n",
    ),
    (
        SourceExecutionProfile::StandardStringV1,
        2,
        "#import std.string;\n#import std.fmt;\n#import std.io;\nfn main() -> unit effects { io } {\n    let s = \"\";\n    let m = V;\n    print dec m;\n    print dec V;\n    return;\n}\n",
    ),
    (
        SourceExecutionProfile::StandardSocketV1,
        2,
        "#import std.socket;\n#import std.fmt;\n#import std.io;\nfn main() -> unit effects { io, alloc } {\n    let m = V;\n    let listener = tcp;\n    bind listener;\n    listen listener;\n    let client = tcp;\n    connect client listener;\n    let server = accept listener;\n    send client [81];\n    recv server 1;\n    print dec m;\n    print dec V;\n    close server;\n    close client;\n    close listener;\n    return;\n}\n",
    ),
    (
        SourceExecutionProfile::ComposedStdIoExternV1,
        3,
        "#import std.extern;\n#import std.fmt;\n#import std.io;\nextern fn q_take_i32(value: i32) -> unit;\nfn main() -> unit effects { io } {\n    let m = V;\n    print dec m;\n    print dec V;\n    q_take_i32(m);\n    return;\n}\n",
    ),
];

fn printing(value: i32) -> impl Iterator<Item = (SourceExecutionProfile, usize, String)> {
    PRINTING.into_iter().map(move |(profile, lines, source)| {
        (profile, lines, source.replace('V', &value.to_string()))
    })
}

/// Every value but the minimum keeps the text it had, and the minimum's old form
/// is gone from every route.
#[test]
fn only_the_minimum_leaves_the_direct_form() {
    for value in VALUES {
        let direct = format!("INT32_C({value})");
        for (profile, lines, source) in printing(value) {
            let c = admitted(&source, profile, host_width()).c_source.unwrap();
            let (old, new) = (c.matches(&direct).count(), c.matches("INT32_MIN").count());
            // The extern route's last line is the callee's.
            let written = if profile == SourceExecutionProfile::ComposedStdIoExternV1 {
                lines - 1
            } else {
                lines
            };
            if value == i32::MIN {
                assert_eq!((old, new), (0, written), "{profile:?}\n{c}");
            } else {
                assert_eq!((old, new), (written, 0), "{profile:?} {value}\n{c}");
            }
        }
    }
}

/// The arguments of one type: both extremes, one inside each, and a middle value.
fn arguments(ty: ScalarType, width: PointerWidth) -> Vec<i128> {
    let (low, high) = ty.range(Some(&target(width))).unwrap();
    let mut values = vec![low, low + 1, 7, high - 1, high];
    values.retain(|value| low <= *value && *value <= high);
    values.dedup();
    values
}

/// One module passing every argument of `types`, and what its callees print.
fn argument_program(types: &[ScalarType], width: PointerWidth) -> (CompiledModule, String) {
    let (mut declarations, mut calls) = (String::new(), String::new());
    let (mut printed, mut observed) = (String::new(), Vec::new());
    for ty in types {
        declarations.push_str(&format!("extern fn q_take_{ty}(value: {ty}) -> unit;\n"));
        for value in arguments(*ty, width) {
            calls.push_str(&format!("    q_take_{ty}({value});\n"));
            printed.push_str(&format!("{ty} {value}\n"));
            observed.push(format!("call q_take_{ty} d:{value}"));
        }
    }
    let source = format!(
        "#import std.extern;\n{declarations}fn main() -> unit effects {{ io }} {{\n{calls}    return;\n}}\n"
    );
    let module = admitted(&source, SourceExecutionProfile::ExternCallsV1, width);
    // The reference observation names the literal itself.
    observed.push("return".to_owned());
    assert_eq!(module.extern_observation.as_deref(), Some(&observed[..]));
    (module, printed)
}

const EVERY_ARGUMENT: [ScalarType; 11] = [
    ScalarType::Bool,
    ScalarType::I8,
    ScalarType::I16,
    ScalarType::I32,
    ScalarType::I64,
    ScalarType::Isize,
    ScalarType::U8,
    ScalarType::U16,
    ScalarType::U32,
    ScalarType::U64,
    ScalarType::Usize,
];

/// An argument strictly inside `i64` is the bare number it was; the `i64`
/// minimum and a value past the maximum are the two others.
#[test]
fn only_arguments_outside_the_bare_range_change_form() {
    for width in [PointerWidth::W32, PointerWidth::W64] {
        let (module, _) = argument_program(&EVERY_ARGUMENT, width);
        let c = module.c_source.unwrap();
        for ty in EVERY_ARGUMENT {
            for value in arguments(ty, width) {
                let text = match i64::try_from(value) {
                    Ok(i64::MIN) => "INT64_MIN".to_owned(),
                    Ok(value) => value.to_string(),
                    Err(_) => format!("UINT64_C({value})"),
                };
                let call = format!("    q_take_{ty}({text});\n");
                assert!(c.contains(&call), "{ty} {value}\n{c}");
            }
        }
    }
}

/// `source.resource-calls.v1` reads no negative literal and `source.task-mutex.v1`
/// none either, so their minimum is reached through the checked model the
/// emitters take.
fn resource_program(value: i32) -> String {
    let source = "#import std.buffer;\nfn give() -> i32 { return 5; }\nfn pass(x: i32) -> i32 { return x; }\nfn fill(value: lend<bytes>) -> i32 effects { mut } { value[0] = 7; let seen = value[0]; let r = pass(5); return r; }\nfn main() -> unit effects { alloc, mut } { let g = give(); let b = bytes(1); let r = fill(lend(b)); drop b; return; }\n";
    let module = admitted(
        source,
        SourceExecutionProfile::ResourceCallsV1,
        host_width(),
    );
    let mut program = module
        .checked
        .as_resource_calls()
        .expect("this route")
        .program()
        .clone();
    let mut replaced = 0;
    for statement in program
        .functions
        .iter_mut()
        .flat_map(|function| &mut function.statements)
    {
        let operands: Vec<&mut BufferOperand> = match statement {
            Statement::Return(ReturnValue::Scalar(operand)) => vec![operand],
            Statement::Call { arguments, .. } => arguments
                .iter_mut()
                .filter_map(|argument| match argument {
                    resource_calls::Argument::Scalar(operand) => Some(operand),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        for operand in operands {
            if *operand == BufferOperand::Literal(5) {
                *operand = BufferOperand::Literal(value);
                replaced += 1;
            }
        }
    }
    assert_eq!(replaced, 2);
    let checked = resource_calls::check(program).expect("the changed literals check");
    qcore_core::resource_calls_c_emit::emit(&checked)
}

#[test]
fn the_resource_call_route_writes_the_shared_constant() {
    for value in VALUES {
        let (c, text) = (resource_program(value), c_i32_constant(value));
        assert!(c.contains(&format!("return {text};")), "{c}");
        assert!(c.contains(&format!("qcore_f1({text})")), "{c}");
    }
}

#[cfg(unix)]
mod native {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let directory = std::env::temp_dir().join(format!(
                "qcore-literal-extrema-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&directory).unwrap();
            Self(directory)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn clang() -> Command {
        let mut command =
            Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into()));
        command.args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"]);
        command
    }

    /// Clang's diagnostics, or standard output of the built program.
    fn run(units: &[&str]) -> Result<String, String> {
        let scratch = Scratch::new();
        let mut command = clang();
        command.args(["-O1", "-fsanitize=undefined", "-fno-sanitize-recover=all"]);
        for (index, unit) in units.iter().enumerate() {
            let path = scratch.0.join(format!("unit{index}.c"));
            std::fs::write(&path, unit).unwrap();
            command.arg(path);
        }
        let binary = scratch.0.join("program");
        let built = command
            .arg("-o")
            .arg(&binary)
            .output()
            .expect("Clang is required for this native check");
        if !built.status.success() {
            return Err(String::from_utf8_lossy(&built.stderr).into_owned());
        }
        let ran = Command::new(&binary).output().unwrap();
        assert!(ran.status.success(), "{:?}\n{}", ran, units[0]);
        assert!(ran.stderr.is_empty(), "{ran:?}");
        Ok(String::from_utf8(ran.stdout).unwrap())
    }

    /// The callees: each prints its parameter at the parameter's own type.
    fn callees(types: &[ScalarType]) -> String {
        let mut text = String::from(
            "#include <inttypes.h>\n#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n",
        );
        for ty in types {
            let (wide, conversion) = if ty.is_signed() {
                ("intmax_t", "PRIdMAX")
            } else {
                ("uintmax_t", "PRIuMAX")
            };
            let c = match ty {
                ScalarType::Isize => "intptr_t",
                ScalarType::Usize => "uintptr_t",
                other => qcore_compiler::scalar_types::c_type(*other),
            };
            text.push_str(&format!(
                "void q_take_{ty}({c} value);\nvoid q_take_{ty}({c} value)\n{{\n    printf(\"{ty} %\" {conversion} \"\\n\", ({wide})value);\n}}\n"
            ));
        }
        text
    }

    #[test]
    fn every_printing_route_builds_and_prints_its_extrema() {
        for value in VALUES {
            for (profile, lines, source) in printing(value) {
                let c = admitted(&source, profile, host_width()).c_source.unwrap();
                let (units, expected) = if profile == SourceExecutionProfile::ComposedStdIoExternV1
                {
                    (
                        vec![c, callees(&[ScalarType::I32])],
                        format!("{value}\n").repeat(lines - 1) + &format!("i32 {value}\n"),
                    )
                } else {
                    (vec![c], format!("{value}\n").repeat(lines))
                };
                let units: Vec<&str> = units.iter().map(String::as_str).collect();
                let printed = run(&units).unwrap_or_else(|e| panic!("{profile:?} {value}: {e}"));
                assert_eq!(printed, expected, "{profile:?} {value}");
            }
        }
    }

    /// The control: the form these routes wrote before is refused by the same
    /// flags wherever a route prints the literal.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn the_former_minimum_form_does_not_build() {
        for (profile, _, source) in printing(i32::MIN) {
            let c = admitted(&source, profile, host_width()).c_source.unwrap();
            let former = c.replace("INT32_MIN", "INT32_C(-2147483648)");
            assert_ne!(former, c);
            let errors = run(&[&former, &callees(&[ScalarType::I32])]).expect_err("-Wformat");
            assert!(errors.contains("-Wformat"), "{profile:?}: {errors}");
        }
    }

    #[test]
    fn every_extern_argument_type_receives_its_extrema() {
        let (module, printed) = argument_program(&EVERY_ARGUMENT, host_width());
        let c = module.c_source.unwrap();
        let received = run(&[&c, &callees(&EVERY_ARGUMENT)]).unwrap_or_else(|e| panic!("{e}\n{c}"));
        assert_eq!(received, printed);
        // The control: the bare numbers do not build.
        for (now, bare) in [
            ("INT64_MIN", "-9223372036854775808"),
            ("UINT64_C(18446744073709551615)", "18446744073709551615"),
        ] {
            let former = c.replace(&format!("({now});"), &format!("({bare});"));
            assert_ne!(former, c, "{now}");
            let errors = run(&[&former, &callees(&EVERY_ARGUMENT)]).expect_err("a bare number");
            assert!(errors.contains("-Wimplicitly-unsigned-literal"), "{errors}");
        }
    }

    #[test]
    fn the_resource_call_route_returns_its_extrema() {
        for value in VALUES {
            let c = resource_program(value).replace(
                "int main(void)",
                "int checked_entry(void);\nint checked_entry(void)",
            ) + "\n#include <inttypes.h>\n#include <stdio.h>\nint main(void)\n{\n    qcore_bytes b = qcore_bytes_new((size_t) 1u);\n    printf(\"%\" PRId32 \"\\n%\" PRId32 \"\\n\", qcore_f0(), qcore_f2(&b));\n    qcore_bytes_drop(&b);\n    return checked_entry();\n}\n";
            let printed = run(&[&c]).unwrap_or_else(|e| panic!("{value}: {e}\n{c}"));
            assert_eq!(printed, format!("{value}\n{value}\n"));
        }
    }

    /// The task-mutex route had the right form before the card; it now calls the
    /// shared renderer. A Buffer's first value is changed in the certified
    /// program, and the run is compared with the route's own reference.
    #[test]
    fn the_task_mutex_route_reads_its_extrema() {
        use qcore_core::task_mutex_c_emit::{
            TaskMutexOutcome, emit_task_mutex_c11, interpret_task_mutex,
        };
        let module = admitted(
            "#import std.concurrency;\nconcurrency checked;\nfn reader(cell: shared<Buffer>) -> unit { with lock cell as g { read cell with g; } return; }\nfn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {\n    let buffer = qcore_buffer_new(7)?;\n    let m = mutex guards buffer;\n    thread scope s {\n        let h = spawn s reader(share buffer under m)?;\n        join move h;\n    }\n    drop buffer;\n    return 0;\n}\n",
            SourceExecutionProfile::TaskMutexShareV1,
            host_width(),
        );
        let checked = module.checked.as_task_mutex_share().expect("this route");
        let mut program = checked.program().expect("a normal path");
        for value in VALUES {
            for initial in program.initial.values_mut() {
                *initial = value;
            }
            let reference = interpret_task_mutex(&program, TaskMutexOutcome::Normal).unwrap();
            assert!(
                reference
                    .iter()
                    .any(|line| line.ends_with(&format!(" {value}"))),
                "{reference:?}"
            );
            let c = emit_task_mutex_c11(&program).unwrap();
            assert!(c.contains(&c_i32_constant(value)), "{c}");
            let instrumented = task_mutex_native::injected(
                &task_mutex_observation::instrument(&c),
                task_mutex_native::Failing::Nothing,
            );
            for sanitized in [false, true] {
                let observed = task_mutex_native::native(&instrumented, sanitized);
                assert_eq!(observed, reference, "{value}");
            }
        }
    }

    /// Type-checking for a 32-bit and an LLP64 target, whose `long` and `INTn_C`
    /// differ from this host's. Clang's own freestanding headers are used, so no
    /// foreign C library is needed. Nothing is run.
    #[test]
    #[cfg(target_os = "linux")]
    fn the_forms_type_check_on_other_data_models() {
        let forms = "#include <stdint.h>\n_Static_assert(INT32_MIN == -2147483647 - 1, \"value\");\n_Static_assert(_Generic(INT32_MIN, int32_t: 1, default: 0), \"i32\");\n_Static_assert(_Generic(INT64_MIN, int64_t: 1, default: 0), \"i64\");\n_Static_assert(INT64_MIN == -INT64_C(9223372036854775807) - 1, \"value\");\n_Static_assert(_Generic(UINT64_C(18446744073709551615), uint64_t: 1, default: 0), \"u64\");\n_Static_assert(!_Generic(INT32_C(-2147483648), int32_t: 1, default: 0), \"the former form\");\n";
        let scratch = Scratch::new();
        for (triple, width) in [
            ("x86_64-pc-windows-msvc", PointerWidth::W64),
            ("i686-pc-windows-msvc", PointerWidth::W32),
            ("i686-unknown-linux-gnu", PointerWidth::W32),
            ("x86_64-unknown-linux-gnu", PointerWidth::W64),
        ] {
            let (module, _) = argument_program(&EVERY_ARGUMENT, width);
            for unit in [forms, module.c_source.as_deref().unwrap()] {
                let path = scratch.0.join("unit.c");
                std::fs::write(&path, unit).unwrap();
                let checked = clang()
                    .args(["-ffreestanding", "-nostdlibinc", "-fsyntax-only"])
                    .arg(format!("--target={triple}"))
                    .arg(&path)
                    .output()
                    .expect("Clang is required for this native check");
                assert!(
                    checked.status.success(),
                    "{triple}: {}",
                    String::from_utf8_lossy(&checked.stderr)
                );
            }
        }
    }
}
