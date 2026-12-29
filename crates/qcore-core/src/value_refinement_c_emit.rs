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

//! Static overflow checker and self-contained C11 runtime emitter for
//! [`crate::value_refinement::ValueRefinementType`] (mirroring
//! `array_refinement_c_emit.rs`).
//!
//! # Fail-closed emission discipline
//!
//! [`emit_refined_value_c`] first runs [`check_refined_value_function`] using
//! [`BaseRefinementType`] / [`ValueRefinementType`]. Any `Unknown` or `Unsafe`
//! arithmetic operation, division, shift, or narrowing cast refuses emission
//! (`Err(ValueCheckResult)`). On `Safe` programs, the emitted C11 uses
//! [`VALUE_REFINEMENT_PRELUDE`] with witness assertions that are provably never
//! triggered.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::c_header_emit::{CHeader, CUnitBuilder};
use crate::value_refinement::{
    BaseRefinementType, DerivedRefinementType, IntDomain, OverflowVerdict, ValueInterval,
    ValueRefinementType,
};

/// Header-free body of [`VALUE_REFINEMENT_PRELUDE`] for composable C emission.
pub const VALUE_REFINEMENT_PRELUDE_BODY: &str = r#"static inline int64_t qcore_value_witness_i64(int64_t val, int64_t lo, int64_t hi) {
    if (val < lo || val > hi) {
        abort();
    }
    return val;
}

static inline uint64_t qcore_value_witness_u64(uint64_t val, uint64_t lo, uint64_t hi) {
    if (val < lo || val > hi) {
        abort();
    }
    return val;
}

static inline int qcore_value_narrow_i64(int64_t raw, int64_t lo, int64_t hi, int64_t *out_val) {
    if (raw < lo || raw > hi) {
        return 0;
    }
    *out_val = raw;
    return 1;
}

static inline int qcore_value_narrow_u64(uint64_t raw, uint64_t lo, uint64_t hi, uint64_t *out_val) {
    if (raw < lo || raw > hi) {
        return 0;
    }
    *out_val = raw;
    return 1;
}
"#;

/// Self-contained C11 runtime support for Quirin refined-value overflow
/// witnesses and dynamic range narrowing.
pub const VALUE_REFINEMENT_PRELUDE: &str = r#"#include <stdint.h>
#include <stdlib.h>

static inline int64_t qcore_value_witness_i64(int64_t val, int64_t lo, int64_t hi) {
    if (val < lo || val > hi) {
        abort();
    }
    return val;
}

static inline uint64_t qcore_value_witness_u64(uint64_t val, uint64_t lo, uint64_t hi) {
    if (val < lo || val > hi) {
        abort();
    }
    return val;
}

static inline int qcore_value_narrow_i64(int64_t raw, int64_t lo, int64_t hi, int64_t *out_val) {
    if (raw < lo || raw > hi) {
        return 0;
    }
    *out_val = raw;
    return 1;
}

static inline int qcore_value_narrow_u64(uint64_t raw, uint64_t lo, uint64_t hi, uint64_t *out_val) {
    if (raw < lo || raw > hi) {
        return 0;
    }
    *out_val = raw;
    return 1;
}
"#;

/// C11 fixed-width type spelling for an [`IntDomain`].
#[must_use]
pub const fn c_type_of_domain(domain: IntDomain) -> &'static str {
    match domain {
        IntDomain::I8 => "int8_t",
        IntDomain::I16 => "int16_t",
        IntDomain::I32 => "int32_t",
        IntDomain::I64 => "int64_t",
        IntDomain::U8 => "uint8_t",
        IntDomain::U16 => "uint16_t",
        IntDomain::U32 => "uint32_t",
        IntDomain::U64 => "uint64_t",
    }
}

/// Binary arithmetic operator checked by [`check_refined_value_function`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Shl,
}

impl ValueBinOp {
    #[must_use]
    pub const fn c_op(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Shl => "<<",
        }
    }
}

/// Parameter with a refined [`ValueRefinementType`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueParam {
    pub name: String,
    pub ty: ValueRefinementType,
}

