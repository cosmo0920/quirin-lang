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

//! Single-threaded reference-counted shared ownership (`source.rc.v1`).
//!
//! Models Rust-style `Rc<T>` under Quirin's orthogonal semantic domains (§L03):
//!
//! - **Live custody (`L`)**: each `Rc<T>` handle (`rc_new` or `rc_clone`) is an
//!   independent linear binding. Bare `let b = a;` on an `Rc<T>` refuses
//!   (`CopyOfOwned`); cloning is always explicit via `rc_clone`. Explicit
//!   `drop r;` is permitted for early release, and any live `Rc`-allocated
//!   binding still in scope when leaving a `{ ... }` block or returning from a
//!   function is deterministically released in reverse declaration order (LIFO).
//! - **Local bidirectional type inference**: `let r = rc_new(expr);` synthesizes
//!   `Rc<T>` from `expr` (or checks `expr` against an explicit `Rc<T>`
//!   annotation, admitting typed literals such as `let r: Rc<u64> = rc_new(42);`);
//!   `let r2 = rc_clone(r);` synthesizes `Rc<T>` from `r` (and checks any
//!   explicit annotation); `let v = rc_get(r);` and `let v = r.field;`
//!   synthesize copyable leaf types.
//! - **Access authority (`A`)**: shared read-only through `Rc<T>`. Mutation of
//!   inner fields and moving out owned inner leaves refuse fail-closed.
//! - **Effects (`E`)**: `rc_new` and `drop` derive `alloc`.
//! - **Concurrency (`!Send`)**: `Rc<T>` is single-threaded and non-transferable
//!   ([`is_send`] is `false` for any type containing `Rc`).
//! - **Lean parity**: `proof/QCore/RcCustody.lean` (`AuditRcCustody.lean`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::scalar_types::ScalarType;
use crate::std_io::{Level, Rendering};

/// Profile identifier for `std.rc` programs.
pub const PROFILE_ID: &str = "source.rc.v1";

/// Maximum nesting depth for `Rc<...>` and record fields (matching `source.record.v1`).
pub const MAX_RC_NESTING_DEPTH: usize = 8;

/// Maximum number of fields in a record type.
pub const MAX_RECORD_FIELDS: usize = 32;

/// Types admitted in `source.rc.v1`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RcType {
    Scalar(ScalarType),
    Bytes,
    Record(String),
    Rc(Box<RcType>),
}

impl RcType {
    /// Whether values of this type may be copied without cloning or moving.
    #[must_use]
    pub fn is_copy(&self, records: &BTreeMap<String, RcRecordDef>) -> bool {
        match self {
            Self::Scalar(_) => true,
            Self::Bytes | Self::Rc(_) => false,
            Self::Record(name) => records
                .get(name)
                .is_some_and(|def| def.fields.iter().all(|f| f.ty.is_copy(records))),
        }
    }

    /// Whether values of this type are transferable across threads (`Send`).
    /// Any type containing `Rc<_>` is strictly `!Send`.
    #[must_use]
    pub fn is_send(&self, records: &BTreeMap<String, RcRecordDef>) -> bool {
        match self {
            Self::Scalar(_) | Self::Bytes => true,
            Self::Rc(_) => false,
            Self::Record(name) => records
                .get(name)
                .is_some_and(|def| def.fields.iter().all(|f| f.ty.is_send(records))),
        }
    }

    /// Whether values of this type are or contain an `Rc<_>` handle that is
    /// deterministically released on lexical scope exit.
    #[must_use]
    pub fn contains_rc(&self, records: &BTreeMap<String, RcRecordDef>) -> bool {
        match self {
            Self::Scalar(_) | Self::Bytes => false,
            Self::Rc(_) => true,
            Self::Record(name) => records
                .get(name)
                .is_some_and(|def| def.fields.iter().any(|f| f.ty.contains_rc(records))),
        }
    }

    /// Nesting depth of `Rc<...>` wrappers and records (for bounded recursion).
    #[must_use]
    pub fn depth(&self, records: &BTreeMap<String, RcRecordDef>) -> usize {
        self.depth_bounded(records, &mut BTreeSet::new())
    }

    fn depth_bounded(
        &self,
        records: &BTreeMap<String, RcRecordDef>,
        visiting: &mut BTreeSet<String>,
    ) -> usize {
        match self {
            Self::Scalar(_) | Self::Bytes => 0,
            Self::Rc(inner) => 1 + inner.depth_bounded(records, visiting),
            Self::Record(name) => {
                if !visiting.insert(name.clone()) {
                    return MAX_RC_NESTING_DEPTH + 1;
                }
                let max_field = records
                    .get(name)
                    .map(|def| {
                        def.fields
                            .iter()
                            .map(|f| f.ty.depth_bounded(records, visiting))
                            .max()
                            .unwrap_or(0)
                    })
                    .unwrap_or(0);
                visiting.remove(name);
                1 + max_field
            }
        }
    }

    /// Deterministic C identifier suffix for monomorphized `Rc<T>` structs/helpers.
    #[must_use]
    pub fn c_mangle(&self) -> String {
        match self {
            Self::Scalar(scalar) => scalar.name().to_owned(),
            Self::Bytes => "bytes".to_owned(),
            Self::Record(name) => format!("rec_{name}"),
            Self::Rc(inner) => format!("rc_{}", inner.c_mangle()),
        }
    }
}

impl fmt::Display for RcType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scalar(scalar) => f.write_str(scalar.name()),
            Self::Bytes => f.write_str("bytes"),
            Self::Record(name) => f.write_str(name),
            Self::Rc(inner) => write!(f, "Rc<{inner}>"),
        }
    }
}

