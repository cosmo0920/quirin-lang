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

use super::*;
use crate::resource_calls::{Function, Parameter, Program, check};

fn function(
    name: &str,
    parameters: Vec<Parameter>,
    result: Type,
    statements: Vec<Statement>,
) -> Function {
    Function {
        name: name.into(),
        parameters,
        result,
        declared_effects: None,
        statements,
    }
}

fn no_load_program() -> Program {
    let fill = function(
        "fill",
        vec![
            Parameter {
                name: "value".into(),
                ty: Type::WriteBytes,
            },
            Parameter {
                name: "byte".into(),
                ty: Type::I32,
            },
        ],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Store {
                name: "value".into(),
                index: BufferOperand::Literal(0),
                value: BufferOperand::Scalar("byte".into()),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 1,
            }),
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![
                    Argument::Lend("b".into()),
                    Argument::Scalar(BufferOperand::Literal(42)),
                ],
            },
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    Program {
        functions: vec![fill, main],
        entry: 1,
    }
}

fn with_load_program() -> Program {
    let inspect = function(
        "inspect",
        vec![Parameter {
            name: "value".into(),
            ty: Type::ReadBytes,
        }],
        Type::I32,
        vec![
            Statement::Buffer(BufferEvent::Load {
                binding: "seen".into(),
                name: "value".into(),
                index: BufferOperand::Literal(0),
            }),
            Statement::Return(ReturnValue::Scalar(BufferOperand::Scalar("seen".into()))),
        ],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 1,
            }),
            Statement::Buffer(BufferEvent::Store {
                name: "b".into(),
                index: BufferOperand::Literal(0),
                value: BufferOperand::Literal(65),
            }),
            Statement::Call {
                binding: Some("seen".into()),
                callee: 0,
                arguments: vec![Argument::Borrow("b".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    Program {
        functions: vec![inspect, main],
        entry: 1,
    }
}

fn scalar_only_program() -> Program {
    let give = function(
        "give",
        vec![],
        Type::I32,
        vec![Statement::Return(ReturnValue::Scalar(
            BufferOperand::Literal(7),
        ))],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Call {
                binding: Some("v".into()),
                callee: 0,
                arguments: vec![],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    Program {
        functions: vec![give, main],
        entry: 1,
    }
}

#[test]
fn emits_only_used_bytes_helpers() {
    let no_load = emit(&check(no_load_program()).unwrap());
    assert!(no_load.contains("static qcore_bytes qcore_bytes_new("));
    assert!(no_load.contains("static void qcore_bytes_drop("));
    assert!(no_load.contains("static void qcore_bytes_store("));
    assert!(!no_load.contains("qcore_bytes_load"));

    let with_load = emit(&check(with_load_program()).unwrap());
    assert!(with_load.contains("static qcore_bytes qcore_bytes_new("));
    assert!(with_load.contains("static void qcore_bytes_drop("));
    assert!(with_load.contains("static int32_t qcore_bytes_load("));
    assert!(with_load.contains("static void qcore_bytes_store("));

    let scalar_only = emit(&check(scalar_only_program()).unwrap());
    assert!(!scalar_only.contains("qcore_bytes_new"));
    assert!(!scalar_only.contains("qcore_bytes_drop"));
    assert!(!scalar_only.contains("qcore_bytes_load"));
    assert!(!scalar_only.contains("qcore_bytes_store"));
}

#[cfg(unix)]
#[test]
fn emitted_c_compiles_with_werror_and_runs_with_and_without_load() {
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "qcore-resource-calls-c-emit-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into());
    for (label, program) in [
        ("no_load", no_load_program()),
        ("with_load", with_load_program()),
        ("scalar_only", scalar_only_program()),
    ] {
        let c_source = emit(&check(program).unwrap());
        let scratch = Scratch::new();
        let c_path = scratch.0.join(format!("{label}.c"));
        let bin_path = scratch.0.join(label);
        std::fs::write(&c_path, &c_source).unwrap();

        let build = Command::new(&compiler)
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
            .arg(&c_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("clang must be available to compile emitted C");
        assert!(
            build.status.success(),
            "{label} failed to compile with -Werror:\n{}\n--- C ---\n{c_source}",
            String::from_utf8_lossy(&build.stderr)
        );

        let run = Command::new(&bin_path)
            .output()
            .expect("compiled binary must execute");
        assert!(
            run.status.success(),
            "{label} exited nonzero: {:?}\nstderr: {}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );
    }
}