/// Expression in the refined-value C11 emission subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueExpr {
    Lit {
        value: i128,
        domain: IntDomain,
    },
    Var(String),
    BinOp {
        op: ValueBinOp,
        lhs: Box<ValueExpr>,
        rhs: Box<ValueExpr>,
        target: IntDomain,
    },
    Cast {
        expr: Box<ValueExpr>,
        target: IntDomain,
    },
}

/// Statement in the refined-value C11 emission subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueStmt {
    Let {
        name: String,
        target: IntDomain,
        expr: ValueExpr,
    },
    /// Narrow `var` to `[lo, hi]` inside `then_body` (guarded by runtime check).
    IfRange {
        var: String,
        lo: Option<i128>,
        hi: Option<i128>,
        then_body: Vec<ValueStmt>,
        else_body: Vec<ValueStmt>,
    },
    Return(ValueExpr),
}

/// Function in the refined-value C11 emission subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueFunction {
    pub name: String,
    pub params: Vec<ValueParam>,
    pub return_domain: IntDomain,
    pub body: Vec<ValueStmt>,
}

/// One overflow-check diagnostic emitted by [`check_refined_value_function`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueDiagnostic {
    pub function: String,
    pub verdict: OverflowVerdict,
    pub reason: String,
}

/// Aggregate result of statically checking a [`ValueFunction`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueCheckResult {
    pub verdict: OverflowVerdict,
    pub diagnostics: Vec<ValueDiagnostic>,
}

/// Statically check a [`ValueFunction`] for integer overflows, wraparound,
/// division-by-zero, invalid shifts, and narrowing truncation.
#[must_use]
pub fn check_refined_value_function(func: &ValueFunction) -> ValueCheckResult {
    let mut env: BTreeMap<String, ValueRefinementType> = BTreeMap::new();
    for param in &func.params {
        env.insert(param.name.clone(), param.ty);
    }
    let mut diagnostics = Vec::new();
    let verdict = check_stmts(
        &func.name,
        func.return_domain,
        &func.body,
        &mut env,
        &mut diagnostics,
    );
    ValueCheckResult {
        verdict,
        diagnostics,
    }
}

fn check_stmts(
    func_name: &str,
    return_domain: IntDomain,
    stmts: &[ValueStmt],
    env: &mut BTreeMap<String, ValueRefinementType>,
    diagnostics: &mut Vec<ValueDiagnostic>,
) -> OverflowVerdict {
    let mut verdict = OverflowVerdict::Safe;
    for stmt in stmts {
        match stmt {
            ValueStmt::Let { name, target, expr } => {
                let (ev, ty) = check_expr(func_name, expr, env, diagnostics);
                verdict = verdict.join(ev);
                let (cv, cast_ty) = ty.check_cast(*target);
                if cv != OverflowVerdict::Safe {
                    diagnostics.push(ValueDiagnostic {
                        function: func_name.to_owned(),
                        verdict: cv,
                        reason: format!(
                            "binding `{name}` into `{}` is not proved overflow-free",
                            c_type_of_domain(*target)
                        ),
                    });
                }
                verdict = verdict.join(cv);
                env.insert(name.clone(), cast_ty);
            }
            ValueStmt::IfRange {
                var,
                lo,
                hi,
                then_body,
                else_body,
            } => {
                let mut then_env = env.clone();
                if let Some(cur) = then_env.get(var).copied() {
                    then_env.insert(
                        var.clone(),
                        cur.narrow_derived(ValueInterval { lo: *lo, hi: *hi }),
                    );
                }
                let mut else_env = env.clone();
                let tv = check_stmts(
                    func_name,
                    return_domain,
                    then_body,
                    &mut then_env,
                    diagnostics,
                );
                let ev = check_stmts(
                    func_name,
                    return_domain,
                    else_body,
                    &mut else_env,
                    diagnostics,
                );
                verdict = verdict.join(tv).join(ev);
            }
            ValueStmt::Return(expr) => {
                let (ev, ty) = check_expr(func_name, expr, env, diagnostics);
                verdict = verdict.join(ev);
                let (cv, _) = ty.check_cast(return_domain);
                if cv != OverflowVerdict::Safe {
                    diagnostics.push(ValueDiagnostic {
                        function: func_name.to_owned(),
                        verdict: cv,
                        reason: format!(
                            "return value conversion into `{}` is not proved overflow-free",
                            c_type_of_domain(return_domain)
                        ),
                    });
                }
                verdict = verdict.join(cv);
            }
        }
    }
    verdict
}