/// One field in a nominal record declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RcRecordField {
    pub name: String,
    pub ty: RcType,
}

/// Nominal `type NAME { field: Type, ... }` definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RcRecordDef {
    pub name: String,
    pub fields: Vec<RcRecordField>,
}

/// Literal or variable operand in `source.rc.v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RcExpr {
    IntLiteral(i128),
    BoolLiteral(bool),
    FloatLiteral(String),
    Var(String),
    BytesAlloc(usize),
    RecordLit {
        record: String,
        fields: Vec<(String, RcExpr)>,
    },
    RcNew(Box<RcExpr>),
    RcClone(String),
    RcGet(String),
    FieldRead {
        target: String,
        field: String,
    },
}

/// Output sink attached to `source.rc.v1` when `std.io` / `std.logger` is imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RcOutput {
    Print {
        rendering: Rendering,
        operand: String,
    },
    Log {
        level: Level,
        rendering: Rendering,
        operand: String,
    },
    Flush,
}

/// Statements in a `source.rc.v1` function body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RcStmt {
    Let {
        name: String,
        annotation: Option<RcType>,
        expr: RcExpr,
        line: usize,
    },
    /// Attempted mutation through a binding (e.g. `r.field = v;`), always
    /// refused fail-closed on `Rc<T>` targets.
    FieldWrite {
        target: String,
        field: String,
        value: RcExpr,
        line: usize,
    },
    Drop {
        name: String,
        line: usize,
    },
    Output {
        output: RcOutput,
        line: usize,
    },
    /// Lexical block scope `{ ... }`: live `Rc`-allocated bindings declared in
    /// the block are automatically released in LIFO order on block exit.
    Block {
        statements: Vec<RcStmt>,
        line: usize,
    },
    Return {
        line: usize,
    },
}

/// Declared effects on a `source.rc.v1` entry function.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RcEffect {
    Alloc,
    Io,
    Mut,
}

impl RcEffect {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Alloc => "alloc",
            Self::Io => "io",
            Self::Mut => "mut",
        }
    }
}

/// Whole `source.rc.v1` program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RcProgram {
    pub entry: String,
    pub records: Vec<RcRecordDef>,
    pub declared_effects: BTreeSet<RcEffect>,
    pub statements: Vec<RcStmt>,
    pub imports_buffer: bool,
    pub imports_io: bool,
    pub imports_logger: bool,
    pub imports_fmt: bool,
}

/// Refusal kind mapped to `Q051`–`Q057` condition extensions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RcRefusalKind {
    /// `Q051`: malformed type/construct, recursion/depth limit, unsupported payload.
    MalformedShape,
    /// `Q052`: type mismatch, non-Rc clone/get, mutation through Rc, moving owned leaf out of Rc.
    TypeOrAccessError,
    /// `Q054`: custody violation (`NormalPathLeak`, `DoubleDrop`, `UseAfterDrop`, `CopyOfOwned`, `BindingAlreadyExists`).
    CustodyError,
    /// `Q057`: undeclared effect (`alloc`, `io`, `mut`).
    EffectError,
}

/// One diagnostic refusal from [`check_rc_program`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RcRefusal {
    pub kind: RcRefusalKind,
    pub line: usize,
    pub message: String,
}

/// Concrete resolved statement after type inference and custody checking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckedRcStmt {
    Let {
        name: String,
        ty: RcType,
        expr: CheckedRcExpr,
    },
    Drop {
        name: String,
        ty: RcType,
    },
    Output {
        output: RcOutput,
        operand_ty: Option<ScalarType>,
    },
    Block {
        statements: Vec<CheckedRcStmt>,
    },
    Return,
}

/// Concrete resolved expression with every subexpression's concrete [`RcType`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckedRcExpr {
    IntLiteral {
        value: i128,
        ty: ScalarType,
    },
    BoolLiteral(bool),
    FloatLiteral {
        literal: String,
        ty: ScalarType,
    },
    Var {
        name: String,
        ty: RcType,
        moved: bool,
    },
    BytesAlloc(usize),
    RecordLit {
        record: String,
        fields: Vec<(String, CheckedRcExpr)>,
    },
    RcNew {
        inner_ty: RcType,
        value: Box<CheckedRcExpr>,
    },
    RcClone {
        source: String,
        inner_ty: RcType,
    },
    RcGet {
        source: String,
        inner_ty: RcType,
    },
    FieldRead {
        target: String,
        through_rc: bool,
        record: String,
        field: String,
        field_ty: RcType,
    },
}

/// Certified, monomorphized `source.rc.v1` artifact ready for C11 emission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RcCertificate {
    pub profile: &'static str,
    pub entry: String,
    pub records: BTreeMap<String, RcRecordDef>,
    /// Concrete payload types `T` for which `Rc<T>` is instantiated, ordered
    /// bottom-up (dependencies before enclosing types) for C11 declaration order.
    pub rc_instantiations: Vec<RcType>,
    pub checked_statements: Vec<CheckedRcStmt>,
    pub derived_effects: BTreeSet<RcEffect>,
    /// Total `rc_new` allocations and `rc_clone` handle mints checked.
    pub rc_allocations: usize,
    pub rc_clones: usize,
    pub rc_drops: usize,
}

#[derive(Clone, Debug)]
struct BindingState {
    ty: RcType,
    live: bool,
    dropped: bool,
}

