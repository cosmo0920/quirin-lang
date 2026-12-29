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

//! C11 backend for checked resource helper calls.
//!
//! The backend retains the checked call graph as real C functions. Owned byte
//! values pass by value and the caller's source binding is poisoned after the
//! call; read and write loans pass `const qcore_bytes *` and `qcore_bytes *`.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::resource_calls::{Argument, Checked, ReturnValue, Statement, Type};
use crate::scalar_types::c_i32_constant;
use crate::std_buffer::{BufferEvent, BufferOperand};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaceKind {
    Owned,
    Read,
    Write,
    Scalar,
}

fn c_type(ty: Type) -> &'static str {
    match ty {
        Type::Unit => "void",
        Type::I32 => "int32_t",
        Type::OwnedBytes => "qcore_bytes",
        Type::ReadBytes => "const qcore_bytes *",
        Type::WriteBytes => "qcore_bytes *",
    }
}

fn scalar(operand: &BufferOperand, names: &BTreeMap<String, (String, PlaceKind)>) -> String {
    match operand {
        BufferOperand::Literal(value) => c_i32_constant(*value),
        BufferOperand::Scalar(name) => names[name].0.clone(),
    }
}

fn data(name: &str, names: &BTreeMap<String, (String, PlaceKind)>) -> String {
    let (name, kind) = &names[name];
    match kind {
        PlaceKind::Owned => format!("{name}.data"),
        PlaceKind::Read | PlaceKind::Write => format!("{name}->data"),
        PlaceKind::Scalar => unreachable!("checked byte place cannot be scalar"),
    }
}

fn length(name: &str, names: &BTreeMap<String, (String, PlaceKind)>) -> String {
    let (name, kind) = &names[name];
    match kind {
        PlaceKind::Owned => format!("{name}.len"),
        PlaceKind::Read | PlaceKind::Write => format!("{name}->len"),
        PlaceKind::Scalar => unreachable!("checked byte place cannot be scalar"),
    }
}

fn emit_function(checked: &Checked, id: usize, out: &mut String) {
    let function = &checked.program().functions[id];
    write!(out, "static {} qcore_f{id}(", c_type(function.result)).unwrap();
    if function.parameters.is_empty() {
        out.push_str("void");
    }
    for (index, parameter) in function.parameters.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        write!(out, "{} q_p{index}", c_type(parameter.ty)).unwrap();
    }
    out.push_str(") {\n");
    let mut names = BTreeMap::new();
    for (index, parameter) in function.parameters.iter().enumerate() {
        let kind = match parameter.ty {
            Type::OwnedBytes => PlaceKind::Owned,
            Type::ReadBytes => PlaceKind::Read,
            Type::WriteBytes => PlaceKind::Write,
            Type::I32 => PlaceKind::Scalar,
            Type::Unit => unreachable!("checked unit parameter"),
        };
        names.insert(parameter.name.clone(), (format!("q_p{index}"), kind));
        writeln!(out, "    (void) q_p{index};").unwrap();
    }
    for (statement, item) in function.statements.iter().enumerate() {
        match item {
            Statement::Buffer(event) => match event {
                BufferEvent::Bind { binding, value } => {
                    let emitted = format!("q_s{statement}");
                    writeln!(out, "    int32_t {emitted} = {};", c_i32_constant(*value)).unwrap();
                    writeln!(out, "    (void) {emitted};").unwrap();
                    names.insert(binding.clone(), (emitted, PlaceKind::Scalar));
                }
                BufferEvent::Acquire { name, extent } => {
                    let emitted = format!("q_b{statement}");
                    writeln!(
                        out,
                        "    qcore_bytes {emitted} = qcore_bytes_new((size_t) {extent}u);"
                    )
                    .unwrap();
                    names.insert(name.clone(), (emitted, PlaceKind::Owned));
                }
                BufferEvent::Store { name, index, value } => {
                    writeln!(
                        out,
                        "    qcore_bytes_store({}, {}, (size_t) ({}), {});",
                        data(name, &names),
                        length(name, &names),
                        scalar(index, &names),
                        scalar(value, &names)
                    )
                    .unwrap();
                }
                BufferEvent::Load {
                    binding,
                    name,
                    index,
                } => {
                    let emitted = format!("q_s{statement}");
                    writeln!(
                        out,
                        "    int32_t {emitted} = qcore_bytes_load({}, {}, (size_t) ({}));",
                        data(name, &names),
                        length(name, &names),
                        scalar(index, &names)
                    )
                    .unwrap();
                    writeln!(out, "    (void) {emitted};").unwrap();
                    names.insert(binding.clone(), (emitted, PlaceKind::Scalar));
                }
                BufferEvent::Extent { binding, name } => {
                    let emitted = format!("q_s{statement}");
                    writeln!(
                        out,
                        "    int32_t {emitted} = (int32_t) {};",
                        length(name, &names)
                    )
                    .unwrap();
                    writeln!(out, "    (void) {emitted};").unwrap();
                    names.insert(binding.clone(), (emitted, PlaceKind::Scalar));
                }
                BufferEvent::Release { name } => {
                    let emitted = &names[name].0;
                    writeln!(out, "    qcore_bytes_drop(&{emitted});").unwrap();
                }
                _ => unreachable!("checked resource call buffer event"),
            },
            Statement::Call {
                binding,
                callee,
                arguments,
            } => {
                let target = &checked.program().functions[*callee];
                let mut rendered = Vec::new();
                let mut moved = Vec::new();
                for argument in arguments {
                    match argument {
                        Argument::Scalar(value) => rendered.push(scalar(value, &names)),
                        Argument::Move(name) => {
                            rendered.push(names[name].0.clone());
                            moved.push(names[name].0.clone());
                        }
                        Argument::Borrow(name) | Argument::Lend(name) => {
                            rendered.push(format!("&{}", names[name].0));
                        }
                    }
                }
                let call = format!("qcore_f{callee}({})", rendered.join(", "));
                match target.result {
                    Type::Unit => writeln!(out, "    {call};").unwrap(),
                    Type::I32 => {
                        let emitted = format!("q_s{statement}");
                        writeln!(out, "    int32_t {emitted} = {call};").unwrap();
                        writeln!(out, "    (void) {emitted};").unwrap();
                        names.insert(binding.clone().unwrap(), (emitted, PlaceKind::Scalar));
                    }
                    Type::OwnedBytes => {
                        let emitted = format!("q_b{statement}");
                        writeln!(out, "    qcore_bytes {emitted} = {call};").unwrap();
                        names.insert(binding.clone().unwrap(), (emitted, PlaceKind::Owned));
                    }
                    Type::ReadBytes | Type::WriteBytes => unreachable!("checked borrowed result"),
                }
                for moved in moved {
                    writeln!(out, "    {moved}.data = NULL; {moved}.len = 0u;").unwrap();
                }
            }
            Statement::Return(ReturnValue::Unit) => out.push_str("    return;\n"),
            Statement::Return(ReturnValue::Scalar(value)) => {
                writeln!(out, "    return {};", scalar(value, &names)).unwrap();
            }
            Statement::Return(ReturnValue::Move(name)) => {
                writeln!(out, "    return {};", names[name].0).unwrap();
            }
        }
    }
    out.push_str("}\n\n");
}