fn check_expr(
    func_name: &str,
    expr: &ValueExpr,
    env: &BTreeMap<String, ValueRefinementType>,
    diagnostics: &mut Vec<ValueDiagnostic>,
) -> (OverflowVerdict, ValueRefinementType) {
    match expr {
        ValueExpr::Lit { value, domain } => {
            let v = ValueRefinementType::check_interval(
                *domain,
                ValueInterval::exact(*value),
                crate::value_refinement::OverflowKind::NarrowingTruncation,
            );
            if v != OverflowVerdict::Safe {
                diagnostics.push(ValueDiagnostic {
                    function: func_name.to_owned(),
                    verdict: v,
                    reason: format!(
                        "literal `{value}` does not fit in `{}`",
                        c_type_of_domain(*domain)
                    ),
                });
            }
            (v, ValueRefinementType::exact(*domain, *value))
        }
        ValueExpr::Var(name) => {
            if let Some(ty) = env.get(name).copied() {
                (OverflowVerdict::Safe, ty)
            } else {
                diagnostics.push(ValueDiagnostic {
                    function: func_name.to_owned(),
                    verdict: OverflowVerdict::Unknown,
                    reason: format!("unbound variable `{name}`"),
                });
                (
                    OverflowVerdict::Unknown,
                    ValueRefinementType::from_base(BaseRefinementType {
                        domain: IntDomain::I64,
                        interval: ValueInterval::top(),
                    }),
                )
            }
        }
        ValueExpr::BinOp {
            op,
            lhs,
            rhs,
            target,
        } => {
            let (lv, lt) = check_expr(func_name, lhs, env, diagnostics);
            let (rv, rt) = check_expr(func_name, rhs, env, diagnostics);
            let (ov, out_ty) = match op {
                ValueBinOp::Add => {
                    ValueRefinementType::check_add(lt.interval(), rt.interval(), *target)
                }
                ValueBinOp::Sub => {
                    ValueRefinementType::check_sub(lt.interval(), rt.interval(), *target)
                }
                ValueBinOp::Mul => {
                    ValueRefinementType::check_mul(lt.interval(), rt.interval(), *target)
                }
                ValueBinOp::Div => {
                    let dv = ValueRefinementType::check_div(lt.interval(), rt.interval(), *target);
                    (dv, ValueRefinementType::of_domain(*target))
                }
                ValueBinOp::Shl => {
                    let sv = ValueRefinementType::check_shl(lt.interval(), rt.interval(), *target);
                    (sv, ValueRefinementType::of_domain(*target))
                }
            };
            if ov != OverflowVerdict::Safe {
                diagnostics.push(ValueDiagnostic {
                    function: func_name.to_owned(),
                    verdict: ov,
                    reason: format!(
                        "operator `{}` in `{}` is not proved overflow-free",
                        op.c_op(),
                        c_type_of_domain(*target)
                    ),
                });
            }
            (lv.join(rv).join(ov), out_ty)
        }
        ValueExpr::Cast { expr, target } => {
            let (ev, ty) = check_expr(func_name, expr, env, diagnostics);
            let (cv, out_ty) = ty.check_cast(*target);
            if cv != OverflowVerdict::Safe {
                diagnostics.push(ValueDiagnostic {
                    function: func_name.to_owned(),
                    verdict: cv,
                    reason: format!(
                        "cast into `{}` is not proved overflow-free",
                        c_type_of_domain(*target)
                    ),
                });
            }
            (ev.join(cv), out_ty)
        }
    }
}