#[derive(Default)]
struct ScopeFrame {
    order: Vec<String>,
    bindings: BTreeMap<String, BindingState>,
}

struct ScopeEnv {
    frames: Vec<ScopeFrame>,
}

impl ScopeEnv {
    fn new() -> Self {
        Self {
            frames: vec![ScopeFrame::default()],
        }
    }

    fn push_scope(&mut self) {
        self.frames.push(ScopeFrame::default());
    }

    fn pop_scope(&mut self) -> ScopeFrame {
        self.frames
            .pop()
            .expect("scope stack always has at least the root frame")
    }

    fn contains_key(&self, name: &str) -> bool {
        self.frames
            .iter()
            .rev()
            .any(|frame| frame.bindings.contains_key(name))
    }

    fn get(&self, name: &str) -> Option<&BindingState> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.bindings.get(name))
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut BindingState> {
        self.frames
            .iter_mut()
            .rev()
            .find_map(|frame| frame.bindings.get_mut(name))
    }

    fn insert(&mut self, name: String, state: BindingState) {
        let frame = self
            .frames
            .last_mut()
            .expect("scope stack always has at least the root frame");
        frame.order.push(name.clone());
        frame.bindings.insert(name, state);
    }
}

/// Type-check, infer concrete `Rc<T>` types, verify linear handle custody,
/// shared immutability, and effects for `program`.
pub fn check_rc_program(program: &RcProgram) -> Result<RcCertificate, Vec<RcRefusal>> {
    let mut refusals = Vec::new();
    let mut records = BTreeMap::new();

    for def in &program.records {
        if def.fields.is_empty() || def.fields.len() > MAX_RECORD_FIELDS {
            refusals.push(RcRefusal {
                kind: RcRefusalKind::MalformedShape,
                line: 1,
                message: format!(
                    "record `{}` field count {} is outside 1..={MAX_RECORD_FIELDS}",
                    def.name,
                    def.fields.len()
                ),
            });
            continue;
        }
        if records.insert(def.name.clone(), def.clone()).is_some() {
            refusals.push(RcRefusal {
                kind: RcRefusalKind::MalformedShape,
                line: 1,
                message: format!("duplicate record declaration `{}`", def.name),
            });
        }
    }

    // Validate every record field type (existence, nesting depth, buffer import).
    for def in records.values() {
        let mut seen_fields = BTreeSet::new();
        for field in &def.fields {
            if !seen_fields.insert(field.name.clone()) {
                refusals.push(RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line: 1,
                    message: format!("duplicate field `{}` in record `{}`", field.name, def.name),
                });
            }
            validate_type(
                &field.ty,
                &records,
                program.imports_buffer,
                1,
                &mut refusals,
            );
        }
        if RcType::Record(def.name.clone()).depth(&records) > MAX_RC_NESTING_DEPTH {
            refusals.push(RcRefusal {
                kind: RcRefusalKind::MalformedShape,
                line: 1,
                message: format!(
                    "record `{}` exceeds maximum nesting depth {MAX_RC_NESTING_DEPTH} (or is cyclic)",
                    def.name
                ),
            });
        }
    }

    if !refusals.is_empty() {
        return Err(refusals);
    }

    let mut env = ScopeEnv::new();
    let mut checked_statements = Vec::new();
    let mut derived_effects = BTreeSet::new();
    let mut rc_types = BTreeSet::new();
    let mut rc_allocations = 0usize;
    let mut rc_clones = 0usize;
    let mut rc_drops = 0usize;

    let returned = check_statements(
        &program.statements,
        program,
        &mut env,
        &records,
        &mut checked_statements,
        &mut derived_effects,
        &mut rc_types,
        &mut rc_allocations,
        &mut rc_clones,
        &mut rc_drops,
        &mut refusals,
    );

    if !returned {
        unwind_current_scope(
            &mut env,
            &records,
            0,
            &mut checked_statements,
            &mut derived_effects,
            &mut rc_drops,
            &mut refusals,
        );
    }

    // Verify declared effects cover all derived effects.
    for effect in &derived_effects {
        if !program.declared_effects.contains(effect) {
            refusals.push(RcRefusal {
                kind: RcRefusalKind::EffectError,
                line: 1,
                message: format!(
                    "entry `{}` derives `{}` but does not declare it in `effects {{ ... }}`",
                    program.entry,
                    effect.name()
                ),
            });
        }
    }

    if !refusals.is_empty() {
        return Err(refusals);
    }

    // Order monomorphized `Rc<T>` instantiations bottom-up by nesting depth so
    // inner `Rc<U>` structs are always emitted before outer `Rc<Rc<U>>` / records.
    let mut rc_instantiations: Vec<RcType> = rc_types.into_iter().collect();
    rc_instantiations.sort_by(|a, b| {
        a.depth(&records)
            .cmp(&b.depth(&records))
            .then_with(|| a.cmp(b))
    });

    Ok(RcCertificate {
        profile: PROFILE_ID,
        entry: program.entry.clone(),
        records,
        rc_instantiations,
        checked_statements,
        derived_effects,
        rc_allocations,
        rc_clones,
        rc_drops,
    })
}