#[must_use]
pub fn emit(checked: &Checked) -> String {
    let mut uses_new = false;
    let mut uses_drop = false;
    let mut uses_load = false;
    let mut uses_store = false;
    for function in &checked.program().functions {
        for statement in &function.statements {
            if let Statement::Buffer(event) = statement {
                match event {
                    BufferEvent::Acquire { .. } => uses_new = true,
                    BufferEvent::Release { .. } => uses_drop = true,
                    BufferEvent::Load { .. } => uses_load = true,
                    BufferEvent::Store { .. } => uses_store = true,
                    _ => {}
                }
            }
        }
    }

    let mut out = String::from(
        "#include <stddef.h>\n#include <stdint.h>\n#include <stdlib.h>\n\n\
typedef struct { unsigned char *data; size_t len; } qcore_bytes;\n",
    );
    if uses_new {
        out.push_str(
            "static qcore_bytes qcore_bytes_new(size_t len) {\n\
    unsigned char *data = (unsigned char *) calloc(len, 1u);\n\
    if (data == NULL) { exit(86); }\n\
    qcore_bytes value = { data, len }; return value;\n\
}\n",
        );
    }
    if uses_drop {
        out.push_str(
            "static void qcore_bytes_drop(qcore_bytes *value) { free(value->data); value->data = NULL; value->len = 0u; }\n",
        );
    }
    if uses_load {
        out.push_str(
            "static int32_t qcore_bytes_load(const unsigned char *data, size_t len, size_t at) { if (at >= len) { exit(86); } return (int32_t) data[at]; }\n",
        );
    }
    if uses_store {
        out.push_str(
            "static void qcore_bytes_store(unsigned char *data, size_t len, size_t at, int32_t value) { if (at >= len || value < 0 || value > 255) { exit(86); } data[at] = (unsigned char) value; }\n",
        );
    }
    out.push('\n');
    for (id, function) in checked.program().functions.iter().enumerate() {
        write!(out, "static {} qcore_f{id}(", c_type(function.result)).unwrap();
        if function.parameters.is_empty() {
            out.push_str("void");
        }
        for (index, parameter) in function.parameters.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }
            write!(out, "{} q_p{index}", c_type(parameter.ty)).unwrap();
        }
        out.push_str(");\n");
    }
    out.push('\n');
    for id in 0..checked.program().functions.len() {
        emit_function(checked, id, &mut out);
    }
    writeln!(
        out,
        "int main(void) {{ qcore_f{}(); return 0; }}",
        checked.program().entry
    )
    .unwrap();
    out
}

#[cfg(test)]
mod tests {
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
}