/// Emit a checked [`ValueFunction`] into a composable [`CUnitBuilder`],
/// deduplicating `<stddef.h>`, `<stdint.h>`, `<stdlib.h>` and the
/// value-refinement runtime prelude.
pub fn emit_refined_value_c_into(
    func: &ValueFunction,
    unit: &mut CUnitBuilder,
) -> Result<(), ValueCheckResult> {
    let check = check_refined_value_function(func);
    if check.verdict != OverflowVerdict::Safe {
        return Err(check);
    }
    unit.include_all([CHeader::StdDef, CHeader::StdInt, CHeader::StdLib]);
    let _ = unit.add_prelude("qcore.value_refinement.v1", VALUE_REFINEMENT_PRELUDE_BODY);
    let mut body = String::new();
    emit_value_function_c(func, &mut body);
    unit.push_section(body);
    Ok(())
}

/// Emit self-contained C11 source for a [`ValueFunction`] after statically
/// proving every arithmetic operation, shift, division, and cast overflow-free.
///
/// Fails closed (`Err(ValueCheckResult)`) whenever `check.verdict != Safe`.
pub fn emit_refined_value_c(func: &ValueFunction) -> Result<String, ValueCheckResult> {
    let mut unit = CUnitBuilder::new();
    emit_refined_value_c_into(func, &mut unit)?;
    Ok(unit.render())
}

fn emit_value_function_c(func: &ValueFunction, out: &mut String) {
    let _ = write!(
        out,
        "{} {}(",
        c_type_of_domain(func.return_domain),
        func.name
    );
    if func.params.is_empty() {
        out.push_str("void");
    } else {
        for (i, param) in func.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            let _ = write!(
                out,
                "{} {}",
                c_type_of_domain(param.ty.domain()),
                param.name
            );
        }
    }
    out.push_str(") {\n");
    for param in &func.params {
        let iv = param.ty.interval();
        if let (Some(lo), Some(hi)) = (iv.lo, iv.hi) {
            if param.ty.domain().is_signed() {
                let _ = writeln!(
                    out,
                    "    (void)qcore_value_witness_i64((int64_t){}, INT64_C({}), INT64_C({}));",
                    param.name, lo, hi
                );
            } else {
                let _ = writeln!(
                    out,
                    "    (void)qcore_value_witness_u64((uint64_t){}, UINT64_C({}), UINT64_C({}));",
                    param.name, lo, hi
                );
            }
        }
    }
    emit_stmts(&func.body, 1, out);
    out.push_str("}\n");
}

fn emit_stmts(stmts: &[ValueStmt], indent: usize, out: &mut String) {
    let pad = "    ".repeat(indent);
    for stmt in stmts {
        match stmt {
            ValueStmt::Let { name, target, expr } => {
                let _ = writeln!(
                    out,
                    "{pad}{} {} = ({})({});",
                    c_type_of_domain(*target),
                    name,
                    c_type_of_domain(*target),
                    emit_expr(expr)
                );
            }
            ValueStmt::IfRange {
                var,
                lo,
                hi,
                then_body,
                else_body,
            } => {
                let mut conds = Vec::new();
                if let Some(l) = lo {
                    conds.push(format!("(int64_t){var} >= INT64_C({l})"));
                }
                if let Some(h) = hi {
                    conds.push(format!("(int64_t){var} <= INT64_C({h})"));
                }
                let cond = if conds.is_empty() {
                    "1".to_owned()
                } else {
                    conds.join(" && ")
                };
                let _ = writeln!(out, "{pad}if ({cond}) {{");
                emit_stmts(then_body, indent + 1, out);
                if !else_body.is_empty() {
                    let _ = writeln!(out, "{pad}}} else {{");
                    emit_stmts(else_body, indent + 1, out);
                }
                let _ = writeln!(out, "{pad}}}");
            }
            ValueStmt::Return(expr) => {
                let _ = writeln!(out, "{pad}return {};", emit_expr(expr));
            }
        }
    }
}