#[allow(clippy::too_many_arguments)]
fn check_statements(
    statements: &[RcStmt],
    program: &RcProgram,
    env: &mut ScopeEnv,
    records: &BTreeMap<String, RcRecordDef>,
    checked_statements: &mut Vec<CheckedRcStmt>,
    derived_effects: &mut BTreeSet<RcEffect>,
    rc_types: &mut BTreeSet<RcType>,
    rc_allocations: &mut usize,
    rc_clones: &mut usize,
    rc_drops: &mut usize,
    refusals: &mut Vec<RcRefusal>,
) -> bool {
    let mut returned = false;

    for stmt in statements {
        if returned {
            refusals.push(RcRefusal {
                kind: RcRefusalKind::MalformedShape,
                line: stmt_line(stmt),
                message: "unreachable statement after `return;`".to_owned(),
            });
            break;
        }
        match stmt {
            RcStmt::Let {
                name,
                annotation,
                expr,
                line,
            } => {
                if env.contains_key(name) {
                    refusals.push(RcRefusal {
                        kind: RcRefusalKind::CustodyError,
                        line: *line,
                        message: format!("BindingAlreadyExists: `{name}` is already bound"),
                    });
                    continue;
                }
                if let Some(ann) = annotation {
                    validate_type(ann, records, program.imports_buffer, *line, refusals);
                    if !refusals.is_empty() {
                        continue;
                    }
                }
                match check_expr(
                    expr,
                    annotation.as_ref(),
                    *line,
                    env,
                    records,
                    program.imports_buffer,
                    derived_effects,
                    rc_types,
                    rc_allocations,
                    rc_clones,
                ) {
                    Ok((ty, checked_expr)) => {
                        collect_rc_types(&ty, records, rc_types);
                        env.insert(
                            name.clone(),
                            BindingState {
                                ty: ty.clone(),
                                live: true,
                                dropped: false,
                            },
                        );
                        checked_statements.push(CheckedRcStmt::Let {
                            name: name.clone(),
                            ty,
                            expr: checked_expr,
                        });
                    }
                    Err(refusal) => refusals.push(refusal),
                }
            }
            RcStmt::FieldWrite {
                target,
                field,
                value: _,
                line,
            } => match env.get(target) {
                None => refusals.push(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line: *line,
                    message: format!("unknown binding `{target}`"),
                }),
                Some(binding) if !binding.live => refusals.push(RcRefusal {
                    kind: RcRefusalKind::CustodyError,
                    line: *line,
                    message: format!("UseAfterDrop: `{target}` is no longer live"),
                }),
                Some(binding) if matches!(binding.ty, RcType::Rc(_)) => {
                    refusals.push(RcRefusal {
                        kind: RcRefusalKind::TypeOrAccessError,
                        line: *line,
                        message: format!(
                            "cannot mutate field `{field}` through shared `Rc` handle `{target}`"
                        ),
                    });
                }
                Some(_) => refusals.push(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line: *line,
                    message: format!(
                        "field mutation `{target}.{field} = ...` is outside `source.rc.v1`"
                    ),
                }),
            },
            RcStmt::Drop { name, line } => match env.get_mut(name) {
                None => refusals.push(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line: *line,
                    message: format!("cannot drop unknown binding `{name}`"),
                }),
                Some(binding) => {
                    if binding.ty.is_copy(records) {
                        refusals.push(RcRefusal {
                            kind: RcRefusalKind::TypeOrAccessError,
                            line: *line,
                            message: format!(
                                "cannot `drop` copyable binding `{name}` of type `{}`",
                                binding.ty
                            ),
                        });
                    } else if !binding.live {
                        let kind_label = if binding.dropped {
                            "DoubleDrop"
                        } else {
                            "UseAfterDrop"
                        };
                        refusals.push(RcRefusal {
                            kind: RcRefusalKind::CustodyError,
                            line: *line,
                            message: format!(
                                "{kind_label}: `{name}` was already consumed or dropped"
                            ),
                        });
                    } else {
                        binding.live = false;
                        binding.dropped = true;
                        derived_effects.insert(RcEffect::Alloc);
                        if binding.ty.contains_rc(records) {
                            *rc_drops += 1;
                        }
                        checked_statements.push(CheckedRcStmt::Drop {
                            name: name.clone(),
                            ty: binding.ty.clone(),
                        });
                    }
                }
            },
            RcStmt::Output { output, line } => match output {
                RcOutput::Print { rendering, operand } => {
                    if !program.imports_io || !program.imports_fmt {
                        refusals.push(RcRefusal {
                            kind: RcRefusalKind::MalformedShape,
                            line: *line,
                            message: "`print` requires `#import std.io;` and `#import std.fmt;`"
                                .to_owned(),
                        });
                        continue;
                    }
                    derived_effects.insert(RcEffect::Io);
                    match check_render_operand(operand, *rendering, *line, env) {
                        Ok(scalar_ty) => checked_statements.push(CheckedRcStmt::Output {
                            output: output.clone(),
                            operand_ty: Some(scalar_ty),
                        }),
                        Err(refusal) => refusals.push(refusal),
                    }
                }
                RcOutput::Log {
                    level: _,
                    rendering,
                    operand,
                } => {
                    if !program.imports_logger || !program.imports_fmt {
                        refusals.push(RcRefusal {
                            kind: RcRefusalKind::MalformedShape,
                            line: *line,
                            message: "`log` requires `#import std.logger;` and `#import std.fmt;`"
                                .to_owned(),
                        });
                        continue;
                    }
                    derived_effects.insert(RcEffect::Io);
                    match check_render_operand(operand, *rendering, *line, env) {
                        Ok(scalar_ty) => checked_statements.push(CheckedRcStmt::Output {
                            output: output.clone(),
                            operand_ty: Some(scalar_ty),
                        }),
                        Err(refusal) => refusals.push(refusal),
                    }
                }
                RcOutput::Flush => {
                    if !program.imports_logger {
                        refusals.push(RcRefusal {
                            kind: RcRefusalKind::MalformedShape,
                            line: *line,
                            message: "`flush` requires `#import std.logger;`".to_owned(),
                        });
                        continue;
                    }
                    derived_effects.insert(RcEffect::Io);
                    checked_statements.push(CheckedRcStmt::Output {
                        output: RcOutput::Flush,
                        operand_ty: None,
                    });
                }
            },
            RcStmt::Block {
                statements: inner,
                line,
            } => {
                env.push_scope();
                let mut inner_checked = Vec::new();
                let inner_returned = check_statements(
                    inner,
                    program,
                    env,
                    records,
                    &mut inner_checked,
                    derived_effects,
                    rc_types,
                    rc_allocations,
                    rc_clones,
                    rc_drops,
                    refusals,
                );
                if !inner_returned {
                    unwind_current_scope(
                        env,
                        records,
                        *line,
                        &mut inner_checked,
                        derived_effects,
                        rc_drops,
                        refusals,
                    );
                }
                env.pop_scope();
                checked_statements.push(CheckedRcStmt::Block {
                    statements: inner_checked,
                });
                if inner_returned {
                    returned = true;
                }
            }
            RcStmt::Return { line } => {
                unwind_all_scopes(
                    env,
                    records,
                    *line,
                    checked_statements,
                    derived_effects,
                    rc_drops,
                    refusals,
                );
                checked_statements.push(CheckedRcStmt::Return);
                returned = true;
            }
        }
    }

    returned
}

