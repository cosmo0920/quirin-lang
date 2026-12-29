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

//! Static refinement checker and self-contained C11 runtime emitter for
//! Quirin's array-size refinement type subset (`array<T, N>`, `slice<T, n>`,
//! `index<N>`).
//!
//! # Runtime witness discipline
//!
//! Every `a[i]` emitted by [`emit_refined_array_c`] has already been proved in
//! bounds by [`check_refined_array_program`] using
//! [`crate::array_refinement::IndexRefinement`]. The emitted runtime prelude
//! (`ARRAY_REFINEMENT_PRELUDE`) provides:
//! - `qcore_u8_slice_t` / `qcore_i64_slice_t` length-carrying slice structs
//! - `qcore_array_index_witness(idx, len)` — a witness assertion that is
//!   provably never triggered on admitted programs
//! - `qcore_array_narrow_index(raw, len, &out_idx)` — fail-closed dynamic
//!   boundary refinement (`0 <= raw < len`) for unrefined integer inputs.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::array_refinement::{ArrayExtent, IndexRefinement, RefinementVerdict};
use crate::c_header_emit::{CHeader, CUnitBuilder};

/// Header-free body of [`ARRAY_REFINEMENT_PRELUDE`] for composable C emission.
pub const ARRAY_REFINEMENT_PRELUDE_BODY: &str = r#"typedef struct qcore_u8_slice {
    uint8_t *data;
    size_t len;
} qcore_u8_slice_t;

typedef struct qcore_i64_slice {
    int64_t *data;
    size_t len;
} qcore_i64_slice_t;

static inline size_t qcore_array_index_witness(size_t idx, size_t len) {
    if (idx >= len) {
        abort();
    }
    return idx;
}

static inline int qcore_array_narrow_index(int64_t raw, size_t len, size_t *out_idx) {
    if (raw < 0 || (uint64_t)raw >= (uint64_t)len) {
        return 0;
    }
    *out_idx = (size_t)raw;
    return 1;
}
"#;

/// Self-contained C11 runtime support for Quirin refined arrays and slices.
pub const ARRAY_REFINEMENT_PRELUDE: &str = r#"#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>

typedef struct qcore_u8_slice {
    uint8_t *data;
    size_t len;
} qcore_u8_slice_t;

typedef struct qcore_i64_slice {
    int64_t *data;
    size_t len;
} qcore_i64_slice_t;

static inline size_t qcore_array_index_witness(size_t idx, size_t len) {
    if (idx >= len) {
        abort();
    }
    return idx;
}