fn emit_expr(expr: &ValueExpr) -> String {
    match expr {
        ValueExpr::Lit { value, domain } => {
            if domain.is_signed() {
                format!("(({})INT64_C({value}))", c_type_of_domain(*domain))
            } else {
                format!("(({})UINT64_C({value}))", c_type_of_domain(*domain))
            }
        }
        ValueExpr::Var(name) => name.clone(),
        ValueExpr::BinOp {
            op,
            lhs,
            rhs,
            target,
        } => format!(
            "(({})({}) {} ({})({}))",
            c_type_of_domain(*target),
            emit_expr(lhs),
            op.c_op(),
            c_type_of_domain(*target),
            emit_expr(rhs)
        ),
        ValueExpr::Cast { expr, target } => {
            format!("(({})({}))", c_type_of_domain(*target), emit_expr(expr))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value_refinement::OverflowKind;

    #[test]
    fn safe_refined_value_function_emits_c11_with_witnesses() {
        let func = ValueFunction {
            name: "add_bounded_u8".into(),
            params: vec![
                ValueParam {
                    name: "a".into(),
                    ty: ValueRefinementType::range(IntDomain::U8, 0, 100),
                },
                ValueParam {
                    name: "b".into(),
                    ty: ValueRefinementType::range(IntDomain::U8, 0, 155),
                },
            ],
            return_domain: IntDomain::U8,
            body: vec![
                ValueStmt::Let {
                    name: "sum".into(),
                    target: IntDomain::U8,
                    expr: ValueExpr::BinOp {
                        op: ValueBinOp::Add,
                        lhs: Box::new(ValueExpr::Var("a".into())),
                        rhs: Box::new(ValueExpr::Var("b".into())),
                        target: IntDomain::U8,
                    },
                },
                ValueStmt::Return(ValueExpr::Var("sum".into())),
            ],
        };

        let c_code = emit_refined_value_c(&func).expect("proved overflow-free");
        assert!(c_code.contains("qcore_value_witness_u64"));
        assert!(c_code.contains("uint8_t add_bounded_u8(uint8_t a, uint8_t b)"));
        assert!(c_code.contains("uint8_t sum = (uint8_t)(((uint8_t)(a) + (uint8_t)(b)));"));
    }

    #[test]
    fn guarded_if_range_narrows_unrefined_input_and_emits_c11() {
        let func = ValueFunction {
            name: "narrow_and_add".into(),
            params: vec![ValueParam {
                name: "x".into(),
                ty: ValueRefinementType::of_domain(IntDomain::I32),
            }],
            return_domain: IntDomain::I32,
            body: vec![ValueStmt::IfRange {
                var: "x".into(),
                lo: Some(0),
                hi: Some(1000),
                then_body: vec![ValueStmt::Return(ValueExpr::BinOp {
                    op: ValueBinOp::Add,
                    lhs: Box::new(ValueExpr::Var("x".into())),
                    rhs: Box::new(ValueExpr::Lit {
                        value: 500,
                        domain: IntDomain::I32,
                    }),
                    target: IntDomain::I32,
                })],
                else_body: vec![ValueStmt::Return(ValueExpr::Lit {
                    value: 0,
                    domain: IntDomain::I32,
                })],
            }],
        };

        let c_code = emit_refined_value_c(&func).expect("guarded branch is safe");
        assert!(c_code.contains("if ((int64_t)x >= INT64_C(0) && (int64_t)x <= INT64_C(1000))"));
    }

    #[test]
    fn overflowing_or_unrefined_function_refuses_c_emission_fail_closed() {
        // Definite overflow -> Unsafe(UnsignedWrap), refuses emission.
        let unsafe_func = ValueFunction {
            name: "always_wraps".into(),
            params: vec![ValueParam {
                name: "a".into(),
                ty: ValueRefinementType::range(IntDomain::U8, 200, 255),
            }],
            return_domain: IntDomain::U8,
            body: vec![ValueStmt::Return(ValueExpr::BinOp {
                op: ValueBinOp::Add,
                lhs: Box::new(ValueExpr::Var("a".into())),
                rhs: Box::new(ValueExpr::Lit {
                    value: 100,
                    domain: IntDomain::U8,
                }),
                target: IntDomain::U8,
            })],
        };
        let err = emit_refined_value_c(&unsafe_func).unwrap_err();
        assert_eq!(
            err.verdict,
            OverflowVerdict::Unsafe(OverflowKind::UnsignedWrap)
        );

        // Unrefined i32 + 1 -> Unknown, refuses emission.
        let unknown_func = ValueFunction {
            name: "unrefined_inc".into(),
            params: vec![ValueParam {
                name: "x".into(),
                ty: ValueRefinementType::of_domain(IntDomain::I32),
            }],
            return_domain: IntDomain::I32,
            body: vec![ValueStmt::Return(ValueExpr::BinOp {
                op: ValueBinOp::Add,
                lhs: Box::new(ValueExpr::Var("x".into())),
                rhs: Box::new(ValueExpr::Lit {
                    value: 1,
                    domain: IntDomain::I32,
                }),
                target: IntDomain::I32,
            })],
        };
        let err = emit_refined_value_c(&unknown_func).unwrap_err();
        assert_eq!(err.verdict, OverflowVerdict::Unknown);
    }

    #[test]
    fn composing_array_and_value_emitters_deduplicates_stddef_and_preludes() {
        use crate::array_refinement_c_emit::{
            RefinedArrayProgram, RefinedBound, RefinedElemType, RefinedExpr, RefinedFunction,
            RefinedParam, RefinedParamType, RefinedStmt, emit_refined_array_c_into,
        };

        let array_prog = RefinedArrayProgram {
            functions: vec![RefinedFunction {
                name: "read_first".into(),
                params: vec![
                    RefinedParam {
                        name: "buf".into(),
                        ty: RefinedParamType::FixedArray {
                            elem: RefinedElemType::U8,
                            len: 4,
                        },
                    },
                    RefinedParam {
                        name: "idx".into(),
                        ty: RefinedParamType::RefinedIndex {
                            bound: RefinedBound::Const(4),
                        },
                    },
                ],
                return_type: Some(RefinedElemType::U8),
                body: vec![
                    RefinedStmt::ArrayRead {
                        binding: "v".into(),
                        array: "buf".into(),
                        index: RefinedExpr::Var("idx".into()),
                    },
                    RefinedStmt::Return(Some(RefinedExpr::Var("v".into()))),
                ],
            }],
        };

        let val_func = ValueFunction {
            name: "inc_small".into(),
            params: vec![ValueParam {
                name: "x".into(),
                ty: ValueRefinementType::range(IntDomain::U8, 0, 200),
            }],
            return_domain: IntDomain::U8,
            body: vec![ValueStmt::Return(ValueExpr::BinOp {
                op: ValueBinOp::Add,
                lhs: Box::new(ValueExpr::Var("x".into())),
                rhs: Box::new(ValueExpr::Lit {
                    value: 1,
                    domain: IntDomain::U8,
                }),
                target: IntDomain::U8,
            })],
        };

        let mut unit = CUnitBuilder::new();
        emit_refined_array_c_into(&array_prog, &mut unit).unwrap();
        emit_refined_value_c_into(&val_func, &mut unit).unwrap();
        emit_refined_value_c_into(&val_func, &mut unit).unwrap();

        let rendered = unit.render();
        assert_eq!(rendered.matches("#include <stddef.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdint.h>").count(), 1);
        assert_eq!(rendered.matches("#include <stdlib.h>").count(), 1);
        assert_eq!(rendered.matches("typedef struct qcore_u8_slice").count(), 1);
        assert_eq!(
            rendered
                .matches("static inline uint64_t qcore_value_witness_u64")
                .count(),
            1
        );
        assert!(rendered.contains("uint8_t read_first("));
        assert!(rendered.contains("uint8_t inc_small("));
    }
}