fn stmt_line(stmt: &RcStmt) -> usize {
    match stmt {
        RcStmt::Let { line, .. }
        | RcStmt::FieldWrite { line, .. }
        | RcStmt::Drop { line, .. }
        | RcStmt::Output { line, .. }
        | RcStmt::Block { line, .. }
        | RcStmt::Return { line } => *line,
    }
}

/// Deterministically release live `Rc`-allocated bindings in the innermost
/// scope in reverse declaration order (LIFO), while refusing leaked non-`Rc`
/// owned bindings (such as raw `bytes`).
fn unwind_frame(
    frame: &mut ScopeFrame,
    records: &BTreeMap<String, RcRecordDef>,
    line: usize,
    checked_statements: &mut Vec<CheckedRcStmt>,
    derived_effects: &mut BTreeSet<RcEffect>,
    rc_drops: &mut usize,
    refusals: &mut Vec<RcRefusal>,
) {
    for name in frame.order.iter().rev() {
        if let Some(binding) = frame.bindings.get_mut(name)
            && binding.live
        {
            if binding.ty.contains_rc(records) {
                binding.live = false;
                binding.dropped = true;
                derived_effects.insert(RcEffect::Alloc);
                *rc_drops += 1;
                checked_statements.push(CheckedRcStmt::Drop {
                    name: name.clone(),
                    ty: binding.ty.clone(),
                });
            } else if !binding.ty.is_copy(records) {
                refusals.push(RcRefusal {
                    kind: RcRefusalKind::CustodyError,
                    line,
                    message: format!(
                        "NormalPathLeak: owned binding `{name}` of type `{}` was not dropped before exit",
                        binding.ty
                    ),
                });
            }
        }
    }
}

fn unwind_current_scope(
    env: &mut ScopeEnv,
    records: &BTreeMap<String, RcRecordDef>,
    line: usize,
    checked_statements: &mut Vec<CheckedRcStmt>,
    derived_effects: &mut BTreeSet<RcEffect>,
    rc_drops: &mut usize,
    refusals: &mut Vec<RcRefusal>,
) {
    if let Some(frame) = env.frames.last_mut() {
        unwind_frame(
            frame,
            records,
            line,
            checked_statements,
            derived_effects,
            rc_drops,
            refusals,
        );
    }
}

fn unwind_all_scopes(
    env: &mut ScopeEnv,
    records: &BTreeMap<String, RcRecordDef>,
    line: usize,
    checked_statements: &mut Vec<CheckedRcStmt>,
    derived_effects: &mut BTreeSet<RcEffect>,
    rc_drops: &mut usize,
    refusals: &mut Vec<RcRefusal>,
) {
    for frame in env.frames.iter_mut().rev() {
        unwind_frame(
            frame,
            records,
            line,
            checked_statements,
            derived_effects,
            rc_drops,
            refusals,
        );
    }
}

fn check_render_operand(
    operand: &str,
    rendering: Rendering,
    line: usize,
    env: &ScopeEnv,
) -> Result<ScalarType, RcRefusal> {
    let binding = env.get(operand).ok_or_else(|| RcRefusal {
        kind: RcRefusalKind::TypeOrAccessError,
        line,
        message: format!("unknown render operand `{operand}`"),
    })?;
    if !binding.live {
        return Err(RcRefusal {
            kind: RcRefusalKind::CustodyError,
            line,
            message: format!("UseAfterDrop: `{operand}` is no longer live"),
        });
    }
    match binding.ty {
        RcType::Scalar(scalar) => {
            if matches!(rendering, Rendering::Hex) && scalar == ScalarType::Bool {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: "`hex` formatting does not accept `bool`".to_owned(),
                });
            }
            if matches!(scalar, ScalarType::F32 | ScalarType::F64)
                && matches!(rendering, Rendering::Hex)
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: "`hex` formatting does not accept floating-point scalars".to_owned(),
                });
            }
            Ok(scalar)
        }
        ref other => Err(RcRefusal {
            kind: RcRefusalKind::TypeOrAccessError,
            line,
            message: format!("cannot render non-scalar `{operand}` of type `{other}`"),
        }),
    }
}