static inline int qcore_array_narrow_index(int64_t raw, size_t len, size_t *out_idx) {
    if (raw < 0 || (uint64_t)raw >= (uint64_t)len) {
        return 0;
    }
    *out_idx = (size_t)raw;
    return 1;
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefinedElemType {
    U8,
    I64,
}

impl RefinedElemType {
    pub const fn c_type(self) -> &'static str {
        match self {
            Self::U8 => "uint8_t",
            Self::I64 => "int64_t",
        }
    }

    pub const fn c_slice_type(self) -> &'static str {
        match self {
            Self::U8 => "qcore_u8_slice_t",
            Self::I64 => "qcore_i64_slice_t",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefinedBound {
    Const(u64),
    Symbolic(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefinedParamType {
    FixedArray {
        elem: RefinedElemType,
        len: u64,
    },
    Slice {
        elem: RefinedElemType,
        len_name: String,
    },
    RefinedIndex {
        bound: RefinedBound,
    },
    Usize,
    I64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefinedParam {
    pub name: String,
    pub ty: RefinedParamType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefinedExpr {
    IntLit(i64),
    Var(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefinedStmt {
    LetFixedArray {
        name: String,
        elem: RefinedElemType,
        len: u64,
    },
    LetIndex {
        name: String,
        bound: Option<RefinedBound>,
        value: RefinedExpr,
    },
    ArrayWrite {
        array: String,
        index: RefinedExpr,
        value: RefinedExpr,
    },
    ArrayRead {
        binding: String,
        array: String,
        index: RefinedExpr,
    },
    IfLt {
        var: String,
        bound: RefinedBound,
        then_body: Vec<RefinedStmt>,
        else_body: Vec<RefinedStmt>,
    },
    Return(Option<RefinedExpr>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefinedFunction {
    pub name: String,
    pub params: Vec<RefinedParam>,
    pub return_type: Option<RefinedElemType>,
    pub body: Vec<RefinedStmt>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefinedArrayProgram {
    pub functions: Vec<RefinedFunction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefinedArrayError {
    pub function: String,
    pub message: String,
}

impl std::fmt::Display for RefinedArrayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.function, self.message)
    }
}

#[derive(Clone, Default)]
struct CheckEnv {
    arrays: BTreeMap<String, (RefinedElemType, ArrayExtent)>,
    indices: BTreeMap<String, IndexRefinement>,
}

impl CheckEnv {
    fn eval_index(&self, expr: &RefinedExpr) -> IndexRefinement {
        match expr {
            RefinedExpr::IntLit(k) => IndexRefinement::exact(i128::from(*k)),
            RefinedExpr::Var(name) => self
                .indices
                .get(name)
                .cloned()
                .unwrap_or_else(IndexRefinement::top),
        }
    }
}

/// Fail-closed static refinement checker for [`RefinedArrayProgram`].
pub fn check_refined_array_program(program: &RefinedArrayProgram) -> Result<(), RefinedArrayError> {
    for func in &program.functions {
        let mut env = CheckEnv::default();
        for param in &func.params {
            match &param.ty {
                RefinedParamType::FixedArray { elem, len } => {
                    env.arrays
                        .insert(param.name.clone(), (*elem, ArrayExtent::Const(*len)));
                }
                RefinedParamType::Slice { elem, len_name } => {
                    env.arrays.insert(
                        param.name.clone(),
                        (*elem, ArrayExtent::symbolic(len_name.clone(), 0)),
                    );
                }
                RefinedParamType::RefinedIndex { bound } => {
                    let refinement = match bound {
                        RefinedBound::Const(n) => IndexRefinement::less_than_const(*n),
                        RefinedBound::Symbolic(name) => {
                            IndexRefinement::less_than_symbolic(name.clone())
                        }
                    };
                    env.indices.insert(param.name.clone(), refinement);
                }
                RefinedParamType::Usize => {
                    env.indices
                        .insert(param.name.clone(), IndexRefinement::non_negative());
                }
                RefinedParamType::I64 => {
                    env.indices
                        .insert(param.name.clone(), IndexRefinement::top());
                }
            }
        }
        check_stmts(&func.name, &func.body, &mut env)?;
    }
    Ok(())
}

fn check_stmts(
    func_name: &str,
    stmts: &[RefinedStmt],
    env: &mut CheckEnv,
) -> Result<(), RefinedArrayError> {
    for stmt in stmts {
        match stmt {
            RefinedStmt::LetFixedArray { name, elem, len } => {
                env.arrays
                    .insert(name.clone(), (*elem, ArrayExtent::Const(*len)));
            }
            RefinedStmt::LetIndex { name, bound, value } => {
                let actual = env.eval_index(value);
                if let Some(bound) = bound {
                    let required = match bound {
                        RefinedBound::Const(n) => IndexRefinement::less_than_const(*n),
                        RefinedBound::Symbolic(s) => IndexRefinement::less_than_symbolic(s.clone()),
                    };
                    if !actual.subsumes(&required) {
                        return Err(RefinedArrayError {
                            function: func_name.to_owned(),
                            message: format!(
                                "index `{name}` does not satisfy required bound `{bound:?}`"
                            ),
                        });
                    }
                    env.indices.insert(name.clone(), required);
                } else {
                    env.indices.insert(name.clone(), actual);
                }
            }
            RefinedStmt::ArrayWrite {
                array,
                index,
                value: _,
            } => {
                check_access(func_name, array, index, env)?;
            }
            RefinedStmt::ArrayRead {
                binding,
                array,
                index,
            } => {
                let elem = check_access(func_name, array, index, env)?;
                let r = match elem {
                    RefinedElemType::U8 => IndexRefinement::range(0, 255),
                    RefinedElemType::I64 => IndexRefinement::top(),
                };
                env.indices.insert(binding.clone(), r);
            }
            RefinedStmt::IfLt {
                var,
                bound,
                then_body,
                else_body,
            } => {
                let mut then_env = env.clone();
                let current = then_env
                    .indices
                    .get(var)
                    .cloned()
                    .unwrap_or_else(IndexRefinement::top);
                let narrowed = match bound {
                    RefinedBound::Const(n) => current.narrow_lt(i128::from(*n)),
                    RefinedBound::Symbolic(s) => current.narrow_lt_symbolic(s.clone(), 0),
                };
                then_env.indices.insert(var.clone(), narrowed);
                check_stmts(func_name, then_body, &mut then_env)?;

                let mut else_env = env.clone();
                if let RefinedBound::Const(n) = bound {
                    let current = else_env
                        .indices
                        .get(var)
                        .cloned()
                        .unwrap_or_else(IndexRefinement::top);
                    else_env
                        .indices
                        .insert(var.clone(), current.narrow_ge(i128::from(*n)));
                }
                check_stmts(func_name, else_body, &mut else_env)?;
            }
            RefinedStmt::Return(_) => {}
        }
    }
    Ok(())
}

fn check_access(
    func_name: &str,
    array: &str,
    index: &RefinedExpr,
    env: &CheckEnv,
) -> Result<RefinedElemType, RefinedArrayError> {
    let Some((elem, extent)) = env.arrays.get(array) else {
        return Err(RefinedArrayError {
            function: func_name.to_owned(),
            message: format!("unknown refined array `{array}`"),
        });
    };
    let idx_ref = env.eval_index(index);
    match idx_ref.check_bounds(extent) {
        RefinementVerdict::Safe => Ok(*elem),
        RefinementVerdict::Unknown => Err(RefinedArrayError {
            function: func_name.to_owned(),
            message: format!(
                "index `{index:?}` is unproved for array `{array}` of extent `{extent:?}`"
            ),
        }),
        RefinementVerdict::Unsafe => Err(RefinedArrayError {
            function: func_name.to_owned(),
            message: format!(
                "index `{index:?}` is out of bounds for array `{array}` of extent `{extent:?}`"
            ),
        }),
    }
}

/// Emit checked [`RefinedArrayProgram`] functions into a composable
/// [`CUnitBuilder`], deduplicating `<stddef.h>`, `<stdint.h>`, `<stdlib.h>`
/// and the array-refinement runtime prelude.
pub fn emit_refined_array_c_into(
    program: &RefinedArrayProgram,
    unit: &mut CUnitBuilder,
) -> Result<(), RefinedArrayError> {
    check_refined_array_program(program)?;
    unit.include_all([CHeader::StdDef, CHeader::StdInt, CHeader::StdLib]);
    let _ = unit.add_prelude("qcore.array_refinement.v1", ARRAY_REFINEMENT_PRELUDE_BODY);
    let mut body = String::new();
    for func in &program.functions {
        emit_array_function_c(func, &mut body);
    }
    unit.push_section(body);
    Ok(())
}

/// Emit standalone C11 code for a checked [`RefinedArrayProgram`].
pub fn emit_refined_array_c(program: &RefinedArrayProgram) -> Result<String, RefinedArrayError> {
    check_refined_array_program(program)?;
    let mut out = String::from(ARRAY_REFINEMENT_PRELUDE);
    for func in &program.functions {
        emit_array_function_c(func, &mut out);
    }
    Ok(out)
}

fn emit_array_function_c(func: &RefinedFunction, out: &mut String) {
    out.push('\n');
    let ret_ty = func.return_type.map_or("void", RefinedElemType::c_type);
    let _ = write!(out, "{ret_ty} {}(", func.name);
    let mut array_kinds: BTreeMap<String, (RefinedElemType, Option<u64>)> = BTreeMap::new();
    for (i, param) in func.params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        match &param.ty {
            RefinedParamType::FixedArray { elem, len } => {
                let _ = write!(out, "{} {}[{len}]", elem.c_type(), param.name);
                array_kinds.insert(param.name.clone(), (*elem, Some(*len)));
            }
            RefinedParamType::Slice { elem, len_name: _ } => {
                let _ = write!(out, "{} {}", elem.c_slice_type(), param.name);
                array_kinds.insert(param.name.clone(), (*elem, None));
            }
            RefinedParamType::RefinedIndex { .. } | RefinedParamType::Usize => {
                let _ = write!(out, "size_t {}", param.name);
            }
            RefinedParamType::I64 => {
                let _ = write!(out, "int64_t {}", param.name);
            }
        }
    }
    if func.params.is_empty() {
        out.push_str("void");
    }
    out.push_str(") {\n");
    emit_stmts(&func.body, 1, &mut array_kinds, out);
    out.push_str("}\n");
}

fn emit_stmts(
    stmts: &[RefinedStmt],
    indent: usize,
    array_kinds: &mut BTreeMap<String, (RefinedElemType, Option<u64>)>,
    out: &mut String,
) {
    let pad = "    ".repeat(indent);
    for stmt in stmts {
        match stmt {
            RefinedStmt::LetFixedArray { name, elem, len } => {
                array_kinds.insert(name.clone(), (*elem, Some(*len)));
                let _ = writeln!(out, "{pad}{} {name}[{len}] = {{0}};", elem.c_type());
            }
            RefinedStmt::LetIndex { name, value, .. } => {
                let _ = writeln!(out, "{pad}size_t {name} = (size_t){};", emit_expr(value));
            }
            RefinedStmt::ArrayWrite {
                array,
                index,
                value,
            } => {
                let idx = emit_expr(index);
                let val = emit_expr(value);
                match array_kinds.get(array) {
                    Some((_, Some(len))) => {
                        let _ = writeln!(
                            out,
                            "{pad}{array}[qcore_array_index_witness((size_t)({idx}), {len})] = {val};"
                        );
                    }
                    Some((_, None)) => {
                        let _ = writeln!(
                            out,
                            "{pad}{array}.data[qcore_array_index_witness((size_t)({idx}), {array}.len)] = {val};"
                        );
                    }
                    None => {}
                }
            }
            RefinedStmt::ArrayRead {
                binding,
                array,
                index,
            } => {
                let idx = emit_expr(index);
                match array_kinds.get(array) {
                    Some((elem, Some(len))) => {
                        let _ = writeln!(
                            out,
                            "{pad}{} {binding} = {array}[qcore_array_index_witness((size_t)({idx}), {len})];",
                            elem.c_type()
                        );
                    }
                    Some((elem, None)) => {
                        let _ = writeln!(
                            out,
                            "{pad}{} {binding} = {array}.data[qcore_array_index_witness((size_t)({idx}), {array}.len)];",
                            elem.c_type()
                        );
                    }
                    None => {}
                }
            }
            RefinedStmt::IfLt {
                var,
                bound,
                then_body,
                else_body,
            } => {
                let rhs = match bound {
                    RefinedBound::Const(n) => n.to_string(),
                    RefinedBound::Symbolic(s) => format!("{s}.len"),
                };
                let _ = writeln!(out, "{pad}if ({var} < {rhs}) {{");
                emit_stmts(then_body, indent + 1, array_kinds, out);
                if else_body.is_empty() {
                    let _ = writeln!(out, "{pad}}}");
                } else {
                    let _ = writeln!(out, "{pad}}} else {{");
                    emit_stmts(else_body, indent + 1, array_kinds, out);
                    let _ = writeln!(out, "{pad}}}");
                }
            }
            RefinedStmt::Return(expr) => match expr {
                Some(e) => {
                    let _ = writeln!(out, "{pad}return {};", emit_expr(e));
                }
                None => {
                    let _ = writeln!(out, "{pad}return;");
                }
            },
        }
    }
}

fn emit_expr(expr: &RefinedExpr) -> String {
    match expr {
        RefinedExpr::IntLit(k) => k.to_string(),
        RefinedExpr::Var(name) => name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refined_array_program_admits_guarded_and_typed_indices_and_emits_c11() {
        let program = RefinedArrayProgram {
            functions: vec![RefinedFunction {
                name: "write_clamped".to_owned(),
                params: vec![
                    RefinedParam {
                        name: "buf".to_owned(),
                        ty: RefinedParamType::Slice {
                            elem: RefinedElemType::U8,
                            len_name: "buf".to_owned(),
                        },
                    },
                    RefinedParam {
                        name: "i".to_owned(),
                        ty: RefinedParamType::Usize,
                    },
                ],
                return_type: Some(RefinedElemType::U8),
                body: vec![
                    RefinedStmt::IfLt {
                        var: "i".to_owned(),
                        bound: RefinedBound::Symbolic("buf".to_owned()),
                        then_body: vec![
                            RefinedStmt::ArrayWrite {
                                array: "buf".to_owned(),
                                index: RefinedExpr::Var("i".to_owned()),
                                value: RefinedExpr::IntLit(42),
                            },
                            RefinedStmt::ArrayRead {
                                binding: "v".to_owned(),
                                array: "buf".to_owned(),
                                index: RefinedExpr::Var("i".to_owned()),
                            },
                            RefinedStmt::Return(Some(RefinedExpr::Var("v".to_owned()))),
                        ],
                        else_body: vec![],
                    },
                    RefinedStmt::Return(Some(RefinedExpr::IntLit(0))),
                ],
            }],
        };

        let c_code = emit_refined_array_c(&program).expect("checked program should emit C11");
        assert!(c_code.contains("qcore_u8_slice_t buf"));
        assert!(c_code.contains("qcore_array_index_witness((size_t)(i), buf.len)"));
    }

    #[test]
    fn unguarded_index_is_refused_fail_closed() {
        let program = RefinedArrayProgram {
            functions: vec![RefinedFunction {
                name: "bad_write".to_owned(),
                params: vec![RefinedParam {
                    name: "i".to_owned(),
                    ty: RefinedParamType::Usize,
                }],
                return_type: None,
                body: vec![
                    RefinedStmt::LetFixedArray {
                        name: "tmp".to_owned(),
                        elem: RefinedElemType::U8,
                        len: 32,
                    },
                    RefinedStmt::ArrayWrite {
                        array: "tmp".to_owned(),
                        index: RefinedExpr::Var("i".to_owned()),
                        value: RefinedExpr::IntLit(0),
                    },
                ],
            }],
        };

        assert!(check_refined_array_program(&program).is_err());
    }
}