fn validate_type(
    ty: &RcType,
    records: &BTreeMap<String, RcRecordDef>,
    imports_buffer: bool,
    line: usize,
    refusals: &mut Vec<RcRefusal>,
) {
    if ty.depth(records) > MAX_RC_NESTING_DEPTH {
        refusals.push(RcRefusal {
            kind: RcRefusalKind::MalformedShape,
            line,
            message: format!("type `{ty}` exceeds maximum nesting depth {MAX_RC_NESTING_DEPTH}"),
        });
        return;
    }
    match ty {
        RcType::Scalar(_) => {}
        RcType::Bytes => {
            if !imports_buffer {
                refusals.push(RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line,
                    message: "`bytes` payload requires `#import std.buffer;`".to_owned(),
                });
            }
        }
        RcType::Record(name) => {
            if !records.contains_key(name) {
                refusals.push(RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line,
                    message: format!("unknown record type `{name}`"),
                });
            }
        }
        RcType::Rc(inner) => validate_type(inner, records, imports_buffer, line, refusals),
    }
}

fn collect_rc_types(
    ty: &RcType,
    records: &BTreeMap<String, RcRecordDef>,
    out: &mut BTreeSet<RcType>,
) {
    match ty {
        RcType::Scalar(_) | RcType::Bytes => {}
        RcType::Record(name) => {
            if let Some(def) = records.get(name) {
                for field in &def.fields {
                    collect_rc_types(&field.ty, records, out);
                }
            }
        }
        RcType::Rc(inner) => {
            collect_rc_types(inner, records, out);
            out.insert((**inner).clone());
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn check_expr(
    expr: &RcExpr,
    expected: Option<&RcType>,
    line: usize,
    env: &mut ScopeEnv,
    records: &BTreeMap<String, RcRecordDef>,
    imports_buffer: bool,
    derived_effects: &mut BTreeSet<RcEffect>,
    rc_types: &mut BTreeSet<RcType>,
    rc_allocations: &mut usize,
    rc_clones: &mut usize,
) -> Result<(RcType, CheckedRcExpr), RcRefusal> {
    match expr {
        RcExpr::IntLiteral(value) => {
            let scalar = match expected {
                None => ScalarType::I32,
                Some(RcType::Scalar(s))
                    if !matches!(s, ScalarType::Bool | ScalarType::F32 | ScalarType::F64) =>
                {
                    *s
                }
                Some(other) => {
                    return Err(RcRefusal {
                        kind: RcRefusalKind::TypeOrAccessError,
                        line,
                        message: format!("integer literal `{value}` does not match type `{other}`"),
                    });
                }
            };
            // For fixed-width types check exact range; for pointer-width
            // `isize`/`usize` check against the conservative 32-bit portable range
            // when no target width is supplied (matching `ScalarType::fits`).
            let fits_range = match scalar {
                ScalarType::Isize => {
                    *value >= i128::from(i32::MIN) && *value <= i128::from(i32::MAX)
                }
                ScalarType::Usize => *value >= 0 && *value <= i128::from(u32::MAX),
                other => other.contains(*value, None),
            };
            if !fits_range {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!(
                        "integer literal `{value}` is out of range for `{}`",
                        scalar.name()
                    ),
                });
            }
            Ok((
                RcType::Scalar(scalar),
                CheckedRcExpr::IntLiteral {
                    value: *value,
                    ty: scalar,
                },
            ))
        }
        RcExpr::BoolLiteral(value) => {
            if let Some(other) = expected
                && *other != RcType::Scalar(ScalarType::Bool)
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!("boolean literal does not match type `{other}`"),
                });
            }
            Ok((
                RcType::Scalar(ScalarType::Bool),
                CheckedRcExpr::BoolLiteral(*value),
            ))
        }
        RcExpr::FloatLiteral(literal) => {
            let scalar = match expected {
                None => ScalarType::F64,
                Some(RcType::Scalar(s @ (ScalarType::F32 | ScalarType::F64))) => *s,
                Some(other) => {
                    return Err(RcRefusal {
                        kind: RcRefusalKind::TypeOrAccessError,
                        line,
                        message: format!("float literal `{literal}` does not match type `{other}`"),
                    });
                }
            };
            Ok((
                RcType::Scalar(scalar),
                CheckedRcExpr::FloatLiteral {
                    literal: literal.clone(),
                    ty: scalar,
                },
            ))
        }
        RcExpr::BytesAlloc(len) => {
            if !imports_buffer {
                return Err(RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line,
                    message: "`bytes(N)` requires `#import std.buffer;`".to_owned(),
                });
            }
            if *len == 0 {
                return Err(RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line,
                    message: "`bytes(0)` is not permitted; extent must be positive".to_owned(),
                });
            }
            if let Some(other) = expected
                && *other != RcType::Bytes
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!("`bytes({len})` does not match expected type `{other}`"),
                });
            }
            derived_effects.insert(RcEffect::Alloc);
            Ok((RcType::Bytes, CheckedRcExpr::BytesAlloc(*len)))
        }
        RcExpr::Var(name) => {
            let binding = env.get(name).ok_or_else(|| RcRefusal {
                kind: RcRefusalKind::TypeOrAccessError,
                line,
                message: format!("unknown binding `{name}`"),
            })?;
            if !binding.live {
                return Err(RcRefusal {
                    kind: RcRefusalKind::CustodyError,
                    line,
                    message: format!("UseAfterDrop: `{name}` is no longer live"),
                });
            }
            let ty = binding.ty.clone();
            if let Some(exp) = expected
                && *exp != ty
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!("binding `{name}` has type `{ty}`, expected `{exp}`"),
                });
            }
            if !ty.is_copy(records) {
                return Err(RcRefusal {
                    kind: RcRefusalKind::CustodyError,
                    line,
                    message: format!(
                        "CopyOfOwned: `{name}` of type `{ty}` cannot be copied by `let`; use `rc_clone({name})` for `Rc` handles"
                    ),
                });
            }
            Ok((
                ty.clone(),
                CheckedRcExpr::Var {
                    name: name.clone(),
                    ty,
                    moved: false,
                },
            ))
        }
        RcExpr::RecordLit { record, fields } => {
            let def = records
                .get(record)
                .ok_or_else(|| RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line,
                    message: format!("unknown record type `{record}`"),
                })?
                .clone();
            let rec_ty = RcType::Record(record.clone());
            if let Some(exp) = expected
                && *exp != rec_ty
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!("record `{record}` does not match expected type `{exp}`"),
                });
            }
            if fields.len() != def.fields.len() {
                return Err(RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line,
                    message: format!(
                        "record `{record}` expects {} field(s), found {}",
                        def.fields.len(),
                        fields.len()
                    ),
                });
            }
            let mut provided = BTreeMap::new();
            for (fname, fexpr) in fields {
                if provided.insert(fname.as_str(), fexpr).is_some() {
                    return Err(RcRefusal {
                        kind: RcRefusalKind::MalformedShape,
                        line,
                        message: format!("duplicate field `{fname}` in `{record}` literal"),
                    });
                }
            }
            let mut checked_fields = Vec::with_capacity(def.fields.len());
            for field_def in &def.fields {
                let fexpr = provided
                    .get(field_def.name.as_str())
                    .ok_or_else(|| RcRefusal {
                        kind: RcRefusalKind::MalformedShape,
                        line,
                        message: format!(
                            "missing field `{}` in `{record}` literal",
                            field_def.name
                        ),
                    })?;
                let (_, checked_fexpr) = check_move_or_copy_expr(
                    fexpr,
                    Some(&field_def.ty),
                    line,
                    env,
                    records,
                    imports_buffer,
                    derived_effects,
                    rc_types,
                    rc_allocations,
                    rc_clones,
                )?;
                checked_fields.push((field_def.name.clone(), checked_fexpr));
            }
            Ok((
                rec_ty,
                CheckedRcExpr::RecordLit {
                    record: record.clone(),
                    fields: checked_fields,
                },
            ))
        }
        RcExpr::RcNew(inner_expr) => {
            let expected_inner = match expected {
                None => None,
                Some(RcType::Rc(inner)) => Some(inner.as_ref()),
                Some(other) => {
                    return Err(RcRefusal {
                        kind: RcRefusalKind::TypeOrAccessError,
                        line,
                        message: format!("`rc_new(...)` produces `Rc<_>`, expected `{other}`"),
                    });
                }
            };
            let (inner_ty, checked_inner) = check_move_or_copy_expr(
                inner_expr,
                expected_inner,
                line,
                env,
                records,
                imports_buffer,
                derived_effects,
                rc_types,
                rc_allocations,
                rc_clones,
            )?;
            let rc_ty = RcType::Rc(Box::new(inner_ty.clone()));
            if rc_ty.depth(records) > MAX_RC_NESTING_DEPTH {
                return Err(RcRefusal {
                    kind: RcRefusalKind::MalformedShape,
                    line,
                    message: format!(
                        "`{rc_ty}` exceeds maximum nesting depth {MAX_RC_NESTING_DEPTH}"
                    ),
                });
            }
            derived_effects.insert(RcEffect::Alloc);
            rc_types.insert(inner_ty.clone());
            *rc_allocations += 1;
            Ok((
                rc_ty,
                CheckedRcExpr::RcNew {
                    inner_ty,
                    value: Box::new(checked_inner),
                },
            ))
        }
        RcExpr::RcClone(source) => {
            let binding = env.get(source).ok_or_else(|| RcRefusal {
                kind: RcRefusalKind::TypeOrAccessError,
                line,
                message: format!("cannot clone unknown binding `{source}`"),
            })?;
            if !binding.live {
                return Err(RcRefusal {
                    kind: RcRefusalKind::CustodyError,
                    line,
                    message: format!("UseAfterDrop: cannot `rc_clone` dead handle `{source}`"),
                });
            }
            let inner_ty = match &binding.ty {
                RcType::Rc(inner) => (**inner).clone(),
                other => {
                    return Err(RcRefusal {
                        kind: RcRefusalKind::TypeOrAccessError,
                        line,
                        message: format!(
                            "`rc_clone` requires an `Rc<_>` handle, found `{source}` of type `{other}`"
                        ),
                    });
                }
            };
            let rc_ty = RcType::Rc(Box::new(inner_ty.clone()));
            if let Some(exp) = expected
                && *exp != rc_ty
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!("`rc_clone({source})` has type `{rc_ty}`, expected `{exp}`"),
                });
            }
            *rc_clones += 1;
            Ok((
                rc_ty,
                CheckedRcExpr::RcClone {
                    source: source.clone(),
                    inner_ty,
                },
            ))
        }
        RcExpr::RcGet(source) => {
            let binding = env.get(source).ok_or_else(|| RcRefusal {
                kind: RcRefusalKind::TypeOrAccessError,
                line,
                message: format!("cannot read unknown binding `{source}`"),
            })?;
            if !binding.live {
                return Err(RcRefusal {
                    kind: RcRefusalKind::CustodyError,
                    line,
                    message: format!("UseAfterDrop: cannot `rc_get` dead handle `{source}`"),
                });
            }
            let inner_ty = match &binding.ty {
                RcType::Rc(inner) => (**inner).clone(),
                other => {
                    return Err(RcRefusal {
                        kind: RcRefusalKind::TypeOrAccessError,
                        line,
                        message: format!(
                            "`rc_get` requires an `Rc<_>` handle, found `{source}` of type `{other}`"
                        ),
                    });
                }
            };
            if !inner_ty.is_copy(records) {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!(
                        "cannot `rc_get` non-copyable inner type `{inner_ty}` from shared handle `{source}`"
                    ),
                });
            }
            if let Some(exp) = expected
                && *exp != inner_ty
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!("`rc_get({source})` has type `{inner_ty}`, expected `{exp}`"),
                });
            }
            Ok((
                inner_ty.clone(),
                CheckedRcExpr::RcGet {
                    source: source.clone(),
                    inner_ty,
                },
            ))
        }
        RcExpr::FieldRead { target, field } => {
            let binding = env.get(target).ok_or_else(|| RcRefusal {
                kind: RcRefusalKind::TypeOrAccessError,
                line,
                message: format!("cannot read field `{field}` of unknown binding `{target}`"),
            })?;
            if !binding.live {
                return Err(RcRefusal {
                    kind: RcRefusalKind::CustodyError,
                    line,
                    message: format!("UseAfterDrop: `{target}` is no longer live"),
                });
            }
            let (through_rc, record_name) = match &binding.ty {
                RcType::Record(name) => (false, name.clone()),
                RcType::Rc(inner) => match inner.as_ref() {
                    RcType::Record(name) => (true, name.clone()),
                    other => {
                        return Err(RcRefusal {
                            kind: RcRefusalKind::TypeOrAccessError,
                            line,
                            message: format!(
                                "cannot project field `{field}` from `Rc<{other}>` (`{target}`)"
                            ),
                        });
                    }
                },
                other => {
                    return Err(RcRefusal {
                        kind: RcRefusalKind::TypeOrAccessError,
                        line,
                        message: format!(
                            "cannot project field `{field}` from non-record `{target}` of type `{other}`"
                        ),
                    });
                }
            };
            let def = records.get(&record_name).ok_or_else(|| RcRefusal {
                kind: RcRefusalKind::MalformedShape,
                line,
                message: format!("unknown record type `{record_name}`"),
            })?;
            let field_def = def
                .fields
                .iter()
                .find(|f| f.name == *field)
                .ok_or_else(|| RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!("record `{record_name}` has no field `{field}`"),
                })?;
            if !field_def.ty.is_copy(records) {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!(
                        "cannot move non-copyable field `{field}` of type `{}` out of `{target}`",
                        field_def.ty
                    ),
                });
            }
            if let Some(exp) = expected
                && *exp != field_def.ty
            {
                return Err(RcRefusal {
                    kind: RcRefusalKind::TypeOrAccessError,
                    line,
                    message: format!(
                        "`{target}.{field}` has type `{}`, expected `{exp}`",
                        field_def.ty
                    ),
                });
            }
            Ok((
                field_def.ty.clone(),
                CheckedRcExpr::FieldRead {
                    target: target.clone(),
                    through_rc,
                    record: record_name,
                    field: field.clone(),
                    field_ty: field_def.ty.clone(),
                },
            ))
        }
    }
}

/// Like [`check_expr`], but a `Var(name)` in a move-consuming position (the
/// payload of `rc_new(...)` or a field initializer of a record literal) moves
/// an owned binding instead of refusing with `CopyOfOwned`.
#[allow(clippy::too_many_arguments)]
fn check_move_or_copy_expr(
    expr: &RcExpr,
    expected: Option<&RcType>,
    line: usize,
    env: &mut ScopeEnv,
    records: &BTreeMap<String, RcRecordDef>,
    imports_buffer: bool,
    derived_effects: &mut BTreeSet<RcEffect>,
    rc_types: &mut BTreeSet<RcType>,
    rc_allocations: &mut usize,
    rc_clones: &mut usize,
) -> Result<(RcType, CheckedRcExpr), RcRefusal> {
    if let RcExpr::Var(name) = expr {
        let binding = env.get_mut(name).ok_or_else(|| RcRefusal {
            kind: RcRefusalKind::TypeOrAccessError,
            line,
            message: format!("unknown binding `{name}`"),
        })?;
        if !binding.live {
            return Err(RcRefusal {
                kind: RcRefusalKind::CustodyError,
                line,
                message: format!("UseAfterDrop: `{name}` is no longer live"),
            });
        }
        let ty = binding.ty.clone();
        if let Some(exp) = expected
            && *exp != ty
        {
            return Err(RcRefusal {
                kind: RcRefusalKind::TypeOrAccessError,
                line,
                message: format!("binding `{name}` has type `{ty}`, expected `{exp}`"),
            });
        }
        let moved = !ty.is_copy(records);
        if moved {
            binding.live = false;
        }
        return Ok((
            ty.clone(),
            CheckedRcExpr::Var {
                name: name.clone(),
                ty,
                moved,
            },
        ));
    }
    check_expr(
        expr,
        expected,
        line,
        env,
        records,
        imports_buffer,
        derived_effects,
        rc_types,
        rc_allocations,
        rc_clones,
    )
}
